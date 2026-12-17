//! The choice of roof core in the calculation pipeline (ADR-0014 and
//! `DEP-006`, both proposed): `calc::generate_project_with(project,
//! Engine)`. The port is the default and gives today's calculation; the
//! own core, where it is asked for, gives the closed forms of plain roofs,
//! and a job it refuses gets exactly the port's result. The expected
//! values are derived by hand in each test; nothing is taken from either
//! core.

mod support;

use support::*;
use tectora_core::calc::{DEFAULT_ENGINE, Engine, generate_project_with, wall_area_with};
use tectora_core::geom::Point2;
use tectora_core::roof::RoofGeometry;
use tectora_core::tower::Tower;
use tectora_core::{Project, own};

const TOL: f64 = 1e-9;

fn area(geos: &[RoofGeometry]) -> f64 {
    geos.iter().flat_map(|g| &g.faces).map(|f| f.area).sum()
}

fn line(geos: &[RoofGeometry], code: &str) -> f64 {
    geos.iter()
        .flat_map(|g| &g.lines)
        .filter(|l| l.dacad_code() == code)
        .map(|l| l.length())
        .sum()
}

/// Whether the serialized geometry names its core: only the own core's
/// does, so every answer of the port stays as it was.
fn names_its_core(g: &RoofGeometry) -> bool {
    serde_json::to_value(g)
        .unwrap()
        .get("calculated_by")
        .is_some()
}

/// The port is the engine that ships, and `generate_project_with(p,
/// Engine::Port)` is `generate_project(p)` on every built-in example:
/// the same roofs, none of them saying which core made it.
#[test]
fn the_port_is_the_default_and_todays_calculation() {
    assert_eq!(DEFAULT_ENGINE, Engine::Port);
    assert_eq!(Engine::default(), Engine::Port);
    for ex in tectora_core::examples::EXAMPLES {
        let p = ex.project();
        let today = tectora_core::calc::generate_project(&p);
        let port = generate_project_with(&p, Engine::Port);
        assert_eq!(port, today, "{}", ex.id);
        for g in &port {
            assert_eq!(g.calculated_by, Engine::Port, "{}", ex.id);
            assert!(!names_its_core(g), "{}", ex.id);
        }
        assert_eq!(
            tectora_core::calc::wall_area(&p),
            wall_area_with(&p, Engine::Port),
            "{}",
            ex.id
        );
    }
}

/// The own core through the whole pipeline on plain roofs, every wall a
/// 30° eave at 3 with overhang 0.5 unless said (one pitch and one eave
/// height: the roof is the roof of the eave outline, MODEL-002, and its
/// area the outline's over `cos 30°`):
///
/// - gable 10 x 6 (gables east and west): eave outline 11 x 7 = 77;
///   eaves `2 · 11`, ridge 11;
/// - hip 10 x 6: outline 77; eaves `2 · (11 + 7)` = 36, ridge `11 - 7`;
/// - the L `(0,0) (10,0) (10,4) (4,4) (4,10) (0,10)`: outline
///   `11 · 5 + 5 · 6` = 85; eaves the outline's perimeter
///   `11 + 5 + 6 + 6 + 5 + 11` = 44.
///
/// Each roof says it was made by the own core, also in its JSON.
#[test]
fn the_own_engine_gives_the_closed_forms() {
    let c = cos(30.0);
    let gable = rect(
        10.0,
        6.0,
        [
            (30.0, 3.0, 0.5),
            (G, 3.0, 0.5),
            (30.0, 3.0, 0.5),
            (G, 3.0, 0.5),
        ],
    );
    let hip = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        30.0,
        3.0,
        0.5,
    );
    let l = uniform(
        &[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 4.0),
            (4.0, 4.0),
            (4.0, 10.0),
            (0.0, 10.0),
        ],
        30.0,
        3.0,
        0.5,
    );
    let cases: [(&str, &Project, f64, f64, Option<f64>); 3] = [
        ("gable", &gable, 77.0, 22.0, Some(11.0)),
        ("hip", &hip, 77.0, 36.0, Some(4.0)),
        ("L", &l, 85.0, 44.0, None),
    ];
    for (name, p, plan, eaves, ridge) in cases {
        let geos = generate_project_with(p, Engine::Own);
        assert_eq!(geos.len(), 1, "{name}");
        assert!(geos[0].error.is_none(), "{name}: {:?}", geos[0].error);
        assert_eq!(geos[0].calculated_by, Engine::Own, "{name}");
        assert!(names_its_core(&geos[0]), "{name}");
        assert!(
            (area(&geos) - plan / c).abs() <= TOL * plan,
            "{name}: area {} against {}",
            area(&geos),
            plan / c
        );
        assert!((line(&geos, "T") - eaves).abs() <= 1e-6, "{name}: eaves");
        if let Some(r) = ridge {
            assert!((line(&geos, "F") - r).abs() <= 1e-6, "{name}: ridge");
        }
        // The pipeline adds nothing to the own core's faces.
        let alone = own::generate_project(p).unwrap();
        assert!((area(&geos) - area(&alone)).abs() <= TOL * plan, "{name}");
    }
}

/// A job the own core refuses (the inputs of `own_cases.rs`'s
/// `the_own_core_refuses_what_the_model_does_not_cover` and
/// `a_gable_leaning_from_its_eave_line_beside_another_building_is_refused`)
/// gets, by `Engine::Own`, exactly what `Engine::Port` gives it: the same
/// roofs, errors and warnings, nothing named as the own core's.
#[test]
fn a_job_the_own_core_refuses_gets_exactly_the_ports_result() {
    let hip = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        30.0,
        3.0,
        0.5,
    );
    // A wall of no length that does not say which way it runs.
    let mut marker = hip.clone();
    let mut e = marker.parts[0].edges[1].clone();
    e.pitch_deg = 45.0;
    marker.parts[0].edges.insert(1, e);
    // A gable leaning out from its eave line beside another building.
    let mut leaning = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        45.0,
        0.0,
        0.0,
    );
    leaning.parts[0].edges[1].pitch_deg = 115.0;
    leaning.parts[0].edges[3].pitch_deg = 90.0;
    let mut other = uniform(
        &[(10.0, 0.0), (16.0, 0.0), (16.0, 6.0), (10.0, 6.0)],
        30.0,
        0.0,
        0.0,
    );
    for i in [1, 3] {
        other.parts[0].edges[i].pitch_deg = 90.0;
    }
    leaning.parts.push(other.parts[0].clone());
    // No building at all.
    let empty = Project::new("empty");
    for (name, p) in [
        ("marker", &marker),
        ("leaning", &leaning),
        ("empty", &empty),
    ] {
        assert!(own::generate_project(p).is_err(), "{name}: not refused");
        let by_own = generate_project_with(p, Engine::Own);
        let by_port = generate_project_with(p, Engine::Port);
        assert_eq!(by_own, by_port, "{name}");
        assert_eq!(by_own.len(), p.parts.len(), "{name}");
        assert!(
            by_own.iter().all(|g| g.calculated_by == Engine::Port),
            "{name}"
        );
        assert_eq!(
            wall_area_with(p, Engine::Own),
            wall_area_with(p, Engine::Port),
            "{name}"
        );
    }
}

/// The pipeline hands the calculation a project whose towers' shafts are
/// already among its chimneys; the own core must not cut them again. On
/// the hip roof of 10 by 6 at 45° from 0 (area `60·√2`) a tower of 1 by 1
/// about (4.5, 1.5) in the south plane takes `√2` (`own_cases.rs`,
/// `a_tower_shaft_is_cut_out_of_the_own_core_like_a_chimney`): `59·√2`,
/// the same as the own core on the project with its tower.
#[test]
fn a_tower_shaft_is_cut_once_through_the_pipeline() {
    let mut p = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        45.0,
        0.0,
        0.0,
    );
    p.towers
        .push(Tower::pyramid(Point2::new(4.5, 1.5), 1.0, 8.0, 2.0));
    assert!(p.towers[0].problems().is_empty());
    let s = 2f64.sqrt();
    let geos = generate_project_with(&p, Engine::Own);
    assert_eq!(geos[0].calculated_by, Engine::Own);
    assert!(
        (area(&geos) - 59.0 * s).abs() <= 1e-6,
        "area {}",
        area(&geos)
    );
    let alone = own::generate_project(&p).unwrap();
    assert!((area(&geos) - area(&alone)).abs() <= TOL * 100.0);
    // One chimney's opening and abutments, as on the own core alone.
    assert!((line(&geos, "WV") - 1.0).abs() <= 1e-6);
    assert!((line(&geos, "WH") - 1.0).abs() <= 1e-6);
    assert!((line(&geos, "WS") - 2.0 * s).abs() <= 1e-6);
    assert_eq!(geos[0].openings.len(), 1);
}

/// The wall area under a roof of the own core, measured as the wall stage
/// measures it: walls stand from 0 up to the roof over their wall line.
/// A gable house 10 x 6, 45° eaves at 3 on its long sides, gables east and
/// west, overhang 0.5 all round: the planes start at 3 on the eave lines
/// `y = -0.5` and `y = 6.5` and rise 1 in 1, so they are at 3.5 over the
/// eave walls and meet at 6.5 over `y = 3`. Eave walls `2 · 10 · 3.5` = 70;
/// each gable wall `6 · 3.5 + 6 · 3 / 2` = 30. Together 130.
#[test]
fn the_wall_area_of_an_own_roof_is_measured_under_it() {
    let p = rect(
        10.0,
        6.0,
        [
            (45.0, 3.0, 0.5),
            (G, 3.0, 0.5),
            (45.0, 3.0, 0.5),
            (G, 3.0, 0.5),
        ],
    );
    let got = wall_area_with(&p, Engine::Own).expect("a wall area");
    assert!((got - 130.0).abs() <= 1e-6, "wall area {got}");
}

/// Bad and odd input never panics by either engine and always gives one
/// geometry per building: an outline of two walls, coordinates at the
/// largest size the model takes, a building given twice, a clockwise
/// part, a part with no walls beside a good one.
#[test]
fn no_input_panics_by_either_engine() {
    let house = || {
        uniform(
            &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
            30.0,
            3.0,
            0.5,
        )
    };
    let mut two_walls = house();
    two_walls.parts[0].edges.truncate(2);
    let far = tectora_core::model::MAX_COORD - 20.0;
    let mut far_away = house();
    for e in far_away.parts[0].edges.iter_mut() {
        e.start = Point2::new(e.start.x + far, e.start.y + far);
    }
    let mut twice = house();
    let part = twice.parts[0].clone();
    twice.parts.push(part);
    let mut clockwise = house();
    clockwise.parts[0].edges.reverse();
    let mut with_empty = house();
    let mut none = with_empty.parts[0].clone();
    none.edges.clear();
    with_empty.parts.push(none);
    for (name, p) in [
        ("two walls", &two_walls),
        ("far away", &far_away),
        ("twice", &twice),
        ("clockwise", &clockwise),
        ("with an empty part", &with_empty),
    ] {
        for engine in [Engine::Port, Engine::Own] {
            let geos = generate_project_with(p, engine);
            assert_eq!(geos.len(), p.parts.len(), "{name} {engine:?}");
            let _ = wall_area_with(p, engine);
        }
    }
}

/// MODEL-024 through the pipeline: the pipeline turns a part drawn
/// clockwise round before the calculation and back after it, and the
/// walls the notice names come back in the user's numbering. The L of
/// `own_cases.rs`'s `a_wall_taken_without_its_overhang_is_named` listed
/// the other way round from `(0,0)` has the high wall from `(4,4)` to
/// `(10,4)` as edge 3 (derived there by hand); by the port the notice is
/// never given.
#[test]
fn the_overhang_left_out_is_named_in_the_users_numbering() {
    use tectora_core::check::WarningKind;
    let pts = [
        (0.0, 0.0),
        (0.0, 10.0),
        (4.0, 10.0),
        (4.0, 4.0),
        (10.0, 4.0),
        (10.0, 0.0),
    ];
    let mut p = uniform(&pts, 30.0, 3.0, 0.5);
    p.parts[0].edges[3].eave_height = 6.5;
    let named = |engine| -> Vec<Vec<usize>> {
        generate_project_with(&p, engine)[0]
            .warnings
            .iter()
            .filter(|w| w.kind == WarningKind::OverhangLeftOut)
            .map(|w| w.edges.clone())
            .collect()
    };
    assert_eq!(named(Engine::Own), vec![vec![3]]);
    assert!(named(Engine::Port).is_empty());
}

/// The plausibility checks (`GEO-010`) on roofs of the own core with
/// objects, through the pipeline: a face keeps its outline and the
/// objects' share is deducted on it (`MODEL-019`), so the area check
/// compares like with like and an object on a face is on the roof. The
/// tower job of `a_tower_shaft_is_cut_once_through_the_pipeline` (its
/// shaft took `√2` of `60√2`, which a face cut round it would show as an
/// area 1.7 % off its outline), the same hip with a chimney and a roof
/// window, and the gable house of `own_cases.rs`'s
/// `a_dormer_leaves_its_footprint_on_its_host` with its dormer: no
/// warning on any of them, by either engine.
#[test]
fn an_own_roof_with_objects_carries_no_warning() {
    use tectora_core::model::{Chimney, RoofWindow};
    let hip = || {
        uniform(
            &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
            45.0,
            0.0,
            0.0,
        )
    };
    let mut tower = hip();
    tower
        .towers
        .push(Tower::pyramid(Point2::new(4.5, 1.5), 1.0, 8.0, 2.0));
    let mut objects = hip();
    objects.chimneys.push(Chimney {
        corners: [(4.0, 1.0), (5.0, 1.0), (5.0, 2.0), (4.0, 2.0)]
            .iter()
            .map(|&(x, y)| Point2::new(x, y))
            .collect(),
        height: 8.0,
    });
    objects.windows.push(RoofWindow {
        x: 6.0,
        y: 5.0,
        width: 0.8,
        height: 1.2,
    });
    let mut dormer = uniform(
        &[(0.0, 0.0), (12.0, 0.0), (12.0, 10.0), (0.0, 10.0)],
        45.0,
        3.0,
        0.5,
    );
    for i in [1, 3] {
        dormer.parts[0].edges[i].pitch_deg = G;
        dormer.parts[0].edges[i].overhang = 0.0;
    }
    dormer.dormers.push(tectora_core::Dormer {
        edges: vec![
            edge(5.0, 4.0, 45.0, 6.0, 0.0),
            edge(5.0, 1.0, G, 6.0, 0.0),
            edge(7.0, 1.0, 45.0, 6.0, 0.0),
        ],
        end: Point2::new(7.0, 4.0),
        host_wall: None,
    });
    for (name, p) in [
        ("tower", &tower),
        ("objects", &objects),
        ("dormer", &dormer),
    ] {
        for engine in [Engine::Port, Engine::Own] {
            let geos = generate_project_with(p, engine);
            assert_eq!(geos[0].calculated_by, engine, "{name}");
            let kinds: Vec<_> = geos
                .iter()
                .flat_map(|g| &g.warnings)
                .map(|w| (w.kind, w.value))
                .collect();
            assert!(kinds.is_empty(), "{name} {engine:?}: {kinds:?}");
        }
    }
}
