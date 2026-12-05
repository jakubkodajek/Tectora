//! Exports of a finished roof for the offer: the plan drawing with line
//! lengths, face areas and pitches (SVG and PDF), and the text list the
//! user pastes into the price sheet.
//!
//! The text list reproduces DACAD's "Liste" (Data > Listen, DACAD.exe
//! FUN_00d0ac30, string table 1750-1782) as TERRAN's DACAD build writes it
//! for the price sheet: Slovak section heads, line and material names with
//! their numeric prefixes (`6 Odkvap -`, `Škridla - `). TERRAN's price sheet
//! looks up exactly these words, so they are the export payload and stay as
//! they are in every UI language.
//!
//! The layout is byte for byte the list TERRAN's DACAD wrote for a real job
//! (2026-11-08, test `the_list_is_terrans_dacad_list`): a head line, then
//! the roof windows when there are any (`STREŠNÉ OKNÁ`), the faces with
//! their rafter length and their deductions (`STREŠNÉ PLOCHY`), the wall
//! and material totals (`PLOCHY`, `Stena : 1` first) and the line totals
//! (`LÍNIE`). Values are checked against lists DACAD wrote under Wine for
//! a 10 × 8 m hip roof (2026-11-08) and for the same roof with a window
//! and a chimney (runs P3a and P3c, 2026-11-10).
//!
//! The sheet (`__VYPOCTY_<date> CZ.xls`, sheet DATA, pasted at DH69) reads
//! face areas only from rows 73-115, i.e. the first 41 faces; DACAD's list
//! has the same limit. Not verified against DACAD: how it numbers dormer
//! faces (here `Z<parts + 1>.nn`, one number for all dormers) and the wall
//! area of several joined roofs.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::Project;
use crate::result::{LineKind, RoofGeometry};

mod labels;
mod list;
mod pdf;
mod sheet;
mod summary;
mod svg;
use labels::*;
pub use list::*;
pub use pdf::*;
pub use sheet::*;
pub use summary::*;
pub use svg::*;

/// The text list alone, checked like [`checked`], without drawing the
/// sheet (MCP `export_list`; audit HUNTC-001).
pub fn checked_list(project: &Project, opts: &ListOptions) -> Result<String, String> {
    project.check_limits()?;
    Ok(crate::work::calculate(|| dacad_list(project, opts))?)
}

/// [`checked_list`] with the list's summary (the tables the Export dialog
/// shows beside the text), from one calculation of the roofs.
pub fn checked_list_with_summary(
    project: &Project,
    opts: &ListOptions,
) -> Result<(String, ListSummary), String> {
    project.check_limits()?;
    Ok(crate::work::calculate(|| {
        let geos = crate::calc::generate_project(project);
        (
            dacad_list_of(project, &geos, opts),
            list_summary_of(project, &geos, opts),
        )
    })?)
}

/// What the Export dialog shows: the list, the sheet (SVG) and the list's
/// summary, from one calculation of the roofs.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Preview {
    pub list: String,
    pub svg: String,
    pub summary: ListSummary,
}

/// [`Preview`] of a project whose input was checked; bounded and guarded
/// like every calculation ([`crate::work::calculate`]).
pub fn preview(
    project: &Project,
    opts: &ListOptions,
    names: &BTreeMap<String, String>,
) -> Result<Preview, crate::work::Refusal> {
    crate::work::calculate(|| {
        let geos = crate::calc::generate_project(project);
        let info = SheetInfo {
            stamp: opts.stamp.clone(),
            decimals: opts.decimals,
        };
        Preview {
            list: dacad_list_of(project, &geos, opts),
            svg: sheet_svg(&plan_sheet_named_of(project, &geos, &info, names)),
            summary: list_summary_of(project, &geos, opts),
        }
    })
}

/// `dd.mm.yyyy hh:mm` of a Unix time in milliseconds, in UTC (for callers
/// without the user's clock, e.g. the MCP server; the app passes local time).
pub fn utc_stamp(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{day:02}.{month:02}.{year:04} {:02}:{:02}",
        rem / 3600,
        rem % 3600 / 60
    )
}

// ---------------------------------------------------------------------------
// Plan drawing

/// The list and the plan sheet (SVG) of a project from the app or an AI
/// client: the project is checked against the model's limits first and a
/// failing calculation is an error, never a panic.
pub fn checked(project: &Project, opts: &ListOptions) -> Result<(String, String), String> {
    checked_named(project, opts, &BTreeMap::new())
}

/// [`checked`] with the sheet's legend of line names (see [`plan_sheet_named`]).
pub fn checked_named(
    project: &Project,
    opts: &ListOptions,
    names: &BTreeMap<String, String>,
) -> Result<(String, String), String> {
    project.check_limits()?;
    Ok(crate::work::calculate(|| {
        let geos = crate::calc::generate_project(project);
        let info = SheetInfo {
            stamp: opts.stamp.clone(),
            decimals: opts.decimals,
        };
        (
            dacad_list_of(project, &geos, opts),
            sheet_svg(&plan_sheet_named_of(project, &geos, &info, names)),
        )
    })?)
}

/// The plan sheet as a file: `pdf` or `svg` bytes, checked like [`checked`].
pub fn checked_sheet_file(project: &Project, stamp: &str, format: &str) -> Result<Vec<u8>, String> {
    checked_sheet_file_named(project, stamp, format, &BTreeMap::new())
}

/// [`checked_sheet_file`] with the sheet's legend of line names.
pub fn checked_sheet_file_named(
    project: &Project,
    stamp: &str,
    format: &str,
    names: &BTreeMap<String, String>,
) -> Result<Vec<u8>, String> {
    project.check_limits()?;
    let info = SheetInfo {
        stamp: stamp.to_string(),
        decimals: 3,
    };
    match format {
        "pdf" => Ok(crate::work::calculate(|| {
            sheet_pdf(&plan_sheet_named(project, &info, names), &project.name)
        })?),
        "svg" => Ok(crate::work::calculate(|| {
            sheet_svg(&plan_sheet_named(project, &info, names)).into_bytes()
        })?),
        other => Err(format!("unknown plan format `{other}` (pdf or svg)")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_and_letters_the_fonts_lack_are_spelt_not_question_marks() {
        // HUNTIO-007 item 7: "≥ № ș ț ŵ" in a job name printed as "?".
        assert_eq!(ansi("≥ 2° № 5"), b">= 2\xb0 No. 5");
        assert_eq!(ansi("ș ț Ș ŵ ǒ"), b"s t S w o");
        assert_eq!(ansi("∅ 12"), b"\xd8 12");
        assert_eq!(ansi("a?b"), b"a?b");
        // What has no such form stays "?"; the known letters keep their code.
        assert_eq!(ansi("家"), b"?");
        assert_eq!(ansi("ř"), [win_ansi('ř')]);
    }
    use crate::examples::{StandardRoof, standard_roof};

    #[test]
    fn the_label_grid_finds_every_collision_a_full_scan_finds() {
        // HUNTC-001: labels are tested only against obstacles near them;
        // that must never miss one. Lines and texts at every angle and
        // size, some long, some beyond the page, against texts all over.
        let mut seed = 7u64;
        let mut rnd = |lo: f64, hi: f64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            lo + (hi - lo) * ((seed >> 11) as f64 / (1u64 << 53) as f64)
        };
        let text = |at: [f64; 2], angle: f64, size: f64| Shape::Text {
            at,
            angle,
            size,
            color: INK,
            bold: false,
            anchor: 0.5,
            text: "12,345m".into(),
        };
        let mut shapes = Vec::new();
        for _ in 0..300 {
            let a = [rnd(-50.0, 900.0), rnd(-50.0, 650.0)];
            let len = if rnd(0.0, 1.0) < 0.1 { 800.0 } else { 40.0 };
            let ang = rnd(0.0, std::f64::consts::TAU);
            shapes.push(Shape::Line {
                a,
                b: [a[0] + len * ang.cos(), a[1] + len * ang.sin()],
                color: INK,
                width: 1.0,
                dashed: false,
            });
        }
        for _ in 0..200 {
            shapes.push(text(
                [rnd(0.0, 842.0), rnd(0.0, 595.0)],
                rnd(-90.0, 90.0),
                rnd(6.0, 10.0),
            ));
        }
        shapes.push(text([5e9, 3.0], 0.0, 8.0));
        let o = Obstacles::of(&shapes);
        let full = |q: &Quad| {
            TEXT_COST * o.quads.iter().filter(|x| convex_overlap(*x, q)).count()
                + o.segments.iter().filter(|x| convex_overlap(*x, q)).count()
        };
        let mut hits = 0;
        for k in 0..2000 {
            let at = if k == 0 {
                [5e9, 3.0]
            } else {
                [rnd(-20.0, 860.0), rnd(-20.0, 610.0)]
            };
            let s = text(at, rnd(-90.0, 90.0), rnd(6.0, 10.0));
            let q = text_quad(&s).unwrap();
            let want = full(&q);
            hits += usize::from(want > 0);
            assert_eq!(o.cost(&s), want, "{at:?}");
            assert_eq!(o.free(&[s]), want == 0, "{at:?}");
        }
        assert!(hits > 500, "{hits}");
    }

    #[test]
    fn the_list_alone_is_the_list_of_the_list_and_sheet() {
        let p = dacad_hip();
        let opts = ListOptions::new("hip", "08.11.2026 12:00");
        assert_eq!(
            checked_list(&p, &opts).unwrap(),
            checked(&p, &opts).unwrap().0
        );
        let both = preview(&p, &opts, &BTreeMap::new()).unwrap();
        assert_eq!(both.list, dacad_list(&p, &opts));
        assert_eq!(
            both.svg,
            sheet_svg(&plan_sheet(
                &p,
                &SheetInfo {
                    stamp: opts.stamp.clone(),
                    decimals: 3
                }
            ))
        );
        assert_eq!(both.summary, list_summary(&p, &opts));
    }

    /// The 10 × 8 m hip roof drawn in DACAD under Wine on 2026-11-08:
    /// pitch 30°, eave height 3 m, overhang 0.5 m, tiles, millimetre
    /// precision. Every line below is copied from the list DACAD wrote.
    fn dacad_hip() -> Project {
        let mut p = Project::new("hip");
        p.parts
            .push(standard_roof(StandardRoof::Hip, 10.0, 8.0, 30.0, 3.0, 0.5));
        p
    }

    /// The L-shaped hip roof of a TERRAN job, two 15 m wings 8 m deep:
    /// pitch 38°, eave height 3 m, no overhang, tiles.
    fn terran_l_roof() -> Project {
        let mut p = Project::new("L");
        let mut part = standard_roof(StandardRoof::Hip, 15.0, 8.0, 38.0, 3.0, 0.0);
        let e = part.edges[0].clone();
        part.edges = [
            (0.0, 0.0),
            (15.0, 0.0),
            (15.0, 8.0),
            (8.0, 8.0),
            (8.0, 15.0),
            (0.0, 15.0),
        ]
        .iter()
        .map(|&(x, y)| crate::model::EdgeDef {
            start: crate::geom::Point2::new(x, y),
            ..e.clone()
        })
        .collect();
        p.parts.push(part);
        p
    }

    /// The list TERRAN's DACAD wrote for [`terran_l_roof`] (sent by TERRAN
    /// on 2026-11-08, from the first separator on).
    const TERRAN_L_LIST: &str = "\
------------------------------------------------------------
STREŠNÉ PLOCHY
------------------------------------------------------------
Z1.01 38,00° 55,837m˛ Dĺžka krokvy=5,076m
Z1.02 38,00° 20,304m˛ Dĺžka krokvy=5,076m
Z1.03 38,00° 35,533m˛ Dĺžka krokvy=5,076m
Z1.04 38,00° 35,533m˛ Dĺžka krokvy=5,076m
Z1.05 38,00° 20,304m˛ Dĺžka krokvy=5,076m
Z1.06 38,00° 55,837m˛ Dĺžka krokvy=5,076m
------------------------------------------------------------


------------------------------------------------------------
PLOCHY
------------------------------------------------------------
Stena : 1 180,001m˛
Škridla -  223,347m˛


------------------------------------------------------------
LÍNIE
------------------------------------------------------------
1 Hrebeň - 14,000m
2 Nárožie - 32,313m
3 Úžlabie - 6,463m
6 Odkvap - 60,000m
";

    /// DACAD runs P3c (a roof window) and P3a (the same window and a
    /// chimney), 10 × 8 m hip roof, pitch 35°, eave height 3 m, no
    /// overhang, calculated in DACAD DE.exe under Wine on 2026-11-10 with
    /// its default settings (no measuring norm, centimetres). The rows are
    /// the ones DACAD's list wrote, its section filter left as it is.
    fn dacad_window_roof(chimney: bool) -> Project {
        use crate::geom::Point2;
        let mut p = Project::new("w");
        p.parts
            .push(standard_roof(StandardRoof::Hip, 10.0, 8.0, 35.0, 3.0, 0.0));
        p.windows.push(crate::model::RoofWindow {
            x: 4.5,
            y: 0.8,
            width: 0.78,
            height: 1.18,
        });
        if chimney {
            p.chimneys.push(crate::model::Chimney {
                corners: vec![
                    Point2::new(5.0, 1.5),
                    Point2::new(5.8, 1.5),
                    Point2::new(5.8, 2.3),
                    Point2::new(5.0, 2.3),
                ],
                height: 9.0,
            });
        }
        p
    }

    fn cm(title: &str) -> ListOptions {
        ListOptions {
            decimals: 2,
            ..ListOptions::new(title, "10.11.2026 09:47")
        }
    }

    #[test]
    fn a_roof_window_is_listed_and_deducted_as_dacad_lists_it() {
        let text = dacad_list(&dacad_window_roof(false), &cm("w"));
        let rows: Vec<&str> = text.lines().collect();
        let at = |row: &str| {
            rows.iter()
                .position(|r| *r == row)
                .unwrap_or_else(|| panic!("no row {row:?} in\n{text}"))
        };
        // The window section comes before the faces.
        assert!(at("STREŠNÉ OKNÁ") < at("STREŠNÉ PLOCHY"), "{text}");
        let w = at(" Fenster1.01/1   Breite = 0,78m   Höhe = 1,18m   Material = žiadny Materiál");
        assert_eq!(rows[w - 1], DASHES);
        let f = at("Z1.01 35,00° 29,30m\u{2db} Dĺžka krokvy=4,88m");
        assert_eq!(
            rows[f + 1],
            "Z1.01/1 35,00° -0,92m\u{2db} Dĺžka krokvy=4,88m",
            "{text}"
        );
        at("Škridla -  96,74m\u{2db}");
        // DACAD's default settings measure to no norm: no gross "-Norm"
        // row for the price sheet to pick up instead.
        assert!(!text.contains("-Norm"), "{text}");
        // The price sheet's face rows add up to the tiled area.
        let sum: f64 = sheet(&text).faces.iter().map(|f| f.1).sum();
        assert!((sum - 96.74).abs() < 0.015, "{sum}\n{text}");
    }

    #[test]
    fn a_chimney_and_a_window_on_one_face_are_numbered_as_dacad_numbers_them() {
        let text = dacad_list(&dacad_window_roof(true), &cm("w"));
        let want = "\
Z1.01 35,00° 29,30m\u{2db} Dĺžka krokvy=4,88m
Z1.01:1 35,00° -0,78m\u{2db} Dĺžka krokvy=0,98m
Z1.01/2 35,00° -0,92m\u{2db} Dĺžka krokvy=4,88m
Z1.02 35,00° 19,53m\u{2db} Dĺžka krokvy=4,88m
";
        assert!(text.contains(want), "{text}");
        assert!(
            text.contains(
                "\n Fenster1.01/1   Breite = 0,78m   Höhe = 1,18m   Material = žiadny Materiál\n"
            ),
            "{text}"
        );
        assert!(text.contains("\nŠkridla -  95,96m\u{2db}\n"), "{text}");
    }

    fn texts(shapes: &[Shape]) -> Vec<&str> {
        shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_plan_sheet_shows_windows_and_chimneys_as_dacads_plan_does() {
        // DACAD's plan of P3a: the face 29,30m², the window -0,92m², the
        // chimney -0,78m²; the other faces 19,53m² and 29,30m².
        let p = dacad_window_roof(true);
        let info = SheetInfo {
            stamp: String::new(),
            decimals: 2,
        };
        let shapes = plan_sheet(&p, &info);
        let t = texts(&shapes);
        for want in ["-0,92m²", "-0,78m²", "19,53m²"] {
            assert!(t.contains(&want), "{want} not in {t:?}");
        }
        assert_eq!(t.iter().filter(|x| **x == "29,30m²").count(), 2, "{t:?}");
        // Faces less cut-outs give the total at the foot.
        assert!(t.contains(&"A = 95,96 m²"), "{t:?}");
        let window_lines = shapes
            .iter()
            .filter(|s| matches!(s, Shape::Line { color, .. } if *color == BRAND))
            .count();
        assert_eq!(window_lines, 4);
        // In plan the window is 0.78 m wide along the eave and
        // 1.18 m × cos 35° deep.
        let o = crate::openings::window_outline(&crate::calc::generate_project(&p), &p.windows[0]);
        // The core's faces are float32.
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        assert!(near(o[1].x - o[0].x, 0.78) && near(o[1].y, o[0].y), "{o:?}");
        assert!(
            near(o[3].y - o[0].y, 1.18 * 35f64.to_radians().cos()),
            "{o:?}"
        );
    }

    /// Every label on the sheet keeps clear of every line and every other
    /// label.
    fn assert_labels_clear(shapes: &[Shape]) {
        let lines: Vec<[[f64; 2]; 2]> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Line { a, b, .. } => Some([*a, *b]),
                _ => None,
            })
            .collect();
        let texts: Vec<(&str, Quad)> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text { text, .. } => Some((text.as_str(), text_quad(s)?)),
                _ => None,
            })
            .collect();
        for (i, (t, q)) in texts.iter().enumerate() {
            for l in &lines {
                assert!(!convex_overlap(l, q), "{t} on the line {l:?}");
            }
            for (u, r) in texts.iter().skip(i + 1) {
                assert!(!convex_overlap(q, r), "{t} over {u}");
            }
        }
    }

    #[test]
    fn labels_keep_clear_of_lines_windows_chimneys_and_each_other() {
        // The window of P3a sits right under the middle of its face.
        let info = SheetInfo {
            stamp: String::new(),
            decimals: 2,
        };
        let p = dacad_window_roof(true);
        let shapes = plan_sheet(&p, &info);
        assert_labels_clear(&shapes);
        // The face label is not inside the window either.
        let window: Vec<[f64; 2]> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Line { a, color, .. } if *color == BRAND => Some(*a),
                _ => None,
            })
            .collect();
        let wq = box_quad(bbox(&window));
        for s in &shapes {
            if let Shape::Text { text, .. } = s
                && (text.ends_with('°') || text.ends_with("m²") && !text.starts_with('-'))
            {
                assert!(
                    !convex_overlap(&text_quad(s).unwrap(), &wq),
                    "{text} in the window"
                );
            }
        }
        // A window on the hip and one under a face label, as the user
        // drew them: the hip's length moves off the window.
        let mut p = dacad_window_roof(true);
        let mut w = p.windows[0].clone();
        w.x = 2.0;
        w.y = 1.0;
        w.width = 1.2;
        w.height = 1.6;
        p.windows.push(w);
        let mut w = p.windows[0].clone();
        w.x = 1.0;
        w.y = 3.6;
        p.windows.push(w);
        assert_labels_clear(&plan_sheet(&p, &info));
    }

    #[test]
    fn the_plan_sheet_draws_hand_drawn_faces_and_lines() {
        use crate::geom::Point2;
        use crate::model::{ManualFace, ManualLine};
        let mut p = dacad_window_roof(false);
        p.manual_faces.push(ManualFace {
            points: vec![
                Point2::new(12.0, 0.0),
                Point2::new(14.0, 0.0),
                Point2::new(14.0, 3.0),
                Point2::new(12.0, 3.0),
            ],
            pitch_deg: 0.0,
            label: String::new(),
        });
        p.manual_lines.push(ManualLine {
            a: [12.0, 4.0, 0.0],
            b: [16.0, 4.0, 0.0],
            code: "M".into(),
            length: None,
            label: String::new(),
        });
        let info = SheetInfo {
            stamp: String::new(),
            decimals: 2,
        };
        let shapes = plan_sheet(&p, &info);
        let t = texts(&shapes);
        assert!(t.contains(&"6,00m²") && t.contains(&"4,00m"), "{t:?}");
        // A dimension line does not count: drawn dashed.
        assert!(
            shapes
                .iter()
                .any(|s| matches!(s, Shape::Line { dashed: true, color, .. } if *color == MUTED))
        );
    }

    #[test]
    fn the_list_is_terrans_dacad_list() {
        let text = dacad_list(&terran_l_roof(), &ListOptions::new("L", "08.11.2026 16:26"));
        let head = format!("L{}08.11.2026 16:26\n\n", " ".repeat(43));
        assert_eq!(text, format!("{head}{TERRAN_L_LIST}"));
    }

    /// What TERRAN's price sheet (`__VYPOCTY_<date> CZ.xls`, sheet DATA)
    /// reads from a list pasted at DH69: its per-row formulas, with Excel's
    /// 1-based character positions. Face areas by row (only rows 73-115
    /// count), line totals by word (`MID(DH, FIND(" ")+1, FIND("-")-4)`, the
    /// value `MID(DH, FIND("-")+2, LEN(DH)-FIND("-")-2)`), the tile total
    /// by its first word.
    struct Sheet {
        faces: Vec<(usize, f64)>,
        lines: Vec<(String, f64)>,
        /// Line totals by leading code (`LEFT(DH, FIND(" ")-1)`, the
        /// abutments 91-93 in cell AD68).
        codes: Vec<(String, f64)>,
        tiles: Option<String>,
    }

    fn sheet(list: &str) -> Sheet {
        let num = |t: &str| t.trim().replace(',', ".").parse::<f64>().ok();
        let mut out = Sheet {
            faces: Vec::new(),
            lines: Vec::new(),
            codes: Vec::new(),
            tiles: None,
        };
        for (i, row) in list.split('\n').enumerate() {
            let c: Vec<char> = row.chars().collect();
            let find = |pat: &str| row.find(pat).map(|b| row[..b].chars().count() + 1);
            let mid =
                |start: usize, n: usize| -> String { c.iter().skip(start - 1).take(n).collect() };
            if let (Some(deg), Some(m2)) = (find("°"), find("m\u{2db}"))
                && !row.starts_with(['k', 'K'])
                && m2 > deg + 2
                && let Some(a) = num(&mid(deg + 2, m2 - deg - 2))
            {
                out.faces.push((69 + i, a));
            }
            if let (Some(sp), Some(dash)) = (find(" "), find("-"))
                && dash >= 4
                && !row.starts_with('-')
                && let Some(v) = num(&mid(dash + 2, c.len().saturating_sub(dash + 2)))
            {
                out.lines.push((mid(sp + 1, dash - 4), v));
                out.codes.push((mid(1, sp - 1), v));
            }
            if row.starts_with('Š') {
                out.tiles = find("-").map(|d| mid(1, d - 2));
            }
        }
        out
    }

    #[test]
    fn the_price_sheet_reads_every_face_and_total() {
        let text = dacad_list(&terran_l_roof(), &ListOptions::new("L", "08.11.2026 16:26"));
        let s = sheet(&text);
        assert_eq!(s.faces.len(), 6, "{text}");
        assert!(
            s.faces.iter().all(|(row, _)| (73..=115).contains(row)),
            "{:?}",
            s.faces
        );
        let sum: f64 = s.faces.iter().map(|f| f.1).sum();
        assert!((sum - 223.348).abs() < 1e-9, "{sum}");
        for (word, v) in [
            ("Hrebeň", 14.0),
            ("Nárožie", 32.313),
            ("Úžlabie", 6.463),
            ("Odkvap", 60.0),
        ] {
            let got = s.lines.iter().find(|(w, _)| w == word).map(|l| l.1);
            assert_eq!(got, Some(v), "{word} in {:?}", s.lines);
        }
        assert_eq!(s.tiles.as_deref(), Some("Škridla"));
    }

    /// Every kind of roof the editor makes: the standard roofs and the L, T
    /// and U buildings, each as it is and with a dormer, a chimney, a roof
    /// window, a hand-drawn face, a clad gable and sheet metal on one wall;
    /// two buildings side by side; a flat roof.
    fn every_kind_of_roof() -> Vec<(String, Project)> {
        use crate::edit::dormers::{DORMER_KINDS, build_dormer, default_params};
        use crate::geom::Point2;
        let mut out = Vec::new();
        for (k, ex) in crate::examples::EXAMPLES.iter().enumerate() {
            let base = ex.project();
            let pts: Vec<Point2> = base.parts.iter().flat_map(|p| p.outline()).collect();
            let (x0, y0) = pts
                .iter()
                .fold((f64::MAX, f64::MAX), |a, p| (a.0.min(p.x), a.1.min(p.y)));
            let x1 = pts.iter().fold(f64::MIN, |a, p| a.max(p.x));
            let eave = base.parts[0].edges[0].eave_height;
            let mid = x0 + (x1 - x0) * 0.4;
            out.push((ex.id.to_string(), base.clone()));

            let mut p = base.clone();
            let kind = DORMER_KINDS[k % DORMER_KINDS.len()];
            // Front 1.2 m inside the first wall, its eave 1 m above the roof
            // there, as the editor places it.
            let host = eave + 1.2 * base.parts[0].edges[0].pitch_deg.to_radians().tan();
            let at = (host * 100.0).round() / 100.0 + 1.0;
            p.dormers.push(build_dormer(&default_params(
                kind,
                Point2::new(mid, y0 + 1.2),
                0.0,
                at,
            )));
            out.push((format!("{} + dormer {kind:?}", ex.id), p));

            let mut p = base.clone();
            let (cx, cy) = (mid, y0 + 2.0);
            p.chimneys.push(crate::model::Chimney {
                corners: vec![
                    Point2::new(cx, cy),
                    Point2::new(cx + 0.6, cy),
                    Point2::new(cx + 0.6, cy + 0.6),
                    Point2::new(cx, cy + 0.6),
                ],
                height: eave + 4.0,
            });
            p.windows.push(crate::model::RoofWindow {
                x: mid + 1.5,
                y: y0 + 1.5,
                width: 0.78,
                height: 1.18,
            });
            out.push((format!("{} + chimney + window", ex.id), p));

            let mut p = base.clone();
            for e in p.parts[0].edges.iter_mut() {
                if e.pitch_deg >= crate::model::GABLE_PITCH_DEG {
                    e.clad = true;
                }
            }
            p.parts[0].edges[0].material = 2;
            p.manual_faces.push(crate::model::ManualFace {
                points: vec![
                    Point2::new(0.0, 0.0),
                    Point2::new(2.0, 0.0),
                    Point2::new(2.0, 1.0),
                ],
                pitch_deg: 15.0,
                label: String::new(),
            });
            out.push((format!("{} + clad gables, metal, manual face", ex.id), p));
        }
        let mut two = terran_l_roof();
        two.parts.push(standard_roof(
            StandardRoof::Gable,
            10.0,
            8.0,
            38.0,
            3.0,
            0.0,
        ));
        for e in two.parts[1].edges.iter_mut() {
            e.start.x += 15.0;
        }
        out.push(("two buildings".into(), two));
        let mut flat = dacad_hip();
        flat.flat_roof = true;
        out.push(("flat roof".into(), flat));
        out
    }

    /// Whether a list row has one of the shapes DACAD's list has.
    fn known_row(row: &str) -> bool {
        let number = |t: &str| {
            let t = t.strip_prefix('-').unwrap_or(t);
            let (a, b) = t.split_once(',').unwrap_or(("", ""));
            !a.is_empty()
                && a.chars().all(|c| c.is_ascii_digit())
                && b.len() == 3
                && b.chars().all(|c| c.is_ascii_digit())
        };
        let m2 = |t: &str| t.strip_suffix("m\u{2db}").is_some_and(number);
        let m = |t: &str| t.strip_suffix('m').is_some_and(number);
        if row.is_empty()
            || row == DASHES
            || ["STREŠNÉ OKNÁ", "STREŠNÉ PLOCHY", "PLOCHY", "LÍNIE"].contains(&row)
        {
            return true;
        }
        if let Some(rest) = row.strip_prefix(" Fenster") {
            // " Fenster1.01/1   Breite = 0,780m   Höhe = 1,180m   Material = žiadny Materiál"
            let f: Vec<&str> = rest.split("   ").collect();
            return f.len() == 4
                && f[0].starts_with(|c: char| c.is_ascii_digit())
                && f[1].strip_prefix("Breite = ").is_some_and(m)
                && f[2].strip_prefix("Höhe = ").is_some_and(m)
                && f[3] == "Material = žiadny Materiál";
        }
        let w: Vec<&str> = row.split(' ').collect();
        if row.starts_with('Z') && row[1..].starts_with(|c: char| c.is_ascii_digit()) {
            // Z1.01 38,00° 55,837m˛ [Dĺžka krokvy=5,076m] or Z1.01:1 38,00° -1,000m˛
            let pitch = w.get(1).and_then(|p| p.strip_suffix('°')).is_some_and(|p| {
                let (a, b) = p.split_once(',').unwrap_or(("", ""));
                !a.is_empty() && b.len() == 2
            });
            let rafter = match w.get(3) {
                None => true,
                Some(r) => {
                    w.len() == 5 && *r == "Dĺžka" && w[4].strip_prefix("krokvy=").is_some_and(m)
                }
            };
            return pitch && w.len() >= 3 && m2(w[2]) && rafter;
        }
        if let Some(rest) = row.strip_prefix("   Dach-Nummer ") {
            return rest.split_once(": normal: S=").is_some_and(|(_, a)| m2(a));
        }
        if let Some(rest) = row.strip_prefix("Stena : 1 ") {
            return m2(rest);
        }
        let last = w.last().copied().unwrap_or("");
        m2(last) || (row.contains(" - ") && m(last))
    }

    #[test]
    fn every_kind_of_roof_exports_a_list_the_price_sheet_reads() {
        for (name, p) in every_kind_of_roof() {
            let text = dacad_list(&p, &ListOptions::new(&name, "08.11.2026 20:30"));
            for row in text.lines().skip(1) {
                assert!(known_row(row), "{name}: row {row:?} in\n{text}");
            }
            let s = sheet(&text);
            let geos = crate::calc::generate_project(&p);
            let shown = |a: f64| a >= 0.0005;
            let n_faces = geos
                .iter()
                .map(|g| {
                    g.faces
                        .iter()
                        .filter(|f| shown(f.area + f.deducted))
                        .count()
                        + g.clad_faces.iter().filter(|f| shown(f.area)).count()
                })
                .sum::<usize>()
                + p.manual_faces
                    .iter()
                    .filter(|f| f.pitch_counts() && shown(f.area()))
                    .count();
            // One sheet row per face with an area (deductions read as 0),
            // all in reach.
            let faces: Vec<_> = s.faces.iter().filter(|f| f.1 > 0.0).collect();
            assert_eq!(faces.len(), n_faces, "{name}:\n{text}");
            if n_faces <= 41 {
                assert!(
                    faces.iter().all(|f| (73..=115).contains(&f.0)),
                    "{name}:\n{text}"
                );
            }
            // Line totals as the sheet looks them up, against the quantities.
            let totals = crate::quantities::dacad_line_totals(&p);
            for (code, word) in [
                ("F", "Hrebeň"),
                ("G", "Nárožie"),
                ("K", "Úžlabie"),
                ("OL", "Krajné ľavé"),
                ("OR", "Krajné pravé"),
                ("T", "Odkvap"),
                ("P", "Pult"),
            ] {
                let want = totals.get(code).copied().unwrap_or(0.0);
                let got = s.lines.iter().find(|(w, _)| w == word).map_or(0.0, |l| l.1);
                assert!(
                    (got - want).abs() < 0.011,
                    "{name}: {word} {got} vs {want}\n{text}"
                );
            }
            for (code, sheet_code) in [("WV", "91"), ("WS", "92"), ("WH", "93")] {
                let want = totals.get(code).copied().unwrap_or(0.0);
                let got = s
                    .codes
                    .iter()
                    .find(|(c, _)| c == sheet_code)
                    .map_or(0.0, |l| l.1);
                assert!(
                    (got - want).abs() < 0.011,
                    "{name}: {code} {got} vs {want}\n{text}"
                );
            }
            // The tile area is the net roof area of the tiles.
            let q = crate::quantities::roof_totals(&p);
            let tiles: f64 = q
                .area_by_material
                .iter()
                .filter(|m| m.0 == 1)
                .map(|m| m.1)
                .sum();
            if tiles > 0.0 {
                assert_eq!(s.tiles.as_deref(), Some("Škridla"), "{name}:\n{text}");
                let row = text.lines().find(|r| r.starts_with("Škridla -  ")).unwrap();
                let v: f64 = row["Škridla -  ".len()..]
                    .trim_end_matches("m\u{2db}")
                    .replace(',', ".")
                    .parse()
                    .unwrap();
                assert!(
                    (v - tiles).abs() < 0.011,
                    "{name}: tiles {v} vs {tiles}\n{text}"
                );
            }
        }
    }

    #[test]
    fn the_list_names_every_line_type_as_the_sheet_looks_it_up() {
        // The words of the sheet's VLOOKUPs (cells AD60-AD67).
        let words = [
            "Hrebeň",
            "Nárožie",
            "Úžlabie",
            "Krajné ľavé",
            "Krajné pravé",
            "Odkvap",
            "Pult",
        ];
        for code in ["F", "G", "K", "OL", "OR", "T", "P"] {
            let row = format!("{} 1,000m", line_group(code));
            let s = sheet(&row);
            assert!(
                words.contains(&s.lines[0].0.as_str()),
                "{code}: {:?}",
                s.lines
            );
            assert_eq!(s.lines[0].1, 1.0);
        }
    }

    #[test]
    fn the_list_has_dacads_values_for_a_hip_roof() {
        let text = dacad_list(&dacad_hip(), &ListOptions::new("", "08.11.2026 13:02"));
        let lines: Vec<&str> = text.lines().collect();
        // Head: padded to 60 characters.
        assert_eq!(lines[0].chars().count(), 60, "{:?}", lines[0]);
        assert!(lines[0].ends_with("08.11.2026 13:02"));
        // Every value as DACAD wrote it for this roof.
        for want in [
            "Z1.01 30,00° 33,775m˛ Dĺžka krokvy=5,196m",
            "Z1.02 30,00° 23,383m˛ Dĺžka krokvy=5,196m",
            "Škridla -  114,315m˛",
            "1 Hrebeň - 2,000m",
            "2 Nárožie - 27,495m",
            "6 Odkvap - 40,000m",
        ] {
            assert!(lines.contains(&want), "missing {want:?} in\n{text}");
        }
        // Sections start after two empty lines, like DACAD's "\n\n".
        let i = lines.iter().position(|l| *l == "PLOCHY").unwrap();
        assert_eq!(&lines[i - 3..i], &["", "", DASHES]);
    }

    /// Sheet metal on one face of a gable roof is not tiled: the tiles'
    /// area is the roof area less the sheet-metal face, in the results
    /// (`area_by_material`) and in the list's material rows. DACAD keeps
    /// one area group per material in its list (`Škridla - `, `Plech - `,
    /// … in every `dacad_norms` fixture's `area_groups`), so a face counts
    /// in its own material's group only.
    #[test]
    fn sheet_metal_is_not_counted_as_tiles() {
        let mut p = crate::examples::find("gable").unwrap().project();
        let all_tiles = crate::quantities::roof_totals(&p).roof_area;
        p.parts[0].edges[0].material = 2;
        let geos = crate::calc::generate_project(&p);
        let sheet_face: f64 = geos[0]
            .faces
            .iter()
            .filter(|f| f.edge == 0)
            .map(|f| f.area)
            .sum();
        assert!(sheet_face > 1.0, "{sheet_face}");

        let q = crate::quantities::roof_totals(&p);
        // The roof area stays the whole roof; the split moves the face.
        assert!((q.roof_area - all_tiles).abs() < 1e-9);
        let by = |m: u8| {
            q.area_by_material
                .iter()
                .find(|(k, _)| *k == m)
                .map_or(0.0, |x| x.1)
        };
        assert!(
            (by(2) - sheet_face).abs() < 1e-9,
            "{:?}",
            q.area_by_material
        );
        assert!(
            (by(1) - (all_tiles - sheet_face)).abs() < 1e-9,
            "{:?}",
            q.area_by_material
        );

        let s = list_summary(&p, &ListOptions::new("", "21.11.2026 12:00"));
        let mat = |m: u8| s.materials.iter().find(|x| x.material == m).map(|x| x.area);
        assert!((mat(1).unwrap() - by(1)).abs() < 1e-9, "{:?}", s.materials);
        assert!((mat(2).unwrap() - by(2)).abs() < 1e-9, "{:?}", s.materials);

        // The price sheet reads the tiles' row: it holds the tiles only.
        let text = dacad_list(&p, &ListOptions::new("", "21.11.2026 12:00"));
        assert_eq!(sheet(&text).tiles.as_deref(), Some("Škridla"));
        let row = |name: &str| -> f64 {
            let r = text.lines().find(|r| r.starts_with(name)).unwrap();
            r[name.len()..]
                .trim()
                .trim_end_matches("m\u{2db}")
                .replace(',', ".")
                .parse()
                .unwrap()
        };
        let tiles = row("Škridla - ");
        assert!((row("Plech - ") - by(2)).abs() < 0.001, "{text}");
        assert!((tiles - by(1)).abs() < 0.001, "{tiles} in\n{text}");
    }

    #[test]
    fn the_list_names_verges_left_and_right_for_a_gable_roof() {
        let mut p = Project::new("gable");
        p.parts.push(standard_roof(
            StandardRoof::Gable,
            14.0,
            7.5,
            33.7,
            3.0,
            0.0,
        ));
        let text = dacad_list(&p, &ListOptions::new("gable.tectora", "01.01.2027 08:00"));
        assert!(text.contains("\n4 Krajné ľavé - "), "{text}");
        assert!(text.contains("\n5 Krajné pravé - "), "{text}");
        // Walls with their gable triangles: 2 × 14 × 3 + 2 × 7.5 × 3 + 2 × 9.38.
        assert!(text.contains("\nStena : 1 147,7"), "{text}");
        // Two faces of 14 × 4.507 m.
        assert_eq!(text.matches("33,70° 63,10").count(), 2, "{text}");
    }

    /// A 12 × 8 m gable roof with a 2 m gable dormer on its front face.
    fn gable_with_dormer() -> Project {
        use crate::edit::dormers::{DormerKind, build_dormer, default_params};
        let mut p = Project::new("dormer");
        p.parts.push(standard_roof(
            StandardRoof::Gable,
            12.0,
            8.0,
            40.0,
            3.0,
            0.5,
        ));
        let d = default_params(
            DormerKind::Gable,
            crate::geom::Point2::new(5.0, 1.0),
            0.0,
            5.0,
        );
        p.dormers.push(build_dormer(&d));
        p
    }

    #[test]
    fn the_list_names_dormer_faces_after_the_walls() {
        let p = gable_with_dormer();
        let geos = crate::calc::generate_project(&p);
        assert!(
            geos[0].faces.iter().any(|f| f.edge == usize::MAX),
            "the dormer is cut into the roof"
        );
        // Used to overflow (`edge` of a dormer face is usize::MAX): a panic
        // in debug builds, every dormer face named Z1.00 in release.
        let text = dacad_list(&p, &ListOptions::new("", "08.11.2026 13:02"));
        assert!(!text.contains("Z1.00"), "{text}");
        let names: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("Z1."))
            .map(|l| l.split(' ').next().unwrap())
            .collect();
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "{names:?}");
        // Dormer faces are listed as a roof of their own after the parts
        // (`Z<parts+1>.nn`, as the price sheet export names them).
        assert!(text.lines().any(|l| l.starts_with("Z2.01 ")), "{text}");
        // The plan sheet takes the dormer too.
        assert!(!plan_sheet(&p, &SheetInfo::default()).is_empty());
    }

    #[test]
    fn numbers_use_a_decimal_comma_and_no_negative_zero() {
        assert_eq!(num(1.23456, 3), "1,235");
        assert_eq!(num(-0.0001, 2), "0,00");
        assert_eq!(num(-1.5, 1), "-1,5");
    }

    #[test]
    fn utc_stamps_follow_the_calendar() {
        assert_eq!(utc_stamp(0), "01.01.1970 00:00");
        // 2026-11-08 12:44 UTC.
        assert_eq!(utc_stamp(1_794_141_840_000), "08.11.2026 12:44");
        // Leap day.
        assert_eq!(utc_stamp(951_782_400_000), "29.02.2000 00:00");
    }

    #[test]
    fn the_sheet_labels_every_face_with_area_and_pitch() {
        let p = dacad_hip();
        let shapes = plan_sheet(
            &p,
            &SheetInfo {
                stamp: "x".into(),
                decimals: 3,
            },
        );
        let texts: Vec<&str> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts.iter().filter(|t| **t == "30,00°").count(), 4);
        assert_eq!(texts.iter().filter(|t| **t == "33,775m²").count(), 2);
        assert!(texts.contains(&"6,874m"));
        assert!(texts.contains(&"A = 114,315 m²"));
        let svg = sheet_svg(&shapes);
        assert!(svg.starts_with("<svg") && svg.contains("30,00°"));
        let pdf = sheet_pdf(&shapes, "Střecha (Novák)");
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        // The degree sign in WinAnsi, octal 260.
        assert!(pdf.windows(4).any(|w| w == b"\\260"));
        // The xref offsets point at the objects.
        let at = pdf.windows(9).position(|w| w == b"xref\n0 8\n").unwrap();
        let entry = std::str::from_utf8(&pdf[at + 9 + 20..at + 9 + 30]).unwrap();
        let first: usize = entry.parse().unwrap();
        assert!(pdf[first..].starts_with(b"1 0 obj"));
    }

    #[test]
    fn the_pdf_keeps_czech_letters_and_typographic_quotes() {
        // MATH2-004: háčky were dropped and quotes turned into "?".
        let text = |t: &str| Shape::Text {
            at: [10.0, 10.0],
            angle: 0.0,
            size: 9.0,
            color: "#000000",
            bold: false,
            anchor: 0.0,
            text: t.into(),
        };
        let pdf = sheet_pdf(
            &[
                text("Dvořák"),
                text("„U Nováků“ – O’Brien"),
                text("Žluťoučký"),
            ],
            "Dvořak",
        );
        let s: String = pdf.iter().map(|&b| char::from(b)).collect();
        // ř is the 13th extra letter, code 13 = octal 015; á is octal 341.
        assert!(s.contains("(Dvo\\015\\341k)"), "{s}");
        // „ \204, “ \223, ů code 17 = octal 021, ’ \222.
        assert!(
            s.contains("(\\204U Nov\\341k\\021\\223 \\226 O\\222Brien)"),
            "{s}"
        );
        assert!(!s.contains("O?Brien") && !s.contains("Nov\\341ku?"));
        for glyph in ["/rcaron", "/uring", "/tcaron", "/ccaron"] {
            assert!(s.contains(glyph), "{glyph}");
        }
        // The title stays plain ASCII.
        assert!(s.contains("/Title (Dvorak)"));
        // The accented letter is as wide as its plain letter.
        assert_eq!(
            text_width(&ansi("ř"), 10.0, false),
            text_width(&ansi("r"), 10.0, false)
        );
    }

    #[test]
    fn the_sheet_foot_shows_every_line_total() {
        // UX-002: totals past the page edge were left out without a word.
        assert_eq!(
            [0, 1, 7, 8, 14, 15].map(foot_rows),
            [1, 1, 1, 2, 2, 3],
            "rows for a number of codes"
        );
        // The last column of a row ends on the page.
        let last = MARGIN + 150.0 + (FOOT_PER_ROW - 1) as f64 * FOOT_COL_W;
        assert!(last + FOOT_COL_W - 10.0 <= PAGE_W - MARGIN, "{last}");
        let info = SheetInfo {
            stamp: "x".into(),
            decimals: 3,
        };
        // A gable roof with four dormers and a chimney: nine line codes.
        let many = Project::from_json(include_str!(
            "../../../../tests/fixtures/edit/sheet_foot_many_codes.tectora"
        ))
        .unwrap();
        let mut most = 0;
        let examples = crate::examples::EXAMPLES.iter().map(|ex| ex.project());
        for p in examples.chain([many]) {
            let codes: Vec<(String, f64)> = crate::quantities::dacad_line_totals(&p)
                .into_iter()
                .filter(|(_, v)| v.abs() > 1e-9)
                .collect();
            most = most.max(codes.len());
            let shapes = plan_sheet(&p, &info);
            for (code, v) in &codes {
                let value = format!("{} m", num(*v, 3));
                let shown = shapes.windows(2).any(|w| {
                    matches!(&w[0], Shape::Text { text, .. } if text == code)
                        && matches!(&w[1], Shape::Text { text, at, .. }
                            if *text == value && at[0] < PAGE_W - MARGIN && at[1] < PAGE_H - MARGIN)
                });
                assert!(shown, "{}: {code} {value} is not in the foot", p.name);
            }
        }
        assert!(
            most > FOOT_PER_ROW,
            "no job fills more than one row ({most})"
        );
    }

    /// The job of review UX-011: a 12 × 8 m gable roof with a 2 m dormer, a
    /// 0,6 m chimney, a roof window and a hand-drawn face.
    fn crowded_job() -> Project {
        serde_json::from_str(r#"{"schema_version": 2, "name": "ux-tools-cs", "parts": [{"name": "Budova 1", "edges": [
            {"start": {"x": 0.0, "y": 0.0}, "pitch_deg": 40.0, "eave_height": 3.0, "overhang": 0.5},
            {"start": {"x": 12.0, "y": 0.0}, "pitch_deg": 90.0, "eave_height": 3.0, "overhang": 0.5},
            {"start": {"x": 12.0, "y": 8.0}, "pitch_deg": 40.0, "eave_height": 3.0, "overhang": 0.5},
            {"start": {"x": 0.0, "y": 8.0}, "pitch_deg": 90.0, "eave_height": 3.0, "overhang": 0.5}]}],
          "dormers": [{"edges": [
            {"start": {"x": 6.0, "y": 2.0}, "pitch_deg": 45.0, "eave_height": 6.11, "overhang": 0.0, "direction_rad": 4.71238898038469},
            {"start": {"x": 6.0, "y": 2.0}, "pitch_deg": 90.0, "eave_height": 6.11, "overhang": 0.0},
            {"start": {"x": 8.0, "y": 2.0}, "pitch_deg": 45.0, "eave_height": 6.11, "overhang": 0.0, "direction_rad": 1.5707963267948966}],
            "end": {"x": 8.0, "y": 2.0}}],
          "chimneys": [{"corners": [{"x": 3.0, "y": 6.0}, {"x": 2.4, "y": 6.0}, {"x": 2.4, "y": 5.4}, {"x": 3.0, "y": 5.4}], "height": 5.85}],
          "windows": [{"x": 9.0, "y": 6.0, "width": 0.78, "height": 1.18}],
          "manual_faces": [{"points": [{"x": 2.0, "y": -2.0}, {"x": 6.0, "y": -2.0}, {"x": 6.0, "y": -5.0}, {"x": 2.0, "y": -5.0}], "pitch_deg": 30.0}]}"#)
        .unwrap()
    }

    /// No label of the sheet covers another one.
    fn assert_texts_apart(shapes: &[Shape]) {
        let texts: Vec<(&str, Quad)> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text { text, .. } => Some((text.as_str(), text_quad(s)?)),
                _ => None,
            })
            .collect();
        for (i, (t, q)) in texts.iter().enumerate() {
            for (u, r) in texts.iter().skip(i + 1) {
                assert!(!convex_overlap(q, r), "{t} over {u}");
            }
        }
    }

    #[test]
    fn labels_at_a_dormer_and_a_chimney_do_not_overlap() {
        // UX-011: "2,549m²2,549m²", "45,00°45,00°" over the dormer and
        // "-0,470m²" over "0,600m" at the chimney.
        let p = crowded_job();
        for decimals in [2, 3] {
            let info = SheetInfo {
                stamp: "14.11.2026 15:00".into(),
                decimals,
            };
            let shapes = plan_sheet(&p, &info);
            assert_texts_apart(&shapes);
            // Every face still has its area and pitch on the sheet.
            let t = texts(&shapes);
            assert_eq!(t.iter().filter(|x| x.ends_with('°')).count(), 5, "{t:?}");
        }
        assert_texts_apart(&plan_sheet(&gable_with_dormer(), &SheetInfo::default()));
    }

    #[test]
    fn small_object_lengths_stay_off_the_object_and_foot_codes_match_their_lines() {
        // Sweep 2026-11-15: the chimney's "0,783m" ran across its own
        // outline, and WH / WS / WV were grey in the foot but brown on the
        // plan. Placement and colour only: the figures stay the same.
        let mut p = crowded_job();
        // Without the hand-drawn face, at the scale of the sweep's sheet.
        p.manual_faces.clear();
        let info = SheetInfo {
            stamp: String::new(),
            decimals: 3,
        };
        let shapes = plan_sheet(&p, &info);
        let ch: Vec<[f64; 2]> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Line {
                    a, color, width, ..
                } if *color == MUTED && *width == 0.8 => Some(*a),
                _ => None,
            })
            .collect();
        assert_eq!(ch.len(), 4, "the chimney's outline");
        let b = bbox(&ch);
        // The inside of the chimney, less a hair for lines on its edge.
        let inside = box_quad([b[0] + 0.5, b[1] + 0.5, b[2] - 0.5, b[3] - 0.5]);
        let mut lengths = 0;
        for s in &shapes {
            if let Shape::Text { text, .. } = s
                && text.ends_with('m')
                && !text.ends_with(" m")
            {
                lengths += 1;
                assert!(
                    !convex_overlap(&text_quad(s).unwrap(), &inside),
                    "{text} inside the chimney"
                );
            }
        }
        assert!(lengths > 0);
        assert_texts_apart(&shapes);
        // Every foot code has the colour its lines are drawn in.
        let roof_colors: Vec<&str> = crate::calc::generate_project(&p)
            .iter()
            .flat_map(|g| g.lines.iter().map(|l| (l.dacad_code(), kind_color(l.kind))))
            .filter(|(c, _)| c.starts_with('W'))
            .map(|(_, col)| col)
            .collect();
        assert!(!roof_colors.is_empty(), "the job has wall abutments");
        let codes = crate::quantities::dacad_line_totals(&p);
        for (code, _) in codes
            .iter()
            .filter(|(c, v)| c.starts_with('W') && **v > 1e-9)
        {
            let color = shapes.iter().find_map(|s| match s {
                Shape::Text {
                    text,
                    color,
                    bold: true,
                    size,
                    ..
                } if text == code && *size == 9.0 => Some(*color),
                _ => None,
            });
            assert_eq!(color, Some(kind_color(code_kind(code).unwrap())), "{code}");
            assert_ne!(color, Some(MUTED), "{code} is grey");
            assert!(roof_colors.contains(&color.unwrap()), "{code}");
        }
        // A code and its total do not touch ("WH0,600 m").
        for w in shapes.windows(2) {
            if let (
                Shape::Text {
                    text: code,
                    at: a,
                    bold: true,
                    size,
                    ..
                },
                Shape::Text {
                    text: value, at: b, ..
                },
            ) = (&w[0], &w[1])
                && *size == 9.0
                && value.ends_with(" m")
            {
                let width = text_width(&ansi(code), 9.0, true);
                assert!(b[0] - a[0] >= width + 2.0, "{code} touches {value}");
            }
        }
        // The figures are the list's.
        let t = texts(&shapes);
        for (code, v) in codes.iter().filter(|(_, v)| **v > 1e-9) {
            let value = format!("{} m", num(*v, 3));
            assert!(t.contains(&value.as_str()), "{code} {value}");
        }
    }

    #[test]
    fn the_sheet_foot_names_the_line_codes_it_lists() {
        // UX-013: the foot had codes only.
        let p = crowded_job();
        let names: BTreeMap<String, String> = [
            ("T", "Okapy"),
            ("F", "Hřebeny"),
            ("K", "Úžlabí"),
            ("OL", "Štítová hrana vlevo"),
            ("OR", "Štítová hrana vpravo"),
            ("WV", "Napojení čelní"),
            ("WS", "Napojení boční"),
            ("WH", "Napojení zadní\u{7}"),
            ("G", "Nároží"),
        ]
        .into_iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        let info = SheetInfo::default();
        let shapes = plan_sheet_named(&p, &info, &names);
        let legend: String = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text {
                    text, size, color, ..
                } if *size == LEGEND_SIZE && *color == MUTED && !text.starts_with("1 : ") => {
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" · ");
        let codes = crate::quantities::dacad_line_totals(&p);
        for (code, _) in codes.iter().filter(|(_, v)| v.abs() > 1e-9) {
            let name = names
                .get(code)
                .map(|n| n.trim_end_matches('\u{7}'))
                .unwrap();
            assert!(
                legend.contains(&format!("{code} {name}")),
                "{code} not in {legend}"
            );
        }
        // A code not on the roof is not in the legend; control characters are dropped.
        assert!(
            !legend.contains("G Nároží") && !legend.contains('\u{7}'),
            "{legend}"
        );
        assert_texts_apart(&shapes);
        // Every legend row stays on the page and under the foot's line.
        for s in &shapes {
            if let Shape::Text { at, .. } = s {
                assert!(at[1] < PAGE_H - MARGIN + 1.0, "{s:?}");
            }
        }
        // Without names the sheet is as before.
        assert_eq!(
            plan_sheet_named(&p, &info, &BTreeMap::new()),
            plan_sheet(&p, &info)
        );
    }

    #[test]
    fn the_summary_has_the_lists_rows() {
        // UX-003: the Export dialog shows the summary in the UI language and
        // copies the list; both must say the same.
        let mut all = every_kind_of_roof();
        all.push(("window".into(), dacad_window_roof(true)));
        for (name, p) in all {
            let opts = ListOptions::new(&name, "08.11.2026 20:30");
            let text = dacad_list(&p, &opts);
            let s = list_summary(&p, &opts);
            let d = s.decimals;
            for f in &s.faces {
                let row = format!("Z{} {}° {}{M2}", f.name, num(f.pitch, 2), num(f.area, d));
                assert!(text.contains(&row), "{name}: {row} not in\n{text}");
            }
            let face_rows = text
                .lines()
                .filter(|l| {
                    l.strip_prefix('Z')
                        .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
                        && !l.contains(':')
                        && !l.contains('/')
                })
                .count();
            assert_eq!(face_rows, s.faces.len(), "{name}");
            for w in &s.windows {
                let row = format!("Fenster{}/", w.face);
                assert!(text.contains(&row), "{name}: {row}");
            }
            for l in &s.lines {
                let row = format!("\n{} {}m\n", line_group(&l.code), num(l.length, d));
                assert!(text.contains(&row), "{name}: {row:?} not in\n{text}");
            }
            let lines_section = text.split("LÍNIE").nth(1).unwrap_or_default();
            let listed = lines_section.lines().filter(|l| l.ends_with('m')).count();
            assert_eq!(listed, s.lines.len(), "{name}: {lines_section}");
            for m in &s.materials {
                let row = format!("{} {}{M2}", material_group(&p, m.material), num(m.area, d));
                assert!(text.contains(&row), "{name}: {row}");
            }
            if let Some(w) = s.wall_area {
                assert!(
                    text.contains(&format!("Stena : 1 {}{M2}", num(w, d))),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn a_material_name_never_replaces_the_word_the_price_sheet_looks_up() {
        // Dad's price sheet read no tile area after an AI gave the job's
        // tiles their model name: the list's `Škridla - ` row had become
        // `Zenit MAX EVO 235,427m˛`, and the sheet finds the tile area only
        // on a row starting with "Š" (cell AD58, `Škridla - `).
        let mut p = crate::examples::find("l-shape").unwrap().project();
        let plain = dacad_list(&p, &ListOptions::new("L", "05.12.2026 14:00"));
        p.material_names = vec!["Zenit MAX EVO".into(), "Plech Lindab".into()];
        let named = dacad_list(&p, &ListOptions::new("L", "05.12.2026 14:00"));
        assert_eq!(named, plain, "own names change nothing in the list");
        let tiles = named
            .lines()
            .find(|l| l.starts_with("Škridla - "))
            .expect("tile row");
        assert!(
            tiles.starts_with("Škridla -  ") && tiles.ends_with(M2),
            "{tiles}"
        );
        assert!(!named.contains("Zenit"));
        // A material DACAD has no word for keeps the job's name.
        p.material_names = vec![String::new(); 5];
        p.material_names.push("Zelená střecha".into());
        assert_eq!(material_group(&p, 6), "Zelená střecha");
        assert_eq!(material_group(&Project::new("x"), 6), "Material 6");
    }

    #[test]
    fn an_empty_project_still_exports() {
        let p = Project::new("empty");
        let text = dacad_list(&p, &ListOptions::new("", ""));
        assert!(text.contains("LÍNIE") && !text.contains("Stena"));
        let shapes = plan_sheet(&p, &SheetInfo::default());
        assert!(!sheet_pdf(&shapes, "").is_empty());
    }
    use crate::geom::Point2;

    fn square_chimney(x: f64, y: f64, s: f64) -> crate::model::Chimney {
        crate::model::Chimney {
            corners: vec![
                Point2::new(x, y),
                Point2::new(x + s, y),
                Point2::new(x + s, y + s),
                Point2::new(x, y + s),
            ],
            height: 9.0,
        }
    }

    /// Audit r23 TEST-2206 (mutant P3): a face whose deduction cannot be
    /// told apart per object (a chimney beside a dormer, whose cut is in
    /// the same face's figure) gives the chimney no figure of its own
    /// (`None`), not a share, and the breakdown names no row.
    #[test]
    fn a_chimney_on_a_face_with_a_dormer_has_no_figure_of_its_own() {
        use crate::edit::dormers::{DormerKind, build_dormer, default_params};
        let mut p = crate::examples::find("gable").unwrap().project();
        p.chimneys.push(square_chimney(2.0, 1.5, 0.6));
        let mut d = default_params(DormerKind::Gable, Point2::new(6.0, 0.5), 0.0, 4.0);
        d.width = 1.6;
        p.dormers.push(build_dormer(&d));
        let geos = crate::openings::generate_project(&p);
        assert!(geos[0].error.is_none(), "{:?}", geos[0].error);
        assert_eq!(cutout_deductions(&p, &geos), vec![None]);
    }

    /// Audit r23 UX-2207: each chimney and tower shaft is its own row of
    /// the breakdown, by the core's index, summing to the deduction.
    #[test]
    fn the_breakdown_names_each_chimney_and_tower_shaft() {
        let mut p = crate::examples::find("gable").unwrap().project();
        p.chimneys.push(square_chimney(3.0, 1.5, 0.6));
        p.towers.push(crate::tower::Tower::pyramid(
            Point2::new(8.5, 2.5),
            1.6,
            12.0,
            2.0,
        ));
        let b = crate::breakdown::breakdown(&p);
        let rows = b.parts[0].cutouts.clone().expect("named rows");
        let named: Vec<(&str, usize)> = rows.iter().map(|r| (r.kind, r.index)).collect();
        assert_eq!(named, [("chimney", 0), ("tower", 0)]);
        assert!(
            (rows[0].area - 0.36 / 40f64.to_radians().cos()).abs() < 1e-3,
            "{}",
            rows[0].area
        );
        let want: f64 = (b.parts[0].openings.iter())
            .filter(|o| matches!(o.kind, crate::roof::OpeningKind::Chimney))
            .map(|o| o.area)
            .sum();
        let got: f64 = rows.iter().map(|r| r.area).sum();
        assert!((want - got).abs() < 1e-3, "{want} {got}");
    }
}
