//! Every entry point that calculates a whole job stops at the work bound
//! (audit HUNTIO-004, round 2 ARCH-102, ARCH-106, TEST-102): the library
//! card, the dormer bar's check, the bundle preview and the PDF / SVG
//! sheet. The bound is lowered for this debug build through its
//! environment variable (its own test binary, so no other test sees it);
//! each call runs under a clock bound too, so a lost work bound fails the
//! test instead of hanging it.

use std::sync::Once;
use std::time::Duration;

use tectora_core::geom::Point2;
use tectora_core::model::{DEFAULT_MATERIAL, EdgeDef, Project, RoofPart};

fn low_bound() {
    static SET: Once = Once::new();
    // SAFETY: set once, before any test of this binary calculates; no test
    // here reads the environment otherwise.
    SET.call_once(|| unsafe { std::env::set_var(tectora_core::work::LIMIT_ENV, "5000000") });
}

/// Runs `f` on its own thread and fails when it takes longer than `secs`
/// (the unbounded calculation of [`stacked`] takes many minutes).
fn within<T: Send + 'static>(secs: u64, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(Duration::from_secs(secs))
        .unwrap_or_else(|_| panic!("still calculating after {secs} s: the work bound is lost"))
}

fn edge(x: f64, y: f64) -> EdgeDef {
    EdgeDef {
        start: Point2::new(x, y),
        pitch_deg: 35.0,
        eave_height: 3.0,
        overhang: 0.5,
        half_hip: None,
        breaks: Vec::new(),
        priority: 0,
        direction_rad: None,
        clad: false,
        source: None,
        material: DEFAULT_MATERIAL,
    }
}

/// `n` copies of a 10-wall round building, each turned 0.01 rad.
fn stacked(n: usize) -> Project {
    let mut p = Project::new("stacked");
    for k in 0..n {
        let edges = (0..10)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / 10.0 + k as f64 * 0.01;
                edge(5.0 * a.cos(), 5.0 * a.sin())
            })
            .collect();
        p.parts.push(RoofPart::new(format!("P{k}"), edges));
    }
    p
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("tectora-bound-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_card_of_a_job_too_complex_to_calculate_says_so_and_frees_its_core() {
    // ARCH-102: the card's figures ran unbounded on a background thread, so
    // the card stayed "pending" for as long as the app ran.
    low_bound();
    let dir = temp_dir("card");
    let store = tectora_core::store::Store::new(dir.clone()).unwrap();
    let stack = store.save(None, &stacked(50)).unwrap();
    let small = store.save(None, &stacked(2)).unwrap();
    let card = within(120, move || {
        let start = std::time::Instant::now();
        loop {
            let s = store.summarize(&stack).unwrap();
            if !s.figures_pending {
                // The small card's figures are computed in the background
                // too: poll it until they are in (r23 TEST-2208), within
                // the same bound.
                loop {
                    let ok = store.summarize(&small).unwrap();
                    if !ok.figures_pending {
                        return (s, ok);
                    }
                    assert!(
                        start.elapsed() < Duration::from_secs(110),
                        "small never resolved"
                    );
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
            assert!(start.elapsed() < Duration::from_secs(110), "never resolved");
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    let (s, ok) = card;
    assert!(s.too_complex, "{s:?}");
    assert_eq!((s.parts, s.parts_failed), (50, 50), "{s:?}");
    assert_eq!(s.roof_area, 0.0);
    // A job inside the bound keeps its figures.
    assert!(
        !ok.too_complex && ok.parts_failed == 0 && ok.roof_area > 0.0,
        "{ok:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_card_of_a_too_complex_job_with_a_face_has_no_area() {
    // Audit 2026-11-22 TEST-301: with one hand-drawn face the card of a job
    // nothing was calculated for read "0.00 m², partly calculated".
    low_bound();
    let dir = temp_dir("card-face");
    let store = tectora_core::store::Store::new(dir.clone()).unwrap();
    let mut p = stacked(50);
    p.manual_faces.push(tectora_core::model::ManualFace {
        points: vec![
            Point2::new(20.0, 0.0),
            Point2::new(26.0, 0.0),
            Point2::new(26.0, 4.0),
            Point2::new(20.0, 4.0),
        ],
        pitch_deg: 30.0,
        label: String::new(),
    });
    let id = store.save(None, &p).unwrap();
    let s = within(120, move || {
        let start = std::time::Instant::now();
        loop {
            let s = store.summarize(&id).unwrap();
            if !s.figures_pending {
                return s;
            }
            assert!(start.elapsed() < Duration::from_secs(110), "never resolved");
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    assert!(s.too_complex, "{s:?}");
    assert_eq!(
        s.coverage(),
        Some(tectora_core::quantities::RoofCoverage::None),
        "{s:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A stacked job with a gable dormer on the south face of its buildings.
fn stacked_with_dormer(n: usize) -> Project {
    use tectora_core::edit::dormers::{self, DormerKind};
    let mut p = stacked(n);
    let params = dormers::default_params(DormerKind::Gable, Point2::new(-0.6, -3.5), 0.0, 4.5);
    p.dormers.push(dormers::build_dormer(&params));
    p
}

#[test]
fn the_dormer_check_of_a_job_too_complex_answers_too_complex() {
    // ARCH-106 item 3: `check_dormer` calculated the host roof unbounded on
    // every committed field of the dormer bar.
    low_bound();
    let e = within(120, || {
        tectora_core::commands::check_dormer(&stacked_with_dormer(50), 0).unwrap_err()
    });
    assert_eq!(e.code, "too_complex", "{e}");
    // The same dormer on a job inside the bound is checked as before.
    let small = stacked_with_dormer(1);
    let host = tectora_core::commands::dormer_host(&small, 0);
    assert!(host.is_ok(), "{host:?}");
    let r = tectora_core::commands::check_dormer(&small, 0);
    assert!(
        r.as_ref().is_ok() || r.as_ref().is_err_and(|e| e.code.starts_with("dormer_")),
        "{r:?}"
    );
}

#[test]
fn placing_an_object_on_a_job_too_complex_answers_too_complex() {
    // Audit 2026-11-24 HUNT-2001: the dormer dialog's `item_placement` and
    // the distance fields' `place_item` calculated the bare roof unbounded.
    use tectora_core::edit::transform::{ItemKind, ItemRef};
    low_bound();
    let dormer = ItemRef {
        kind: ItemKind::Dormer,
        index: 0,
    };
    let e = within(120, move || {
        tectora_core::commands::item_placement(&stacked_with_dormer(50), dormer).unwrap_err()
    });
    assert_eq!(e.code, "too_complex", "{e}");
    let e = within(120, move || {
        tectora_core::commands::place_item(&stacked_with_dormer(50), dormer, Some(1.0), None, None)
            .unwrap_err()
    });
    assert_eq!(e.code, "too_complex", "{e}");
    // A wrong index answers at once: no placement, a refusal.
    let gone = ItemRef {
        kind: ItemKind::Window,
        index: 0,
    };
    let r = within(5, move || {
        tectora_core::commands::item_placement(&stacked_with_dormer(50), gone)
    });
    assert_eq!(r, Ok(None));
    let e = within(5, move || {
        tectora_core::commands::place_item(&stacked_with_dormer(50), gone, Some(1.0), None, None)
            .unwrap_err()
    });
    assert_eq!(e.code, "refused", "{e}");
    // Inside the bound the dormer is measured as before.
    let small = stacked_with_dormer(1);
    let r = tectora_core::commands::item_placement(&small, dormer);
    assert!(r.as_ref().is_ok_and(Option::is_some), "{r:?}");
}

#[test]
fn the_plan_sheet_of_a_job_too_complex_is_refused_in_both_formats() {
    // TEST-102: the app's PDF / SVG sheet (`checked_sheet_file_named`).
    low_bound();
    for format in ["pdf", "svg"] {
        let e = within(120, move || {
            tectora_core::export::checked_sheet_file_named(
                &stacked(50),
                "01.01.2026 00:00",
                format,
                &Default::default(),
            )
            .unwrap_err()
        });
        assert_eq!(e, tectora_core::work::TOO_COMPLEX, "{format}");
    }
    let ok = tectora_core::export::checked_sheet_file_named(
        &stacked(2),
        "01.01.2026 00:00",
        "svg",
        &Default::default(),
    );
    assert!(ok.is_ok_and(|b| !b.is_empty()));
}

#[test]
fn a_job_too_complex_is_exported_as_a_bundle_without_its_preview() {
    // TEST-102: the bundle's preview is calculated in the bound; the job,
    // its history and files are still exported.
    low_bound();
    let dir = temp_dir("bundle");
    let lib = dir.join("lib");
    let store = tectora_core::store::Store::new(lib).unwrap();
    let id = store.save(None, &stacked(50)).unwrap();
    let dest = dir.join("stack.tectorajob");
    let to = dest.clone();
    let manifest = within(120, move || {
        tectora_core::bundle::export(&store, &id, &to).unwrap()
    });
    assert!(
        !manifest.files.iter().any(|f| f.contains("preview")),
        "{manifest:?}"
    );
    let zip = zip::ZipArchive::new(std::fs::File::open(&dest).unwrap()).unwrap();
    let names: Vec<String> = zip
        .file_names()
        .filter_map(Result::ok)
        .map(|n| n.to_string())
        .collect();
    assert!(names.iter().any(|n| n == "project.tectora"), "{names:?}");
    assert!(!names.iter().any(|n| n == "preview.svg"), "{names:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_save_check_of_a_job_too_complex_skips_the_object_rules_at_once() {
    // Audit 2026-11-28 ERR-003, TEST-013: `check_write` calculated the bare
    // roof outside the work bound; a save of a stacked job with a new
    // chimney or window ran for minutes. A `too_complex` answer skips the
    // rules, as MCP `commit` does.
    low_bound();
    let mut p = stacked(50);
    p.chimneys.push(tectora_core::model::Chimney {
        corners: vec![
            Point2::new(40.0, 40.0),
            Point2::new(41.0, 40.0),
            Point2::new(41.0, 41.0),
            Point2::new(40.0, 41.0),
        ],
        height: 9.0,
    });
    p.windows.push(tectora_core::model::RoofWindow {
        x: 1.0,
        y: 1.0,
        width: 0.78,
        height: 1.18,
    });
    let r = within(60, move || tectora_core::commands::check_write(None, &p));
    assert!(r.is_ok(), "{r:?}");
    // The bounded window check of the editor answers too_complex as well.
    let mut q = stacked(50);
    q.windows.push(tectora_core::model::RoofWindow {
        x: 1.0,
        y: 1.0,
        width: 0.78,
        height: 1.18,
    });
    let r = within(60, move || tectora_core::commands::check_windows(&q));
    assert_eq!(r.unwrap_err().code, "too_complex");
}

/// A stacked job with a roof window on the buildings and a chimney far
/// from them.
fn stacked_with_objects(n: usize) -> Project {
    let mut p = stacked(n);
    p.windows.push(tectora_core::model::RoofWindow {
        x: 1.0,
        y: 1.0,
        width: 0.78,
        height: 1.18,
    });
    p.chimneys.push(tectora_core::model::Chimney {
        corners: vec![
            Point2::new(40.0, 40.0),
            Point2::new(41.0, 40.0),
            Point2::new(41.0, 41.0),
            Point2::new(40.0, 41.0),
        ],
        height: 9.0,
    });
    p
}

#[test]
fn deleting_a_building_of_a_job_too_complex_answers_with_the_objects_judged_by_the_plan() {
    // Review 2026-12-12 ARCH-001 / ERR-002 / TEST-007: Delete building, its
    // question and a building's transform calculated the bare roof outside
    // the work bound. The delete still deletes (objects by the plan, said);
    // a mirror is refused; a move goes on with the windows by the plan.
    use tectora_core::edit::transform::PlanMap;
    low_bound();
    let asked = within(120, || {
        tectora_core::commands::towers_removed_by(&stacked_with_objects(50), 0).unwrap()
    });
    assert_eq!(asked["objects_by_plan"], true, "{asked}");
    let done = within(120, || {
        tectora_core::commands::delete_part(&stacked_with_objects(50), 0).unwrap()
    });
    assert_eq!(done["objects_by_plan"], true, "{done}");
    assert_eq!(done["removed"], asked["removed"]);
    assert_eq!(done["project"]["parts"].as_array().map(Vec::len), Some(49));
    let mirror = PlanMap::Mirror {
        centre: Point2::new(0.0, 0.0),
        deg: 90.0,
    };
    let e = within(120, move || {
        tectora_core::commands::transform_part(&stacked_with_objects(50), 0, mirror, 0).unwrap_err()
    });
    assert_eq!(e.code, "too_complex", "{e}");
    let shift = PlanMap::Move { dx: 30.0, dy: 0.0 };
    let moved = within(120, move || {
        tectora_core::commands::transform_part(&stacked_with_objects(50), 0, shift, 0).unwrap()
    });
    assert_eq!(moved["objects_by_plan"], true, "{moved}");
    // A part that does not exist is refused at once.
    let e = within(5, || {
        tectora_core::commands::delete_part(&stacked_with_objects(50), 99).unwrap_err()
    });
    assert_eq!(e.code, "refused");
    // Inside the bound the roof decides.
    let small = tectora_core::commands::delete_part(&stacked_with_objects(1), 0).unwrap();
    assert_eq!(small["objects_by_plan"], false);
}
