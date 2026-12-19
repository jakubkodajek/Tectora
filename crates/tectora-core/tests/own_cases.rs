//! The own roof core (`tectora_core::own`, ADR-0013) on roofs whose lines
//! follow from plane geometry: which DACAD line code each kind of line
//! gets (MODEL-010) and what the adapter refuses (MODEL-015). The expected
//! lengths are derived by hand in each test; nothing is taken from the own
//! core or from the port.

mod support;
use std::collections::BTreeMap;

use support::*;
use tectora_core::model::PitchBreak;
use tectora_core::own::{OwnError, generate_project};

const TOL: f64 = 1e-6;

/// Line totals by DACAD code.
fn codes(p: &tectora_core::Project) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for g in generate_project(p).expect("the own core calculates the roof") {
        for l in &g.lines {
            *out.entry(l.dacad_code().to_string()).or_default() += l.length();
        }
    }
    out.retain(|_, v| *v > TOL);
    out
}

fn expect(name: &str, got: &BTreeMap<String, f64>, want: &[(&str, f64)]) {
    let want: BTreeMap<String, f64> = want.iter().map(|&(k, v)| (k.to_string(), v)).collect();
    assert_eq!(
        got.keys().collect::<Vec<_>>(),
        want.keys().collect::<Vec<_>>(),
        "{name}: codes"
    );
    for (k, v) in &want {
        assert!(
            (got[k] - v).abs() <= TOL * v.max(1.0),
            "{name}: {k} = {}, want {v}",
            got[k]
        );
    }
}

/// MODEL-010: eave `T`, ridge `F`, hip `G`, valley `K`, verges `OL`/`OR`,
/// break `c`, shed top `P`, a plane along an upright cheek `WS`.
#[test]
fn line_codes_of_the_own_core() {
    let (e, p) = (3.0, 30.0);

    // Hip roof 10 x 6: ridge 10 - 6, four hips of plan length 3·√2 rising
    // 3·tan p.
    let hip = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        p,
        e,
        0.0,
    );
    let h = 3.0 * tan(p);
    expect(
        "hip",
        &codes(&hip),
        &[("T", 32.0), ("F", 4.0), ("G", 4.0 * (18.0 + h * h).sqrt())],
    );

    // Gable roof 10 x 6: each plane has a left and a right verge of 3/cos p.
    let gable = rect(
        10.0,
        6.0,
        [(p, e, 0.0), (G, e, 0.0), (p, e, 0.0), (G, e, 0.0)],
    );
    expect(
        "gable",
        &codes(&gable),
        &[
            ("T", 20.0),
            ("F", 10.0),
            ("OL", 2.0 * 3.0 / cos(p)),
            ("OR", 2.0 * 3.0 / cos(p)),
        ],
    );

    // Shed 10 x 6: the plane ends on the top of the back wall.
    let shed = rect(
        10.0,
        6.0,
        [(p, e, 0.0), (G, e, 0.0), (G, e, 0.0), (G, e, 0.0)],
    );
    expect(
        "shed",
        &codes(&shed),
        &[
            ("T", 10.0),
            ("P", 10.0),
            ("OL", 6.0 / cos(p)),
            ("OR", 6.0 / cos(p)),
        ],
    );

    // Gambrel 10 x 6: 60° up to 1 m above the eave, 30° above. The break
    // is 10 long on each side; the verge is the two slope lengths.
    let mut gambrel = rect(
        10.0,
        6.0,
        [(60.0, e, 0.0), (G, e, 0.0), (60.0, e, 0.0), (G, e, 0.0)],
    );
    for i in [0, 2] {
        gambrel.parts[0].edges[i].breaks = vec![PitchBreak {
            height: e + 1.0,
            pitch_deg: p,
        }];
    }
    let low = 1.0 / tan(60.0);
    let verge = 1.0 / 60f64.to_radians().sin() + (3.0 - low) / cos(p);
    expect(
        "gambrel",
        &codes(&gambrel),
        &[
            ("T", 20.0),
            ("F", 10.0),
            ("c", 20.0),
            ("OL", 2.0 * verge),
            ("OR", 2.0 * verge),
        ],
    );

    // L of two arms 4 wide, outer sides 10: one valley and five hips of
    // plan length 2·√2 rising 2·tan p, ridges 6 + 6... each arm's ridge
    // runs from 2 m inside its end to the corner of the L: 10 - 2 - 2.
    let l = uniform(
        &[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 4.0),
            (4.0, 4.0),
            (4.0, 10.0),
            (0.0, 10.0),
        ],
        p,
        e,
        0.0,
    );
    let h = 2.0 * tan(p);
    let slant = (8.0 + h * h).sqrt();
    expect(
        "L",
        &codes(&l),
        &[("T", 40.0), ("F", 12.0), ("G", 5.0 * slant), ("K", slant)],
    );

    // A notch 3 wide and 1 deep in the eave wall of a shed 10 x 9, its back
    // wall at 50°: the planes are level y = tan 50 / (tan 50 - tan 30) from
    // the front; below, the notch plane runs along two upright cheeks.
    let mut notch = project(vec![
        edge(0.0, 0.0, p, e, 0.0),
        edge(3.0, 0.0, G, e, 0.0),
        edge(3.0, 1.0, 50.0, e, 0.0),
        edge(6.0, 1.0, G, e, 0.0),
        edge(6.0, 0.0, p, e, 0.0),
        edge(10.0, 0.0, G, e, 0.0),
        edge(10.0, 9.0, G, e, 0.0),
        edge(0.0, 9.0, G, e, 0.0),
    ]);
    let y = tan(50.0) / (tan(50.0) - tan(p));
    let want = [
        ("T", 10.0),
        ("P", 10.0),
        ("c", 3.0),
        ("WS", 2.0 * (y - 1.0) / cos(50.0)),
        ("OL", (9.0 + y) / cos(p)),
        ("OR", (9.0 + y) / cos(p)),
    ];
    expect("notch", &codes(&notch), &want);
    // Priority on the notch's back wall changes nothing: it is the plane
    // that ends anyway.
    notch.parts[0].edges[2].priority = 1;
    expect("notch, priority on the back wall", &codes(&notch), &want);
}

/// MODEL-010: left and right are seen from outside the eave, whichever way
/// round the building was drawn. A roof 10 x 6 with eaves at 30°, 45° and
/// 50° and a gable on the left: the 30° and the 50° plane meet over the
/// gable `y = 6·tan 50 / (tan 30 + tan 50)` from the front. The front
/// plane's verge on the gable is on its left, the back plane's on its
/// right.
#[test]
fn verge_sides_do_not_depend_on_the_way_round() {
    let (w, d) = (10.0, 6.0);
    let ccw = project(vec![
        edge(0.0, 0.0, 30.0, 3.0, 0.0),
        edge(w, 0.0, 45.0, 3.0, 0.0),
        edge(w, d, 50.0, 3.0, 0.0),
        edge(0.0, d, G, 3.0, 0.0),
    ]);
    let cw = project(vec![
        edge(0.0, 0.0, G, 3.0, 0.0),
        edge(0.0, d, 50.0, 3.0, 0.0),
        edge(w, d, 45.0, 3.0, 0.0),
        edge(w, 0.0, 30.0, 3.0, 0.0),
    ]);
    let y = d * tan(50.0) / (tan(30.0) + tan(50.0));
    for (name, p) in [("counter-clockwise", &ccw), ("clockwise", &cw)] {
        let got = codes(p);
        for (code, want) in [("OL", y / cos(30.0)), ("OR", (d - y) / cos(50.0))] {
            assert!(
                (got[code] - want).abs() <= TOL,
                "{name}: {code} = {}, want {want}",
                got[code]
            );
        }
    }
}

/// MODEL-015: what the model does not cover is refused by name.
#[test]
fn the_own_core_refuses_what_the_model_does_not_cover() {
    let hip = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        30.0,
        3.0,
        0.5,
    );
    assert!(generate_project(&hip).is_ok());

    // Several buildings are one roof (MODEL-018): the same building given
    // twice is that building, every surface and line counted once.
    let mut two = hip.clone();
    let part = two.parts[0].clone();
    two.parts.push(part);
    let (one, twice) = (codes(&hip), codes(&two));
    assert_eq!(
        one.keys().collect::<Vec<_>>(),
        twice.keys().collect::<Vec<_>>()
    );
    for (code, len) in &one {
        assert!(
            (twice[code] - len).abs() <= TOL,
            "{code}: {} against {len}",
            twice[code]
        );
    }
    let area = |p: &tectora_core::Project| -> f64 {
        generate_project(p)
            .unwrap()
            .iter()
            .flat_map(|g| &g.faces)
            .map(|f| f.area)
            .sum()
    };
    assert!((area(&two) - area(&hip)).abs() <= TOL);

    // An L whose inner wall has a higher eave and an overhang: the lower
    // roof runs under that overhang (MODEL-017).
    let mut l = uniform(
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
    l.parts[0].edges[2].eave_height = 3.6;
    assert!(generate_project(&l).is_ok());
    // With its eave above the roof behind it the wall has no plane of its
    // own for the overhang to belong to: the overhang is left out and the
    // roof is the roof of the wall without it (MODEL-017). Before, this
    // roof was refused.
    l.parts[0].edges[2].eave_height = 6.5;
    let with = area(&l);
    l.parts[0].edges[2].overhang = 0.0;
    assert!((with - area(&l)).abs() <= TOL);

    // A wall of no length that says which way it runs is a plane from a
    // point (MODEL-021); one that does not is no wall, and the model does
    // not guess.
    let mut marker = hip.clone();
    let mut e = marker.parts[0].edges[1].clone();
    e.pitch_deg = 45.0;
    e.direction_rad = Some(std::f64::consts::FRAC_PI_4);
    marker.parts[0].edges.insert(1, e);
    assert!(generate_project(&marker).is_ok());
    marker.parts[0].edges[1].direction_rad = None;
    assert!(matches!(
        generate_project(&marker).unwrap_err(),
        OwnError::NotCovered(_)
    ));
}

/// MODEL-019 through the adapter, on a hip roof of 10 by 6 at 45 degrees
/// (every plane rises 1 in 1): a chimney of 1 by 1 in the south plane takes
/// `sqrt(2)` of roof and 1 of plan and has `WV` 1, `WH` 1, `WS` 2 sqrt(2);
/// a window of 0.8 by 1.2 in the north plane takes 0.96 off its face.
#[test]
fn objects_of_the_own_core() {
    use tectora_core::geom::Point2;
    use tectora_core::model::{Chimney, RoofWindow};
    use tectora_core::result::OpeningKind;
    let mut p = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        45.0,
        0.0,
        0.0,
    );
    let plain: f64 = generate_project(&p).unwrap()[0]
        .faces
        .iter()
        .map(|f| f.area)
        .sum();
    assert!((plain - 60.0 * 2f64.sqrt()).abs() <= TOL);
    let corners = |pts: &[(f64, f64)]| pts.iter().map(|&(x, y)| Point2::new(x, y)).collect();
    p.chimneys.push(Chimney {
        corners: corners(&[(4.0, 1.0), (5.0, 1.0), (5.0, 2.0), (4.0, 2.0)]),
        height: 8.0,
    });
    p.windows.push(RoofWindow {
        x: 6.0,
        y: 5.0,
        width: 0.8,
        height: 1.2,
    });
    let got = codes(&p);
    let s = 2f64.sqrt();
    for (code, want) in [("WV", 1.0), ("WH", 1.0), ("WS", 2.0 * s), ("T", 32.0)] {
        assert!((got[code] - want).abs() <= TOL, "{code} = {}", got[code]);
    }
    let geo = &generate_project(&p).unwrap()[0];
    let area: f64 = geo.faces.iter().map(|f| f.area).sum();
    assert!((area - (plain - s - 0.96)).abs() <= TOL, "area {area}");
    let deducted: f64 = geo.faces.iter().map(|f| f.deducted).sum();
    // What the faces lost is what the objects took (`RoofFace::deducted`
    // is "for windows and chimneys").
    assert!((deducted - (0.96 + s)).abs() <= TOL, "deducted {deducted}");
    let taken: f64 = geo.openings.iter().map(|o| o.area).sum();
    assert!((deducted - taken).abs() <= TOL, "{deducted} vs {taken}");
    let kinds: Vec<_> = geo.openings.iter().map(|o| (o.kind, o.area)).collect();
    assert_eq!(kinds.len(), 2, "{kinds:?}");
    assert_eq!(kinds[0].0, OpeningKind::Chimney);
    assert!((kinds[0].1 - s).abs() <= TOL && (geo.openings[0].plan_area - 1.0).abs() <= TOL);
    assert_eq!(kinds[1].0, OpeningKind::Window);
    assert!((kinds[1].1 - 0.96).abs() <= TOL);
    assert_eq!(geo.window_cuts.len(), 1);
    // The window lies on the north plane: the face of wall 2.
    assert_eq!(geo.faces[geo.window_cuts[0].face].edge, 2);
    assert!((geo.openings[1].plan_area - 0.96 / s).abs() <= TOL);
}

/// MODEL-019: a tower's shaft is cut out of the roof as a chimney is. On
/// the hip roof of 10 by 6 at 45 degrees a square tower of 1 by 1 about
/// (4.5, 1.5) stands in the south plane, which rises 1 in 1: it takes
/// `sqrt(2)` of roof and 1 of plan and has `WV` 1 (its low side), `WH` 1
/// (its high side) and `WS` 2 sqrt(2) (its two sides up the slope); the
/// eaves stay 32. A tower beside the house changes nothing.
#[test]
fn a_tower_shaft_is_cut_out_of_the_own_core_like_a_chimney() {
    use tectora_core::geom::Point2;
    use tectora_core::tower::Tower;
    let mut p = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        45.0,
        0.0,
        0.0,
    );
    let s = 2f64.sqrt();
    let area = |p: &tectora_core::Project| -> f64 {
        generate_project(p)
            .expect("a roof with a tower")
            .iter()
            .flat_map(|g| &g.faces)
            .map(|f| f.area)
            .sum()
    };
    let plain = codes(&p);
    p.towers
        .push(Tower::pyramid(Point2::new(20.0, 20.0), 1.0, 8.0, 2.0));
    assert!(p.towers[0].problems().is_empty());
    assert!((area(&p) - 60.0 * s).abs() <= TOL);
    assert_eq!(
        codes(&p).keys().collect::<Vec<_>>(),
        plain.keys().collect::<Vec<_>>()
    );
    p.towers[0].center = Point2::new(4.5, 1.5);
    assert!(p.towers[0].problems().is_empty());
    let got = codes(&p);
    for (code, want) in [("WV", 1.0), ("WH", 1.0), ("WS", 2.0 * s), ("T", 32.0)] {
        assert!((got[code] - want).abs() <= TOL, "{code} = {}", got[code]);
    }
    assert!((area(&p) - 59.0 * s).abs() <= TOL, "area {}", area(&p));
    let geo = &generate_project(&p).unwrap()[0];
    assert_eq!(geo.openings.len(), 1);
    assert!((geo.openings[0].plan_area - 1.0).abs() <= TOL);
}

/// MODEL-007: a half-hip belongs to a gable; on an eave wall it means
/// nothing. A hip roof of 10 by 6 at 45 degrees has eaves 32, a ridge of
/// 10 - 6 = 4, four hips of 3 sqrt(3) and an area of 60 sqrt(2), with a
/// half-hip given on its south wall or without one.
#[test]
fn a_half_hip_on_an_eave_wall_means_nothing() {
    use tectora_core::model::HalfHip;
    let mut p = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        45.0,
        0.0,
        0.0,
    );
    p.parts[0].edges[0].half_hip = Some(HalfHip {
        height: 1.0,
        pitch_deg: 30.0,
    });
    let want = [("T", 32.0), ("F", 4.0), ("G", 12.0 * 3f64.sqrt())];
    expect("half-hip on an eave wall", &codes(&p), &want);
    let area: f64 = generate_project(&p).unwrap()[0]
        .faces
        .iter()
        .map(|f| f.area)
        .sum();
    assert!((area - 60.0 * 2f64.sqrt()).abs() <= TOL, "area {area}");
}

/// MODEL-021: a wall that says which way it runs and is drawn 2 mm long
/// is a wall without length at its start. A house of 16 by 10 (eaves
/// south and north at 45 degrees from height 3 with an overhang of 1,
/// gables without one) has a wing on its north side, `x` 6 to 10 up to
/// `y = 18` (eaves from height 2 with an overhang of 0.5, a gable with
/// 0.5). At `(10, 12)` and `(6, 12)` stand walls that run west and carry
/// the house's north plane, `z = 3 + (11 - y)`, down between the wing's
/// stubs; the wall after the east one is drawn from 2 mm further south.
///
/// The wing's ridge over `x = 8` at 4.5 meets the north plane at
/// `y = 9.5`; the valleys run there from `(10.5, 12, 2)` and
/// `(5.5, 12, 2)`: `2.5 sqrt(3)` each. Eaves 16 south, twice 5.5 north,
/// twice 6.5 on the wing: 40. Ridges 16 and 9: 25. Verges on each hand:
/// two of the house's `6 sqrt(2)`, one of the wing's gable `2.5 sqrt(2)`
/// and the north plane's edge over a stub `sqrt(2)`: `15.5 sqrt(2)`.
/// Plan 16 by 12 and 5 by 7.5: area `229.5 sqrt(2)`.
#[test]
fn a_wall_drawn_millimetres_long_that_says_its_direction_is_a_point() {
    let pi = std::f64::consts::PI;
    let marker = |x: f64, y: f64| {
        let mut e = edge(x, y, 45.0, 2.0, 0.0);
        e.direction_rad = Some(pi);
        e
    };
    let p = project(vec![
        edge(0.0, 0.0, 45.0, 3.0, 1.0),
        edge(16.0, 0.0, 90.0, 3.0, 0.0),
        edge(16.0, 10.0, 45.0, 3.0, 1.0),
        edge(10.0, 10.0, 90.0, 2.0, 0.5),
        marker(10.0, 12.0),
        edge(10.0, 11.998, 45.0, 2.0, 0.5),
        edge(10.0, 18.0, 90.0, 2.0, 0.5),
        edge(6.0, 18.0, 45.0, 2.0, 0.5),
        marker(6.0, 12.0),
        edge(6.0, 12.0, 90.0, 2.0, 0.5),
        edge(6.0, 10.0, 45.0, 3.0, 1.0),
        edge(0.0, 10.0, 90.0, 3.0, 0.0),
    ]);
    let r2 = 2f64.sqrt();
    let want = [
        ("T", 40.0),
        ("F", 25.0),
        ("K", 5.0 * 3f64.sqrt()),
        ("OL", 15.5 * r2),
        ("OR", 15.5 * r2),
    ];
    expect("millimetre marker", &codes(&p), &want);
    let area: f64 = generate_project(&p).unwrap()[0]
        .faces
        .iter()
        .map(|f| f.area)
        .sum();
    assert!((area - 229.5 * r2).abs() <= TOL, "area {area}");
    // Two such walls in a row, 2 mm east and 2 mm south, are both that
    // point, from whichever wall the outline is drawn.
    let mut edges = p.parts[0].edges.clone();
    edges[5].start = tectora_core::geom::Point2::new(10.002, 11.998);
    edges.insert(5, marker(10.002, 12.0));
    for first in 0..edges.len() {
        let mut turned = edges.clone();
        turned.rotate_left(first);
        let p = project(turned);
        expect(&format!("two markers from wall {first}"), &codes(&p), &want);
    }
    // Two points typed to the centimetre on their own can lie 7 mm apart:
    // the wall after the mark drawn from 5 mm west and 5 mm south of it.
    let mut edges = p.parts[0].edges.clone();
    edges[5].start = tectora_core::geom::Point2::new(9.995, 11.995);
    expect(
        "a mark 7 mm from its corner",
        &codes(&project(edges)),
        &want,
    );
}

/// MODEL-023, MODEL-020: a dormer whose front leans outward from where it
/// stands on the roof. A gable house 10 by 6 at 45 degrees from height 0
/// (south plane `z = y`). The dormer's front stands on it at `y = 1` over
/// `x` 4 to 6 and leans out at 115 degrees from height 1: `t = tan 25`
/// per metre. Its cheeks carry planes at 45 degrees from 1.5, so its
/// ridge is over `x = 5` at 2.5 and meets the roof at `y = 2.5`; in front
/// it ends on the leaning face at `y = 1 - 1.5 t`: `1.5 + 1.5 t` long.
/// At 1.5 the face is `0.5 t` out, and the roof reaches the cheeks' eave
/// lines at `y = 1.5`: eaves of `0.5 + 0.5 t`. Valleys from
/// `(4, 1.5, 1.5)` and `(6, 1.5, 1.5)` to `(5, 2.5, 2.5)`: `sqrt(3)`.
/// The verges on the leaning face run 1 across, 1 up and `t` out. The
/// roof ends under the front (`WV` 2; DACAD books none under a front that
/// leans, case C71) and runs along each cheek from `y = 1` to 1.5
/// (`WS` `0.5 sqrt(2)`). The dormer stands on 1 by 0.5 and a triangle 2
/// by 1 of the roof, plan 2, and each of its planes has a plan 1 wide
/// between `0.5 + 0.5 t` and `1.5 + 1.5 t`: plan `2 + 2 t`.
#[test]
fn a_dormer_front_that_leans_outward_carries_the_dormer_roof_out() {
    use tectora_core::geom::Point2;
    let mut p = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        45.0,
        0.0,
        0.0,
    );
    for i in [1, 3] {
        p.parts[0].edges[i].pitch_deg = 90.0;
    }
    p.dormers.push(tectora_core::Dormer {
        edges: vec![
            edge(4.0, 3.5, 45.0, 1.5, 0.0),
            edge(4.0, 1.0, 115.0, 1.0, 0.0),
            edge(6.0, 1.0, 45.0, 1.5, 0.0),
        ],
        end: Point2::new(6.0, 3.5),
        host_wall: None,
    });
    let t = 25f64.to_radians().tan();
    let r2 = 2f64.sqrt();
    let want = [
        ("T", 20.0 + 1.0 + t),
        ("F", 10.0 + 1.5 + 1.5 * t),
        ("K", 2.0 * 3f64.sqrt()),
        ("OS", 2.0 * (2.0 + t * t).sqrt()),
        ("WV", 2.0),
        ("WS", r2),
        ("OL", 6.0 * r2),
        ("OR", 6.0 * r2),
    ];
    expect("leaning dormer front", &codes(&p), &want);
    let area: f64 = generate_project(&p)
        .unwrap()
        .iter()
        .flat_map(|g| &g.faces)
        .map(|f| f.area)
        .sum();
    assert!((area - (60.0 + 2.0 * t) * r2).abs() <= TOL, "area {area}");
}

/// MODEL-023: a gable that leans outward from its eave line beside
/// another building is refused by name: the join takes a building's solid
/// from its wall outline, so the other roof would run on into the leaning
/// wall (a reviewer's input, 2026-12-15: 2.42 m2 of plan too much).
#[test]
fn a_gable_leaning_from_its_eave_line_beside_another_building_is_refused() {
    let mut p = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        45.0,
        0.0,
        0.0,
    );
    p.parts[0].edges[1].pitch_deg = 115.0;
    p.parts[0].edges[3].pitch_deg = 90.0;
    // Alone the house is calculated.
    generate_project(&p).unwrap();
    let mut other = uniform(
        &[(10.0, 0.0), (16.0, 0.0), (16.0, 6.0), (10.0, 6.0)],
        30.0,
        0.0,
        0.0,
    );
    for i in [1, 3] {
        other.parts[0].edges[i].pitch_deg = 90.0;
    }
    p.parts.push(other.parts[0].clone());
    match generate_project(&p).unwrap_err() {
        OwnError::NotCovered(what) => assert!(what.contains("several buildings"), "{what}"),
        e => panic!("{e:?}"),
    }
}

/// MODEL-002: a courtyard the overhangs close is roofed round. The house
/// of `tectora-roof`'s `a_courtyard_the_overhangs_close_is_roofed_round`
/// (12 by 12, yard 4 by 4, mouth 0.6, overhang 0.5, 45 degrees from 0):
/// eaves 52 and 12, ridge 32, four hips and four valleys of
/// `2.5 sqrt(3)`, plan 160.
#[test]
fn a_courtyard_the_overhangs_close_is_roofed_round_by_the_own_core() {
    let e = |x: f64, y: f64| edge(x, y, 45.0, 0.0, 0.5);
    let p = project(vec![
        e(0.0, 0.0),
        e(12.0, 0.0),
        e(12.0, 5.7),
        e(8.0, 5.7),
        e(8.0, 4.0),
        e(4.0, 4.0),
        e(4.0, 8.0),
        e(8.0, 8.0),
        e(8.0, 6.3),
        e(12.0, 6.3),
        e(12.0, 12.0),
        e(0.0, 12.0),
    ]);
    let r3 = 3f64.sqrt();
    let want = [("T", 64.0), ("F", 32.0), ("G", 10.0 * r3), ("K", 10.0 * r3)];
    expect("courtyard", &codes(&p), &want);
    let area: f64 = generate_project(&p).unwrap()[0]
        .faces
        .iter()
        .map(|f| f.area)
        .sum();
    assert!((area - 160.0 * 2f64.sqrt()).abs() <= TOL, "area {area}");
}

/// MODEL-022: a clad gable counts as roof what of it stands over its eave
/// line from its eave height up to the roof. A gable roof of 10 by 6 at 45
/// degrees with eaves at 3 has its ridge at 6: the east gable is a
/// triangle of base 6 and height 3, area 9. With its own eave height at 4
/// the triangle starts where the planes are 4 high, 1 m in from each
/// eave: base 4, height 2, area 4. Clad from 2 up, below the eaves, it
/// also has the wall between the two eave lines from 2 to 3, 6 by 1: 15.
/// An overhang of the gable moves the face out and changes nothing of its
/// size. The roof itself and its lines are the roof without the cladding.
#[test]
fn a_clad_gable_counts_its_upright_face() {
    let mut p = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        45.0,
        3.0,
        0.0,
    );
    p.parts[0].edges[1].pitch_deg = 90.0;
    p.parts[0].edges[3].pitch_deg = 90.0;
    let bare = generate_project(&p).unwrap().remove(0);
    assert!(bare.clad_faces.is_empty() && bare.clad_area == 0.0);
    for (overhang, eave, want, x) in [
        (0.0, 3.0, 9.0, 10.0),
        (0.0, 4.0, 4.0, 10.0),
        (0.0, 2.0, 15.0, 10.0),
        (0.5, 3.0, 9.0, 10.5),
    ] {
        let mut q = p.clone();
        q.parts[0].edges[1].clad = true;
        q.parts[0].edges[1].material = 4;
        q.parts[0].edges[1].overhang = overhang;
        q.parts[0].edges[1].eave_height = eave;
        let geo = generate_project(&q).unwrap().remove(0);
        assert!((geo.clad_area - want).abs() <= TOL, "{}", geo.clad_area);
        assert_eq!(geo.clad_faces.len(), 1);
        let face = &geo.clad_faces[0];
        assert!(face.pieces.iter().all(|piece| piece.len() >= 3));
        assert_eq!((face.edge, face.material), (1, 4));
        assert!((face.area - want).abs() <= TOL);
        assert!(
            face.pieces
                .iter()
                .flatten()
                .all(|c| (c[0] - x).abs() <= TOL)
        );
        assert_eq!(geo.clad_materials.len(), 1);
        assert_eq!(geo.clad_materials[0].0, 4);
        assert!((geo.clad_materials[0].1 - want).abs() <= TOL);
        let area: f64 = geo.faces.iter().map(|f| f.area).sum();
        let s = 2f64.sqrt();
        assert!((area - (10.0 + overhang) * 6.0 * s).abs() <= TOL, "{area}");
        // The gables themselves are drawn as before.
        assert_eq!(geo.gables.len(), bare.gables.len());
    }
    // A second house 20 m away changes nothing of the gable: each house
    // books its own, 9 and (clad from 4 up) 4.
    let mut two = p.clone();
    two.parts[0].edges[1].clad = true;
    let mut far = two.parts[0].clone();
    for e in &mut far.edges {
        e.start.x += 30.0;
    }
    far.edges[1].eave_height = 4.0;
    two.parts.push(far);
    let geos = generate_project(&two).unwrap();
    assert!(
        (geos[0].clad_area - 9.0).abs() <= TOL,
        "{}",
        geos[0].clad_area
    );
    assert!(
        (geos[1].clad_area - 4.0).abs() <= TOL,
        "{}",
        geos[1].clad_area
    );
    assert_eq!(geos[1].clad_faces[0].edge, 1);
    // What stays of a clad gable that another building stands against is
    // not in the model yet (MODEL-015): refused by name. Also a small
    // house against the middle of the gable, none of whose corners the
    // gable's own corners come near.
    for e in &mut two.parts[1].edges {
        e.start.x -= 21.0;
    }
    let mut small = uniform(
        &[(10.0, 4.0), (13.0, 4.0), (13.0, 5.5), (10.0, 5.5)],
        45.0,
        2.5,
        0.0,
    );
    small.parts[0].edges[1].pitch_deg = 90.0;
    small.parts[0].edges[3].pitch_deg = 90.0;
    let mut against = p.clone();
    against.parts[0].edges[1].clad = true;
    against.parts.push(small.parts.remove(0));
    for q in [&two, &against] {
        match generate_project(q).unwrap_err() {
            OwnError::NotCovered(what) => assert!(what.contains("clad gable"), "{what}"),
            e => panic!("{e:?}"),
        }
    }
}

/// MODEL-022: a gable drawn as two walls. The east gable of the house
/// above, cut at `y = 3`: under the south half the roof is `z = 3 + y`,
/// under the north half `z = 9 - y`. With the south wall clad from 4 up
/// (the roof is above 4 from `y = 1`: a triangle of 2 by 2, area 2) and
/// the north wall clad from 3 up (3 by 3, area 4.5) the gable counts 6.5,
/// each wall its own stretch from its own eave height; with only the
/// north wall clad, 4.5.
#[test]
fn each_wall_of_a_clad_gable_counts_its_own_stretch() {
    let mut p = project(vec![
        edge(0.0, 0.0, 45.0, 3.0, 0.0),
        edge(10.0, 0.0, 90.0, 4.0, 0.0),
        edge(10.0, 3.0, 90.0, 3.0, 0.0),
        edge(10.0, 6.0, 45.0, 3.0, 0.0),
        edge(0.0, 6.0, 90.0, 3.0, 0.0),
    ]);
    p.parts[0].edges[1].clad = true;
    p.parts[0].edges[2].clad = true;
    let geo = generate_project(&p).unwrap().remove(0);
    assert!((geo.clad_area - 6.5).abs() <= TOL, "{}", geo.clad_area);
    let of = |edge: usize| {
        geo.clad_faces
            .iter()
            .find(|c| c.edge == edge)
            .map_or(0.0, |c| c.area)
    };
    assert!((of(1) - 2.0).abs() <= TOL && (of(2) - 4.5).abs() <= TOL);
    p.parts[0].edges[1].clad = false;
    let geo = generate_project(&p).unwrap().remove(0);
    assert!((geo.clad_area - 4.5).abs() <= TOL, "{}", geo.clad_area);
    assert_eq!(geo.clad_faces.len(), 1);
    assert_eq!(geo.clad_faces[0].edge, 2);
}

/// MODEL-022 where a clad wall goes on as a cheek between two planes. A
/// house of 10 by 8 at 45 degrees from height 0 with a recess 2 wide and
/// 1 deep in its south side (`x` 4 to 6), whose back wall rises 2 in 1.
/// The south plane is `z = y`, the plane from the recess `z = 2 (y - 1)`,
/// below the south plane up to `y = 2`. Each side wall of the recess is a
/// clad gable 1 long: under the south plane it is a triangle of 1 by 1
/// (0.5), and beyond its end the south plane stands above the plane from
/// the recess, from 1 at `y = 1` to nothing at `y = 2` (0.5): 1 each.
#[test]
fn a_clad_gable_goes_on_as_the_cheek_between_two_planes() {
    let mut p = uniform(
        &[
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 1.0),
            (6.0, 1.0),
            (6.0, 0.0),
            (10.0, 0.0),
            (10.0, 8.0),
            (0.0, 8.0),
        ],
        45.0,
        0.0,
        0.0,
    );
    p.parts[0].edges[2].pitch_deg = 2f64.atan().to_degrees();
    for i in [1, 3] {
        p.parts[0].edges[i].pitch_deg = 90.0;
        p.parts[0].edges[i].clad = true;
    }
    let geo = generate_project(&p).unwrap().remove(0);
    assert!((geo.clad_area - 2.0).abs() <= TOL, "{}", geo.clad_area);
    for c in &geo.clad_faces {
        assert!((c.area - 1.0).abs() <= TOL, "wall {}: {}", c.edge, c.area);
    }
}

/// MODEL-022 on a roof with eaves at two heights (MODEL-017). A T-shaped
/// house at 45 degrees with eaves at 3; the arm to the north (`x` 4 to 8)
/// has its eaves at 4 with an overhang of 0.5 and a clad gable at
/// `y = 10` from 4 up. The arm's planes start on the eave lines `x = 3.5`
/// and `x = 8.5` at 4 and meet over `x = 6` at 6.5: the gable is a
/// triangle of 5 by 2.5 over its eave line, area 6.25.
#[test]
fn a_clad_gable_reaches_to_the_eave_lines_of_higher_eaves_beside_it() {
    let mut p = uniform(
        &[
            (0.0, 0.0),
            (12.0, 0.0),
            (12.0, 6.0),
            (8.0, 6.0),
            (8.0, 10.0),
            (4.0, 10.0),
            (4.0, 6.0),
            (0.0, 6.0),
        ],
        45.0,
        3.0,
        0.0,
    );
    for i in [3, 4, 5] {
        p.parts[0].edges[i].eave_height = 4.0;
    }
    p.parts[0].edges[3].overhang = 0.5;
    p.parts[0].edges[5].overhang = 0.5;
    p.parts[0].edges[4].pitch_deg = 90.0;
    p.parts[0].edges[4].clad = true;
    let geo = generate_project(&p).unwrap().remove(0);
    assert!((geo.clad_area - 6.25).abs() <= TOL, "{}", geo.clad_area);
}

/// MODEL-019: a tower with a problem of its own is no input for the roof.
/// The hip roof of 10 by 6 at 45 degrees keeps its `60 sqrt(2)` with a
/// tower of no width standing in it.
#[test]
fn a_tower_with_a_problem_cuts_nothing_out_of_the_roof() {
    use tectora_core::geom::Point2;
    use tectora_core::tower::Tower;
    let mut p = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        45.0,
        0.0,
        0.0,
    );
    p.towers
        .push(Tower::pyramid(Point2::new(4.5, 1.5), -1.0, 8.0, 2.0));
    assert!(!p.towers[0].problems().is_empty());
    let geo = generate_project(&p).expect("the roof without the tower");
    let area: f64 = geo.iter().flat_map(|g| &g.faces).map(|f| f.area).sum();
    assert!((area - 60.0 * 2f64.sqrt()).abs() <= TOL, "{area}");
    assert!(geo[0].openings.is_empty());
}

/// MODEL-020 with an overhang on the host wall. A house of 12 by 10,
/// eaves on the long sides 3 high at 45 degrees with an overhang of 0.5,
/// gables on the short sides: the south plane starts on the eave line
/// `y = -0.5` and is `z = y + 3.5`, the ridge 8.5 high over `y = 5`. A
/// gable dormer with its front at `y = 1` over `x` 5 to 7 and cheeks 6
/// high at 45 degrees is the dormer of
/// `tectora-roof/tests/dormers.rs::a_gable_dormer_meets_the_roof_in_two_valleys`
/// lifted by 3.5: ridge over `x = 6` at 7, 2.5 long, two valleys of
/// `sqrt(3)`, eaves of 1.5 along the cheeks, `WV` 2 under the front and
/// `WS` `1.5 sqrt(2)` along each cheek. The house has eaves 24, a ridge of
/// 12 and an area of `12 * 11 * sqrt(2)`, which the dormer does not change
/// (it has the pitch of the plane it stands on). The same whether the
/// dormer names its host wall or stands on the plane under it.
#[test]
fn a_dormer_stands_on_the_plane_of_a_host_wall_with_an_overhang() {
    use tectora_core::geom::Point2;
    let mut p = uniform(
        &[(0.0, 0.0), (12.0, 0.0), (12.0, 10.0), (0.0, 10.0)],
        45.0,
        3.0,
        0.5,
    );
    for i in [1, 3] {
        p.parts[0].edges[i].pitch_deg = 90.0;
        p.parts[0].edges[i].overhang = 0.0;
    }
    let s = 2f64.sqrt();
    for host_wall in [None, Some([Point2::new(0.0, 0.0), Point2::new(12.0, 0.0)])] {
        let mut q = p.clone();
        q.dormers.push(tectora_core::Dormer {
            edges: vec![
                edge(5.0, 4.0, 45.0, 6.0, 0.0),
                edge(5.0, 1.0, 90.0, 6.0, 0.0),
                edge(7.0, 1.0, 45.0, 6.0, 0.0),
            ],
            end: Point2::new(7.0, 4.0),
            host_wall,
        });
        let got = codes(&q);
        for (code, want) in [
            ("T", 24.0 + 3.0),
            ("F", 12.0 + 2.5),
            ("K", 2.0 * 3f64.sqrt()),
            ("WV", 2.0),
            ("WS", 3.0 * s),
        ] {
            assert!(
                (got[code] - want).abs() <= TOL,
                "{host_wall:?}: {code} = {}, want {want}",
                got[code]
            );
        }
        let area: f64 = generate_project(&q)
            .unwrap()
            .iter()
            .flat_map(|g| &g.faces)
            .map(|f| f.area)
            .sum();
        assert!((area - 132.0 * s).abs() <= TOL, "{host_wall:?}: {area}");

        // With cheeks 8 high the dormer's ridge is 9 high, above the
        // house's ridge (8.5). The host plane counts past the ridge: the
        // dormer's ridge runs from its front at `y = 1` to where it meets
        // `z = y + 3.5`, at `y = 5.5`, 4.5 long, and each of its planes
        // meets the host plane from `(5, 4.5, 8)` to `(6, 5.5, 9)`. Up to
        // the house's ridge, `(5.5, 5, 8.5)`, that is a valley of
        // `sqrt(3) / 2`; beyond it the line lies above the north plane
        // `z = 13.5 - y` (by 1 at the apex) and is a verge, oblique in
        // plan, of `sqrt(3) / 2` with an upright face under it (GAP-MATH-001;
        // before, the whole line was a valley). Under the dormer the
        // house's ridge is gone where the dormer is above it, over `x` 5.5
        // to 6.5: 11 m stay.
        for e in &mut q.dormers[0].edges {
            e.eave_height = 8.0;
        }
        let got = codes(&q);
        for (code, want) in [("F", 11.0 + 4.5), ("K", 3f64.sqrt()), ("OS", 3f64.sqrt())] {
            assert!(
                (got[code] - want).abs() <= TOL,
                "high, {host_wall:?}: {code} = {}, want {want}",
                got[code]
            );
        }
    }
}

/// MODEL-020 on a host wall with a pitch break. A house of 12 by 10 with
/// gables on the short sides; its south wall rises at 45 degrees from 0
/// to 1 (`z = y` to `y = 1`) and from there 1 in 2 (`z = 0.5 + y / 2`),
/// its north wall at 45 degrees (`z = 10 - y`): a break 12 long over
/// `y = 1` and the ridge 12 long over `y = 19 / 3`.
///
/// A gable dormer stands on the upper stretch: front at `y = 3` over `x`
/// 5 to 7, cheeks 2.5 high at 45 degrees, ridge over `x = 6` at 3.5. The
/// cheek eaves (`z = 2.5`) meet `z = 0.5 + y / 2` at `y = 4`, the ridge
/// at `y = 6`: the ridge is 3 long, each cheek eave 1, each valley runs
/// from `(5, 4, 2.5)` to `(6, 6, 3.5)`, `sqrt(6)` long. The host plane has
/// `WV` 2 under the front and `WS` along each cheek from `y` 3 to 4,
/// `sqrt(5) / 2`. Each dormer plane has a plan of 2 (`x` 5 to 6, `y` 3 to
/// `4 + 2 (x - 5)`), `2 sqrt(2)` of roof; the host loses that plan of 4
/// at 1 in 2, `2 sqrt(5)`. The house alone has `12 sqrt(2)` below the
/// break, `12 * 16 / 3 * sqrt(5) / 2 = 32 sqrt(5)` above it and
/// `12 * 11 / 3 * sqrt(2) = 44 sqrt(2)` in the north plane.
///
/// A dormer whose walls stand over the break is refused by name.
#[test]
fn a_dormer_stands_on_one_stretch_of_a_host_wall_with_a_pitch_break() {
    use tectora_core::geom::Point2;
    let mut p = uniform(
        &[(0.0, 0.0), (12.0, 0.0), (12.0, 10.0), (0.0, 10.0)],
        45.0,
        0.0,
        0.0,
    );
    for i in [1, 3] {
        p.parts[0].edges[i].pitch_deg = 90.0;
    }
    p.parts[0].edges[0].breaks.push(PitchBreak {
        height: 1.0,
        pitch_deg: 0.5f64.atan().to_degrees(),
    });
    let (r2, r5, r6) = (2f64.sqrt(), 5f64.sqrt(), 6f64.sqrt());
    expect(
        "the house alone",
        &codes(&p),
        &[
            ("T", 24.0),
            ("F", 12.0),
            ("c", 12.0),
            // Each gable has the south verge on one hand (`sqrt(2)` to
            // the break, then `16 / 3 * sqrt(5) / 2`) and the north one
            // (`11 / 3 * sqrt(2)`) on the other.
            ("OL", r2 + 8.0 / 3.0 * r5 + 11.0 / 3.0 * r2),
            ("OR", r2 + 8.0 / 3.0 * r5 + 11.0 / 3.0 * r2),
        ],
    );
    let dormer = |front: f64| tectora_core::Dormer {
        edges: vec![
            edge(5.0, front + 2.0, 45.0, 2.5, 0.0),
            edge(5.0, front, 90.0, 2.5, 0.0),
            edge(7.0, front, 45.0, 2.5, 0.0),
        ],
        end: Point2::new(7.0, front + 2.0),
        host_wall: Some([Point2::new(0.0, 0.0), Point2::new(12.0, 0.0)]),
    };
    let mut q = p.clone();
    q.dormers.push(dormer(3.0));
    let got = codes(&q);
    for (code, want) in [
        ("T", 24.0 + 2.0),
        ("F", 12.0 + 3.0),
        ("c", 12.0),
        ("K", 2.0 * r6),
        ("WV", 2.0),
        ("WS", r5),
    ] {
        assert!(
            (got[code] - want).abs() <= TOL,
            "{code} = {}, want {want}",
            got[code]
        );
    }
    let area: f64 = generate_project(&q)
        .unwrap()
        .iter()
        .flat_map(|g| &g.faces)
        .map(|f| f.area)
        .sum();
    let want = 56.0 * r2 + 32.0 * r5 + 4.0 * r2 - 2.0 * r5;
    assert!((area - want).abs() <= TOL, "area {area}, want {want}");

    q.dormers[0] = dormer(0.5);
    match generate_project(&q).unwrap_err() {
        OwnError::NotCovered(what) => assert!(what.contains("pitch break"), "{what}"),
        e => panic!("{e:?}"),
    }
}

// ------------------------------------------------- against the port

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[(self.next() % of.len() as u64) as usize]
    }

    /// A length on the half-metre grid in `lo..=hi` metres.
    fn len(&mut self, lo: u64, hi: u64) -> f64 {
        (2 * lo + self.next() % (2 * (hi - lo) + 1)) as f64 / 2.0
    }
}

/// The figures in which the own core and the port differ on `p` by more
/// than 2 cm (the port merges points that close, DEV-005).
fn against_the_port(p: &tectora_core::Project) -> Result<Vec<String>, String> {
    let own = generate_project(p).map_err(|e| e.to_string())?;
    let port = calc(p);
    let mut ours: BTreeMap<String, f64> = BTreeMap::new();
    for l in own.iter().flat_map(|g| &g.lines) {
        *ours.entry(l.dacad_code().to_string()).or_default() += l.length();
    }
    let mut out = Vec::new();
    let all: std::collections::BTreeSet<&String> = ours.keys().chain(port.lines.keys()).collect();
    for code in all {
        let (a, b) = (ours.get(code).copied().unwrap_or(0.0), port.line(code));
        if (a - b).abs() > 0.02 {
            out.push(format!("{code} {a:.3}/{b:.3}"));
        }
    }
    let area: f64 = own.iter().flat_map(|g| &g.faces).map(|f| f.area).sum();
    if (area - port.area).abs() > 0.02 {
        out.push(format!("area {area:.3}/{:.3}", port.area));
    }
    Ok(out)
}

/// Roofs on which the two differ, by their number in the run below. Both
/// are the port's: it merges heights within 1 cm and points within 2 cm
/// (DEV-005).
const PORT_DIFFERS: [(usize, &str); 2] = [
    (
        431,
        "a break 3 mm under the ridge: the port merges the two levels, loses the ridge and one break and books 93.55 m² for 67.31",
    ),
    (
        564,
        "a ridge 2 cm long: the port merges its ends into one point",
    ),
];

/// MODEL-016: on plain roofs (rectangles with eaves, gables and two
/// pitches, L and T houses with hips, gambrels) the own core and the port
/// give the same line totals and area to 2 cm, except on the roofs listed
/// above. Two independent programs, so agreement is evidence for both.
#[test]
fn own_core_agrees_with_the_port_on_random_plain_roofs() {
    let mut errors = Vec::new();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut stats: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for i in 0..600 {
        let pitch = rng.pick(&[20.0, 25.0, 30.0, 35.0, 40.0, 45.0]);
        let ov = rng.pick(&[0.0, 0.3, 0.5]);
        let e = 3.0;
        let (class, p) = match i % 4 {
            0 => {
                let (w, d) = (rng.len(6, 14), rng.len(4, 9));
                let mut defs = [(pitch, e, ov); 4];
                for k in [1, 3] {
                    if rng.next().is_multiple_of(2) {
                        defs[k] = (G, e, ov);
                    }
                }
                defs[2].0 = rng.pick(&[pitch, pitch, 25.0, 50.0]);
                ("rectangle", rect(w, d, defs))
            }
            1 => {
                let (w, d, a, b) = (rng.len(8, 14), rng.len(8, 14), rng.len(3, 6), rng.len(3, 6));
                (
                    "L",
                    uniform(
                        &[(0.0, 0.0), (w, 0.0), (w, a), (b, a), (b, d), (0.0, d)],
                        pitch,
                        e,
                        ov,
                    ),
                )
            }
            2 => {
                let (w, a, s, t, d) = (
                    rng.len(10, 14),
                    rng.len(3, 5),
                    rng.len(1, 3),
                    rng.len(3, 5),
                    rng.len(3, 6),
                );
                (
                    "T",
                    uniform(
                        &[
                            (0.0, 0.0),
                            (w, 0.0),
                            (w, a),
                            (s + t, a),
                            (s + t, a + d),
                            (s, a + d),
                            (s, a),
                            (0.0, a),
                        ],
                        pitch,
                        e,
                        ov,
                    ),
                )
            }
            _ => {
                let (w, d) = (rng.len(6, 14), rng.len(4, 9));
                let mut p = rect(
                    w,
                    d,
                    [(pitch, e, ov), (G, e, ov), (pitch, e, ov), (G, e, ov)],
                );
                for k in [0, 2] {
                    p.parts[0].edges[k].breaks = vec![PitchBreak {
                        height: e + 1.0,
                        pitch_deg: pitch - 10.0,
                    }];
                }
                ("gambrel", p)
            }
        };
        let s = stats.entry(class).or_default();
        let listed = PORT_DIFFERS.iter().any(|d| d.0 == i);
        match against_the_port(&p) {
            Ok(d) if d.is_empty() => {
                s.0 += 1;
                if listed {
                    errors.push(format!("{class} {i}: listed and no longer differs"));
                }
            }
            Ok(d) => {
                s.1 += 1;
                if !listed {
                    errors.push(format!("{class} {i} p={pitch} ov={ov}: {}", d.join("; ")));
                }
            }
            Err(e) => errors.push(format!("{class} {i}: {e}")),
        }
    }
    println!("own core against the port (the same, differ as listed): {stats:?}");
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

/// MODEL-023 through the adapter. A house of 10 by 10, every wall at 45°
/// from an eave at 3, upright from 4, leaning outward at 135° from 5 and
/// at 45° again from 5.5: the lower planes come 1 m in, the leaning faces
/// bring the surface 0.5 m back out, and a pyramid stands on the square
/// of 9 by 9 that is left, its top at `5.5 + 4.5`.
///
/// Eaves: 40 round the house and 36 round the foot of the pyramid. Break
/// lines: 32 where the lower planes end on the upright faces, 1 m in.
/// Hips: four of `√3` on the lower planes (plan `√2`, rise 1) and four of
/// `4.5·√3` on the pyramid. Area: the ring of 100 - 64 and the square of
/// 81, over the cosine of 45°. The upright and the leaning faces are no
/// roof.
#[test]
fn a_wall_leaning_outward_above_a_plane() {
    let house = || {
        let mut p = uniform(
            &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)],
            45.0,
            3.0,
            0.0,
        );
        for e in &mut p.parts[0].edges {
            e.breaks = vec![
                PitchBreak {
                    height: 4.0,
                    pitch_deg: 90.0,
                },
                PitchBreak {
                    height: 5.0,
                    pitch_deg: 135.0,
                },
                PitchBreak {
                    height: 5.5,
                    pitch_deg: 45.0,
                },
            ];
        }
        p
    };
    let p = house();
    let (r2, r3) = (2f64.sqrt(), 3f64.sqrt());
    expect(
        "leaning",
        &codes(&p),
        &[("T", 76.0), ("c", 32.0), ("G", 22.0 * r3)],
    );
    let area: f64 = generate_project(&p)
        .unwrap()
        .iter()
        .flat_map(|g| &g.faces)
        .map(|f| f.area)
        .sum();
    assert!((area - 117.0 * r2).abs() <= TOL, "area {area}");

    // A wall never comes out past its eave line: not from its eave, and
    // not further than it has come in.
    let refused = |p: &tectora_core::Project, want: &str| match generate_project(p).unwrap_err() {
        OwnError::NotCovered(what) => assert!(what.contains(want), "{what}"),
        e => panic!("{e:?}"),
    };
    let mut from_eave = house();
    from_eave.parts[0].edges[0].pitch_deg = 100.0;
    refused(&from_eave, "past its eave line");
    let mut too_far = house();
    too_far.parts[0].edges[0].breaks[2].height = 6.5;
    refused(&too_far, "past its eave line");

    // Under the leaning faces (the ring from 0.5 to 1 m in) the lower
    // and the upper planes lie over each other: a chimney that stands
    // in that ring is not placed.
    let mut with = house();
    with.chimneys.push(tectora_core::model::Chimney {
        corners: [(4.0, 0.2), (4.5, 0.2), (4.5, 0.7), (4.0, 0.7)]
            .iter()
            .map(|&(x, y)| tectora_core::geom::Point2::new(x, y))
            .collect(),
        height: 8.0,
    });
    refused(&with, "under a wall that leans outward");

    // Clear of that ring objects stand as on any roof. The pyramid's
    // south plane is `z = 5 + y`. A chimney of 1 by 1 on it takes
    // `sqrt(2)` of roof and has `WV` 1, `WH` 1 and `WS` `2 sqrt(2)`
    // (`objects_of_the_own_core`).
    let mut clear = house();
    clear.chimneys.push(tectora_core::model::Chimney {
        corners: [(4.5, 2.0), (5.5, 2.0), (5.5, 3.0), (4.5, 3.0)]
            .iter()
            .map(|&(x, y)| tectora_core::geom::Point2::new(x, y))
            .collect(),
        height: 12.0,
    });
    expect(
        "leaning, chimney",
        &codes(&clear),
        &[
            ("T", 76.0),
            ("c", 32.0),
            ("G", 22.0 * r3),
            ("WV", 1.0),
            ("WH", 1.0),
            ("WS", 2.0 * r2),
        ],
    );
    let area: f64 = generate_project(&clear)
        .unwrap()
        .iter()
        .flat_map(|g| &g.faces)
        .map(|f| f.area)
        .sum();
    assert!((area - 116.0 * r2).abs() <= TOL, "area {area}");
    // A gable dormer with its front at `y = 1.5` over `x` 4 to 6, where
    // the plane is 6.5 high, and cheeks 8 high at 45 degrees is the
    // dormer of `a_dormer_stands_on_the_plane_of_a_host_wall_with_an_overhang`
    // on this plane: ridge 9 high over `x = 5` from the front to
    // `y = 4`, 2.5 long, two valleys of `sqrt(3)` from `(4, 3, 8)` and
    // `(6, 3, 8)` to `(5, 4, 9)`, eaves of 1.5 along the cheeks, `WV` 2
    // under the front, `WS` `1.5 sqrt(2)` along each cheek and the two
    // verges of its front, `sqrt(2)` each; the area
    // stays, the dormer has the pitch of the plane. All of it lies on
    // the south plane, which at `y` is `2 (5 - y)` wide round `x = 5`.
    let mut dormer = house();
    dormer.dormers.push(tectora_core::Dormer {
        edges: vec![
            edge(4.0, 4.5, 45.0, 8.0, 0.0),
            edge(4.0, 1.5, 90.0, 8.0, 0.0),
            edge(6.0, 1.5, 45.0, 8.0, 0.0),
        ],
        end: tectora_core::geom::Point2::new(6.0, 4.5),
        host_wall: None,
    });
    expect(
        "leaning, dormer",
        &codes(&dormer),
        &[
            ("T", 76.0 + 3.0),
            ("c", 32.0),
            ("G", 22.0 * r3),
            ("F", 2.5),
            ("K", 2.0 * r3),
            ("WV", 2.0),
            ("WS", 3.0 * r2),
            ("OL", r2),
            ("OR", r2),
        ],
    );
    let area: f64 = generate_project(&dormer)
        .unwrap()
        .iter()
        .flat_map(|g| &g.faces)
        .map(|f| f.area)
        .sum();
    assert!((area - 117.0 * r2).abs() <= TOL, "area {area}");
    // A roof window is not placed on such a roof yet.
    let mut window = house();
    window.windows.push(tectora_core::model::RoofWindow {
        x: 5.0,
        y: 2.5,
        width: 0.8,
        height: 1.2,
    });
    refused(&window, "leaning outward on a roof with roof windows");

    // Nor is a dormer whose own wall leans outward above its plane.
    let mut hip = uniform(
        &[(0.0, 0.0), (12.0, 0.0), (12.0, 10.0), (0.0, 10.0)],
        45.0,
        3.0,
        0.0,
    );
    let mut cheek = edge(5.0, 4.0, 45.0, 4.5, 0.0);
    cheek.breaks = vec![
        PitchBreak {
            height: 4.8,
            pitch_deg: 135.0,
        },
        PitchBreak {
            height: 4.9,
            pitch_deg: 45.0,
        },
    ];
    hip.dormers.push(tectora_core::Dormer {
        edges: vec![
            cheek,
            edge(5.0, 1.0, 45.0, 4.5, 0.0),
            edge(7.0, 1.0, 45.0, 4.5, 0.0),
        ],
        end: tectora_core::geom::Point2::new(7.0, 4.0),
        host_wall: None,
    });
    refused(
        &hip,
        "leaning outward on a roof with roof windows, or on a dormer",
    );
}

/// One notice of a wall left out: `(edges, value, dormer, is_notice)`.
type LeftOut = (Vec<usize>, f64, Option<usize>, bool);

/// The walls the own core names as taken without their overhang
/// (MODEL-024): per building, the warnings of kind `overhang_left_out`
/// as `(edges, value, dormer, is_notice)`. The kind is found by its
/// serialized name, which is what `calc` answers.
fn left_out(p: &tectora_core::Project) -> Vec<Vec<LeftOut>> {
    generate_project(p)
        .expect("the own core calculates the roof")
        .iter()
        .map(|g| {
            g.warnings
                .iter()
                .filter(|w| serde_json::to_value(w.kind).unwrap() == "overhang_left_out")
                .map(|w| (w.edges.clone(), w.value, w.dormer, w.kind.is_notice()))
                .collect()
        })
        .collect()
}

/// MODEL-024 on the walls of the kernel's MODEL-017 oracles
/// (`crates/tectora-roof/tests/overhangs.rs`), derived by hand:
///
/// - The L `(0,0) (10,0) (10,4) (4,4) (4,10) (0,10)`, every wall a 30°
///   eave at 3 with overhang 0.5 but wall 2 (on `y = 4` from `(10,4)` to
///   `(4,4)`), whose eave is at 6.5
///   (`an_overhang_whose_eave_is_above_the_roof_is_left_out`). Wall 2
///   carries no plane, so the south plane runs on up to its wall line
///   `y = 4`, 4.5 from its eave line `y = -0.5`: it is
///   `3 + 4.5·tan 30° = 5.60` high there, below the eave at 6.5. The roof
///   closes below the eave of wall 2 and its overhang of 0.5 is left out:
///   the building names wall 2, value 0.5, and no other wall (every other
///   wall starts its plane at its eave at 3 and carries it).
/// - The same walls listed the other way round from `(0,0)`: edge `j`
///   runs from point `q_j` to `q_{j+1}` of `(0,0) (0,10) (4,10) (4,4)
///   (10,4) (10,0)`, so the stretch `(4,4)`-`(10,4)` is edge 3.
/// - The same walls listed from `(4,10)`: edge `i` runs from point
///   `(i + 3) mod 6` of the first list, so wall 2 is edge 5.
/// - Wall 2 given overhang 0: nothing is left out and nothing is named
///   (the kernel's oracle asserts `without_overhang` empty there).
/// - The house `[0,10] x [0,8]` with a bay `[3,5] x [-1,0]`, no overhangs,
///   45° eaves at 3, the bay's front rising 1 in 2, and the bay's east
///   wall (edge 3, on `x = 5`) with its eave at 4.5 and overhang 0.5
///   (`a_short_wall_whose_eave_the_roof_closes_below_has_no_overhang`).
///   Along edge 3 the front plane is `3 + (y + 1)/2`, at most 3.5 over
///   the wall, and it meets the south plane `3 + y` at `y = 1`, height 4:
///   all below the eave at 4.5. Edge 3 is named, value 0.5; the walls
///   given no overhang are not.
/// - The L beside a second building (listed first, far away, every wall
///   with overhang 0.5 and one eave height): the L, now part 1, names
///   edge 2; the plain house names nothing. And the L with a chimney on
///   its south plane, which the joined path calculates: edge 2 again.
///
/// Each named wall is a notice: the roof is sound, the figures are kept.
#[test]
fn a_wall_taken_without_its_overhang_is_named() {
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 4.0),
        (4.0, 4.0),
        (4.0, 10.0),
        (0.0, 10.0),
    ];
    // Wall `i` of the list above runs from `pts[i]` to `pts[i + 1]`.
    let l_from = |order: &[usize], high_overhang: f64| {
        let mut p = project(
            order
                .iter()
                .map(|&i| {
                    let (x, y) = pts[i];
                    edge(x, y, 30.0, 3.0, 0.5)
                })
                .collect(),
        );
        // The wall on `y = 4` between `(4,4)` and `(10,4)`, whichever way
        // round and from wherever the list starts.
        let n = order.len();
        let on = |q: (f64, f64)| q == (10.0, 4.0) || q == (4.0, 4.0);
        for j in 0..n {
            if on(pts[order[j]]) && on(pts[order[(j + 1) % n]]) {
                p.parts[0].edges[j].eave_height = 6.5;
                p.parts[0].edges[j].overhang = high_overhang;
            }
        }
        p
    };
    let one = |edges: Vec<usize>| vec![vec![(edges, 0.5, None, true)]];

    assert_eq!(left_out(&l_from(&[0, 1, 2, 3, 4, 5], 0.5)), one(vec![2]));
    assert_eq!(left_out(&l_from(&[0, 5, 4, 3, 2, 1], 0.5)), one(vec![3]));
    assert_eq!(left_out(&l_from(&[3, 4, 5, 0, 1, 2], 0.5)), one(vec![5]));
    assert_eq!(left_out(&l_from(&[0, 1, 2, 3, 4, 5], 0.0)), vec![vec![]]);
    assert_eq!(left_out(&l_from(&[0, 5, 4, 3, 2, 1], 0.0)), vec![vec![]]);

    // The bay whose east wall the roof closes below.
    let bay_pts = [
        (0.0, 0.0),
        (3.0, 0.0),
        (3.0, -1.0),
        (5.0, -1.0),
        (5.0, 0.0),
        (10.0, 0.0),
        (10.0, 8.0),
        (0.0, 8.0),
    ];
    let mut bay = uniform(&bay_pts, 45.0, 3.0, 0.0);
    bay.parts[0].edges[2].pitch_deg = 0.5f64.atan().to_degrees();
    bay.parts[0].edges[3].eave_height = 4.5;
    bay.parts[0].edges[3].overhang = 0.5;
    assert_eq!(left_out(&bay), one(vec![3]));

    // The L as the second of two buildings standing apart.
    let l = l_from(&[0, 1, 2, 3, 4, 5], 0.5);
    let mut two = uniform(
        &[(100.0, 0.0), (110.0, 0.0), (110.0, 6.0), (100.0, 6.0)],
        30.0,
        3.0,
        0.5,
    );
    two.parts.push(l.parts[0].clone());
    assert_eq!(
        left_out(&two),
        vec![vec![], vec![(vec![2], 0.5, None, true)]]
    );

    // The L with a chimney on its south plane.
    let mut chimney = l.clone();
    chimney.chimneys.push(tectora_core::model::Chimney {
        corners: [(7.0, 1.0), (7.5, 1.0), (7.5, 1.5), (7.0, 1.5)]
            .iter()
            .map(|&(x, y)| tectora_core::geom::Point2::new(x, y))
            .collect(),
        height: 8.0,
    });
    assert_eq!(left_out(&chimney), one(vec![2]));
}

/// The sloped area of a planar 3D polygon (Newell).
fn area3(poly: &[[f64; 3]]) -> f64 {
    let n = poly.len();
    let mut s = [0.0; 3];
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        s[0] += a[1] * b[2] - a[2] * b[1];
        s[1] += a[2] * b[0] - a[0] * b[2];
        s[2] += a[0] * b[1] - a[1] * b[0];
    }
    0.5 * (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt()
}

/// The plan area of a 3D polygon.
fn plan_area(poly: &[[f64; 3]]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        .abs()
        / 2.0
}

/// How many faces each wall of each building has (`usize::MAX`: a
/// dormer's).
fn faces_per_wall(geos: &[tectora_core::roof::RoofGeometry]) -> Vec<BTreeMap<usize, usize>> {
    geos.iter()
        .map(|g| {
            let mut m = BTreeMap::new();
            for f in &g.faces {
                *m.entry(f.edge).or_default() += 1;
            }
            m
        })
        .collect()
}

/// The contract every consumer of a face reads (`RoofFace`, GEO-004, the
/// area check of `check::check_cut`): a face is its plane's piece of the
/// roof as one polygon, the objects on it do not cut its outline, and its
/// `area` and `deducted` together are its polygon's area.
fn faces_keep_their_outline(name: &str, geos: &[tectora_core::roof::RoofGeometry]) {
    for (k, g) in geos.iter().enumerate() {
        for (i, f) in g.faces.iter().enumerate() {
            let whole = area3(&f.polygon);
            assert!(
                (f.area + f.deducted - whole).abs() <= 1e-6 * whole.max(1.0),
                "{name}: building {k} face {i}: area {} + deducted {} against its polygon's {whole}",
                f.area,
                f.deducted
            );
        }
    }
}

/// Gap 1 of the switch (plan `own-core-switch`): one face per roof plane.
/// The hip roof of 10 by 6 at 45 degrees from 0 has four planes: the
/// south and north ones trapezoids of plan `(10 + 4) / 2 · 3 = 21`, the
/// east and west ones triangles of plan `6 · 3 / 2 = 9`, each at `√2`.
/// A chimney of 1 by 1 about `(4.5, 1.5)` in the south plane and a roof
/// window on the north one cut nothing out of a face's outline (as with
/// the port, whose faces keep theirs): still four faces, each with the
/// polygon of the roof without them; the south face's area is
/// `21√2 - √2` with `√2` deducted, the north one's `21√2 - 0.96` with
/// `0.96` deducted.
#[test]
fn a_plane_with_objects_on_it_is_one_face_with_its_whole_outline() {
    use tectora_core::geom::Point2;
    use tectora_core::model::{Chimney, RoofWindow};
    let s = 2f64.sqrt();
    let mut p = uniform(
        &[(0.0, 0.0), (10.0, 0.0), (10.0, 6.0), (0.0, 6.0)],
        45.0,
        0.0,
        0.0,
    );
    let plain = generate_project(&p).unwrap().remove(0);
    p.chimneys.push(Chimney {
        corners: [(4.0, 1.0), (5.0, 1.0), (5.0, 2.0), (4.0, 2.0)]
            .iter()
            .map(|&(x, y)| Point2::new(x, y))
            .collect(),
        height: 8.0,
    });
    p.windows.push(RoofWindow {
        x: 6.0,
        y: 5.0,
        width: 0.8,
        height: 1.2,
    });
    let geos = generate_project(&p).unwrap();
    faces_keep_their_outline("hip with a chimney", &geos);
    let g = &geos[0];
    assert_eq!(g.faces.len(), 4, "{:?}", faces_per_wall(&geos));
    for (wall, plan, deducted) in [(0, 21.0, s), (1, 9.0, 0.0), (2, 21.0, 0.96), (3, 9.0, 0.0)] {
        let f = g.faces.iter().find(|f| f.edge == wall).expect("a face");
        assert!(
            (plan_area(&f.polygon) - plan).abs() <= TOL,
            "wall {wall}: plan"
        );
        assert!(
            (f.deducted - deducted).abs() <= TOL,
            "wall {wall}: deducted {}",
            f.deducted
        );
        assert!(
            (f.area - (plan * s - deducted)).abs() <= TOL,
            "wall {wall}: area {}",
            f.area
        );
        let alone = plain.faces.iter().find(|f| f.edge == wall).unwrap();
        assert!((area3(&f.polygon) - area3(&alone.polygon)).abs() <= TOL);
    }
    assert_eq!(g.faces[g.window_cuts[0].face].edge, 2);
}

/// Gap 1 on a joined roof. House A `[0,12] x [0,6]` and wing B
/// `[4,8] x [4,12]`, every wall a 45° eave at 0 without overhang: two hip
/// roofs, A's ridge 3 high over `y = 3`, B's 2 high over `x = 6`. Where B
/// stands in A's north plane `z = 6 - y`, B's west plane `z = x - 4` is
/// above it beyond `x + y = 10`, its east plane `z = 8 - x` beyond
/// `y = x - 2` and its south plane `z = y - 4` beyond `y = 5`: valleys
/// from `(4,6)` to `(5,5)` and from `(8,6)` to `(7,5)` and a level line
/// from `(5,5)` to `(7,5)`. A's north plane loses the trapezoid
/// `(4,6) (5,5) (7,5) (8,6)` of plan 3 and is one face of plan
/// `(12 + 6) / 2 · 3 - 3 = 24`; its south plane has 27, the ends 9 each.
/// B's west plane alone is `x` 4 to 6, `y` from `x` to `16 - x`; above
/// A it keeps `y` from `max(x, 10 - x)`: plan `6 + 5 = 11`, the east one
/// the same; its south plane keeps the triangle `(5,5) (7,5) (6,6)`,
/// plan 1, and its north end the triangle of plan 4. Together 96, A's 72
/// and B's 24 beyond it. Eight faces, one per plane, each at `√2`; the
/// port gives the same planes one face each.
#[test]
fn a_plane_of_a_joined_roof_is_one_face() {
    let s = 2f64.sqrt();
    let mut p = uniform(
        &[(0.0, 0.0), (12.0, 0.0), (12.0, 6.0), (0.0, 6.0)],
        45.0,
        0.0,
        0.0,
    );
    let wing = uniform(
        &[(4.0, 4.0), (8.0, 4.0), (8.0, 12.0), (4.0, 12.0)],
        45.0,
        0.0,
        0.0,
    );
    p.parts.push(wing.parts[0].clone());
    let geos = generate_project(&p).unwrap();
    faces_keep_their_outline("T", &geos);
    let one = |walls: &[usize]| walls.iter().map(|&w| (w, 1)).collect::<BTreeMap<_, _>>();
    assert_eq!(
        faces_per_wall(&geos),
        vec![one(&[0, 1, 2, 3]), one(&[0, 1, 2, 3])],
        "faces per wall"
    );
    let plan = |k: usize, wall: usize| {
        let f = geos[k].faces.iter().find(|f| f.edge == wall).unwrap();
        assert!((f.area - plan_area(&f.polygon) * s).abs() <= TOL);
        plan_area(&f.polygon)
    };
    for (k, wall, want) in [
        (0, 0, 27.0),
        (0, 1, 9.0),
        (0, 2, 24.0),
        (0, 3, 9.0),
        (1, 0, 1.0),
        (1, 1, 11.0),
        (1, 2, 4.0),
        (1, 3, 11.0),
    ] {
        assert!(
            (plan(k, wall) - want).abs() <= TOL,
            "building {k} wall {wall}: plan {}, want {want}",
            plan(k, wall)
        );
    }
    let port = tectora_core::calc::generate_project_with(&p, tectora_core::calc::Engine::Port);
    assert_eq!(
        faces_per_wall(&port),
        faces_per_wall(&geos),
        "against the port"
    );
}

/// Gaps 2 and 3 of the switch: the gables of a joined roof stand in 3D,
/// and the roof says which buildings it is joined with. House A, a gable
/// roof `[0,12] x [0,6]` at 45° from 0 (gables on `x = 0` and `x = 12`,
/// each the triangle of base 6 and height 3, plan 0, area 9), and wing B
/// `[4,8] x [4,12]` with eaves at 45° from 0 on `x = 4` and `x = 8` and a
/// gable on its north wall `y = 12` (base 4, height 2, area 4), its south
/// wall `y = 4` a gable too, inside A's roof (B's ridge `z = 2` meets A's
/// north plane `z = 6 - y` at `y = 4`, so nothing of it stands out). A
/// third building far away is joined with neither. The same three gables
/// with the port; a single building with a chimney keeps its gables too.
#[test]
fn the_gables_of_a_joined_roof_stand_and_its_joins_are_named() {
    let g = 90.0;
    let mut p = rect(
        12.0,
        6.0,
        [
            (45.0, 0.0, 0.0),
            (g, 0.0, 0.0),
            (45.0, 0.0, 0.0),
            (g, 0.0, 0.0),
        ],
    );
    let wing = project(vec![
        edge(4.0, 4.0, g, 0.0, 0.0),
        edge(8.0, 4.0, 45.0, 0.0, 0.0),
        edge(8.0, 12.0, g, 0.0, 0.0),
        edge(4.0, 12.0, 45.0, 0.0, 0.0),
    ]);
    let far = uniform(
        &[(100.0, 0.0), (110.0, 0.0), (110.0, 6.0), (100.0, 6.0)],
        30.0,
        3.0,
        0.5,
    );
    p.parts.push(wing.parts[0].clone());
    p.parts.push(far.parts[0].clone());
    let geos = generate_project(&p).unwrap();
    let areas = |g: &tectora_core::roof::RoofGeometry| {
        let mut a: Vec<f64> = g.gables.iter().map(|q| area3(q)).collect();
        a.sort_by(f64::total_cmp);
        a
    };
    let near_all = |got: Vec<f64>, want: &[f64]| {
        got.len() == want.len() && got.iter().zip(want).all(|(a, b)| (a - b).abs() <= 1e-6)
    };
    assert!(
        near_all(areas(&geos[0]), &[9.0, 9.0]),
        "A: {:?}",
        areas(&geos[0])
    );
    assert!(
        near_all(areas(&geos[1]), &[4.0]),
        "B: {:?}",
        areas(&geos[1])
    );
    assert!(areas(&geos[2]).is_empty());
    let port = tectora_core::calc::generate_project_with(&p, tectora_core::calc::Engine::Port);
    for k in 0..2 {
        assert!(
            near_all(areas(&geos[k]), &areas(&port[k])),
            "building {k}: own {:?}, port {:?}",
            areas(&geos[k]),
            areas(&port[k])
        );
    }
    // Every gable stands upright in its wall's eave line.
    for q in geos.iter().flat_map(|g| &g.gables) {
        assert!(plan_area(q) <= 1e-9, "{q:?}");
    }
    assert_eq!(geos[0].joined_with, vec![1]);
    assert_eq!(geos[1].joined_with, vec![0]);
    assert!(geos[2].joined_with.is_empty());
    let joins: Vec<_> = port.iter().map(|g| g.joined_with.clone()).collect();
    assert_eq!(
        joins,
        geos.iter()
            .map(|g| g.joined_with.clone())
            .collect::<Vec<_>>()
    );

    // One building with a chimney goes the joined way and keeps both
    // gables; two buildings standing apart are joined with nothing.
    let mut one = rect(
        12.0,
        6.0,
        [
            (45.0, 0.0, 0.0),
            (g, 0.0, 0.0),
            (45.0, 0.0, 0.0),
            (g, 0.0, 0.0),
        ],
    );
    one.chimneys
        .push(support::buildings::square(2.0, 1.0, 1.0, 1.0, 8.0));
    let geos = generate_project(&one).unwrap();
    assert!(
        near_all(areas(&geos[0]), &[9.0, 9.0]),
        "{:?}",
        areas(&geos[0])
    );
    let mut apart = one.clone();
    apart.chimneys.clear();
    apart.parts.push(far.parts[0].clone());
    let geos = generate_project(&apart).unwrap();
    assert!(geos.iter().all(|g| g.joined_with.is_empty()));
    assert!(
        near_all(areas(&geos[0]), &[9.0, 9.0]),
        "{:?}",
        areas(&geos[0])
    );
}

/// Gap 4 of the switch: a dormer's plan outline on its host roof
/// (`RoofGeometry::footprints`, which the plan drawing dashes and the
/// object checks read). The dormer of
/// `a_dormer_stands_on_the_plane_of_a_host_wall_with_an_overhang`: host
/// plane `z = y + 3.5`, front gable on `y = 1` over `x` 5 to 7, cheeks
/// at 45° from 6, ridge 7 over `x = 6`. Its eaves `z = 6` meet the host
/// at `y = 2.5`, its ridge at `y = 3.5`: the footprint is
/// `(5,1) (7,1) (7,2.5) (6,3.5) (5,2.5)`, plan `2 · 1.5 + 1 = 4`, on the
/// host building; the house's south face keeps its outline and has the
/// dormer's `4√2` deducted. The dormer's front gable stands with the
/// house's gables.
#[test]
fn a_dormer_leaves_its_footprint_on_its_host() {
    use tectora_core::geom::Point2;
    let s = 2f64.sqrt();
    let mut p = uniform(
        &[(0.0, 0.0), (12.0, 0.0), (12.0, 10.0), (0.0, 10.0)],
        45.0,
        3.0,
        0.5,
    );
    for i in [1, 3] {
        p.parts[0].edges[i].pitch_deg = 90.0;
        p.parts[0].edges[i].overhang = 0.0;
    }
    p.dormers.push(tectora_core::Dormer {
        edges: vec![
            edge(5.0, 4.0, 45.0, 6.0, 0.0),
            edge(5.0, 1.0, 90.0, 6.0, 0.0),
            edge(7.0, 1.0, 45.0, 6.0, 0.0),
        ],
        end: Point2::new(7.0, 4.0),
        host_wall: None,
    });
    let geos = generate_project(&p).unwrap();
    faces_keep_their_outline("dormer", &geos);
    let fp = &geos[0].footprints;
    assert_eq!(fp.len(), 1, "{fp:?}");
    let area = tectora_core::geom::signed_area(&fp[0]).abs();
    assert!((area - 4.0).abs() <= TOL, "footprint {area}");
    for q in [(5.0, 1.0), (7.0, 1.0), (7.0, 2.5), (6.0, 3.5), (5.0, 2.5)] {
        assert!(
            fp[0].iter().any(|p| (p.x - q.0).hypot(p.y - q.1) <= TOL),
            "{q:?} not in {:?}",
            fp[0]
        );
    }
    let south = geos[0].faces.iter().find(|f| f.edge == 0).unwrap();
    assert!(
        (south.deducted - 4.0 * s).abs() <= TOL,
        "{}",
        south.deducted
    );
    // The house's gables on `x = 0` and `x = 12` stand on the eave line
    // from `y = -0.5` to `10.5` at 3 up to the ridge at 8.5 over `y = 5`:
    // `11 · 5.5 / 2 = 30.25` each. The dormer's front gable on `y = 1`
    // stands from its eaves at 6 over `x` 5 to 7 up to its ridge at 7:
    // 1. The gable closing the dormer's walls behind it is under the
    // roof and stands nowhere. The port has the same three.
    let mut gables: Vec<f64> = geos[0].gables.iter().map(|q| area3(q)).collect();
    gables.sort_by(f64::total_cmp);
    let want = [1.0, 30.25, 30.25];
    assert!(
        gables.len() == 3 && gables.iter().zip(want).all(|(a, b)| (a - b).abs() <= TOL),
        "{gables:?}"
    );
    let port = tectora_core::calc::generate_project_with(&p, tectora_core::calc::Engine::Port);
    let mut by_port: Vec<f64> = port[0].gables.iter().map(|q| area3(q)).collect();
    by_port.sort_by(f64::total_cmp);
    assert!(
        by_port.len() == 3 && by_port.iter().zip(want).all(|(a, b)| (a - b).abs() <= 1e-3),
        "port {by_port:?}"
    );
}
