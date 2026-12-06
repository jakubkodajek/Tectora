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
