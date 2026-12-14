//! Input checks every write path shares (audit 2026-11-21): the
//! standard-roof bounds (ARCH-001), the pitch a gable gets back as an eave
//! (ARCH-005, UI-007), the wall ranges a helper's OK keeps (ARCH-003) and
//! the dormer checks (MATH-001, MATH-003).

use tectora_core::commands;
use tectora_core::edit::calc::BuildUpEave;
use tectora_core::edit::dormers::{self, DormerKind, HostSlope};
use tectora_core::edit::helper::{self, HelperRequest, HipBy, Neighbour};
use tectora_core::edit::{self, check_standard_size};
use tectora_core::geom::Point2;
use tectora_core::{Project, examples};

fn hip() -> Project {
    examples::find("hip").expect("example").project()
}

#[test]
fn a_standard_roof_takes_the_forms_bounds() {
    assert!(check_standard_size(12.0, 8.0).is_ok());
    assert!(check_standard_size(0.1, 10_000.0).is_ok());
    for (l, w) in [
        (10.0, 0.004),
        (1e-300, 1e-300),
        (99_999.0, 99_999.0),
        (f64::NAN, 5.0),
    ] {
        assert!(check_standard_size(l, w).is_err(), "{l} x {w}");
    }
    let e = commands::check_standard_roof(Some("x"), 10.0, 0.004, 40.0, 3.0, 0.5).unwrap_err();
    assert_eq!(e.code, "out_of_range");
    assert!(e.detail.contains("width"), "{}", e.detail);
    assert!(commands::check_standard_roof(None, 10.0, 8.0, 40.0, 3.0, 0.5).is_ok());
}

#[test]
fn a_gable_turned_back_takes_its_own_then_the_nearest_eave_pitch() {
    let mut p = hip();
    let es = &mut p.parts[0].edges;
    for (i, pitch) in [35.0, 33.0, 31.0, 29.0].into_iter().enumerate() {
        es[i].pitch_deg = pitch;
    }
    es[1].pitch_deg = 90.0;
    // Remembered pitch first, then the previous wall's, then the next.
    assert_eq!(edit::eave_pitch(es, 1, Some(37.0), 40.0), 37.0);
    assert_eq!(edit::eave_pitch(es, 1, None, 40.0), 35.0);
    es[0].pitch_deg = 90.0;
    assert_eq!(edit::eave_pitch(es, 1, None, 40.0), 31.0);
    for e in es.iter_mut() {
        e.pitch_deg = 90.0;
    }
    assert_eq!(edit::eave_pitch(es, 1, None, 40.0), 40.0);
}

#[test]
fn a_helper_ok_refuses_values_no_wall_takes() {
    let p = hip();
    // A hip barely longer than its plan diagonal gives both walls a pitch
    // around 1.3°, flatter than any wall takes. The lengths stay well away
    // from the helper's own limits, so every platform's libm agrees.
    let req = HelperRequest::Hip {
        neighbour: Neighbour::Next,
        by: HipBy::Eaves,
        hip: 7.072,
        first: 5.0,
        second: 5.0,
    };
    let e = commands::roof_helper_apply(&p, 0, 0, &req).unwrap_err();
    assert_eq!(e.code, "refused");
    assert!(e.detail.contains("pitch_deg"), "{}", e.detail);
    // A build-up of 99 999 m gives a 57 km overhang.
    let req = HelperRequest::BuildUp {
        thickness: 99_999.0,
        eave: BuildUpEave::default(),
    };
    let e = commands::roof_helper_apply(&p, 0, 0, &req).unwrap_err();
    assert_eq!(e.code, "refused");
    // A sensible build-up still applies.
    let req = HelperRequest::BuildUp {
        thickness: 0.2,
        eave: BuildUpEave::default(),
    };
    assert!(commands::roof_helper_apply(&p, 0, 0, &req).is_ok());
    let mut q = p.clone();
    assert!(helper::apply(&mut q, 0, 0, &req).is_ok());
}

#[test]
fn a_helper_ok_refuses_an_overhang_past_20_m() {
    // TEST-109: a horizontal build-up finish leaves the eave height and the
    // pitch alone and adds d / sin(35°) to the overhang, so the wall bar's
    // 20 m overhang bound is the only check that can refuse it (the wall's
    // own `problems` bound the overhang only at 100 km).
    let p = hip();
    let before = p.parts[0].edges[0].overhang;
    let grow = |d: f64| before + d / 35f64.to_radians().sin();
    let req = |thickness| HelperRequest::BuildUp {
        thickness,
        eave: BuildUpEave::Horizontal,
    };
    assert!(grow(14.0) > 21.0, "{}", grow(14.0));
    let e = commands::roof_helper_apply(&p, 0, 0, &req(14.0)).unwrap_err();
    assert_eq!(e.code, "refused");
    assert!(e.detail.contains("overhang"), "{}", e.detail);
    // The same finish that stays below 20 m applies and changes only the
    // overhang.
    assert!(grow(10.0) < 19.0, "{}", grow(10.0));
    let q = commands::roof_helper_apply(&p, 0, 0, &req(10.0)).expect("below 20 m");
    let (a, b) = (&p.parts[0].edges[0], &q.parts[0].edges[0]);
    assert!((b.overhang - grow(10.0)).abs() < 1e-3, "{}", b.overhang);
    assert_eq!((a.eave_height, a.pitch_deg), (b.eave_height, b.pitch_deg));
}

/// The gable example with a gable dormer at y = 1.6 on its 40° face.
fn dormer_job(eave: f64, pitch: f64) -> (Project, f64) {
    let mut p = examples::find("gable").expect("example").project();
    let geos = dormers::host_roof(&p);
    let mut params = dormers::default_params(DormerKind::Gable, Point2::new(4.0, 1.6), 0.0, eave);
    params.pitch_deg = pitch;
    let host = dormers::host_slope_in(&geos, &params).expect("on the roof");
    p.dormers.push(dormers::build_dormer(&params));
    (p, host.height)
}

#[test]
fn a_dormer_below_the_roof_or_flatter_than_2_degrees_is_refused() {
    let (_, roof) = dormer_job(5.0, 45.0);
    let params = |eave: f64, pitch: f64| {
        let mut q = dormers::default_params(DormerKind::Gable, Point2::new(4.0, 1.6), 0.0, eave);
        q.pitch_deg = pitch;
        q
    };
    let host = HostSlope {
        height: roof,
        tan: 0.8,
    };
    assert!(dormers::check_params(&params(roof + 1.0, 45.0), Some(host)).is_ok());
    assert!(dormers::check_params(&params(roof, 45.0), Some(host)).is_ok());
    let (code, why) = dormers::check_params(&params(roof - 0.3, 45.0), Some(host)).unwrap_err();
    assert_eq!(code, "dormer_below_roof");
    assert!(why.contains("wall_height must be 0 or more"), "{why}");
    let (code, _) = dormers::check_params(&params(roof + 1.0, 1.0), None).unwrap_err();
    assert_eq!(code, "dormer_pitch");
    assert!(dormers::check_params(&params(roof + 1.0, 2.0), None).is_ok());
    let mut shed =
        dormers::default_params(DormerKind::Shed, Point2::new(4.0, 1.6), 0.0, roof + 1.0);
    shed.front_pitch_deg = 1.0;
    assert_eq!(
        dormers::check_params(&shed, None).unwrap_err().0,
        "dormer_pitch"
    );

    // The command the dormer bar and dialog ask.
    let (p, _) = dormer_job(roof + 1.0, 45.0);
    assert!(commands::check_dormer(&p, 0).is_ok());
    let (p, _) = dormer_job(roof - 0.262, 45.0);
    assert_eq!(
        commands::check_dormer(&p, 0).unwrap_err().code,
        "dormer_below_roof"
    );
    let (p, _) = dormer_job(roof + 1.0, 1.0);
    assert_eq!(
        commands::check_dormer(&p, 0).unwrap_err().code,
        "dormer_pitch"
    );
    assert_eq!(
        commands::check_dormer(&p, 5).unwrap_err().code,
        "out_of_range"
    );
}

#[test]
fn the_dormer_checks_hold_at_their_edges() {
    // Round 2 TEST-103: the checks of MATH-001 / MATH-003 were tested at one
    // point each, so a 10 cm tolerance below the roof, a 90° pitch and an
    // unchecked half-hip pitch all passed.
    let (_, roof) = dormer_job(5.0, 45.0);
    let host = HostSlope {
        height: roof,
        tan: 0.8,
    };
    let at = |kind: DormerKind, eave: f64| {
        let mut q = dormers::default_params(kind, Point2::new(4.0, 1.6), 0.0, eave);
        q.pitch_deg = 45.0;
        q
    };
    let code = |q: &dormers::DormerParams, host: Option<HostSlope>| {
        dormers::check_params(q, host).err().map(|e| e.0)
    };
    // Below the roof by 5 mm is refused, by half a millimetre (rounding of a
    // pointed dormer's eave) is not.
    assert_eq!(
        code(&at(DormerKind::Gable, roof - 0.005), Some(host)),
        Some("dormer_below_roof")
    );
    assert_eq!(
        code(&at(DormerKind::Gable, roof - 0.0005), Some(host)),
        None
    );
    // A pitch just under 90° is taken, 90° is not.
    let mut q = at(DormerKind::Gable, roof + 1.0);
    q.pitch_deg = 89.9;
    assert_eq!(code(&q, None), None);
    q.pitch_deg = 90.0;
    assert_eq!(code(&q, None), Some("dormer_pitch"));
    // Every pitch a kind uses is checked, not only the main one.
    let mut q = at(DormerKind::HalfHip, roof + 1.0);
    q.half_hip_pitch_deg = 1.0;
    assert_eq!(code(&q, None), Some("dormer_pitch"));
    q.half_hip_pitch_deg = 60.0;
    assert_eq!(code(&q, None), None);
    let mut q = at(DormerKind::Trapezoid, roof + 1.0);
    q.front_pitch_deg = 1.0;
    assert_eq!(code(&q, None), Some("dormer_pitch"));
    q.front_pitch_deg = 30.0;
    assert_eq!(code(&q, None), None);
}

#[test]
fn a_refused_tiny_or_huge_size_is_named_in_a_short_number() {
    // Round 2 ARCH-106 item 1: 1e-300 was printed with 300 zeros.
    for v in [1e-300, 1e300, 4e-9] {
        let e = check_standard_size(v, 8.0).unwrap_err();
        assert!(e.len() < 120, "{e}");
        assert!(e.starts_with("length ") && e.contains('e'), "{e}");
    }
    let e = check_standard_size(0.004, 8.0).unwrap_err();
    assert!(e.starts_with("length 0.004 out of range"), "{e}");
}

/// Audit 2026-11-21 HUNT-103: a round dormer with so many segments that its
/// flattest one is under 2° (or two of its breaks fall on one height) is
/// refused, as the calculation would leave its walls out.
#[test]
fn a_round_dormer_with_too_many_segments_is_refused() {
    let round = |segments: u32| {
        let mut q = dormers::default_params(DormerKind::Round, Point2::new(4.0, 1.0), 0.0, 5.0);
        q.segments = segments;
        q
    };
    for segments in [0, 1, 2] {
        assert!(
            dormers::check_params(&round(segments), None).is_ok(),
            "{segments}"
        );
    }
    for segments in [15, 20, 30] {
        let (code, why) = dormers::check_params(&round(segments), None).unwrap_err();
        assert_eq!(code, "dormer_segments", "{segments}");
        assert!(why.contains("segments"), "{why}");
    }
    // What is refused is exactly what the calculation would leave out.
    for segments in 0..=30 {
        let d = dormers::build_dormer(&round(segments));
        let left_out = d.edges.iter().any(|e| e.problems().next().is_some());
        assert_eq!(
            dormers::check_params(&round(segments), None).is_err(),
            left_out,
            "{segments}"
        );
    }
}

/// Vacková job (2026-11-29): a house with a lower wing set 0.89 m north at
/// its east gable. The house's north face then starts with corners on the
/// join, and the host roof under a shed dormer's front came out kilometres
/// off: the dormer was refused with a front wall of -132268 m. The front
/// wall must be the dormer's eave over the roof at the wall (40°, eave
/// 3.41 m at a 0.75 m overhang: 4.04 m).
#[test]
fn a_shed_dormer_beside_a_lower_offset_wing_finds_the_roof_under_it() {
    use tectora_core::model::RoofPart;
    let edge = |x: f64, y: f64, pitch: f64, eave: f64, overhang: f64| {
        edit::plain_edge(Point2::new(x, y), pitch, eave, overhang)
    };
    let mut p = Project::new("Vackova");
    p.parts.push(RoofPart::new(
        "House",
        vec![
            edge(0.0, 0.0, 40.0, 3.41, 0.75),
            edge(11.0, 0.0, 90.0, 3.41, 0.0),
            edge(11.0, 10.5, 40.0, 3.41, 0.75),
            edge(0.0, 10.5, 90.0, 3.41, 0.5),
        ],
    ));
    p.parts.push(RoofPart::new(
        "Wing",
        vec![
            edge(11.0, 0.89, 40.0, 2.66, 0.75),
            edge(15.5, 0.89, 90.0, 2.66, 0.5),
            edge(15.5, 11.39, 40.0, 2.66, 0.75),
            edge(11.0, 11.39, 90.0, 2.66, 0.0),
        ],
    ));
    let geos = dormers::host_roof(&p);
    let roof_at_wall = 3.41 + 0.75 * 40f64.to_radians().tan();
    // Both dormers on the north slope (front facing north, angle 180°),
    // the second with its cheek on the wing's wall.
    for start in [5.75, 11.0] {
        let mut d = dormers::default_params(
            DormerKind::Shed,
            Point2::new(start, 10.5),
            std::f64::consts::PI,
            5.71,
        );
        d.width = 3.5;
        d.front_pitch_deg = 20.0;
        let host = dormers::host_slope_in(&geos, &d).expect("on the roof");
        assert!(
            (host.height - roof_at_wall).abs() < 0.02,
            "{start}: {}",
            host.height
        );
        assert!(
            (host.tan - 40f64.to_radians().tan()).abs() < 1e-3,
            "{start}: {}",
            host.tan
        );
        assert!(dormers::check_params(&d, Some(host)).is_ok(), "{start}");
        p.dormers.push(dormers::build_dormer(&d));
        let i = p.dormers.len() - 1;
        assert!(commands::check_dormer(&p, i).is_ok(), "{start}");
    }
}

/// The 10 x 8 m hip roof of `onroof::tests`, a tower at (5, 1.6) and a
/// gable dormer 1.6 m wide at `x`.
fn tower_job(x: f64) -> Project {
    let e = |x: f64, y: f64| edit::plain_edge(Point2::new(x, y), 40.0, 3.0, 0.0);
    let mut p = Project::new("Tower");
    p.parts.push(tectora_core::RoofPart::new(
        "House",
        vec![e(0.0, 0.0), e(10.0, 0.0), e(10.0, 8.0), e(0.0, 8.0)],
    ));
    p.towers.push(tectora_core::tower::Tower::pyramid(
        Point2::new(5.0, 1.6),
        2.0,
        8.0,
        3.0,
    ));
    let mut d = dormers::default_params(DormerKind::Gable, Point2::new(x, 0.3), 0.0, 4.26);
    d.width = 1.6;
    p.dormers.push(dormers::build_dormer(&d));
    p
}

/// Audit r23 TEST-2202 (mutant D5): the dormer bar's own check answers
/// `dormer_in_tower` (the code the UI localizes), not only the save.
#[test]
fn the_dormer_bar_check_names_the_tower() {
    let e = commands::check_dormer(&tower_job(4.2), 0).unwrap_err();
    assert_eq!(e.code, "dormer_in_tower", "{e:?}");
    assert!(e.detail.contains("tower 0"), "{e:?}");
    assert!(commands::check_dormer(&tower_job(0.8), 0).is_ok());
}

/// Audit r24 TEST-2303 (mutant T10: the dormer bar's check ignores the job
/// before the edit): a dormer the job already has in a tower's shaft stays
/// editable in the dormer bar (a pitch change that does not grow the
/// overlap), while the same dormer judged without `before` is refused.
#[test]
fn the_dormer_bar_keeps_a_stored_dormer_in_a_shaft_editable() {
    let e = |x: f64, y: f64| edit::plain_edge(Point2::new(x, y), 40.0, 3.0, 0.0);
    let mut job = Project::new("Tower");
    job.parts.push(tectora_core::RoofPart::new(
        "House",
        vec![e(0.0, 0.0), e(10.0, 0.0), e(10.0, 8.0), e(0.0, 8.0)],
    ));
    job.towers.push(tectora_core::tower::Tower::pyramid(
        Point2::new(5.0, 1.6),
        2.0,
        8.0,
        3.0,
    ));
    let mut d = dormers::default_params(DormerKind::Gable, Point2::new(4.2, 0.3), 0.0, 4.26);
    d.width = 1.6;
    job.dormers.push(dormers::build_dormer(&d));
    let mut edited = job.clone();
    let mut d = dormers::parse_dormer(&edited.dormers[0]);
    d.pitch_deg -= 5.0;
    edited.dormers[0] = dormers::build_dormer(&d);
    assert_eq!(
        commands::check_dormer(&edited, 0).unwrap_err().code,
        "dormer_in_tower"
    );
    commands::check_dormer_edit(Some(&job), &edited, 0)
        .expect("a stored overlap that does not grow stays editable");
}

/// The check session's texts from an AI or a file (ADR 0011): one-line
/// texts lose control, bidi and invisible characters and line breaks;
/// a finding's detail keeps its line breaks and tabs; both are cut to
/// their limit in characters, never inside a character.
#[test]
fn check_texts_lose_control_and_bidi_characters_and_are_cut() {
    assert_eq!(
        edit::clean_line("Eave\u{202e} 3,0\u{0} m\u{200b}\nwall 2", 100),
        "Eave 3,0 mwall 2"
    );
    assert_eq!(
        edit::clean_notes("one\r\n\ttwo\u{7}\u{2066}three\u{feff}", 100),
        "one\r\n\ttwothree"
    );
    let long = "ř".repeat(3000);
    assert_eq!(edit::clean_notes(&long, 2000).chars().count(), 2000);
    assert_eq!(edit::clean_line(&long, 500).chars().count(), 500);
    assert_eq!(edit::clean_line("\u{202e}\u{200b}", 10), "");
}

// ------------------------------------------------ HUNT-001 (audit r1)

mod support;
use support::{G, rect};
use tectora_core::model::{HalfHip, PitchBreak};

/// T of the standard calculation itself (no Tectora step in between); 0
/// when it ends with an error.
fn core_eave(p: &Project) -> f64 {
    let Ok(geos) = tectora_core::engine::generate(p) else {
        return 0.0;
    };
    geos.iter()
        .flat_map(|g| &g.lines)
        .filter(|l| l.dacad_code() == "T")
        .map(|l| l.length())
        .sum()
}

#[test]
fn every_height_where_the_core_loses_the_eave_is_at_the_eave() {
    // The proof of `wallrules::AT_EAVE`: bisect the height at which the
    // standard calculation gives the eave line back; just below it the
    // write rule must call the level "at the eave".
    for pitch in [20.0, 40.0, 60.0, 80.0] {
        let job = |h: f64| {
            let mut p = rect(
                12.0,
                8.0,
                [
                    (pitch, 3.0, 0.5),
                    (G, 3.0, 0.5),
                    (pitch, 3.0, 0.5),
                    (G, 3.0, 0.5),
                ],
            );
            for i in [0, 2] {
                p.parts[0].edges[i].breaks = vec![PitchBreak {
                    height: h,
                    pitch_deg: 20.0,
                }];
            }
            p
        };
        assert!(core_eave(&job(3.0)) < 1.0, "{pitch}");
        let (mut lo, mut hi) = (3.0, 3.5);
        for _ in 0..30 {
            let m = 0.5 * (lo + hi);
            if core_eave(&job(m)) > 25.9 {
                hi = m
            } else {
                lo = m
            }
        }
        let e = &job(lo).parts[0].edges[0];
        assert!(
            tectora_core::edit::wallrules::level_at_eave(e),
            "{pitch}°: lost up to {lo}"
        );
    }
    let job = |h: f64| {
        let mut p = rect(
            12.0,
            8.0,
            [
                (40.0, 3.0, 0.0),
                (G, 3.0, 0.0),
                (40.0, 3.0, 0.0),
                (G, 3.0, 0.0),
            ],
        );
        for i in [1, 3] {
            p.parts[0].edges[i].half_hip = Some(HalfHip {
                height: h,
                pitch_deg: 50.0,
            });
        }
        p
    };
    let (mut lo, mut hi) = (3.0, 3.5);
    for _ in 0..30 {
        let m = 0.5 * (lo + hi);
        if core_eave(&job(m)) > 30.0 {
            hi = m
        } else {
            lo = m
        }
    }
    let e = &job(lo).parts[0].edges[1];
    assert!(
        tectora_core::edit::wallrules::level_at_eave(e),
        "half-hip: lost up to {lo}"
    );
}

fn audit_job(name: &str) -> Project {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/audit_r1")
        .join(format!("{name}.tectora"));
    Project::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

fn stacked_edges(r: &support::Roof) -> Option<Vec<usize>> {
    r.geos[0]
        .warnings
        .iter()
        .find(|w| w.kind == tectora_core::check::WarningKind::StackedAtEave)
        .map(|w| w.edges.clone())
}

/// Audit 2026-12-13 HUNT-001 (plan addendum 2 A3): a stored level at the
/// eave keeps the standard calculation's roof and says what it does.
#[test]
fn a_stored_level_at_the_eave_keeps_its_roof_and_is_warned() {
    let r = support::calc(&audit_job("h002_break_at_eave_gable"));
    assert!((r.area - 124.509).abs() < 0.005, "{}", r.area);
    assert!((r.line("c") - 26.0).abs() < 0.005, "{:?}", r.lines);
    assert_eq!(stacked_edges(&r), Some(vec![0, 2]));
    let r = support::calc(&audit_job("h002_halfhip_at_eave"));
    assert!((r.area - 130.959).abs() < 0.005, "{}", r.area);
    assert!((r.line("T") - 24.0).abs() < 0.005, "{:?}", r.lines);
    assert!((r.line("c") - 16.0).abs() < 0.005, "{:?}", r.lines);
    assert_eq!(stacked_edges(&r), Some(vec![1, 3]));
}

/// Audit r3 UX-202: the editor's save and the wall bar's check (Tauri and
/// browser-preview `check_wall_rules`, `save_project` through
/// `check_write_restoring`) let a stored at-eave half-hip or break be
/// replaced by another at-eave level (pitch 50 -> 45 at 3,00 m), which MCP
/// refused. One core rule now: keep, remove or move it above the eave.
#[test]
fn the_editor_refuses_another_level_at_the_eave_as_mcp_does() {
    let restored = commands::RestoredObjects::default();
    // Half-hip at the eave (walls 1 and 3), its pitch changed.
    let before = audit_job("h002_halfhip_at_eave");
    let mut after = before.clone();
    after.parts[0].edges[1].half_hip.as_mut().unwrap().pitch_deg = 45.0;
    let e = commands::check_write_restoring(Some(&before), &after, &restored).unwrap_err();
    assert_eq!(e.code, "wall_rule");
    assert!(
        e.detail.starts_with("edge 1: half_hip_below_eave: "),
        "{}",
        e.detail
    );
    assert_eq!(
        commands::check_wall_rules(&before, &after).unwrap(),
        serde_json::json!({ "owner": "part", "index": 0, "edge": 1, "code": "half_hip_below_eave" })
    );
    // Its height moved 1 cm, still at the eave: refused too.
    let mut after = before.clone();
    after.parts[0].edges[1].half_hip.as_mut().unwrap().height = 3.01;
    assert!(commands::check_write_restoring(Some(&before), &after, &restored).is_err());
    // Kept, removed or moved above the eave: saves.
    let mut kept = before.clone();
    kept.parts[0].edges[0].overhang = 0.6;
    commands::check_write_restoring(Some(&before), &kept, &restored).unwrap();
    let mut removed = before.clone();
    removed.parts[0].edges[1].half_hip = None;
    commands::check_write_restoring(Some(&before), &removed, &restored).unwrap();
    let mut above = before.clone();
    above.parts[0].edges[1].half_hip = Some(HalfHip {
        height: 3.5,
        pitch_deg: 45.0,
    });
    commands::check_write_restoring(Some(&before), &above, &restored).unwrap();
    // Undo puts the changed state back: it is the job's own.
    let undone = commands::RestoredObjects {
        parts: after.parts.clone(),
        ..Default::default()
    };
    commands::check_write_restoring(Some(&before), &after, &undone).unwrap();
    // A pitch break at the eave, its pitch changed.
    let before = audit_job("h002_break_at_eave_gable");
    let mut after = before.clone();
    after.parts[0].edges[0].breaks[0].pitch_deg = 25.0;
    let e = commands::check_write_restoring(Some(&before), &after, &restored).unwrap_err();
    assert!(
        e.detail.starts_with("edge 0: break_below_eave: "),
        "{}",
        e.detail
    );
    // Review r3 CODE-001: the building's height or the part's eave moved,
    // its stored at-eave levels move with it (same height above the eave,
    // same pitch): accepted, as before the rule.
    for name in ["h002_halfhip_at_eave", "h002_break_at_eave_gable"] {
        let job = audit_job(name);
        let h = job.parts[0].building_height().unwrap();
        let mut higher = job.clone();
        edit::height::set_part_height(&mut higher, 0, h + 0.5).unwrap();
        commands::check_write_restoring(Some(&job), &higher, &restored)
            .unwrap_or_else(|e| panic!("{name} height: {}", e.detail));
        tectora_core::edit::wallrules::check_walls_write(Some(&job), &higher).unwrap();
        let mut eave = job.clone();
        edit::height::set_part_eave_height(&mut eave, 0, 3.2).unwrap();
        commands::check_write_restoring(Some(&job), &eave, &restored)
            .unwrap_or_else(|e| panic!("{name} eave: {}", e.detail));
        // Moved with the eave but given another pitch: refused.
        let mut other = higher.clone();
        for e in &mut other.parts[0].edges {
            if let Some(hh) = e.half_hip.as_mut() {
                hh.pitch_deg = 45.0;
            }
            for b in &mut e.breaks {
                b.pitch_deg = 25.0;
            }
        }
        assert!(
            commands::check_write_restoring(Some(&job), &other, &restored).is_err(),
            "{name}"
        );
    }
    // A dormer whose half-hip is rebuilt at its eave + half-hip height when
    // its eave moves keeps a stored at-eave half-hip too.
    let job = audit_job("h002_halfhip_at_eave");
    let mut with = job.clone();
    with.dormers.push(tectora_core::model::Dormer {
        edges: job.parts[0].edges.clone(),
        end: job.parts[0].edges[0].start,
        host_wall: None,
    });
    let mut moved = with.clone();
    for e in &mut moved.dormers[0].edges {
        e.eave_height += 0.3;
        if let Some(hh) = e.half_hip.as_mut() {
            hh.height += 0.3;
        }
    }
    tectora_core::edit::wallrules::check_walls_write(Some(&with), &moved).unwrap();
    // MCP's `written_level_refused` gives the same answer for both.
    let stored = tectora_core::edit::wallrules::stored_levels(&before.parts[0].edges[0]);
    assert!(tectora_core::edit::wallrules::written_level_refused(
        &after.parts[0].edges[0],
        &stored,
        3.0,
        25.0
    ));
}

#[test]
fn a_break_below_two_and_a_half_centimetres_is_refused_and_warned() {
    let base = rect(
        12.0,
        8.0,
        [
            (40.0, 3.0, 0.5),
            (G, 3.0, 0.5),
            (40.0, 3.0, 0.5),
            (G, 3.0, 0.5),
        ],
    );
    for d in [0.0, 0.004, 0.01, 0.0168, 0.02, 0.024, 0.025, 0.03, 0.1] {
        let mut p = base.clone();
        for i in [0, 2] {
            p.parts[0].edges[i].breaks = vec![PitchBreak {
                height: 3.0 + d,
                pitch_deg: 20.0,
            }];
        }
        let at = d < 0.025;
        let write = tectora_core::edit::wallrules::check_walls_write(Some(&base), &p);
        assert_eq!(write.is_err(), at, "eave + {d}: {write:?}");
        let r = support::calc(&p);
        assert_eq!(stacked_edges(&r).is_some(), at, "eave + {d}");
        if !at {
            assert!(
                (r.line("T") - 26.0).abs() < 1e-3,
                "eave + {d}: {:?}",
                r.lines
            );
        }
    }
}
