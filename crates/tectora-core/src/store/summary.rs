//! The library's cards: [`ProjectSummary`], their roof figures and thumbnail geometry,
//! the summary cache and the listing and scan of the library.

use super::*;

/// A job's id, name and number, without the rest of the job
/// ([`Store::names_and_numbers`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobName {
    pub id: String,
    pub name: String,
    pub number: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub notes: String,
    pub job: JobInfo,
    pub modified_ms: u64,
    pub roof_area: f64,
    pub parts: usize,
    /// Footprint outlines for the card thumbnail.
    pub outlines: Vec<Vec<[f64; 2]>>,
    /// Ridge, hip and valley lines in plan for the thumbnail.
    pub lines: Vec<[[f64; 2]; 2]>,
    /// Latest recorded change, if any.
    pub last_activity: Option<ActivityInfo>,
    /// The job was last changed by an AI client ([`changed_by_ai`]): that
    /// change. The library's "changed by AI" filter, count and badge and
    /// `library::search`'s `by_ai` all read this (audit 2026-11-22 UX-806).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_by_ai: Option<ActivityInfo>,
    /// The AI's changes wait for the user's review (the banner's check,
    /// [`Store::pending_review`]): the number of listed steps; `None` when
    /// nothing waits. The library's "waits for review" mark and filter and
    /// MCP `list_projects` read it (audit 2026-11-24 UX-2003).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_pending: Option<u32>,
    /// Lowest and highest roof pitch, degrees (gables left out).
    pub pitch_range: Option<[f64; 2]>,
    pub dormers: usize,
    /// Attached drawings and photos.
    pub files: usize,
    /// The figures an offer was made with are stored.
    pub has_result: bool,
    /// The roof took longer than the listing waits for ([`SUMMARY_BUDGET`]):
    /// `roof_area` and `lines` are empty while it is still calculated in the
    /// background; a later listing has them (ARCH-001).
    pub figures_pending: bool,
    /// Buildings the core gave no roof for (ERRU-005): equal to `parts`, the
    /// roof is not calculated and `roof_area` is no figure; fewer, the roof
    /// is partly calculated and `roof_area` leaves them out. 0 while
    /// `figures_pending`.
    pub parts_failed: usize,
    /// The roof area of the stored result (the offer's figure), if any
    /// (UX-008): the library shows it instead of the current one.
    pub stored_area: Option<f64>,
    /// The current figures differ from the stored result's
    /// (`snapshot::status`); false without a stored result or while
    /// `figures_pending`.
    pub result_differs: bool,
    /// The job is too complex to calculate (`work`, ARCH-102): no figures,
    /// `parts_failed` equals `parts`.
    #[serde(default)]
    pub too_complex: bool,
    /// Hand-drawn faces: with any, the roof is calculated (partly) even when
    /// every building is without a roof (audit 2026-11-21 ERR-202).
    #[serde(default)]
    pub faces: usize,
    /// The design is outside the limits (`Project::check_limits`): nothing
    /// is calculated, hand-drawn faces neither.
    #[serde(default)]
    pub refused: bool,
    /// Towers left out of the figures for their input (`Tower::problems`):
    /// a tower is a roof of its own, so the card's area is not the whole
    /// roof (owner decision 7 of audit round 22, 2026-11-30).
    #[serde(default)]
    pub towers_failed: usize,
}

impl ProjectSummary {
    /// The area the library lists and sorts by: the stored (offer) result's
    /// for a job with one, else the current roof's (the app's `listedArea`,
    /// review UX-008).
    pub fn listed_area(&self) -> f64 {
        match self.stored_area {
            Some(a) if self.has_result && a.is_finite() => a,
            _ => self.roof_area,
        }
    }

    /// How much of the roof the card's figures cover; `None` while
    /// `figures_pending` (see [`crate::quantities::RoofCoverage`]). A job
    /// too complex to calculate or outside the limits has no roof, its
    /// hand-drawn faces notwithstanding: nothing was calculated (TEST-301).
    pub fn coverage(&self) -> Option<crate::quantities::RoofCoverage> {
        (!self.figures_pending).then(|| {
            if self.too_complex || self.refused {
                crate::quantities::RoofCoverage::None
            } else {
                match crate::quantities::RoofCoverage::from_counts(
                    self.parts,
                    self.parts_failed,
                    self.faces,
                ) {
                    crate::quantities::RoofCoverage::Complete if self.towers_failed > 0 => {
                        crate::quantities::RoofCoverage::Partial
                    }
                    c => c,
                }
            }
        })
    }
}

/// Plan view of the inner roof lines (everything except eaves).
pub fn roof_lines(project: &Project) -> Vec<[[f64; 2]; 2]> {
    lines_of(&crate::calc::generate_project(project))
}

/// [`roof_lines`] of roofs already calculated.
fn lines_of(geos: &[roof::RoofGeometry]) -> Vec<[[f64; 2]; 2]> {
    geos.iter()
        .flat_map(|g| &g.lines)
        .filter(|l| l.kind != roof::LineKind::Eave)
        .map(|l| [[l.a[0], l.a[1]], [l.b[0], l.b[1]]])
        .collect()
}

/// A library card's roof figures, from one calculation (ARCH-006).
type CardFigures = (f64, Vec<[[f64; 2]; 2]>, usize, bool);

/// A library card's roof area, plan lines and the number of buildings
/// without a roof (ERRU-005), from one calculation (ARCH-006). A building
/// is without a roof when the core gave none or when its input was left
/// out of the calculation (a wall under 1 cm, crossing walls, a refused
/// pitch: `Project::problems` of the part), so the area of the others is
/// never shown as the job's whole roof (audit 2026-11-21 ERR-001).
fn card_figures(project: &Project) -> CardFigures {
    #[cfg(test)]
    if project.name == CARD_FAILS {
        panic!("the card calculation of this test job fails");
    }
    let geos = crate::calc::generate_project(project);
    let failed = crate::quantities::parts_without_roof(&geos, project);
    (
        crate::quantities::roof_totals_of(&geos, project).roof_area,
        lines_of(&geos),
        failed,
        crate::snapshot::status_of(&geos, project).is_some_and(|s| !s.differences.is_empty()),
    )
}

pub fn outlines(project: &Project) -> Vec<Vec<[f64; 2]>> {
    project
        .parts
        .iter()
        .map(|p| p.outline().iter().map(|pt| [pt.x, pt.y]).collect())
        .collect()
}

/// Most outline points a library card carries in all. A job within the
/// limits can hold 500 hand-drawn faces of 500 corners each: carried
/// whole, such a card was megabytes of the library listing and its
/// thumbnail emptied the library screen (audit 2026-11-22 ARCH-402).
pub const MAX_CARD_POINTS: usize = 2000;

/// The outlines of a library card's thumbnail: the walls of each part, the
/// hand-drawn faces and the towers' shafts, so a job of faces or towers
/// only has a thumbnail too (audit 2026-11-22 HUNT-305 item 5, r2
/// ARCH-006), at most [`MAX_CARD_POINTS`] points.
pub fn card_outlines(project: &Project) -> Vec<Vec<[f64; 2]>> {
    let mut out = outlines(project);
    out.extend(
        project
            .manual_faces
            .iter()
            .filter(|f| f.points.len() >= 3)
            .map(|f| f.points.iter().map(|p| [p.x, p.y]).collect()),
    );
    // And the towers' shafts, so a job of towers only has one too (audit
    // r2 ARCH-006).
    out.extend(
        project
            .towers
            .iter()
            .filter(|t| t.problems().is_empty())
            .map(|t| t.footprint())
            .filter(|f| f.len() >= 3)
            .map(|f| f.iter().map(|p| [p.x, p.y]).collect()),
    );
    bounded_outlines(out, MAX_CARD_POINTS)
}

/// Outlines of at most this many points are kept whole on a card: they
/// cost little, and a rectangle thinned to a triangle looks wrong (audit
/// 2026-11-22 HUNT-505; HUNT-601: rectangles with a point on one side and
/// L shapes of 5 to 8 points lost a corner too).
const WHOLE_OUTLINE: usize = 8;

/// `o` without its corners that lie on a straight line between their
/// neighbours (a wall split for a door or a pitch change): the same shape
/// in fewer points. Kept as it is when fewer than 3 points would be left.
fn without_straight_points(o: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let n = o.len();
    if n <= 3 {
        return o.to_vec();
    }
    let kept: Vec<[f64; 2]> = (0..n)
        .filter(|&i| {
            let (a, b, c) = (o[(i + n - 1) % n], o[i], o[(i + 1) % n]);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [c[0] - b[0], c[1] - b[1]]);
            let cross = u[0] * v[1] - u[1] * v[0];
            let dot = u[0] * v[0] + u[1] * v[1];
            let lens = u[0].hypot(u[1]) * v[0].hypot(v[1]);
            // Straight on: no turn and no reversal (a spike stays).
            let straight = lens > 0.0 && cross.abs() <= 1e-9 * lens && dot > 0.0;
            !straight
        })
        .map(|i| o[i])
        .collect();
    if kept.len() >= 3 { kept } else { o.to_vec() }
}

/// `outlines` with at most `max` points in all: corners on a straight
/// line go first, outlines of up to [`WHOLE_OUTLINE`] points are kept
/// whole, the larger ones keep evenly spread points, their share of what
/// the small ones leave (at least [`WHOLE_OUTLINE`], and what rounding
/// down leaves over is handed out again); outlines past the budget are
/// replaced by one box around all of them, so the thumbnail keeps the
/// job's extent.
pub(super) fn bounded_outlines(outlines: Vec<Vec<[f64; 2]>>, max: usize) -> Vec<Vec<[f64; 2]>> {
    let total: usize = outlines.iter().map(Vec::len).sum();
    if total <= max {
        return outlines;
    }
    let outlines: Vec<Vec<[f64; 2]>> = outlines
        .iter()
        .map(|o| without_straight_points(o))
        .collect();
    let total: usize = outlines.iter().map(Vec::len).sum();
    if total <= max {
        return outlines;
    }
    let budget = max.saturating_sub(4);
    let small: usize = outlines
        .iter()
        .map(Vec::len)
        .filter(|&n| n <= WHOLE_OUTLINE)
        .sum();
    let large = (total - small).max(1);
    let large_budget = budget.saturating_sub(small);
    // Each large outline's share, rounded down, then the points that
    // leaves over one by one to the largest remainders.
    let mut shares: Vec<usize> = outlines
        .iter()
        .map(|o| {
            if o.len() <= WHOLE_OUTLINE {
                o.len()
            } else {
                (o.len() * large_budget / large).clamp(WHOLE_OUTLINE, o.len())
            }
        })
        .collect();
    let given: usize = shares
        .iter()
        .zip(&outlines)
        .filter(|(_, o)| o.len() > WHOLE_OUTLINE)
        .map(|(s, _)| *s)
        .sum();
    let mut left = large_budget.saturating_sub(given);
    let mut by_remainder: Vec<usize> = (0..outlines.len())
        .filter(|&i| outlines[i].len() > WHOLE_OUTLINE && shares[i] < outlines[i].len())
        .collect();
    by_remainder.sort_by_key(|&i| std::cmp::Reverse((outlines[i].len() * large_budget) % large));
    for i in by_remainder {
        if left == 0 {
            break;
        }
        shares[i] += 1;
        left -= 1;
    }
    let mut used = 0;
    let mut out = Vec::new();
    let mut rest: Option<[f64; 4]> = None;
    for (o, share) in outlines.into_iter().zip(shares) {
        let thin: Vec<[f64; 2]> = (0..share).map(|i| o[i * o.len() / share]).collect();
        if used + thin.len() <= budget {
            used += thin.len();
            out.push(thin);
        } else {
            for p in &o {
                let b = rest.get_or_insert([p[0], p[1], p[0], p[1]]);
                *b = [
                    b[0].min(p[0]),
                    b[1].min(p[1]),
                    b[2].max(p[0]),
                    b[3].max(p[1]),
                ];
            }
        }
    }
    if let Some([x0, y0, x1, y1]) = rest {
        out.push(vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
    }
    out
}

/// A card's figures when its calculation was refused: no roof for any
/// building, and `too_complex` only when it was over the work bound, not
/// when it failed (TEST-404 N13).
pub(super) fn refused_card(project: &Project, r: &crate::work::Refusal) -> (CardFigures, bool) {
    (
        (0.0, Vec::new(), project.parts.len(), false),
        *r == crate::work::Refusal::TooComplex,
    )
}

pub fn roof_area(project: &Project) -> f64 {
    crate::quantities::roof_totals(project).roof_area
}

/// How long listing the library waits for one job's roof figures before it
/// lists the job without them (ARCH-001).
pub const SUMMARY_BUDGET: std::time::Duration = std::time::Duration::from_millis(500);

#[derive(Default)]
pub(super) struct SummaryCache {
    entries: HashMap<String, (Stamp, ProjectSummary)>,
    /// Jobs whose figures a background thread is calculating: at most one
    /// thread per job, however often the library is listed.
    running: std::collections::HashSet<String>,
}

fn lock_cache(cache: &Mutex<SummaryCache>) -> std::sync::MutexGuard<'_, SummaryCache> {
    cache.lock().unwrap_or_else(|e| e.into_inner())
}

/// What a cached summary depends on: the project file, its activity log and
/// its files folder (modification time and size of each).
type Stamp = [Option<(SystemTime, u64)>; 5];

impl Store {
    /// The library card of job `id`. Its roof figures are waited for at
    /// most the store's summary budget ([`SUMMARY_BUDGET`]); a roof that
    /// takes longer is finished in a background thread and the card comes
    /// back without them (`figures_pending`) until a later call (ARCH-001).
    pub fn summarize(&self, id: &str) -> Result<ProjectSummary, StoreError> {
        let stamp = self.stamp(id)?;
        if stamp[0].is_some()
            && let Some((s, summary)) = lock_cache(&self.cache).entries.get(id)
            && *s == stamp
        {
            return Ok(summary.clone());
        }
        let (mut summary, project) = self.summarize_uncached(id)?;
        // A broken design still shows up in the library (so it can be opened
        // and fixed or deleted), just without its roof preview.
        if project.check_limits().is_err() {
            summary.parts_failed = summary.parts;
            summary.refused = true;
            lock_cache(&self.cache)
                .entries
                .insert(id.to_string(), (stamp, summary.clone()));
            return Ok(summary);
        }
        if !lock_cache(&self.cache).running.insert(id.to_string()) {
            // An older version of this job is still being calculated: the
            // next listing after it finishes calculates this one.
            summary.figures_pending = true;
            return Ok(summary);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let (cache, job, at) = (Arc::clone(&self.cache), id.to_string(), stamp);
        let started = std::thread::Builder::new()
            .name(format!("summary {id}"))
            .spawn(move || {
                // A roof that panicked has no figures at all (ERRU-005); one
                // over the work bound stops there instead of keeping a core
                // busy for as long as the app runs (ARCH-102).
                let figures = match crate::work::calculate(|| card_figures(&project)) {
                    Ok(f) => (f, false),
                    Err(r) => refused_card(&project, &r),
                };
                // Under the lock, so `summarize` either sees the answer or
                // has left its pending card for this thread to fill in.
                let mut c = lock_cache(&cache);
                c.running.remove(&job);
                if let Some((s, card)) = c.entries.get_mut(&job)
                    && *s == at
                    && card.figures_pending
                {
                    (
                        card.roof_area,
                        card.lines,
                        card.parts_failed,
                        card.result_differs,
                    ) = figures.0.clone();
                    card.too_complex = figures.1;
                    card.figures_pending = false;
                }
                let _ = tx.send(figures);
            });
        if started.is_err() {
            // No thread to be had: listed without its figures this time.
            lock_cache(&self.cache).running.remove(id);
            summary.figures_pending = true;
            return Ok(summary);
        }
        let figures = rx.recv_timeout(self.summary_budget).ok();
        let mut c = lock_cache(&self.cache);
        match figures.or_else(|| rx.try_recv().ok()) {
            Some(((area, lines, failed, differs), too_complex)) => {
                (summary.roof_area, summary.lines, summary.parts_failed) = (area, lines, failed);
                summary.result_differs = differs;
                summary.too_complex = too_complex;
            }
            None => summary.figures_pending = true,
        }
        c.entries.insert(id.to_string(), (stamp, summary.clone()));
        Ok(summary)
    }

    fn stamp(&self, id: &str) -> Result<Stamp, StoreError> {
        let of = |p: PathBuf| {
            fs::metadata(p)
                .ok()
                .and_then(|m| Some((m.modified().ok()?, m.len())))
        };
        Ok([
            of(self.path(id)?),
            of(self.activity_path(id)?),
            of(self.files_dir(id)?),
            // Accept moves the card's AI mark (`summarize_uncached`).
            of(self.review_path(id)?),
            // So does the review's baseline (`review_pending`).
            of(self.baseline_path(id)?),
        ])
    }

    /// The card of job `id` without its roof figures, and the job.
    fn summarize_uncached(&self, id: &str) -> Result<(ProjectSummary, Project), StoreError> {
        let (project, digest) = self.load_with_digest(id)?;
        let log = self.activity(id);
        let waiting = self.pending_steps(id, &log, &project, Some(&digest));
        let summary = ProjectSummary {
            id: id.to_string(),
            name: project.name.clone(),
            notes: project.notes.clone(),
            job: project.job.clone(),
            modified_ms: modified_ms(&self.path(id)?),
            roof_area: 0.0,
            parts: project.parts.len(),
            outlines: card_outlines(&project),
            lines: Vec::new(),
            last_activity: log.last().map(ActivityEntry::info),
            // The newest step waiting for review when a review is open (also
            // an AI's revert of accepted work, which no "newest change"
            // rule sees), else the newest change that stands (audit
            // 2026-11-24 HUNT-1702).
            changed_by_ai: match waiting.last() {
                Some(&i) => Some(log[i].info()),
                None => changed_by_ai(&log).map(ActivityEntry::info),
            },
            review_pending: (!waiting.is_empty())
                .then(|| u32::try_from(waiting.len()).unwrap_or(u32::MAX)),
            pitch_range: crate::library::pitch_range(&project),
            dormers: project.dormers.len(),
            files: self.attachments(id).len(),
            has_result: project.result_snapshot.is_some(),
            figures_pending: false,
            parts_failed: 0,
            stored_area: project.result_snapshot.as_ref().map(|s| s.roof_area),
            result_differs: false,
            too_complex: false,
            refused: false,
            // Towers count like hand-drawn faces: a roof of their own.
            faces: project.manual_faces.len() + project.towers.len(),
            towers_failed: (project.towers.iter())
                .filter(|t| !t.problems().is_empty())
                .count(),
        };
        Ok((summary, project))
    }

    /// The name and number of every job in the library, read from each
    /// file without its roof, change log or files: an import's copy rule
    /// needs no more, and listing the library made every card and so
    /// calculated every roof first (audit r25 ARCH-2401: 21 s for a 3 KB
    /// bundle into a library of 20 large jobs). A file that cannot be read
    /// or holds no job name is left out. Sorted by id.
    pub fn names_and_numbers(&self) -> Vec<JobName> {
        #[derive(Deserialize)]
        struct Light {
            name: String,
            #[serde(default)]
            job: LightJob,
        }
        #[derive(Deserialize, Default)]
        #[serde(default)]
        struct LightJob {
            number: String,
        }
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut out: Vec<JobName> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some(EXTENSION))
            .filter_map(|p| {
                let id = p.file_stem()?.to_str()?.to_string();
                // The same ids the library lists, read as bounded as a load.
                let path = self.path(&id).ok()?;
                let light: Light = serde_json::from_str(&read_job_text(&path).ok()?).ok()?;
                Some(JobName {
                    id,
                    name: light.name,
                    number: light.job.number,
                })
            })
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    /// Library cards made or being made by this store (its summary cache),
    /// for tests that a step calculates no card (audit r25 ARCH-2401).
    #[cfg(test)]
    pub(crate) fn cards_made(&self) -> usize {
        let c = lock_cache(&self.cache);
        c.entries.len() + c.running.len()
    }

    pub fn list(&self) -> Vec<ProjectSummary> {
        self.scan().map(|(ok, _)| ok).unwrap_or_default()
    }

    /// What in the library's own folders really blocks work, for the
    /// library screen to name before the user edits a job that then cannot
    /// be saved (audit 2026-11-22 UX-601, ARCH-701): a link or a file in
    /// place of `.activity`, `.files`, `.trash` or `exports`; a link in
    /// `.files`, or a file in place of an existing job's folder there; and
    /// in `.activity` a folder with files in place of a lock file (every
    /// save of that job is refused) or anything but a file in place of a
    /// lock's `.fix` file. A plain file in `.files` that is no job's folder
    /// (`Thumbs.db`, `desktop.ini`, a drawing dropped there) blocks nothing
    /// and is not named. Each with `id` its path in the library, `code`
    /// `foreign_entry`, the detail, and `kind` (see [`ForeignItem`]); at
    /// most 20 of `.files` and 20 of `.activity`, sorted. A few `lstat`
    /// calls and one listing of `.files` and of `.activity`.
    pub fn foreign_entries(&self) -> Vec<ForeignItem> {
        let mut found = Vec::new();
        let mut check = |rel: String, kind: &'static str, job: Option<String>| {
            if let Err(e) = not_foreign(&self.dir.join(&rel))
                && is_foreign(&e)
            {
                found.push(ForeignItem {
                    id: rel,
                    code: "foreign_entry",
                    detail: e.to_string(),
                    kind,
                    job,
                });
            }
        };
        for (dir, kind) in [
            (ACTIVITY_DIR, "activity"),
            (FILES_DIR, "files"),
            (TRASH_DIR, "trash"),
            (crate::bundle::EXPORTS_DIR, "exports"),
        ] {
            check(dir.to_string(), kind, None);
        }
        let listed = |dir: &Path| -> Vec<(String, fs::FileType)> {
            let mut v: Vec<(String, fs::FileType)> = fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| Some((e.file_name().into_string().ok()?, e.file_type().ok()?)))
                .collect();
            v.sort_by(|a, b| a.0.cmp(&b.0));
            v
        };
        let files = self.dir.join(FILES_DIR);
        if is_own_folder(&files) {
            let blocking = listed(&files).into_iter().filter(|(name, t)| {
                !name.starts_with('.')
                    && (t.is_symlink()
                        || (!t.is_dir()
                            && self
                                .path(name)
                                .is_ok_and(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))))
            });
            for (name, _) in blocking.take(20) {
                check(format!("{FILES_DIR}/{name}"), "job_files", Some(name));
            }
        }
        let activity = self.activity_dir();
        if is_own_folder(&activity) {
            let odd_locks = listed(&activity).into_iter().filter_map(|(name, t)| {
                let path = activity.join(&name);
                let (what, fix) = if name.ends_with(".lock") && t.is_dir() {
                    // An empty one is replaced by the next save.
                    fs::read_dir(&path).ok()?.next()?.ok()?;
                    ("a folder with files in it stands where the lock file belongs, so every save of this job is refused; it is not Tectora's: move it out of the jobs folder", false)
                } else if name.ends_with(".lock.fix") && !t.is_file() {
                    ("a link, folder or pipe stands where Tectora keeps a lock's helper file, so saves of this job can be refused; it is not Tectora's: move it out of the jobs folder", true)
                } else {
                    return None;
                };
                // Each suffix once: an id may end in `.lock` (ARCH-804).
                let base = name.strip_suffix(".fix").unwrap_or(&name);
                let base = base.strip_suffix(".lock").unwrap_or(base);
                let (kind, job) = if base == ".new" {
                    ("new_lock", None)
                } else {
                    self.path(base).ok()?;
                    // The helper file only may block a save, not every
                    // one as the lock does (ARCH-803).
                    (if fix { "lock_fix" } else { "lock" }, Some(base.to_string()))
                };
                Some(ForeignItem {
                    id: format!("{ACTIVITY_DIR}/{name}"),
                    code: "foreign_entry",
                    detail: format!("{}: {what}", path.display()),
                    kind,
                    job,
                })
            });
            found.extend(odd_locks.take(20));
        }
        found
    }

    /// Every project in the library, newest first, and the project files
    /// that could not be read (so the app can say so instead of hiding
    /// them). Fails only when the folder itself cannot be read.
    pub fn scan(&self) -> Result<(Vec<ProjectSummary>, Vec<BrokenFile>), StoreError> {
        let entries = fs::read_dir(&self.dir).map_err(|e| StoreError::io(None, e))?;
        let mut ok = Vec::new();
        let mut broken = Vec::new();
        let ids = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some(EXTENSION))
            .filter_map(|p| p.file_stem().and_then(|s| s.to_str()).map(str::to_string));
        for id in ids {
            // One bad design must not take the whole library down.
            let summary =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.summarize(&id)));
            match summary {
                Ok(Ok(s)) => ok.push(s),
                Ok(Err(e)) => broken.push(BrokenFile {
                    id,
                    code: e.code(),
                    detail: e.detail().unwrap_or_default().to_string(),
                }),
                Err(panic) => broken.push(BrokenFile {
                    id,
                    code: "internal",
                    detail: panic_message(&*panic),
                }),
            }
        }
        ok.sort_by_key(|s| std::cmp::Reverse(s.modified_ms));
        broken.sort_by(|a, b| a.id.cmp(&b.id));
        // Forget deleted projects.
        lock_cache(&self.cache)
            .entries
            .retain(|id, _| ok.iter().any(|s| &s.id == id));
        Ok((ok, broken))
    }
}
