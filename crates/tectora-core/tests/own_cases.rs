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
    // own for the overhang to belong to.
    l.parts[0].edges[2].eave_height = 6.5;
    match generate_project(&l).unwrap_err() {
        OwnError::NotCovered(what) => assert!(what.contains("higher eave"), "{what}"),
        e => panic!("{e:?}"),
    }
    // Without the overhang there is nothing the model cannot place.
    l.parts[0].edges[2].overhang = 0.0;
    assert!(generate_project(&l).is_ok());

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
