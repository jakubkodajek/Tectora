//! The roof check (ADR 0010): `set_evidence` records what the builder read
//! from the drawings in the job, `check_roof` checks the job against its
//! calculation, that evidence and the drawn lines of its roof plan. The
//! rules are the core's ([`tectora_core::roofcheck`]); here the drawn lines
//! are read, in a drawing worker with a memory and time cap, so a PDF that
//! fails makes only the drawing items `cannot_check`.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use serde_json::{Value, json};
use tectora_core::commands::CommandError;
use tectora_core::edit::evidence::EvidenceInput;
use tectora_core::roofcheck::{DrawnLines, SheetFit, SheetLines};

use crate::Server;
use crate::args::arg_str;
use crate::server::ToolResult;
use crate::tools::{id_prop, schema, summary_prop};

/// The worker call that reads a sheet's drawn lines and answers the shares
/// the check asks for. Not a tool: the server starts it for `check_roof`.
pub(crate) const SHEET_SHARES: &str = "sheet_shares";

/// One share the check asks for: sheet ends (mm) and the tolerance.
type Query = ([f64; 2], [f64; 2], f64);

const READING_KINDS: [&str; 10] = [
    "roof_area",
    "plan_area",
    "area_by_pitch",
    "ridge_height",
    "eave_height",
    "pitch",
    "overhang",
    "wall_length",
    "extent_x",
    "extent_y",
];

pub(crate) fn set_evidence_tool() -> Value {
    let point =
        json!({ "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 });
    json!({
        "name": "set_evidence",
        "description": "Record what you read from the drawings in the job (step 6 of the guide), replacing the evidence it has: the `sheets` you used and every value you read (`readings`). `[]` for both removes it. A sheet: `file` (the attached drawing, see attach_file), `page` from 0, `role` (roof_plan | plan | elevation | section | other), `title` as printed, and for the roof plan the measured `scale` (100 for 1:100) and `origin_sheet_mm`, the sheet point of the model's (0, 0) as trace_outline gives it (sheet mm, y down): check_roof then measures the walls and roof lines against that sheet. A reading: `kind` (roof_area, plan_area: whole job, m²; area_by_pitch with `pitch_deg`: one pitch group, m²; ridge_height of `part`, eave_height of `part` (and `wall`), m; pitch, overhang, wall_length of `part` + `wall`; extent_x / extent_y of the wall lines, of `part` or the whole job, m; `extent_x`, `extent_y` and `wall_length` are measured on the wall lines, not along the roof edge: a dimension of the roof edge is the wall-line value plus the overhang at both ends (roof edge 21.90 m = walls 20.42 m + 2 × 0.74 m), so record the wall-line value.), `value`, `text` as printed (\"+5,810\"), `sheet` (index into `sheets`) and `at_sheet_mm` where you read it, `unsure: true` and `note` (why) for a value you could not read or had to assume. Readings keep an `id` you pass back; new ones get the job's next id (`evidence.next_reading_id`), never one used before. Not roof input: it changes no figure and no stored offer result. Limits: 50 sheets, 500 readings; refusals end with their code (`evidence_limit`, `evidence_file`, `evidence_sheet`, `evidence_target` for a part or wall the job does not have or a kind without the part, wall or pitch it needs, `evidence_duplicate_id`, `out_of_range`); a refused call saves nothing. The answer counts the evidence and names sheets not attached to the job yet. `plan_area` is the roof's plan projection with the overhangs, not the built-up area of the building, compared gross (roof windows, chimneys and openings counted in); `roof_area` and `area_by_pitch` are net of them, as calc gives them. Ids run from 1 to 2147483647; after 2147483647 a reading without `id` is refused.",
        "inputSchema": schema(json!({
            "id": id_prop(),
            "sheets": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "file": { "type": "string" },
                        "page": { "type": "integer" },
                        "role": { "type": "string", "enum": ["roof_plan", "plan", "elevation", "section", "other"] },
                        "title": { "type": "string" },
                        "scale": { "type": "number", "description": "Plot scale denominator, 1 to 10000." },
                        "origin_sheet_mm": point,
                    },
                    "required": ["file", "role"]
                }
            },
            "readings": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer" },
                        "kind": { "type": "string", "enum": READING_KINDS, "description": "What was read; extent_x, extent_y and wall_length on the wall lines, not the roof edge (the roof edge adds the overhang at both ends)." },
                        "value": { "type": "number" },
                        "text": { "type": "string" },
                        "sheet": { "type": "integer" },
                        "at_sheet_mm": point,
                        "part": { "type": "integer" },
                        "wall": { "type": "integer" },
                        "pitch_deg": { "type": "number" },
                        "unsure": { "type": "boolean" },
                        "note": { "type": "string" },
                    },
                    "required": ["kind", "value"]
                }
            },
            "summary": summary_prop(),
        }), &["id", "summary", "readings"]),
    })
}

pub(crate) fn check_roof_tool() -> Value {
    json!({
        "name": "check_roof",
        "description": "Check a job without changing it (step 6 of the guide): every item has a stable `code`, a `group` (calc, drawing, evidence, process), a `status` (ok, warning, cannot_check with its `reason`) and the numbers behind it. calc: `calc_error` (`detail`: the error kind, `target.part`), `calc_warning` / `calc_notice` (`detail`: the warning kind, `warning`: the warning as calc gives it; notices are ok), `input_notice` (`break` for a pitch break), `model_problem`, `not_calculated`, `calc_ok`. drawing (on each roof plan of the evidence with `scale` and `origin_sheet_mm`, or the `sheet` given here): `outline_on_drawing` per wall (`actual`: share of the wall, or of its eave line, `on`: wall | eave, lying on drawn lines; warning under `threshold` 0.5; only the pieces outside the other buildings are measured, a wall wholly inside another building has no item), `roof_lines_on_drawing` per kind (ridge, hip, valley; length-weighted share, `lines`, `below`) and `roof_line_on_drawing` for each line under the threshold (`a`, `b` in m), `drawing_not_checked` (`reason`: no_sheet, sheet_not_attached, sheet_unreadable, no_vector_lines, roof_off_sheet, not_calculated, too_many_sheets for a roof plan past the first 4, out_of_range for a sheet out of range, no_file_name for a sheet whose file name in the job file was only control characters, files_unreadable when the job's files cannot be listed, evidence_over_limit). evidence: `evidence_reading` per reading (`expected`: the drawing's value, `actual`: the calculation's, `difference` = actual − expected, `tolerance`, `unit`, `unsure`; cannot_check reasons target_missing, not_calculated, no_pitch_group, gable_wall, out_of_range), `evidence_missing`, `evidence_over_limit` (a job file with more than 50 sheets or 500 readings: none is read; record the evidence again with set_evidence). process (jobs with evidence): `sheet_not_attached`, `job_data_missing`, `notes_empty`, `files_not_listed` (cannot_check, reason files_unreadable: the job's files cannot be listed; list_files says why). `status` is the worst item, `counts` per status and the unsure readings. An ok on the drawing items is not a proof: any drawn line along a roof line counts (tile hatching); look at view_drawing with `overlay` too. Every warning is yours to resolve: fix the roof or a reading you entered wrong, at most two rounds, then tell the user what is still open; never bend the roof or a reading to make an item pass.",
        "inputSchema": schema(json!({
            "id": id_prop(),
            "sheet": {
                "type": "object",
                "description": "A roof plan to check against instead of the evidence's (a job drawn by hand, or before set_evidence): the attached `file` or a `path`, `page`, the measured `scale` and the sheet point (mm) of the model's (0, 0) as `origin`.",
                "properties": {
                    "file": { "type": "string" },
                    "path": { "type": "string" },
                    "page": { "type": "integer" },
                    "scale": { "type": "number" },
                    "origin": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
                },
                "required": ["scale", "origin"]
            },
        }), &["id"]),
    })
}

/// Records the queries of a first pass of the check (the shares asked do
/// not depend on the answers), answering 0.
#[derive(Default)]
struct Recorder(RefCell<Vec<Query>>);

impl DrawnLines for Recorder {
    fn share(&self, a: [f64; 2], b: [f64; 2], tol_mm: f64) -> f64 {
        self.0.borrow_mut().push((a, b, tol_mm));
        0.0
    }
}

/// Answers the shares read in the worker, in the order they were asked.
struct Replay {
    shares: Vec<f64>,
    next: Cell<usize>,
    page_mm: Option<[f64; 2]>,
}

impl DrawnLines for Replay {
    fn share(&self, _: [f64; 2], _: [f64; 2], _: f64) -> f64 {
        let i = self.next.get();
        self.next.set(i + 1);
        self.shares.get(i).copied().unwrap_or(0.0)
    }

    fn page_mm(&self) -> Option<[f64; 2]> {
        self.page_mm
    }
}

/// The drawn lines of a page as the check reads them.
pub(crate) struct PageLines<'a>(pub(crate) &'a tectora_drawing::PageContent);

impl DrawnLines for PageLines<'_> {
    fn share(&self, a: [f64; 2], b: [f64; 2], tol_mm: f64) -> f64 {
        self.0.drawn_share(a, b, tol_mm)
    }
}

/// A sheet to check against: where its file is, or why it cannot be read.
struct Source {
    index: usize,
    fit: SheetFit,
    file: Option<String>,
    path: Result<(PathBuf, usize), &'static str>,
}

fn finite_pair(v: &Value) -> Option<[f64; 2]> {
    let a = v.as_array().filter(|a| a.len() == 2)?;
    let p = [a[0].as_f64()?, a[1].as_f64()?];
    p.iter()
        .all(|x| x.is_finite() && x.abs() <= tectora_core::model::MAX_ABS_VALUE)
        .then_some(p)
}

impl Server {
    pub(crate) fn set_evidence(&self, args: &Value) -> ToolResult {
        let summary = arg_str(args, "summary")?;
        let (id, before) = self.load(args)?;
        let input: EvidenceInput = serde_json::from_value(json!({
            "sheets": args.get("sheets").filter(|v| !v.is_null()).cloned().unwrap_or(json!([])),
            "readings": args.get("readings").cloned().unwrap_or(Value::Null),
        }))
        .map_err(|e| format!("evidence: {e}; nothing was changed"))?;
        let mut p = before.clone();
        tectora_core::edit::evidence::set_evidence(&mut p, &input)?;
        let mut out = self.commit(Some(&id), Some(&before), &p, summary)?;
        let ev = p.evidence.clone().unwrap_or_default();
        out["evidence"] = json!({
            "sheets": ev.sheets.len(),
            "readings": ev.readings.len(),
            "unsure": ev.unsure(),
        });
        // Only files that could be listed are called missing (ERR-003).
        let listed = self.store.try_attachments(&id);
        let attached: Vec<String> = listed
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|a| tectora_core::nfc::nfc(&a.name).into_owned())
            .collect();
        let missing: Vec<&str> = ev
            .sheets
            .iter()
            .map(|s| s.file.as_str())
            .filter(|f| !attached.iter().any(|a| a == f))
            .collect();
        if let Err(e) = &listed
            && !ev.sheets.is_empty()
        {
            let note = out["note"].as_str().unwrap_or("Saved.").to_string();
            out["note"] = json!(format!(
                "{note} The job's files could not be listed ({e}), so check_roof cannot read the sheets; tell the user (list_files gives the reason)."
            ));
        } else if !missing.is_empty() {
            let note = out["note"].as_str().unwrap_or("Saved.").to_string();
            out["note"] = json!(format!(
                "{note} Not attached to the job yet: {}; attach them with attach_file so the user and check_roof can read them.",
                missing.join(", ")
            ));
        }
        Ok(out)
    }

    pub(crate) fn check_roof(&self, args: &Value) -> ToolResult {
        let (id, p) = self.load(args)?;
        // `None` when the job's files cannot be listed (ERR-003).
        let listed = self.store.try_attachments(&id).ok();
        let attachments = listed.as_deref();
        let given = args.get("sheet").filter(|v| !v.is_null());
        let sources = match given {
            Some(sheet) => vec![self.given_sheet(&id, &p, attachments, sheet)?],
            None => self.registered_sheets(&id, &p, attachments),
        };
        self.live(
            "comparing",
            Some(&p.name),
            format!("Checking “{}”", p.name),
            Some(&id),
        );
        let roofs = self.roof_of(&p).ok_or_else(|| CommandError {
            code: tectora_core::work::CODE,
            detail: tectora_core::work::TOO_COMPLEX.into(),
        });
        // First pass: the shares the check asks of each sheet.
        let recorders: Vec<Recorder> = sources.iter().map(|_| Recorder::default()).collect();
        let first: Vec<(usize, SheetFit, SheetLines)> = sources
            .iter()
            .zip(&recorders)
            .map(|(s, r)| (s.index, s.fit, sheet_lines(s, r)))
            .collect();
        let _ = tectora_core::roofcheck::run_listed(&p, &roofs, attachments, &first, "no_sheet");
        // The shares of every sheet, read in one capped worker: one time
        // budget for the whole call, each file and page read once (BUG-1).
        let queries: Vec<Vec<Query>> = recorders.iter().map(|r| r.0.borrow().clone()).collect();
        let read = self.sheets_shares(&sources, &queries);
        let second: Vec<(usize, SheetFit, SheetLines)> = sources
            .iter()
            .zip(&read)
            .map(|(s, r)| {
                let lines = match r {
                    Ok(replay) => SheetLines::Lines(replay as &dyn DrawnLines),
                    Err(reason) => SheetLines::Unavailable(reason),
                };
                (s.index, s.fit, lines)
            })
            .collect();
        let answer =
            tectora_core::roofcheck::run_listed(&p, &roofs, attachments, &second, "no_sheet");
        let mut v = serde_json::to_value(answer).map_err(|e| e.to_string())?;
        v["id"] = json!(id);
        // A sheet given here may not be in the evidence: name its file.
        if let Some(list) = v["checked"]["sheets"].as_array_mut() {
            for (entry, s) in list.iter_mut().zip(&sources) {
                if entry.get("file").is_none_or(Value::is_null)
                    && let Some(f) = &s.file
                {
                    entry["file"] = json!(f);
                }
            }
        }
        Ok(v)
    }

    /// The evidence's roof plans with a scale and an origin.
    fn registered_sheets(
        &self,
        id: &str,
        p: &tectora_core::Project,
        attachments: Option<&[tectora_core::store::Attachment]>,
    ) -> Vec<Source> {
        let sheets = p.evidence.as_ref().map_or(&[][..], |e| e.sheets.as_slice());
        tectora_core::roofcheck::drawing::registered_roof_plans(p)
            .into_iter()
            .filter_map(|(index, fit)| {
                let s = sheets.get(index)?;
                let attached = attachments.map(|list| {
                    list.iter()
                        .any(|a| tectora_core::nfc::nfc(&a.name) == tectora_core::nfc::nfc(&s.file))
                });
                let path = if attached.is_none() {
                    Err("files_unreadable")
                } else if attached == Some(true) {
                    self.store
                        .attachment_path(id, &s.file)
                        .map(|p| (p, s.page as usize))
                        .map_err(|_| "sheet_unreadable")
                } else {
                    Err("sheet_not_attached")
                };
                Some(Source {
                    index,
                    fit,
                    file: Some(s.file.clone()),
                    path,
                })
            })
            .collect()
    }

    /// The `sheet` argument: an attached `file` or a readable `path`, with
    /// its scale and origin.
    fn given_sheet(
        &self,
        id: &str,
        p: &tectora_core::Project,
        attachments: Option<&[tectora_core::store::Attachment]>,
        sheet: &Value,
    ) -> Result<Source, String> {
        let scale = sheet
            .get("scale")
            .and_then(Value::as_f64)
            .filter(|s| s.is_finite() && (1.0..=10_000.0).contains(s))
            .ok_or("`sheet.scale` must be the plot scale denominator, 1 to 10000")?;
        let origin = sheet
            .get("origin")
            .and_then(finite_pair)
            .ok_or("`sheet.origin` must be [x, y] in sheet mm, within ±100000")?;
        let page = match sheet.get("page") {
            None | Some(Value::Null) => 0,
            Some(v) => v
                .as_u64()
                .filter(|p| *p <= u64::from(tectora_core::model::MAX_SHEET_PAGE))
                .ok_or("`sheet.page` must be a whole number from 0 to 9999")?
                as usize,
        };
        let file = sheet.get("file").and_then(Value::as_str);
        let path = sheet.get("path").and_then(Value::as_str);
        let (path, name) = match (file, path) {
            (Some(f), None) => {
                let Some(attachments) = attachments else {
                    return Err(format!(
                        "the files of job `{id}` could not be listed (list_files gives the reason); pass `path` or tell the user"
                    ));
                };
                let attached = attachments
                    .iter()
                    .any(|a| tectora_core::nfc::nfc(&a.name) == tectora_core::nfc::nfc(f));
                if !attached {
                    return Err(format!(
                        "`{}` is not attached to job `{id}`; attach it with attach_file or pass `path`",
                        tectora_core::edit::clean_line(f, 80)
                    ));
                }
                (
                    self.store
                        .attachment_path(id, f)
                        .map_err(crate::present::coded_file)?,
                    f.to_string(),
                )
            }
            (None, Some(path)) => {
                let path = PathBuf::from(path);
                self.readable_path(&path, "read_drawing")?;
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                (path, name)
            }
            _ => return Err("`sheet` needs `file` (an attached drawing) or `path`".into()),
        };
        // The evidence's sheet of this file and page, if it has one.
        let sheets = p.evidence.as_ref().map_or(&[][..], |e| e.sheets.as_slice());
        let index = sheets
            .iter()
            .position(|s| {
                tectora_core::nfc::nfc(&s.file) == tectora_core::nfc::nfc(&name)
                    && s.page as usize == page
            })
            .unwrap_or(sheets.len());
        Ok(Source {
            index,
            fit: SheetFit {
                scale,
                origin_sheet_mm: origin,
            },
            file: Some(name),
            path: Ok((path, page)),
        })
    }

    /// The shares of each source's `queries` (and its page size), read in
    /// one drawing worker with one time budget: the sources grouped by
    /// file and page, so a page shared by several sheets is read once.
    /// The reason code for a source whose sheet gives none.
    fn sheets_shares(
        &self,
        sources: &[Source],
        queries: &[Vec<Query>],
    ) -> Vec<Result<Replay, &'static str>> {
        // The distinct pages, and for each source its page and offset there.
        let mut pages: Vec<(PathBuf, usize, Vec<Query>)> = Vec::new();
        let mut slot: Vec<Result<(usize, usize, usize), &'static str>> = Vec::new();
        for (s, q) in sources.iter().zip(queries) {
            slot.push(s.path.clone().map(|(path, page)| {
                let k = match pages.iter().position(|(p, n, _)| *p == path && *n == page) {
                    Some(k) => k,
                    None => {
                        pages.push((path, page, Vec::new()));
                        pages.len() - 1
                    }
                };
                let at = pages[k].2.len();
                pages[k].2.extend_from_slice(q);
                (k, at, q.len())
            }));
        }
        let answers: Vec<PageAnswer> = if pages.is_empty() {
            Vec::new()
        } else {
            // The pages of a file side by side: the worker keeps one file
            // open at a time.
            let mut order: Vec<usize> = (0..pages.len()).collect();
            order.sort_by(|&a, &b| pages[a].0.cmp(&pages[b].0));
            let args = json!({
                "pages": order.iter().map(|&k| &pages[k]).map(|(path, page, q)| json!({
                    "path": path.display().to_string(),
                    "page": page,
                    "queries": q.iter().map(|(a, b, t)| [a[0], a[1], b[0], b[1], *t]).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
            });
            match self.run_sheet_worker(&args) {
                Ok(answer) => {
                    let mut got = vec![Err("sheet_unreadable"); pages.len()];
                    for (sent, &k) in order.iter().enumerate() {
                        got[k] = page_answer(answer["pages"].get(sent));
                    }
                    got
                }
                // Out of time or memory, or broken: no page was read.
                Err(_) => vec![Err("sheet_unreadable"); pages.len()],
            }
        };
        slot.into_iter()
            .map(|s| {
                let (k, at, n) = s?;
                let (shares, page_mm) =
                    answers.get(k).cloned().unwrap_or(Err("sheet_unreadable"))?;
                Ok(Replay {
                    shares: shares
                        .get(at..at + n)
                        .map_or_else(Vec::new, <[f64]>::to_vec),
                    next: Cell::new(0),
                    page_mm,
                })
            })
            .collect()
    }

    /// [`SHEET_SHARES`] in this process: opens each file once (the paths
    /// were checked by the server that asked) and answers the shares and
    /// the size of each page.
    pub(crate) fn sheet_shares_here(&self, args: &Value) -> ToolResult {
        let max = tectora_drawing::MAX_PDF_BYTES as u64;
        let open = |path: &str| {
            tectora_core::store::open_regular(std::path::Path::new(path), max)
                .map_err(|e| e.to_string())
                .and_then(|file| {
                    let mut bytes = Vec::new();
                    std::io::Read::read_to_end(&mut std::io::Read::take(file, max + 1), &mut bytes)
                        .map_err(|e| e.to_string())?;
                    if bytes.len() as u64 > max {
                        return Err("too large".to_string());
                    }
                    tectora_drawing::Drawing::open(bytes).map_err(|e| e.to_string())
                })
        };
        let pages = args["pages"].as_array().map_or(&[][..], Vec::as_slice);
        // The file read last, kept for its next pages (the server groups
        // the pages of a file together).
        let mut current: Option<(String, Result<tectora_drawing::Drawing, String>)> = None;
        let mut out = Vec::with_capacity(pages.len());
        for p in pages {
            let path = p.get("path").and_then(Value::as_str).unwrap_or("");
            let page = p.get("page").and_then(Value::as_u64).unwrap_or(0) as usize;
            if current.as_ref().is_none_or(|(c, _)| c != path) {
                // The previous file is freed before the next is read.
                drop(current.take());
                current = Some((path.to_string(), open(path)));
            }
            let Some((_, Ok(drawing))) = &current else {
                out.push(json!({ "unavailable": "sheet_unreadable" }));
                continue;
            };
            let Ok(content) = drawing.content(page) else {
                out.push(json!({ "unavailable": "sheet_unreadable" }));
                continue;
            };
            if content.segments.is_empty() {
                out.push(json!({ "unavailable": "no_vector_lines" }));
                continue;
            }
            let lines = PageLines(&content);
            let shares: Vec<f64> = p["queries"]
                .as_array()
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .map(|q| {
                    let n: Vec<f64> = q
                        .as_array()
                        .map_or(&[][..], Vec::as_slice)
                        .iter()
                        .filter_map(Value::as_f64)
                        .collect();
                    match n[..] {
                        [ax, ay, bx, by, t] if n.iter().all(|x| x.is_finite()) => {
                            lines.share([ax, ay], [bx, by], t)
                        }
                        _ => 0.0,
                    }
                })
                .collect();
            let size = drawing.page_size_mm(page).ok().map(|(w, h)| [w, h]);
            out.push(json!({ "shares": shares, "page_mm": size }));
        }
        Ok(json!({ "pages": out }))
    }
}

/// One page of the worker's answer: its shares and size (mm), or why it
/// gives none.
type PageAnswer = Result<(Vec<f64>, Option<[f64; 2]>), &'static str>;

/// [`PageAnswer`] of the worker's JSON for one page.
fn page_answer(a: Option<&Value>) -> PageAnswer {
    let a = a.ok_or("sheet_unreadable")?;
    if let Some(reason) = a.get("unavailable").and_then(Value::as_str) {
        return Err(match reason {
            "no_vector_lines" => "no_vector_lines",
            _ => "sheet_unreadable",
        });
    }
    let shares = a["shares"]
        .as_array()
        .ok_or("sheet_unreadable")?
        .iter()
        .map(|s| s.as_f64().filter(|x| x.is_finite()).unwrap_or(0.0))
        .collect();
    let page_mm = a.get("page_mm").and_then(finite_pair);
    Ok((shares, page_mm))
}

/// The lines of the first pass: the recorder for a sheet that can be read,
/// else the reason it cannot.
fn sheet_lines<'a>(s: &Source, r: &'a Recorder) -> SheetLines<'a> {
    match &s.path {
        Ok(_) => SheetLines::Lines(r),
        Err(reason) => SheetLines::Unavailable(reason),
    }
}
