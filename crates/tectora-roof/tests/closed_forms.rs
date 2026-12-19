//! Roofs whose every figure follows from plane geometry (MODEL-003 to
//! MODEL-008). The expected values are derived by hand in each test's
//! comment; nothing is taken from the kernel or from another program.
//!
//! Notation: `W`, `D` are the plan length and depth of the eave outline,
//! `t = tan(pitch)`; a line of plan length `l` rising `h` is `hypot(l, h)`
//! long.

mod common;

use common::*;
use tectora_roof::LineKind::*;

const PITCHES: [f64; 7] = [12.0, 22.5, 30.0, 35.0, 45.0, 55.0, 68.0];

/// Gable roof: ridge `L`, eaves `2L`, a left and a right verge of slope
/// length `s = (D/2)/cos` on each plane, area `2·L·s`, ridge height
/// `e + (D/2)·t`; `L = w + 2·og`, `D = d + 2·oe`.
#[test]
fn gable_rectangle() {
    let mut r = Report::default();
    for (w, d) in [(4.0, 3.0), (7.5, 6.0), (12.3, 9.4), (20.0, 6.0)] {
        for p in PITCHES {
            for (oe, og) in [(0.0, 0.0), (0.3, 0.0), (0.0, 0.25), (0.75, 0.6)] {
                let e = 2.5;
                let roof = build(&rect(w, d), &[(eave(p, e), oe), (gable(), og)]).unwrap();
                let mut c = Case::new(format!("gable {w}x{d} p={p} o={oe}/{og}"));
                let (len, dd) = (w + 2.0 * og, d + 2.0 * oe);
                let s = dd / 2.0 / cos(p);
                c.len(&roof, Ridge, len);
                c.len(&roof, Eave, 2.0 * len);
                c.len(&roof, VergeLeft, 2.0 * s);
                c.len(&roof, VergeRight, 2.0 * s);
                c.only(&roof, &[Ridge, Eave, VergeLeft, VergeRight]);
                c.eq("area", roof.area(), 2.0 * len * s);
                c.eq("ridge z", max_z(&roof), e + dd / 2.0 * tan(p));
                c.eq("faces", roof.faces.len() as f64, 2.0);
                r.add(c);
            }
        }
    }
    r.finish("gable_rectangle");
}

/// Hip roof, one pitch: ridge `W − D`, four hips of plan length `D/√2`
/// rising `(D/2)·t`, eaves `2(W + D)`, area `W·D/cos`. `W = D` is a
/// pyramid: no ridge.
#[test]
fn hip_rectangle() {
    let mut r = Report::default();
    for (w, d) in [
        (10.0, 6.0),
        (6.0, 6.0),
        (15.3, 4.2),
        (8.0, 7.9),
        (21.0, 11.0),
    ] {
        for p in PITCHES {
            for ov in [0.0, 0.2, 0.5, 1.1] {
                let e = 3.0;
                let roof = build(&rect(w, d), &[(eave(p, e), ov)]).unwrap();
                let mut c = Case::new(format!("hip {w}x{d} p={p} o={ov}"));
                let (ww, dd) = (w + 2.0 * ov, d + 2.0 * ov);
                let h = dd / 2.0 * tan(p);
                c.len(&roof, Ridge, ww - dd);
                c.len(&roof, Hip, 4.0 * (dd / 2.0 * 2f64.sqrt()).hypot(h));
                c.len(&roof, Eave, 2.0 * (ww + dd));
                c.only(&roof, &[Ridge, Hip, Eave]);
                c.eq("area", roof.area(), ww * dd / cos(p));
                c.eq("ridge z", max_z(&roof), e + h);
                c.eq("faces", roof.faces.len() as f64, 4.0);
                r.add(c);
            }
        }
    }
    r.finish("hip_rectangle");
}

/// Hip roof with the long sides at `α` and the ends at `β`: the ridge lies
/// at `h = (D/2)·tan α`, the end planes reach it `a = h/tan β` in from
/// their eaves, so the ridge is `W − 2a` and each hip has plan length
/// `hypot(a, D/2)` and rises `h`. Long planes cover `(W − a)·D/2` in plan
/// each, end planes `D·a/2`.
#[test]
fn hip_rectangle_two_pitches() {
    let mut r = Report::default();
    for (w, d) in [(14.0, 6.0), (24.0, 9.0)] {
        for alpha in [25.0, 35.0, 50.0] {
            for beta in [30.0, 45.0, 70.0] {
                for ov in [0.0, 0.4] {
                    let e = 3.0;
                    let roof =
                        build(&rect(w, d), &[(eave(alpha, e), ov), (eave(beta, e), ov)]).unwrap();
                    let mut c = Case::new(format!("hip2 {w}x{d} a={alpha} b={beta} o={ov}"));
                    let (ww, dd) = (w + 2.0 * ov, d + 2.0 * ov);
                    let h = dd / 2.0 * tan(alpha);
                    let a = h / tan(beta);
                    c.len(&roof, Ridge, ww - 2.0 * a);
                    c.len(&roof, Hip, 4.0 * a.hypot(dd / 2.0).hypot(h));
                    c.len(&roof, Eave, 2.0 * (ww + dd));
                    c.only(&roof, &[Ridge, Hip, Eave]);
                    c.eq(
                        "area",
                        roof.area(),
                        (ww - a) * dd / cos(alpha) + dd * a / cos(beta),
                    );
                    c.eq("ridge z", max_z(&roof), e + h);
                    r.add(c);
                }
            }
        }
    }
    r.finish("hip_rectangle_two_pitches");
}

/// Pyramid on a regular `n`-gon of circumradius `R`: with the overhang the
/// eave outline has the apothem `ap = R·cos(π/n) + ov`; the apex is
/// `ap·t` above the eaves, every hip has plan length `ap/cos(π/n)`, the
/// area is the outline's `n·ap²·tan(π/n)` over the cosine. All `n` planes
/// close in one point: `n` simultaneous events (MODEL-009).
#[test]
fn pyramid_regular_polygon() {
    use std::f64::consts::PI;
    let mut r = Report::default();
    for n in [3usize, 5, 6, 8, 12] {
        for radius in [3.0, 7.7] {
            for p in [20.0, 45.0, 60.0] {
                for ov in [0.0, 0.5] {
                    for turn in [0.0, 0.3] {
                        let pts: Vec<(f64, f64)> = (0..n)
                            .map(|i| {
                                let a = turn + 2.0 * PI * i as f64 / n as f64;
                                (5.0 + radius * a.cos(), -2.0 + radius * a.sin())
                            })
                            .collect();
                        let roof = build(&pts, &[(eave(p, 3.0), ov)]).unwrap();
                        let mut c = Case::new(format!("pyramid n={n} R={radius} p={p} o={ov}"));
                        let ap = radius * (PI / n as f64).cos() + ov;
                        let side = 2.0 * ap * (PI / n as f64).tan();
                        c.len(&roof, Eave, n as f64 * side);
                        c.len(
                            &roof,
                            Hip,
                            n as f64 * (ap / (PI / n as f64).cos()).hypot(ap * tan(p)),
                        );
                        c.only(&roof, &[Eave, Hip]);
                        c.eq("area", roof.area(), n as f64 * side * ap / 2.0 / cos(p));
                        c.eq("apex", max_z(&roof), 3.0 + ap * tan(p));
                        c.eq("faces", roof.faces.len() as f64, n as f64);
                        r.add(c);
                    }
                }
            }
        }
    }
    r.finish("pyramid_regular_polygon");
}

/// Gable roof with eaves at different heights and pitches (MODEL-004):
/// plane 0 is `z = e0 + y·t0`, plane 2 is `z = e2 + (D − y)·t2`; they meet
/// at `y = (e2 − e0 + D·t2)/(t0 + t2)`. The planes are `y/cos α0` and
/// `(D − y)/cos α2` deep; each has a verge of that length at both ends.
/// The higher wall stands upright between the two eave heights and is no
/// roof plane.
#[test]
fn gable_asymmetric() {
    let mut r = Report::default();
    for (w, d) in [(9.0, 7.0), (14.0, 10.0)] {
        for (a0, a2) in [(30.0, 30.0), (25.0, 50.0), (60.0, 35.0)] {
            for (e0, e2) in [(3.0, 3.0), (3.0, 4.2), (4.0, 2.8)] {
                for (oe, og) in [(0.0, 0.0), (0.5, 0.3)] {
                    let pts = rect(w, d);
                    let defs = [
                        (eave(a0, e0), oe),
                        (gable(), og),
                        (eave(a2, e2), oe),
                        (gable(), og),
                    ];
                    let roof = build(&pts, &defs).unwrap();
                    let mut c =
                        Case::new(format!("asym {w}x{d} a={a0}/{a2} e={e0}/{e2} o={oe}/{og}"));
                    let (len, dd) = (w + 2.0 * og, d + 2.0 * oe);
                    let y = (e2 - e0 + dd * tan(a2)) / (tan(a0) + tan(a2));
                    let (s0, s2) = (y / cos(a0), (dd - y) / cos(a2));
                    c.len(&roof, Ridge, len);
                    c.len(&roof, Eave, 2.0 * len);
                    c.len(&roof, VergeLeft, s0 + s2);
                    c.len(&roof, VergeRight, s0 + s2);
                    c.only(&roof, &[Ridge, Eave, VergeLeft, VergeRight]);
                    c.eq("area", roof.area(), len * (s0 + s2));
                    c.eq("ridge z", max_z(&roof), e0 + y * tan(a0));
                    r.add(c);
                }
            }
        }
    }
    r.finish("gable_asymmetric");
}

/// Shed roof: one plane from its eave to the far wall, which stands
/// upright. The plane is `D/cos` deep with `D = d + oe + ob` (`ob` the far
/// wall's overhang); its top line against the far wall is `L` long.
#[test]
fn shed() {
    let mut r = Report::default();
    for (w, d) in [(6.0, 4.0), (11.0, 7.5)] {
        for p in [5.0, 15.0, 30.0] {
            for (oe, ob, og) in [(0.0, 0.0, 0.0), (0.4, 0.2, 0.3)] {
                let defs = [
                    (eave(p, 2.6), oe),
                    (gable(), og),
                    (gable(), ob),
                    (gable(), og),
                ];
                let roof = build(&rect(w, d), &defs).unwrap();
                let mut c = Case::new(format!("shed {w}x{d} p={p} o={oe}/{ob}/{og}"));
                let (len, dd) = (w + 2.0 * og, d + oe + ob);
                c.len(&roof, Eave, len);
                c.len(&roof, ShedTop, len);
                c.len(&roof, VergeLeft, dd / cos(p));
                c.len(&roof, VergeRight, dd / cos(p));
                c.only(&roof, &[Eave, ShedTop, VergeLeft, VergeRight]);
                c.eq("area", roof.area(), len * dd / cos(p));
                c.eq("top z", max_z(&roof), 2.6 + dd * tan(p));
                c.eq("faces", roof.faces.len() as f64, 1.0);
                r.add(c);
            }
        }
    }
    r.finish("shed");
}

/// Mansard (MODEL-006): the lower planes at `α1` rise to the break height,
/// which lies `k = rise/tan α1` in from the eaves; above it a hip roof at
/// `α2` covers the `(W − 2k) × (D − 2k)` rectangle. Break lines run round
/// that rectangle; the lower hips have plan length `k√2` and rise `rise`.
#[test]
fn mansard_hip() {
    let mut r = Report::default();
    for (w, d) in [(10.0, 6.0), (12.0, 9.0)] {
        for a1 in [55.0, 65.0, 75.0] {
            for a2 in [15.0, 25.0, 35.0] {
                for rise in [1.2, 2.0] {
                    for ov in [0.0, 0.4] {
                        let e = 3.0;
                        let k = rise / tan(a1);
                        let (ww, dd) = (w + 2.0 * ov, d + 2.0 * ov);
                        let (w2, d2) = (ww - 2.0 * k, dd - 2.0 * k);
                        let roof =
                            build(&rect(w, d), &[(broken(a1, e, &[(e + rise, a2)]), ov)]).unwrap();
                        let mut c =
                            Case::new(format!("mansard {w}x{d} a={a1}/{a2} rise={rise} o={ov}"));
                        let h2 = d2 / 2.0 * tan(a2);
                        c.len(&roof, Break, 2.0 * (w2 + d2));
                        c.len(&roof, Eave, 2.0 * (ww + dd));
                        c.len(&roof, Ridge, w2 - d2);
                        let lower = 4.0 * (k * 2f64.sqrt()).hypot(rise);
                        let upper = 4.0 * (d2 / 2.0 * 2f64.sqrt()).hypot(h2);
                        c.len(&roof, Hip, lower + upper);
                        c.only(&roof, &[Break, Eave, Ridge, Hip]);
                        c.eq(
                            "area",
                            roof.area(),
                            (ww * dd - w2 * d2) / cos(a1) + w2 * d2 / cos(a2),
                        );
                        c.eq("ridge z", max_z(&roof), e + rise + h2);
                        c.eq("faces", roof.faces.len() as f64, 8.0);
                        r.add(c);
                    }
                }
            }
        }
    }
    r.finish("mansard_hip");
}

/// Gambrel (gable roof with a break on both eaves): break lines `2L`,
/// each verge `k/cos α1 + (D/2 − k)/cos α2` long.
#[test]
fn gambrel() {
    let mut r = Report::default();
    for (w, d) in [(10.0, 8.0), (7.0, 11.0)] {
        for a1 in [50.0, 60.0, 70.0] {
            for a2 in [20.0, 30.0] {
                for rise in [1.0, 2.2] {
                    for (oe, og) in [(0.0, 0.0), (0.5, 0.3)] {
                        let e = 3.2;
                        let k = rise / tan(a1);
                        let (len, dd) = (w + 2.0 * og, d + 2.0 * oe);
                        let roof = build(
                            &rect(w, d),
                            &[(broken(a1, e, &[(e + rise, a2)]), oe), (gable(), og)],
                        )
                        .unwrap();
                        let mut c = Case::new(format!(
                            "gambrel {w}x{d} a={a1}/{a2} rise={rise} o={oe}/{og}"
                        ));
                        let (s1, s2) = (k / cos(a1), (dd / 2.0 - k) / cos(a2));
                        c.len(&roof, Break, 2.0 * len);
                        c.len(&roof, Ridge, len);
                        c.len(&roof, Eave, 2.0 * len);
                        c.len(&roof, VergeLeft, 2.0 * (s1 + s2));
                        c.len(&roof, VergeRight, 2.0 * (s1 + s2));
                        c.only(&roof, &[Break, Ridge, Eave, VergeLeft, VergeRight]);
                        c.eq("area", roof.area(), 2.0 * len * (s1 + s2));
                        c.eq("ridge z", max_z(&roof), e + rise + (dd / 2.0 - k) * tan(a2));
                        r.add(c);
                    }
                }
            }
        }
    }
    r.finish("gambrel");
}

/// Half-hip on both gables (MODEL-007): the clipped plane at `β` starts at
/// height `hh` on the gable's eave line. The ridge (height
/// `H = e + (D/2)·tan α`) is cut back by `cut = (H − hh)/tan β` at each
/// end; the clipped eave runs between the main planes, which reach `hh` a
/// plan distance `s = (hh − e)/tan α` in from their eaves.
#[test]
fn half_hip() {
    let mut r = Report::default();
    for (w, d) in [(10.0, 6.0), (12.5, 8.0)] {
        for alpha in [30.0, 40.0, 50.0] {
            for beta in [45.0, 60.0, 75.0] {
                for frac in [0.35, 0.6] {
                    for (oe, og) in [(0.0, 0.0), (0.5, 0.3)] {
                        let e = 3.0;
                        let (len, dd) = (w + 2.0 * og, d + 2.0 * oe);
                        let big_h = e + dd / 2.0 * tan(alpha);
                        let hh = e + frac * (big_h - e);
                        let roof =
                            build(&rect(w, d), &[(eave(alpha, e), oe), (eave(beta, hh), og)])
                                .unwrap();
                        let mut c = Case::new(format!(
                            "halfhip {w}x{d} a={alpha} b={beta} f={frac} o={oe}/{og}"
                        ));
                        let cut = (big_h - hh) / tan(beta);
                        let s = (hh - e) / tan(alpha);
                        let clipped = dd - 2.0 * s;
                        c.len(&roof, Ridge, len - 2.0 * cut);
                        c.len(&roof, Eave, 2.0 * len + 2.0 * clipped);
                        c.len(&roof, Hip, 4.0 * cut.hypot(dd / 2.0 - s).hypot(big_h - hh));
                        c.len(&roof, VergeLeft, 2.0 * s / cos(alpha));
                        c.len(&roof, VergeRight, 2.0 * s / cos(alpha));
                        c.only(&roof, &[Ridge, Eave, Hip, VergeLeft, VergeRight]);
                        let tri = clipped * cut / 2.0;
                        c.eq(
                            "area",
                            roof.area(),
                            (len * dd - 2.0 * tri) / cos(alpha) + 2.0 * tri / cos(beta),
                        );
                        c.eq("ridge z", max_z(&roof), big_h);
                        r.add(c);
                    }
                }
            }
        }
    }
    r.finish("half_hip");
}

/// One pitch and one overhang on an outline of arms of one width `b`
/// (after the overhang): every hip and valley runs at 45° in plan over
/// half the arm width (plan `b/√2`, rise `b·t/2`), the ridges along the arm
/// axes; the area is the eave outline's over the cosine.
#[allow(clippy::too_many_arguments)]
fn arms(
    r: &mut Report,
    label: &str,
    pts: &[(f64, f64)],
    plan: f64,
    eaves: f64,
    b: f64,
    ridge: f64,
    hips: f64,
    valleys: f64,
    faces: f64,
) {
    for p in [20.0, 35.0, 45.0, 60.0] {
        let roof = build(pts, &[(eave(p, 3.0), 0.0)]).unwrap();
        let mut c = Case::new(format!("{label} p={p}"));
        let diag = (b / 2f64.sqrt()).hypot(b * tan(p) / 2.0);
        c.len(&roof, Ridge, ridge);
        c.len(&roof, Hip, hips * diag);
        c.len(&roof, Valley, valleys * diag);
        c.len(&roof, Eave, eaves);
        c.only(&roof, &[Ridge, Hip, Valley, Eave]);
        c.eq("area", roof.area(), plan / cos(p));
        c.eq("ridge z", max_z(&roof), 3.0 + b * tan(p) / 2.0);
        c.eq("faces", roof.faces.len() as f64, faces);
        r.add(c);
    }
}

/// L, T, U and cross outlines with arms of one width. In the T, the U and
/// the cross several corners of the front meet in one point at one height
/// (MODEL-009).
#[test]
fn arms_of_one_width() {
    let mut r = Report::default();
    for b in [3.0, 4.6] {
        for (la, lb) in [(10.0, 9.0), (14.5, 8.0)] {
            // L: arms la and lb long. Ridges la − b and lb − b along the
            // axes, meeting at the corner; five hips, one valley.
            let l = [(0.0, 0.0), (la, 0.0), (la, b), (b, b), (b, lb), (0.0, lb)];
            let plan = la * b + (lb - b) * b;
            arms(
                &mut r,
                &format!("L b={b} {la}/{lb}"),
                &l,
                plan,
                2.0 * (la + lb),
                b,
                la + lb - 2.0 * b,
                5.0,
                1.0,
                6.0,
            );
            // T: a bar la long with a stem lb long from its middle. The
            // bar's ridge la − b, the stem's lb from its hip end to the
            // bar's axis; six hips, two valleys. The two valleys end on
            // the bar's ridge in one point, so the bar's plane on the
            // stem's side is two faces: eight in all.
            let x0 = (la - b) / 2.0;
            let t = [
                (0.0, 0.0),
                (la, 0.0),
                (la, b),
                (x0 + b, b),
                (x0 + b, b + lb),
                (x0, b + lb),
                (x0, b),
                (0.0, b),
            ];
            let plan = la * b + lb * b;
            arms(
                &mut r,
                &format!("T b={b} {la}/{lb}"),
                &t,
                plan,
                2.0 * la + 2.0 * lb + 2.0 * b,
                b,
                la - b + lb,
                6.0,
                2.0,
                8.0,
            );
            // U: a base la long with two arms lb long. Base ridge la − b,
            // each arm's lb from its hip end to the base's axis; six
            // hips, two valleys.
            let u = [
                (0.0, 0.0),
                (la, 0.0),
                (la, b + lb),
                (la - b, b + lb),
                (la - b, b),
                (b, b),
                (b, b + lb),
                (0.0, b + lb),
            ];
            let plan = la * b + 2.0 * lb * b;
            arms(
                &mut r,
                &format!("U b={b} {la}/{lb}"),
                &u,
                plan,
                2.0 * la + 4.0 * lb + 2.0 * b,
                b,
                la - b + 2.0 * lb,
                6.0,
                2.0,
                8.0,
            );
        }
        // Cross: four arms a long round a b × b centre. Each arm's ridge
        // runs from its hip end to the centre point: a; eight hips, four
        // valleys.
        let a = 4.0;
        let x = [
            (a, 0.0),
            (a + b, 0.0),
            (a + b, a),
            (2.0 * a + b, a),
            (2.0 * a + b, a + b),
            (a + b, a + b),
            (a + b, 2.0 * a + b),
            (a, 2.0 * a + b),
            (a, a + b),
            (0.0, a + b),
            (0.0, a),
            (a, a),
        ];
        let plan = b * b + 4.0 * a * b;
        arms(
            &mut r,
            &format!("cross b={b}"),
            &x,
            plan,
            8.0 * a + 4.0 * b,
            b,
            4.0 * a,
            8.0,
            4.0,
            12.0,
        );
    }
    r.finish("arms_of_one_width");
}

/// One pitch and one eave height with a different overhang on every wall:
/// the roof is the hip roof of the eave rectangle, whatever the overhangs
/// are (MODEL-002, MODEL-003). Area `W·D/cos` with `W = w + o1 + o3`,
/// `D = d + o0 + o2`.
#[test]
fn mixed_overhangs_are_the_roof_of_the_eave_outline() {
    let mut r = Report::default();
    for (w, d) in [(10.0, 6.0), (7.0, 7.0)] {
        for p in [18.0, 35.0, 50.0] {
            for o in [
                [0.2, 0.5, 0.8, 0.0],
                [1.0, 0.3, 0.3, 0.6],
                [0.0, 0.0, 0.9, 0.0],
            ] {
                let pr = eave(p, 3.0);
                let defs: Vec<_> = o.iter().map(|&o| (pr.clone(), o)).collect();
                let roof = build(&rect(w, d), &defs).unwrap();
                let mut c = Case::new(format!("mixed {w}x{d} p={p} o={o:?}"));
                let (ww, dd) = (w + o[1] + o[3], d + o[0] + o[2]);
                let (long, short) = (ww.max(dd), ww.min(dd));
                c.len(&roof, Eave, 2.0 * (ww + dd));
                c.len(&roof, Ridge, long - short);
                c.len(
                    &roof,
                    Hip,
                    4.0 * (short / 2f64.sqrt()).hypot(short / 2.0 * tan(p)),
                );
                c.only(&roof, &[Eave, Ridge, Hip]);
                c.eq("area", roof.area(), ww * dd / cos(p));
                r.add(c);
            }
        }
    }
    r.finish("mixed_overhangs_are_the_roof_of_the_eave_outline");
}

/// A gable roof whose west gable is drawn as two walls in line, cut at
/// `y = cut_at`, with a half-hip at `β` from height `hh` on one of them
/// only (MODEL-007): the gable is one gable and the roof is the one of
/// `half_hip` with the west end clipped and the east end plain. With
/// `H = e + (D/2)·tan α`, `cut = (H − hh)/tan β` and `s = (hh − e)/tan α`:
/// the ridge is `L − cut`, the clipped eave `D − 2s`, two hips, the west
/// verges `s/cos α` each and the east ones `(D/2)/cos α` each, and the
/// clipped triangle `(D − 2s)·cut/2` lies at `β` instead of `α`.
#[test]
fn a_half_hip_on_one_wall_of_a_gable_clips_the_whole_gable() {
    let mut r = Report::default();
    let (w, d, e, alpha, beta) = (12.0, 8.0, 3.0, 40.0, 50.0);
    for (oe, og) in [(0.0, 0.0), (0.5, 0.3)] {
        for cut_at in [1.5, 4.0, 5.5] {
            for clipped_wall in [6, 7] {
                let (len, dd) = (w + 2.0 * og, d + 2.0 * oe);
                let big_h = e + dd / 2.0 * tan(alpha);
                let hh = e + 0.6 * (big_h - e);
                let pts = [(0.0, 0.0), (w, 0.0), (w, d), (0.0, d), (0.0, cut_at)];
                let defs = [
                    (eave(alpha, e), oe),
                    (gable(), og),
                    (eave(alpha, e), oe),
                    (gable(), og),
                    (gable(), og),
                ];
                let mut ws = walls(&pts, &defs);
                // The half-hip on the wall north or south of the cut.
                let k = clipped_wall - 3;
                ws[k].profile = eave(beta, hh);
                ws[k].eave_wall = false;
                let mut c = Case::new(format!(
                    "cut at {cut_at}, half-hip on wall {k}, o={oe}/{og}"
                ));
                match tectora_roof::roof(&ws) {
                    Ok(roof) => {
                        let cut = (big_h - hh) / tan(beta);
                        let s = (hh - e) / tan(alpha);
                        let clipped = dd - 2.0 * s;
                        c.len(&roof, Ridge, len - cut);
                        c.len(&roof, Eave, 2.0 * len + clipped);
                        c.len(&roof, Hip, 2.0 * cut.hypot(dd / 2.0 - s).hypot(big_h - hh));
                        c.len(&roof, VergeLeft, (s + dd / 2.0) / cos(alpha));
                        c.len(&roof, VergeRight, (s + dd / 2.0) / cos(alpha));
                        c.only(&roof, &[Ridge, Eave, Hip, VergeLeft, VergeRight]);
                        let tri = clipped * cut / 2.0;
                        c.eq(
                            "area",
                            roof.area(),
                            (len * dd - tri) / cos(alpha) + tri / cos(beta),
                        );
                    }
                    Err(e) => c.eq(&format!("{e:?}"), 1.0, 0.0),
                }
                r.add(c);
            }
        }
    }
    r.finish("a_half_hip_on_one_wall_of_a_gable_clips_the_whole_gable");
}

/// A U whose two arms (4 wide, eaves at 45° from 3) end in gables on one
/// line, `y = 10`, with the yard between them: two gables (MODEL-007). A
/// half-hip at 60° from 4 on the west one clips only that arm. Its planes
/// reach 4 one metre in from their eaves, so the clipped eave is `4 − 2·1`
/// long; were the east gable clipped too there would be twice that.
#[test]
fn a_half_hip_on_one_arm_does_not_clip_the_other() {
    let pts = [
        (0.0, 0.0),
        (12.0, 0.0),
        (12.0, 10.0),
        (8.0, 10.0),
        (8.0, 4.0),
        (4.0, 4.0),
        (4.0, 10.0),
        (0.0, 10.0),
    ];
    let plane = (eave(45.0, 3.0), 0.0);
    let defs = [
        plane.clone(),
        plane.clone(),
        (gable(), 0.0),
        plane.clone(),
        plane.clone(),
        plane.clone(),
        (eave(60.0, 4.0), 0.0),
        plane,
    ];
    let mut ws = walls(&pts, &defs);
    ws[6].eave_wall = false;
    let roof = tectora_roof::roof(&ws).unwrap();
    let clipped: f64 = roof
        .lines
        .iter()
        .filter(|l| l.kind == Eave && (l.a[2] - 4.0).abs() < 1e-9 && (l.b[2] - 4.0).abs() < 1e-9)
        .map(|l| l.length())
        .sum();
    let mut c = Case::new("half-hip on the west arm".into());
    c.eq("clipped eave", clipped, 2.0);
    // The east gable keeps its two verges, each `2·√2` long; the west one
    // has `√2` left of each.
    c.len(&roof, VergeLeft, 3.0 * 2f64.sqrt());
    c.len(&roof, VergeRight, 3.0 * 2f64.sqrt());
    let mut r = Report::default();
    r.add(c);
    r.finish("a_half_hip_on_one_arm_does_not_clip_the_other");
}

/// A recess narrower than the overhangs on its two sides closes in the
/// eave outline (MODEL-002): the roof is the one of the plain rectangle.
#[test]
fn a_recess_under_the_overhang_is_roofed_over() {
    let mut r = Report::default();
    for (width, depth) in [(0.2, 0.2), (0.6, 0.3), (0.9, 0.1)] {
        for p in [25.0, 40.0] {
            let (w, d, ov) = (10.0, 6.0, 0.5);
            let pts = [
                (0.0, 0.0),
                (4.0, 0.0),
                (4.0, depth),
                (4.0 + width, depth),
                (4.0 + width, 0.0),
                (w, 0.0),
                (w, d),
                (0.0, d),
            ];
            let roof = build(&pts, &[(eave(p, 3.0), ov)]).unwrap();
            let mut c = Case::new(format!("recess {width}x{depth} p={p}"));
            let (ww, dd) = (w + 2.0 * ov, d + 2.0 * ov);
            c.len(&roof, Eave, 2.0 * (ww + dd));
            c.len(&roof, Ridge, ww - dd);
            c.only(&roof, &[Eave, Ridge, Hip]);
            c.eq("area", roof.area(), ww * dd / cos(p));
            c.eq("faces", roof.faces.len() as f64, 4.0);
            r.add(c);
        }
    }
    r.finish("a_recess_under_the_overhang_is_roofed_over");
}

/// A recess exactly as wide as the overhangs on its two sides closes too
/// (MODEL-002): their eave lines are one line, no eave has a length left
/// in it, and the roof is the gable roof of the plain rectangle (see
/// `gable_rectangle`) from whichever corner the outline is drawn. The
/// walls of the recess have other pitches and eave heights; without an
/// eave they have no plane to show them.
#[test]
fn a_recess_the_overhangs_just_close_is_roofed_over() {
    let mut r = Report::default();
    for (width, left, right) in [(1.0, 0.5, 0.5), (2.0, 1.2, 0.8), (0.75, 0.25, 0.5)] {
        for depth in [0.3, 2.0] {
            let (w, d, ov, p) = (10.0, 6.0, 0.5, 40.0);
            let pts = [
                (0.0, 0.0),
                (4.0, 0.0),
                (4.0, depth),
                (4.0 + width, depth),
                (4.0 + width, 0.0),
                (w, 0.0),
                (w, d),
                (0.0, d),
            ];
            let plain = (eave(p, 3.0), ov);
            let defs = [
                plain.clone(),
                (eave(20.0, 3.5), left),
                (eave(60.0, 1.0), ov),
                (eave(60.0, 1.0), right),
                plain.clone(),
                (gable(), ov),
                plain,
                (gable(), ov),
            ];
            for start in 0..8 {
                let mut ws = walls(&pts, &defs);
                // Every wall on its eave line: the sweep alone.
                for w in &mut ws {
                    w.eave_wall = false;
                }
                ws.rotate_left(start);
                let mut c = Case::new(format!("recess {width}x{depth} from corner {start}"));
                match tectora_roof::roof(&ws) {
                    Ok(roof) => {
                        let (len, dd) = (w + 2.0 * ov, d + 2.0 * ov);
                        let s = dd / 2.0 / cos(p);
                        c.len(&roof, Ridge, len);
                        c.len(&roof, Eave, 2.0 * len);
                        c.len(&roof, VergeLeft, 2.0 * s);
                        c.len(&roof, VergeRight, 2.0 * s);
                        c.only(&roof, &[Ridge, Eave, VergeLeft, VergeRight]);
                        c.eq("area", roof.area(), 2.0 * len * s);
                        c.eq("faces", roof.faces.len() as f64, 2.0);
                    }
                    Err(e) => c.eq(&format!("{e:?}"), 1.0, 0.0),
                }
                r.add(c);
            }
        }
    }
    r.finish("a_recess_the_overhangs_just_close_is_roofed_over");
}

/// Two walls in line with different pitches (MODEL-008): a shed whose
/// eave wall is split in the middle, the halves at `p1` and `p2`. Each
/// half is its own plane to the far wall, `d/cos` deep; where they part
/// an upright step stands between them, and each plane has a verge along
/// it as well as at its outer end.
#[test]
fn walls_in_line_with_two_pitches_part_at_a_step() {
    let mut r = Report::default();
    for (p1, p2) in [(20.0, 35.0), (50.0, 10.0)] {
        let (w, d) = (8.0, 5.0);
        let pts = [(0.0, 0.0), (w / 2.0, 0.0), (w, 0.0), (w, d), (0.0, d)];
        let defs = [
            (eave(p1, 3.0), 0.0),
            (eave(p2, 3.0), 0.0),
            (gable(), 0.0),
            (gable(), 0.0),
            (gable(), 0.0),
        ];
        let roof = build(&pts, &defs).unwrap();
        let mut c = Case::new(format!("step {p1}/{p2}"));
        let (s1, s2) = (d / cos(p1), d / cos(p2));
        c.len(&roof, Eave, w);
        c.len(&roof, ShedTop, w);
        c.eq(
            "verges",
            roof.length(VergeLeft) + roof.length(VergeRight) + roof.length(WallValley),
            2.0 * (s1 + s2),
        );
        c.eq("area", roof.area(), w / 2.0 * (s1 + s2));
        c.eq("faces", roof.faces.len() as f64, 2.0);
        c.eq("top z", max_z(&roof), 3.0 + d * tan(p1.max(p2)));
        r.add(c);
    }
    r.finish("walls_in_line_with_two_pitches_part_at_a_step");
}

/// Walls in line with one definition are one wall (MODEL-008): a hip roof
/// whose long walls are drawn in three pieces is the plain hip roof.
#[test]
fn walls_in_line_with_one_definition_are_one_plane() {
    let pts = [
        (0.0, 0.0),
        (3.0, 0.0),
        (7.0, 0.0),
        (10.0, 0.0),
        (10.0, 6.0),
        (4.0, 6.0),
        (0.0, 6.0),
    ];
    let split = build(&pts, &[(eave(30.0, 3.0), 0.5)]).unwrap();
    let plain = build(&rect(10.0, 6.0), &[(eave(30.0, 3.0), 0.5)]).unwrap();
    assert_eq!(split.faces.len(), 4);
    assert!((split.area() - plain.area()).abs() < 1e-9);
    for k in [Eave, Ridge, Hip] {
        assert!((split.length(k) - plain.length(k)).abs() < 1e-9, "{k:?}");
    }
    assert_eq!(split.walls_of(0).collect::<Vec<_>>(), [0, 1, 2]);
}

/// A notch in the eave wall of a shed (MODEL-008). The shed is `W` wide
/// and `D` deep at pitch `p`; the notch is `n` wide and `r` deep, its back
/// wall at the steeper pitch `q`, its sides gables. The plane of the back
/// wall is lower than the shed's plane up to the line `y* = r·tq/(tq - tp)`
/// from the front, where the two are level. There the shed's plane has
/// caught up and goes on alone across the notch: the line is a break `n`
/// long. Below it the notch plane lies between two upright cheeks, a wall
/// valley of `(y* - r)/cos q` on each side, and the shed's plane has a
/// verge of `y*/cos p` above each cheek.
///
/// With the shed's eave walls yielding, it is the shed's plane that ends
/// on the line (`W - n` of break) and the notch's that goes on across the
/// whole width.
#[test]
fn a_plane_that_catches_up_takes_over() {
    let mut r = Report::default();
    for (p, q) in [(30.0, 50.0), (20.0, 35.0), (40.0, 60.0)] {
        for yields in [false, true] {
            let (w, d, n, rr, e) = (10.0, 9.0, 3.0, 1.0, 3.0);
            let pts = [
                (0.0, 0.0),
                (3.0, 0.0),
                (3.0, rr),
                (3.0 + n, rr),
                (3.0 + n, 0.0),
                (w, 0.0),
                (w, d),
                (0.0, d),
            ];
            let profiles = [
                eave(p, e),
                gable(),
                eave(q, e),
                gable(),
                eave(p, e),
                gable(),
                gable(),
                gable(),
            ];
            let mut ws = walls(&pts, &profiles.map(|p| (p, 0.0)));
            ws[0].yields = yields;
            ws[4].yields = yields;
            let roof = tectora_roof::roof(&ws).unwrap();
            let mut c = Case::new(format!("notch {p}/{q} yields={yields}"));
            let y = rr * tan(q) / (tan(q) - tan(p));
            assert!(y < d);
            c.len(&roof, Eave, w);
            c.len(&roof, ShedTop, w);
            c.len(&roof, WallValley, 2.0 * (y - rr) / cos(q));
            if yields {
                c.len(&roof, Break, w - n);
                c.eq(
                    "area",
                    roof.area(),
                    (w - n) * y / cos(p) + (n * (y - rr) + w * (d - y)) / cos(q),
                );
                c.eq(
                    "verges",
                    roof.length(VergeLeft) + roof.length(VergeRight),
                    2.0 * y / cos(p) + 2.0 * y / cos(p) + 2.0 * (d - y) / cos(q),
                );
                c.eq("top z", max_z(&roof), e + (d - rr) * tan(q));
            } else {
                c.len(&roof, Break, n);
                c.eq(
                    "area",
                    roof.area(),
                    (w * d - n * y) / cos(p) + n * (y - rr) / cos(q),
                );
                c.eq(
                    "verges",
                    roof.length(VergeLeft) + roof.length(VergeRight),
                    2.0 * d / cos(p) + 2.0 * y / cos(p),
                );
                c.eq("top z", max_z(&roof), e + d * tan(p));
            }
            r.add(c);
        }
    }
    r.finish("a_plane_that_catches_up_takes_over");
}

/// A plane passes over the cheek of a lower one (MODEL-008). A building
/// `W` x `D` with gables in front, on the left and on the left part of the
/// back; the right wall carries a plane at `p`, the back wall from `a` to
/// `W` one at `q`. The two meet in a hip from the back right corner that
/// reaches `x = a` at `y1 = D - (W - a)·tp/tq`, `h = (W - a)·tp` up. From
/// there the right plane goes on alone over the whole depth. Between `y1`
/// and the back wall an upright cheek stands at `x = a`: the back plane
/// runs along its foot (a wall valley rising `h` over `D - y1`) and the
/// right plane starts on its level top (an eave `D - y1` long).
#[test]
fn a_plane_passes_over_the_cheek_of_a_lower_one() {
    let mut r = Report::default();
    for (p, q) in [(25.0, 30.0), (30.0, 30.0), (40.0, 25.0), (35.0, 55.0)] {
        let (w, d, a, e) = (6.0, 5.0, 3.5, 3.0);
        let pts = [(0.0, 0.0), (w, 0.0), (w, d), (a, d), (0.0, d)];
        let defs = [
            (gable(), 0.0),
            (eave(p, e), 0.0),
            (eave(q, e), 0.0),
            (gable(), 0.0),
            (gable(), 0.0),
        ];
        let roof = build(&pts, &defs).unwrap();
        let mut c = Case::new(format!("cheek {p}/{q}"));
        let h = (w - a) * tan(p);
        let run = h / tan(q);
        assert!(run < d);
        let t = 0.5 * (w - a) * run;
        c.len(&roof, Eave, d + (w - a) + run);
        c.len(&roof, Hip, ((w - a).powi(2) + run * run + h * h).sqrt());
        c.len(&roof, WallValley, run.hypot(h));
        c.len(&roof, ShedTop, d);
        c.eq(
            "verges",
            roof.length(VergeLeft) + roof.length(VergeRight),
            (w + a) / cos(p),
        );
        c.eq("area", roof.area(), (w * d - t) / cos(p) + t / cos(q));
        c.eq("faces", roof.faces.len() as f64, 2.0);
        c.eq("top z", max_z(&roof), e + w * tan(p));
        r.add(c);
    }
    r.finish("a_plane_passes_over_the_cheek_of_a_lower_one");
}

/// MODEL-017. A main block `[0, m] x [0, n]` with eaves at `e` and an
/// overhang `o` all round, and a lower wing `[m, m + l] x [c - b, c + b]`
/// with eaves at 0, no overhang and a gable at its end. The wing's ridge
/// is `b·tan q` up, below `e`, so the whole wing roof runs under the main
/// block's eave to its wall `x = m`: each wing plane is `l x b` in plan and
/// ends at the wall in an abutment `b / cos q` long, its eave is `l` long
/// and the ridge `l`. The main roof is the hip roof of the rectangle
/// `(m + 2o) x (n + 2o)`, whole: its east eave runs on above the wing. The
/// strip `o x 2b` between the wall and the eave line is roofed twice.
#[test]
fn a_lower_roof_runs_under_the_overhang_of_a_higher_eave() {
    let mut r = Report::default();
    for (p, q, o, e, b) in [
        (45.0, 45.0, 0.5, 3.0, 2.0),
        (30.0, 40.0, 0.8, 2.5, 1.5),
        (50.0, 25.0, 0.3, 1.0, 2.0),
        (35.0, 35.0, 1.0, 4.0, 2.5),
    ] {
        let (m, n, l, c) = (6.0, 10.0, 4.0, 5.5);
        assert!(b * tan(q) < e && m + 2.0 * o < n + 2.0 * o);
        let pts = [
            (0.0, 0.0),
            (m, 0.0),
            (m, c - b),
            (m + l, c - b),
            (m + l, c + b),
            (m, c + b),
            (m, n),
            (0.0, n),
        ];
        let defs = [
            (eave(p, e), o),
            (eave(p, e), o),
            (eave(q, 0.0), 0.0),
            (gable(), 0.0),
            (eave(q, 0.0), 0.0),
            (eave(p, e), o),
            (eave(p, e), o),
            (eave(p, e), o),
        ];
        let roof = build(&pts, &defs).unwrap();
        let mut k = Case::new(format!("wing {p}/{q} o={o} e={e} b={b}"));
        let (w, d) = (m + 2.0 * o, n + 2.0 * o);
        let half = 0.5 * w;
        k.len(&roof, Eave, 2.0 * (w + d) + 2.0 * l);
        k.len(&roof, Ridge, (d - w) + l);
        k.len(
            &roof,
            Hip,
            4.0 * (2.0 * half * half + (half * tan(p)).powi(2)).sqrt(),
        );
        k.len(&roof, WallValley, 2.0 * b / cos(q));
        k.eq(
            "verges",
            roof.length(VergeLeft) + roof.length(VergeRight),
            2.0 * b / cos(q),
        );
        k.only(
            &roof,
            &[Eave, Ridge, Hip, WallValley, VergeLeft, VergeRight],
        );
        k.eq("area", roof.area(), w * d / cos(p) + 2.0 * l * b / cos(q));
        k.eq("roofed twice", roof.under_overhangs, o * 2.0 * b);
        k.eq("top z", max_z(&roof), e + half * tan(p));
        r.add(k);
    }
    r.finish("a_lower_roof_runs_under_the_overhang_of_a_higher_eave");
}

/// MODEL-017 with MODEL-023: the wing of
/// `a_lower_roof_runs_under_the_overhang_of_a_higher_eave` with eave
/// walls that lean. Each rises at `q` to `z1`, `k = z1 / tan q` in, stands
/// upright for 0.4 m, leans back out by `g` over 0.3 m and goes on at
/// `q2` from `z3 = z1 + 0.7`, `s = k - g` in. The wing's ridge,
/// `z3 + (b - s)·tan q2` up, is below `e`, so all of the wing runs under
/// the main block's eave to its wall and the main roof is whole.
///
/// Each side of the wing has a lower plane `l x k` and an upper plane
/// `l x (b - s)` in plan. The lower one starts in an eave `l` long and
/// ends on the upright face in a break line `l` long; the upper one
/// starts above the leaning face in an eave `l` long and ends in the
/// ridge. Both end on the main block's wall in an abutment and over the
/// wing's gable in a verge, `k / cos q` and `(b - s) / cos q2` long. The
/// upright and the leaning faces are no roof. Under the main block's
/// overhang lie the lower planes over `k` and the upper ones over
/// `b - s` of each half of the wing.
#[test]
fn a_lower_roof_with_walls_that_lean_runs_under_the_overhang_of_a_higher_eave() {
    use tectora_roof::{Knot, Profile};
    let mut r = Report::default();
    for (p, q, q2, o, e, b, z1, g) in [
        (45.0, 45.0, 45.0, 0.5, 4.0, 2.0, 0.5, 0.25),
        (30.0, 40.0, 25.0, 0.8, 3.5, 1.5, 0.6, 0.4),
        (50.0, 60.0, 35.0, 0.3, 3.0, 2.0, 0.9, 0.2),
        (35.0, 35.0, 35.0, 1.0, 4.0, 2.5, 0.7, 0.9),
    ] {
        let (m, n, l, c) = (6.0, 10.0, 4.0, 5.5);
        let k = z1 / tan(q);
        let s = k - g;
        let z3 = z1 + 0.7;
        assert!(s >= 0.0 && s < b && z3 + (b - s) * tan(q2) < e);
        let lean = || {
            let knots = vec![
                Knot {
                    z: 0.0,
                    slope: 1.0 / tan(q),
                },
                Knot { z: z1, slope: 0.0 },
                Knot {
                    z: z1 + 0.4,
                    slope: -g / 0.3,
                },
                Knot {
                    z: z3,
                    slope: 1.0 / tan(q2),
                },
            ];
            (Profile::new(knots).unwrap(), 0.0)
        };
        let pts = [
            (0.0, 0.0),
            (m, 0.0),
            (m, c - b),
            (m + l, c - b),
            (m + l, c + b),
            (m, c + b),
            (m, n),
            (0.0, n),
        ];
        let defs = [
            (eave(p, e), o),
            (eave(p, e), o),
            lean(),
            (gable(), 0.0),
            lean(),
            (eave(p, e), o),
            (eave(p, e), o),
            (eave(p, e), o),
        ];
        let roof = build(&pts, &defs).unwrap();
        let mut t = Case::new(format!("leaning wing {p}/{q}/{q2} o={o} z1={z1} g={g}"));
        let (w, d) = (m + 2.0 * o, n + 2.0 * o);
        let half = 0.5 * w;
        let ends = 2.0 * (k / cos(q) + (b - s) / cos(q2));
        t.len(&roof, Eave, 2.0 * (w + d) + 4.0 * l);
        t.len(&roof, Break, 2.0 * l);
        t.len(&roof, Ridge, (d - w) + l);
        t.len(
            &roof,
            Hip,
            4.0 * (2.0 * half * half + (half * tan(p)).powi(2)).sqrt(),
        );
        t.len(&roof, WallValley, ends);
        t.eq(
            "verges",
            roof.length(VergeLeft) + roof.length(VergeRight),
            ends,
        );
        t.only(
            &roof,
            &[Eave, Break, Ridge, Hip, WallValley, VergeLeft, VergeRight],
        );
        t.eq(
            "area",
            roof.area(),
            w * d / cos(p) + 2.0 * l * (k / cos(q) + (b - s) / cos(q2)),
        );
        t.eq("roofed twice", roof.under_overhangs, o * 2.0 * b);
        t.eq("top z", max_z(&roof), e + half * tan(p));
        r.add(t);
    }
    r.finish("a_lower_roof_with_walls_that_lean_runs_under_the_overhang_of_a_higher_eave");
}

/// MODEL-017 with MODEL-023, found by the review of 2026-12-15: the
/// leaning wing with a hip end that reaches the block's wall before its
/// sides have met. The block `[0, 6] x [0, 10]` has eaves at 4 at 45°
/// and an overhang of 0.5; the wing `[6, 8.2] x [3.5, 7.5]` has a 45°
/// end and sides that rise at 45° to 0.5, stand upright to 0.9, lean
/// back out by 0.25 to 1.2 and go on at 45°.
///
/// The end plane `z = 8.2 - x` is 2.2 high at the wall. Between the
/// sides it is, from each side wall, `z` in up to 0.5, 0.5 in to 0.9,
/// back out to 0.25 at 1.2 and `0.25 + (z - 1.2)` in from there: 1.25
/// at the wall, so it is still 1.5 wide there and ends on the wall's
/// face. Its plan is the sum over the four stretches of its width
/// `4 - 2·in`: `0.5·(4 + 3)/2 + 0.4·3 +
/// 0.3·(3 + 3.5)/2 + 1·(3.5 + 1.5)/2 = 6.425`. Each lower side plane is
/// a trapezoid `(2.2 + 1.7)/2 x 0.5`, each upper one the triangle
/// `1 x 1 / 2` between its start, 1 m long, and the wall. The block's
/// roof is whole, and its overhang lies over the wing's `0.5 x 4`.
#[test]
fn a_leaning_wing_with_a_hip_end_ends_on_the_higher_wall() {
    use tectora_roof::{Knot, Profile};
    let k = |z, slope| Knot { z, slope };
    let lean = || {
        let knots = vec![k(0.0, 1.0), k(0.5, 0.0), k(0.9, -0.25 / 0.3), k(1.2, 1.0)];
        (Profile::new(knots).unwrap(), 0.0)
    };
    let pts = [
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 3.5),
        (8.2, 3.5),
        (8.2, 7.5),
        (6.0, 7.5),
        (6.0, 10.0),
        (0.0, 10.0),
    ];
    let main = || (eave(45.0, 4.0), 0.5);
    let defs = [
        main(),
        main(),
        lean(),
        (eave(45.0, 0.0), 0.0),
        lean(),
        main(),
        main(),
        main(),
    ];
    let roof = build(&pts, &defs).unwrap();
    let mut t = Case::new("leaning wing with a hip end".into());
    let r2 = 2f64.sqrt();
    t.len(&roof, Ridge, 4.0);
    t.eq(
        "area",
        roof.area(),
        (77.0 + 6.425 + 2.0 * 0.975 + 2.0 * 0.5) * r2,
    );
    t.eq("roofed twice", roof.under_overhangs, 2.0);
    t.eq("top z", max_z(&roof), 7.5);
    let mut r = Report::default();
    r.add(t);
    r.finish("a_leaning_wing_with_a_hip_end_ends_on_the_higher_wall");
}

/// MODEL-017. A main block `[0, m] x [0, n]` with a gable roof (eaves at
/// `e` on the long sides, overhang `o` all round) and a bump `w` wide and
/// `d` deep in the middle of its south side, whose side walls have their
/// eaves `r` higher, the same pitch and the overhang `v`, and whose front
/// is a gable with the overhang `o`.
///
/// The south plane rises `r` over `a = r / tan p` before it is as high as
/// the bump's eaves, and `v` further before it is as high as the bump's
/// planes are over their walls. So on each side of the bump it runs to
/// the bump's wall, under the overhang, and ends there in an abutment
/// `(a + v) / cos p` long; the valley starts at the bump's eave line, `a`
/// from the main eave line, and reaches the wall line `v` further on. The
/// south eave is the main eave less the bump's width; a bump eave runs
/// from the front verge to the start of its valley, `d + a` long. Roofed
/// twice is, on each side, the strip `v` wide from the main eave line to
/// the valley: `v·a + v²/2`. Every plane has one pitch, so the area is the
/// plan of the eave outline and of what is roofed twice over `cos p`.
#[test]
fn the_valley_of_a_higher_eave_starts_under_its_overhang() {
    let mut rep = Report::default();
    for (p, o, v, r) in [
        (40.0, 0.5, 0.5, 0.6),
        (30.0, 0.4, 0.7, 0.3),
        (45.0, 0.6, 0.3, 1.0),
        (35.0, 0.0, 0.5, 0.5),
    ] {
        let (m, n, w, d, e) = (12.0, 8.0, 4.0, 2.0, 3.0);
        let x0 = 0.5 * (m - w);
        let pts = [
            (0.0, 0.0),
            (x0, 0.0),
            (x0, -d),
            (x0 + w, -d),
            (x0 + w, 0.0),
            (m, 0.0),
            (m, n),
            (0.0, n),
        ];
        let defs = [
            (eave(p, e), o),
            (eave(p, e + r), v),
            (gable(), o),
            (eave(p, e + r), v),
            (eave(p, e), o),
            (gable(), o),
            (eave(p, e), o),
            (gable(), o),
        ];
        let roof = build(&pts, &defs).unwrap();
        let mut k = Case::new(format!("bump {p} o={o} v={v} r={r}"));
        let a = r / tan(p);
        // The bump's ridge stays below the main one and its valleys end
        // before the main ridge.
        assert!(r + (0.5 * w + v) * tan(p) < (0.5 * n + o) * tan(p));
        k.len(
            &roof,
            Eave,
            (m + 2.0 * o) + (m + 2.0 * o - w) + 2.0 * (d + a),
        );
        k.len(&roof, WallValley, 2.0 * (a + v) / cos(p));
        let twice = 2.0 * (v * a + 0.5 * v * v);
        k.eq("roofed twice", roof.under_overhangs, twice);
        let plan = (m + 2.0 * o) * (n + 2.0 * o) + (w + 2.0 * v) * d;
        k.eq("area", roof.area(), (plan + twice) / cos(p));
        k.only(
            &roof,
            &[Eave, Ridge, Valley, WallValley, VergeLeft, VergeRight],
        );
        rep.add(k);
    }
    rep.finish("the_valley_of_a_higher_eave_starts_under_its_overhang");
}

/// MODEL-013. Two 45° planes whose eaves `(0, 0) (m/2, -c) (m, 0)` meet
/// at a slight outside corner, against a back wall `(m, d + a)
/// (m/2 + s, d - c + t) (0, d + b)` that is parallel to them but for `a`,
/// `b`, `s` and `t`, a few hundredths of a millimetre to half a
/// millimetre: each plane reaches its half of the back wall nearly
/// parallel to it, and where a corner of the front then is, is known only
/// along the two lines (the roof of a ring round a tower drawn to four
/// decimals stopped there).
///
/// The planes end at the wall and cover the outline: the area is its plan
/// over `cos 45°`, the eaves are whole and the roof is highest where the
/// outline is furthest from an eave line. With `s = t = 0` the hip runs
/// straight from the corner of the eaves to the corner of the back wall,
/// `d` in plan, and rises by that corner's distance from an eave line,
/// `(m/2)·d / L` with `L` the length of an eave; the planes' other edges
/// are the two halves of the back wall and the side walls, whatever kind
/// a line that rises by a fraction of a millimetre has.
#[test]
fn planes_reach_an_upright_face_nearly_parallel_to_them() {
    let mut r = Report::default();
    for (a, b, s, t) in [
        (1e-4, 7e-5, 0.0, 0.0),
        (5e-4, 4e-4, 0.0, 0.0),
        (3e-4, 0.0, 0.0, 0.0),
        (0.0, 0.0, 0.0, 0.0),
        (1e-4, 7e-5, 8e-5, -5e-5),
        (0.0, 0.0, -1e-4, 1e-4),
        (2e-4, -1e-4, 5e-5, 5e-5),
        (-3e-5, 6e-5, -2e-5, -9e-5),
    ] {
        let (m, d, c, e): (f64, f64, f64, f64) = (10.0, 4.0, 0.4, 3.0);
        let h = 0.5 * m;
        let len = h.hypot(c);
        let pts = [
            (0.0, 0.0),
            (h, -c),
            (m, 0.0),
            (m, d + a),
            (h + s, d - c + t),
            (0.0, d + b),
        ];
        let defs = [
            (eave(45.0, e), 0.0),
            (eave(45.0, e), 0.0),
            (gable(), 0.0),
            (gable(), 0.0),
            (gable(), 0.0),
            (gable(), 0.0),
        ];
        let mut k = Case::new(format!("back wall off by {a}, {b}, {s}, {t}"));
        match build(&pts, &defs) {
            Ok(roof) => {
                let n = pts.len();
                let plan = 0.5
                    * (0..n)
                        .map(|i| {
                            let (p, q) = (pts[i], pts[(i + 1) % n]);
                            p.0 * q.1 - p.1 * q.0
                        })
                        .sum::<f64>();
                k.eq("area", roof.area(), plan / cos(45.0));
                k.len(&roof, Eave, 2.0 * len);
                // The distances of the back wall's corners from the eave
                // line they are over.
                let (east, west) = (h * (d + a) / len, h * (d + b) / len);
                let mid_east = (h * (d + t) - c * s) / len;
                let mid_west = (h * (d + t) + c * s) / len;
                k.eq(
                    "top z",
                    max_z(&roof),
                    e + east.max(west).max(mid_east.max(mid_west)),
                );
                if s == 0.0 && t == 0.0 {
                    k.len(&roof, Hip, d.hypot(h * d / len));
                    k.eq(
                        "at upright faces",
                        roof.length(ShedTop) + roof.length(VergeOblique) + roof.length(WallValley),
                        h.hypot(c + a) + h.hypot(c + b) + (d + a).hypot(east) + (d + b).hypot(west),
                    );
                }
            }
            Err(e) => k.errors.push(format!("{e:?}")),
        }
        r.add(k);
    }
    r.finish("planes_reach_an_upright_face_nearly_parallel_to_them");
}

/// MODEL-013. Half a ring round a tower: 45° planes from the outer
/// corners (radius `ro`, every `step` degrees) against the upright inner
/// wall (radius `ri`), closed by two gables, with every corner written
/// to four decimals as a drawing has it. Each plane reaches the inner wall
/// parallel to it but for the rounding, at both of its ends and at its
/// hips nearly at once.
///
/// Every plane ends at the inner wall, so the planes cover the outline:
/// the area is its plan over `cos 45°`, the eaves are the outer sides, and
/// the roof is as high as the inner wall is far from the eave lines,
/// `(ro - ri)·cos(step/2)` but for the rounding.
#[test]
fn a_ring_drawn_to_four_decimals() {
    let mut r = Report::default();
    let mut rng = Rng(0x51ab_17c3_9d2e_4f01);
    let mut cases = vec![
        (4.0f64, 3.0f64, 30.0f64, 0.0, 0.0),
        (4.04, 3.19, 20.0, 12.1, -0.3),
        (5.5, 5.0, 22.5, 1.37, 2.91),
        (3.3, 1.7, 36.0, -4.2, 7.7),
        (6.0, 5.2, 15.0, 0.33, 0.77),
    ];
    for _ in 0..400 {
        let ro = 2.0 + 5.0 * rng.unit();
        let ri = ro - 0.3 - (ro - 1.0) * 0.6 * rng.unit();
        let step = rng.pick(&[15.0, 18.0, 20.0, 22.5, 30.0, 36.0, 45.0]);
        cases.push((
            (ro * 100.0).round() / 100.0,
            (ri * 100.0).round() / 100.0,
            step,
            (20.0 * rng.unit() - 10.0).round(),
            (20.0 * rng.unit() - 10.0).round(),
        ));
    }
    for (ro, ri, step, cx, cy) in cases {
        let n = (180.0 / step).round() as usize;
        let round = |v: f64| (v * 1e4).round() / 1e4;
        let at = |rad: f64, i: usize| {
            let a = (-90.0 + step * i as f64).to_radians();
            (round(cx + rad * a.cos()), round(cy + rad * a.sin()))
        };
        let mut pts: Vec<(f64, f64)> = (0..=n).map(|i| at(ro, i)).collect();
        pts.extend((0..=n).rev().map(|i| at(ri, i)));
        let mut defs = vec![(eave(45.0, 3.0), 0.0); n];
        defs.extend(vec![(gable(), 0.0); n + 2]);
        let mut k = Case::new(format!("ring {ro}/{ri} every {step}° round {cx}, {cy}"));
        match build(&pts, &defs) {
            Ok(roof) => {
                let m = pts.len();
                let plan = 0.5
                    * (0..m)
                        .map(|i| {
                            let (p, q) = (pts[i], pts[(i + 1) % m]);
                            p.0 * q.1 - p.1 * q.0
                        })
                        .sum::<f64>();
                k.eq("area", roof.area(), plan / cos(45.0));
                let eaves: f64 = (0..n)
                    .map(|i| (pts[i + 1].0 - pts[i].0).hypot(pts[i + 1].1 - pts[i].1))
                    .sum();
                k.len(&roof, Eave, eaves);
                let top = 3.0 + (ro - ri) * cos(0.5 * step);
                if (max_z(&roof) - top).abs() > 5e-4 {
                    k.errors
                        .push(format!("top z={:.6} want {top:.6}", max_z(&roof)));
                }
            }
            Err(e) => k.errors.push(format!("{e:?}")),
        }
        r.add(k);
    }
    r.finish("a_ring_drawn_to_four_decimals");
}

/// MODEL-008. Two walls in line seen from the north, the second a metre
/// further in with its eave a metre higher: the 45° plane of the first is
/// over the second wall's line exactly at that wall's eave height. There
/// it ends on the 30° plane that starts; the line between them is a break
/// as long as the first wall, and the eave of the second is its own wall
/// only. The rest stands upright.
#[test]
fn a_plane_that_ends_where_another_starts_leaves_a_break_not_an_eave() {
    let pts = [
        (4.0, 0.0),
        (10.0, 0.0),
        (10.0, 5.0),
        (8.0, 5.0),
        (8.0, 4.0),
        (4.0, 4.0),
    ];
    let defs = [
        (gable(), 0.0),
        (gable(), 0.0),
        (eave(45.0, 3.0), 0.0),
        (gable(), 0.0),
        (eave(30.0, 4.0), 0.0),
        (gable(), 0.0),
    ];
    let roof = build(&pts, &defs).unwrap();
    let mut k = Case::new("break at an eave".to_string());
    k.len(&roof, Break, 2.0);
    k.len(&roof, Eave, 2.0 + 4.0);
    k.eq(
        "area",
        roof.area(),
        2.0 * 1.0 / cos(45.0) + (6.0 * 4.0) / cos(30.0),
    );
    let mut rep = Report::default();
    rep.add(k);
    rep.finish("a_plane_that_ends_where_another_starts_leaves_a_break_not_an_eave");
}

/// MODEL-008: a plane that reaches the line of a gable goes on over its
/// top. South `z = y` and north `z = 6 - y` at 45 degrees, the west wall at
/// `x = -1` rising 1 in 2: `z = (x + 1) / 2`. The west plane reaches the
/// gable's line `x = 0` at height 0.5, where the south plane has come to
/// `y = 0.5`; from there it goes on east and meets the south plane on
/// `(x + 1) / 2 = y`, up to the ridge `y = 3` at `(5, 3, 3)`, and the north
/// plane from `(-1, 6, 0)` to that point. Its lower edge on the gable is
/// the stretch `x = 0`, `y` from 0.5 to 2, at height 0.5.
#[test]
fn a_plane_that_reaches_the_line_of_a_gable_goes_on_over_it() {
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 6.0),
        (-1.0, 6.0),
        (-1.0, 2.0),
        (0.0, 2.0),
    ];
    let low = 0.5f64.atan().to_degrees();
    let defs = [
        (eave(45.0, 0.0), 0.0),
        (gable(), 0.0),
        (eave(45.0, 0.0), 0.0),
        (eave(low, 0.0), 0.0),
        (gable(), 0.0),
        (gable(), 0.0),
    ];
    let roof = build(&pts, &defs).unwrap();
    let mut k = Case::new("a plane over a gable".to_string());
    k.len(&roof, Eave, 10.0 + 11.0 + 4.0 + 1.5);
    k.len(&roof, Ridge, 5.0);
    k.len(&roof, Hip, 37.5f64.sqrt() + 54.0f64.sqrt());
    k.len(&roof, Valley, 0.0);
    k.len(&roof, WallValley, 0.0);
    k.len(&roof, ShedTop, 0.0);
    k.len(&roof, Break, 0.0);
    k.eq(
        "verges",
        roof.length(VergeLeft) + roof.length(VergeRight),
        1.25f64.sqrt() + 0.5f64.sqrt() + 2.0 * 18.0f64.sqrt(),
    );
    // Plan areas by the shoelace formula: west 16.25, south 23.75, north 24;
    // together the outline's 64.
    k.eq(
        "area",
        roof.area(),
        16.25 * 1.25f64.sqrt() + (23.75 + 24.0) * 2.0f64.sqrt(),
    );
    let mut rep = Report::default();
    rep.add(k);
    rep.finish("a_plane_that_reaches_the_line_of_a_gable_goes_on_over_it");
}

/// MODEL-008: a plane whose wall has priority ends on the gable whose
/// line it reaches. The house of the test above with priority on the west
/// wall: its plane `z = (x + 1) / 2` reaches `x = 0` at height 0.5 and ends
/// there, level against the gable's face, which goes on north along
/// `x = 0`. The west plane meets the north plane `z = 6 - y` in the hip
/// from `(-1, 6, 0)` to `(0, 5.5, 0.5)`, `sqrt(1.5)`, so it ends on the
/// face from `y = 2` to 5.5: a wall front of 3.5. In plan it is the
/// trapezium `(-1, 2) (0, 2) (0, 5.5) (-1, 6)`, 3.75. East of `x = 0`
/// stands the gable roof of 10 by 6: ridge 10; its south plane ends over
/// `x = 0` from the eave to the ridge, `3 * sqrt(2)`, its north plane from
/// the ridge down to the west plane's top, `2.5 * sqrt(2)`; with the east
/// gable's `6 * sqrt(2)` and the west plane's verge over the stub gable,
/// `sqrt(1.25)`. Eaves 10, 11 and 4. Plan: south 30, north 30 and the
/// triangle beyond `x = 0` above the hip, 0.25.
#[test]
fn a_plane_with_priority_ends_on_the_gable_whose_line_it_reaches() {
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 6.0),
        (-1.0, 6.0),
        (-1.0, 2.0),
        (0.0, 2.0),
    ];
    let low = 0.5f64.atan().to_degrees();
    let defs = [
        (eave(45.0, 0.0), 0.0),
        (gable(), 0.0),
        (eave(45.0, 0.0), 0.0),
        (eave(low, 0.0), 0.0),
        (gable(), 0.0),
        (gable(), 0.0),
    ];
    let mut ws = walls(&pts, &defs);
    ws[3].yields = true;
    let roof = tectora_roof::roof(&ws).unwrap();
    let mut k = Case::new("a plane with priority at a gable".to_string());
    k.len(&roof, Eave, 10.0 + 11.0 + 4.0);
    k.len(&roof, Ridge, 10.0);
    k.len(&roof, Hip, 1.5f64.sqrt());
    k.len(&roof, WallFront, 3.5);
    for kind in [Valley, WallValley, ShedTop, Break] {
        k.len(&roof, kind, 0.0);
    }
    k.eq(
        "verges",
        roof.length(VergeLeft) + roof.length(VergeRight),
        1.25f64.sqrt() + 11.5 * 2.0f64.sqrt(),
    );
    k.eq(
        "area",
        roof.area(),
        3.75 * 1.25f64.sqrt() + 60.25 * 2.0f64.sqrt(),
    );
    let mut rep = Report::default();
    rep.add(k);
    rep.finish("a_plane_with_priority_ends_on_the_gable_whose_line_it_reaches");
}

/// MODEL-008: a plane with priority ends on an upright face in its line
/// only where other planes roof what lies beyond the face. A shed roof,
/// `x` 0 to 5 by `y` 1 to 3: its one plane rises 30 degrees from the east
/// eave (overhang 0.5) and has priority. The south side is two gables in
/// line, overhang 0.5 west of `x = 4` and 0.3 east of it, so the eave
/// outline has a jog of 0.2 at `x = 4`: an upright face in the line of
/// nothing but the plane's own way up. Nothing else could roof the house
/// beyond it, so the plane goes on as without priority: plan 1.5 by 2.3
/// and 4.3 by 2.5 (west overhang 0.3), `14.2 / cos 30`. Its level lower
/// edges are the eave, 2.3, and the jog, 0.2, where the strip under the
/// wider overhang starts higher up the plane.
///
/// Two more outlines of the same kind (a reviewer's, 2026-12-15) must
/// give a roof that passes its own check (MODEL-014).
#[test]
fn a_plane_with_priority_goes_on_where_nothing_else_roofs_beyond_the_gable() {
    let pts = [(0.0, 1.0), (4.0, 1.0), (5.0, 1.0), (5.0, 3.0), (0.0, 3.0)];
    let defs = [
        (gable(), 0.5),
        (gable(), 0.3),
        (eave(30.0, 3.0), 0.5),
        (gable(), 0.0),
        (gable(), 0.3),
    ];
    let mut rep = Report::default();
    for priority in [false, true] {
        let mut ws = walls(&pts, &defs);
        ws[2].yields = priority;
        let roof = tectora_roof::roof(&ws).unwrap();
        let mut k = Case::new(format!("shed, priority {priority}"));
        k.eq("area", roof.area(), 14.2 / cos(30.0));
        k.len(&roof, Eave, 2.3 + 0.2);
        k.len(&roof, WallFront, 0.0);
        rep.add(k);
    }
    rep.finish("a_plane_with_priority_goes_on_where_nothing_else_roofs_beyond_the_gable");

    let pts = [
        (3.0, 0.0),
        (7.0, 0.0),
        (7.0, 7.0),
        (5.0, 7.0),
        (5.0, 6.0),
        (3.0, 6.0),
    ];
    let defs = [
        (gable(), 0.0),
        (gable(), 0.0),
        (gable(), 0.0),
        (gable(), 0.0),
        (eave(30.0, 2.0), 0.0),
        (eave(45.0, 3.0), 0.0),
    ];
    let mut ws = walls(&pts, &defs);
    ws[5].yields = true;
    tectora_roof::roof(&ws).expect("the plane goes on");

    let pts = [
        (0.0, 6.0),
        (4.0, 6.0),
        (4.0, 4.0),
        (7.0, 4.0),
        (7.0, 8.0),
        (4.0, 8.0),
        (0.0, 8.0),
    ];
    let defs = [
        (gable(), 0.0),
        (eave(60.0, 2.0), 0.0),
        (eave(30.0, 2.0), 0.0),
        (gable(), 0.0),
        (eave(60.0, 3.0), 0.0),
        (gable(), 0.0),
        (gable(), 0.0),
    ];
    let mut ws = walls(&pts, &defs);
    ws[2].yields = true;
    tectora_roof::roof(&ws).expect("the plane goes on");
}

/// MODEL-023: a gable that leans outward from its eave line carries the
/// planes beside it out with it. A house 3.7 by 5 with eaves at 45
/// degrees from height 0 on its long sides, an upright gable at the back
/// and a front gable at 115 degrees: it comes out `tan 25` per metre of
/// height. The ridge is over the middle at 1.85 and runs from the back to
/// `1.85 tan 25` in front of the front wall. The front verges run from
/// the front corners to the ridge's end, 1.85 across, 1.85 up and
/// `1.85 tan 25` out, and are oblique; the back ones are `1.85 sqrt(2)`.
/// The eaves stay 5 each. Each plane's plan is 1.85 by 5 and a triangle
/// 1.85 by `1.85 tan 25`.
#[test]
fn a_gable_that_leans_outward_from_its_eave_line_carries_its_planes_out() {
    let lean = tectora_roof::Profile::new(vec![tectora_roof::Knot {
        z: 0.0,
        slope: 1.0 / tan(115.0),
    }])
    .unwrap();
    let pts = [(0.0, 0.0), (3.7, 0.0), (3.7, 5.0), (0.0, 5.0)];
    let defs = [
        (lean, 0.0),
        (eave(45.0, 0.0), 0.0),
        (gable(), 0.0),
        (eave(45.0, 0.0), 0.0),
    ];
    let mut rep = Report::default();
    for start in 0..4 {
        let mut ws = walls(&pts, &defs);
        ws[0].eave_wall = false;
        ws.rotate_left(start);
        let roof = tectora_roof::roof(&ws).unwrap();
        let out = 1.85 * tan(25.0);
        let mut k = Case::new(format!("leaning gable from wall {start}"));
        k.len(&roof, Eave, 10.0);
        k.len(&roof, Ridge, 5.0 + out);
        k.len(
            &roof,
            VergeOblique,
            2.0 * (2.0 * 1.85 * 1.85 + out * out).sqrt(),
        );
        k.eq(
            "back verges",
            roof.length(VergeLeft) + roof.length(VergeRight),
            2.0 * 1.85 * 2f64.sqrt(),
        );
        k.only(&roof, &[Eave, Ridge, VergeOblique, VergeLeft, VergeRight]);
        k.eq(
            "area",
            roof.area(),
            2.0 * (1.85 * 5.0 + 0.5 * 1.85 * out) * 2f64.sqrt(),
        );
        rep.add(k);
    }
    rep.finish("a_gable_that_leans_outward_from_its_eave_line_carries_its_planes_out");
}

/// MODEL-023, MODEL-007: a lean from the eave line is its own wall's; a
/// gable in line with it that is typed upright stays upright (a
/// reviewer's input, 2026-12-15). A gable house 10 by 6 at 45 degrees
/// from 0 whose east gable is two walls: the south half leans at 115
/// degrees, the north half stands. Only the south plane runs out with the
/// lean: by `3 tan 25` at the ridge, a triangle of plan `4.5 tan 25`. Its
/// verge there is oblique, 3 across, 3 up and `3 tan 25` out; the north
/// plane's is `3 sqrt(2)` as the two in the west.
#[test]
fn a_lean_from_the_eave_line_is_not_taken_by_the_gable_in_line_with_it() {
    let lean = tectora_roof::Profile::new(vec![tectora_roof::Knot {
        z: 0.0,
        slope: 1.0 / tan(115.0),
    }])
    .unwrap();
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 3.0),
        (10.0, 6.0),
        (0.0, 6.0),
    ];
    let defs = [
        (eave(45.0, 0.0), 0.0),
        (lean, 0.0),
        (gable(), 0.0),
        (eave(45.0, 0.0), 0.0),
        (gable(), 0.0),
    ];
    let mut ws = walls(&pts, &defs);
    ws[1].eave_wall = false;
    let roof = tectora_roof::roof(&ws).unwrap();
    let t = tan(25.0);
    let mut k = Case::new("half a gable leans".to_string());
    k.eq("area", roof.area(), (60.0 + 4.5 * t) * 2f64.sqrt());
    k.len(&roof, VergeOblique, (18.0 + 9.0 * t * t).sqrt());
    k.eq(
        "verges",
        roof.length(VergeLeft) + roof.length(VergeRight),
        9.0 * 2f64.sqrt(),
    );
    k.len(&roof, Eave, 20.0);
    let mut rep = Report::default();
    rep.add(k);
    rep.finish("a_lean_from_the_eave_line_is_not_taken_by_the_gable_in_line_with_it");
}

/// MODEL-002: a courtyard the overhangs close is roofed round. A house
/// 12 by 12 with a yard 4 by 4 in its middle, open to the east through a
/// mouth `w` wide; every wall an eave at `p` from height 0 with overhang
/// 0.5. A mouth up to 1 wide closes under its two overhangs: the eave
/// outline is the square 13 by 13 and, round the yard, the square 3 by 3.
/// The roof between them is 5 wide, so its ridge runs 2.5 in from both: a
/// square 8 by 8, 32 long. Four hips from the outer corners and four
/// valleys from the yard's corners, each `2.5 sqrt(2)` in plan and rising
/// `2.5 tan p`. Eaves 52 and 12. Plan 169 less 9.
#[test]
fn a_courtyard_the_overhangs_close_is_roofed_round() {
    let mut rep = Report::default();
    for w in [0.2, 0.6, 1.0] {
        for p in [45.0, 30.0] {
            let (a, b) = (6.0 - w / 2.0, 6.0 + w / 2.0);
            let pts = [
                (0.0, 0.0),
                (12.0, 0.0),
                (12.0, a),
                (8.0, a),
                (8.0, 4.0),
                (4.0, 4.0),
                (4.0, 8.0),
                (8.0, 8.0),
                (8.0, b),
                (12.0, b),
                (12.0, 12.0),
                (0.0, 12.0),
            ];
            for start in 0..pts.len() {
                let mut turned = pts.to_vec();
                turned.rotate_left(start);
                let roof = match build(&turned, &[(eave(p, 0.0), 0.5)]) {
                    Ok(r) => r,
                    Err(e) => panic!("mouth {w} at {p} from wall {start}: {e:?}"),
                };
                let mut k = Case::new(format!("mouth {w} at {p} from wall {start}"));
                let slant = (12.5 + (2.5 * tan(p)).powi(2)).sqrt();
                k.len(&roof, Eave, 64.0);
                k.len(&roof, Ridge, 32.0);
                k.len(&roof, Hip, 4.0 * slant);
                k.len(&roof, Valley, 4.0 * slant);
                k.only(&roof, &[Eave, Ridge, Hip, Valley]);
                k.eq("area", roof.area(), 160.0 / cos(p));
                k.eq("courtyards", roof.courtyards.len() as f64, 1.0);
                rep.add(k);
            }
        }
    }
    rep.finish("a_courtyard_the_overhangs_close_is_roofed_round");
}

/// MODEL-002, MODEL-014: a courtyard with gables. The house of
/// `a_courtyard_the_overhangs_close_is_roofed_round` at 30 degrees. With
/// gables on three walls that leave a plane over every part of the plan
/// (a reviewer's inputs, 2026-12-15: the fronts then meet along stretches
/// of two sides and part in two) the roof covers the plan between the
/// outline and the courtyard, 160. With gables on the south wall, the
/// lower east wall and the yard's lower east wall, the block south of the
/// mouth has no plane at all (the mouth's own wall has no eave left): it
/// is refused as the courtyard it is.
#[test]
fn a_courtyard_whose_roof_does_not_come_out_is_refused_by_name() {
    let pts = [
        (0.0, 0.0),
        (12.0, 0.0),
        (12.0, 5.7),
        (8.0, 5.7),
        (8.0, 4.0),
        (4.0, 4.0),
        (4.0, 8.0),
        (8.0, 8.0),
        (8.0, 6.3),
        (12.0, 6.3),
        (12.0, 12.0),
        (0.0, 12.0),
    ];
    let with = |gables: &[usize]| {
        let defs: Vec<_> = (0..12)
            .map(|i| {
                if gables.contains(&i) {
                    (gable(), 0.5)
                } else {
                    (eave(30.0, 0.0), 0.5)
                }
            })
            .collect();
        build(&pts, &defs)
    };
    for gables in [[0, 1, 7], [1, 4, 7]] {
        let roof = with(&gables).unwrap_or_else(|e| panic!("gables {gables:?}: {e:?}"));
        assert_eq!(roof.courtyards.len(), 1, "gables {gables:?}");
        let want = 160.0 / cos(30.0);
        assert!(
            (roof.area() - want).abs() <= 1e-6,
            "gables {gables:?}: area {}",
            roof.area()
        );
    }
    assert!(matches!(
        with(&[0, 1, 3]),
        Err(tectora_roof::RoofError::Courtyard)
    ));
}

/// MODEL-008, MODEL-017: a plane with priority ends on the face of a
/// gable under whose verge it runs. A house, `x` 2 to 14 by `y` 0 to 12,
/// eaves south and north at 45 degrees from height 4 (ridge over `y = 6`
/// at 10), has a wing to the west, `x` -4 to 2 by `y` 6 to 12, under the
/// same north plane, with an eave on its south wall as far as `x = 0.5`
/// (ridge over `y = 9` at 7). From `(0.5, 6)` a wall with priority runs
/// south to `(0.5, 3)`, a gable east to `(2, 3)`, and the house's west
/// gable, with an overhang of 1, south to `(2, 0)`.
///
/// The verge of the house runs along `x = 1`: south plane from the eave to
/// the ridge, `6 * sqrt(2)`, north plane from the ridge down to the wing's
/// ridge, `3 * sqrt(2)`. Under it the wall with priority's plane,
/// `z = 4 + (x - 0.5)`, runs to the gable's line `x = 2` at height 5.5 and
/// ends there against the face, which goes on north as a cheek: a wall
/// front from `y = 3` to the valley with the wing's south plane
/// `z = 4 + (y - 6)`, which runs from `(0.5, 6, 4)` to `(2, 7.5, 5.5)`
/// (`1.5 * sqrt(3)`): 4.5. The wing's south plane ends on the cheek from
/// there up to its ridge at `(2, 9, 7)`: `1.5 * sqrt(2)`. The wing's ridge
/// is a line as far as the verge, `x` -4 to 1; beyond, the plane comes up
/// under the north plane, which goes on over it.
///
/// Eaves: 13 south (from the verge), 18 north, 4.5 and 3. Ridge 13 and 5.
/// Verges: the two along `x = 1`, the east gable `12 * sqrt(2)`, the
/// wing's gable `6 * sqrt(2)`, the plane with priority over its stub gable
/// `1.5 * sqrt(2)`. Plan: house 13 by 12, wing 5 by 6 west of the verge,
/// under the verge the strip `x` 1 to 2 by `y` 3 to 9, and the plane with
/// priority west of it, 0.5 by 3: `193.5 * sqrt(2)`, of which 6 in plan
/// lie under the overhang.
#[test]
fn a_plane_with_priority_ends_on_the_gable_under_whose_verge_it_runs() {
    let e = eave(45.0, 4.0);
    let pts = [
        (2.0, 0.0),
        (14.0, 0.0),
        (14.0, 12.0),
        (-4.0, 12.0),
        (-4.0, 6.0),
        (0.5, 6.0),
        (0.5, 3.0),
        (2.0, 3.0),
    ];
    let defs = [
        (e.clone(), 0.0),
        (gable(), 0.0),
        (e.clone(), 0.0),
        (gable(), 0.0),
        (e.clone(), 0.0),
        (e, 0.0),
        (gable(), 0.0),
        (gable(), 1.0),
    ];
    let mut ws = walls(&pts, &defs);
    ws[5].yields = true;
    let roof = tectora_roof::roof(&ws).unwrap();
    let r2 = 2.0f64.sqrt();
    let mut k = Case::new("a plane with priority under a verge".to_string());
    k.len(&roof, Eave, 13.0 + 18.0 + 4.5 + 3.0);
    k.len(&roof, Ridge, 13.0 + 5.0);
    k.len(&roof, Valley, 1.5 * 3.0f64.sqrt());
    k.len(&roof, WallFront, 4.5);
    k.len(&roof, WallValley, 1.5 * r2);
    for kind in [Hip, ShedTop, Break] {
        k.len(&roof, kind, 0.0);
    }
    k.eq(
        "verges",
        roof.length(VergeLeft) + roof.length(VergeRight),
        28.5 * r2,
    );
    k.eq("area", roof.area(), 193.5 * r2);
    k.eq("under overhangs", roof.under_overhangs, 6.0);
    let mut rep = Report::default();
    rep.add(k);
    rep.finish("a_plane_with_priority_ends_on_the_gable_under_whose_verge_it_runs");
}

/// MODEL-008, MODEL-010: the outline of the test above, the west plane
/// turning to 45 degrees at height 0.5, where it reaches the gable's line.
/// At that height its edge lies on `x = 0` from the south plane (`y = 0.5`)
/// to the north plane (`y = 5.5`): over the gable (`y` up to 2) it is the
/// plane's lower edge, an eave; beyond it is the plane's own break. Above,
/// `z = 0.5 + x` meets the south plane on `y = x + 0.5` and the north plane
/// on `y = 5.5 - x`, both up to the ridge at `(2.5, 3, 3)`.
#[test]
fn a_break_at_the_height_a_plane_passes_over_a_gable_is_not_counted_on_the_gable() {
    let pts = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 6.0),
        (-1.0, 6.0),
        (-1.0, 2.0),
        (0.0, 2.0),
    ];
    let low = 0.5f64.atan().to_degrees();
    let defs = [
        (eave(45.0, 0.0), 0.0),
        (gable(), 0.0),
        (eave(45.0, 0.0), 0.0),
        (broken(low, 0.0, &[(0.5, 45.0)]), 0.0),
        (gable(), 0.0),
        (gable(), 0.0),
    ];
    let roof = build(&pts, &defs).unwrap();
    let mut k = Case::new("a break beside a gable's top".to_string());
    k.len(&roof, Eave, 10.0 + 11.0 + 4.0 + 1.5);
    k.len(&roof, Break, 3.5);
    k.len(&roof, Ridge, 7.5);
    // Plan areas: west below the break 3.75, above it 6.25, south 26.875,
    // north 27.125; together the outline's 64.
    k.eq(
        "area",
        roof.area(),
        3.75 * 1.25f64.sqrt() + (6.25 + 26.875 + 27.125) * 2.0f64.sqrt(),
    );
    let mut rep = Report::default();
    rep.add(k);
    rep.finish("a_break_at_the_height_a_plane_passes_over_a_gable_is_not_counted_on_the_gable");
}

/// Two eaves at 45° from height 0, the north one a centimetre or less out
/// of parallel: walls `y = 0` and `y = 10 + m·x`, gables at `x = 0` and
/// `x = 20`. The planes are `z = y` and `z = (10 + m·x − y)/s` with
/// `s = √(1 + m²)`, so they meet in `y = z = (10 + m·x)/(1 + s)`: a line
/// from `x = 0` to `x = 20` that rises `20·m/(1 + s)` and is
/// `√(20² + 2·(20·m/(1 + s))²)` long. Rising up to 5 mm it is a ridge
/// (MODEL-010); rising 5 cm it is a hip.
#[test]
fn a_ridge_between_eaves_a_centimetre_out_of_parallel() {
    let mut r = Report::default();
    for (off, ridge) in [(0.004, true), (0.008, true), (-0.009, true), (0.1, false)] {
        let m: f64 = off / 20.0;
        let s = (1.0 + m * m).sqrt();
        let rise = 20.0 * m / (1.0 + s);
        let len = (400.0 + 2.0 * rise * rise).sqrt();
        let pts = [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0 + off), (0.0, 10.0)];
        let roof = build(&pts, &[(eave(45.0, 0.0), 0.0), (gable(), 0.0)]).unwrap();
        let mut c = Case::new(format!("north corner off by {off}"));
        c.len(&roof, Ridge, if ridge { len } else { 0.0 });
        c.len(&roof, Hip, if ridge { 0.0 } else { len });
        c.eq("top", max_z(&roof), (10.0 + off.max(0.0)) / (1.0 + s));
        r.add(c);
    }
    r.finish("a_ridge_between_eaves_a_centimetre_out_of_parallel");
}

/// A wall that leans outward (MODEL-023). On a rectangle every wall is a
/// plane at `α1` up to `rise` above the eave, `k = rise/tan α1` in; then
/// it stands upright for 1 m, leans back out by `back` over 0.5 m, and
/// from there a hip roof at `α2` covers the rectangle that lies
/// `k2 = k - back` in from the eaves.
///
/// The lower planes end on the upright face in break lines round the
/// rectangle `k` in. The upright and the leaning faces are no roof: no
/// area, and no line where they meet each other. The upper planes start
/// above the leaning faces in eaves round the rectangle `k2` in, so the
/// eaves are those of both rectangles. The lower hips have plan length
/// `k·√2` and rise `rise`; the upper roof is the hip roof of its
/// rectangle. In plan the upper planes lie over the lower ones on the
/// ring between `k2` and `k`.
#[test]
fn a_wall_that_leans_outward_carries_the_roof_above_it_back_out() {
    use tectora_roof::{Knot, Profile};
    let mut r = Report::default();
    for (w, d) in [(10.0, 6.0), (12.0, 9.0)] {
        for (a1, a2) in [(45.0, 45.0), (60.0, 30.0), (30.0, 38.0)] {
            for (rise, back) in [(1.0, 0.5), (1.0, 0.25), (0.6, 0.3)] {
                for ov in [0.0, 0.4] {
                    let e = 3.0;
                    let k = rise / tan(a1);
                    if back > k {
                        continue;
                    }
                    let k2 = k - back;
                    let profile = Profile::new(vec![
                        Knot {
                            z: e,
                            slope: 1.0 / tan(a1),
                        },
                        Knot {
                            z: e + rise,
                            slope: 0.0,
                        },
                        Knot {
                            z: e + rise + 1.0,
                            slope: -back / 0.5,
                        },
                        Knot {
                            z: e + rise + 1.5,
                            slope: 1.0 / tan(a2),
                        },
                    ])
                    .unwrap();
                    let roof = build(&rect(w, d), &[(profile, ov)]).unwrap();
                    let (ww, dd) = (w + 2.0 * ov, d + 2.0 * ov);
                    let (w1, d1) = (ww - 2.0 * k, dd - 2.0 * k);
                    let (w2, d2) = (ww - 2.0 * k2, dd - 2.0 * k2);
                    let h2 = d2 / 2.0 * tan(a2);
                    let mut c = Case::new(format!(
                        "leaning {w}x{d} a={a1}/{a2} rise={rise} back={back} o={ov}"
                    ));
                    c.len(&roof, Break, 2.0 * (w1 + d1));
                    c.len(&roof, Eave, 2.0 * (ww + dd) + 2.0 * (w2 + d2));
                    c.len(&roof, Ridge, w2 - d2);
                    let lower = 4.0 * (k * 2f64.sqrt()).hypot(rise);
                    let upper = 4.0 * (d2 / 2.0 * 2f64.sqrt()).hypot(h2);
                    c.len(&roof, Hip, lower + upper);
                    c.only(&roof, &[Break, Eave, Ridge, Hip]);
                    c.eq(
                        "area",
                        roof.area(),
                        (ww * dd - w1 * d1) / cos(a1) + w2 * d2 / cos(a2),
                    );
                    c.eq("faces", roof.faces.len() as f64, 8.0);
                    c.eq("ridge z", max_z(&roof), e + rise + 1.5 + h2);
                    r.add(c);
                }
            }
        }
    }
    r.finish("a_wall_that_leans_outward_carries_the_roof_above_it_back_out");
}

/// A wall leans outward only where the sweep can follow it (MODEL-023):
/// while the roof is one piece and every wall still has its face. Where a
/// leaning wall would grow into a part that has split off, or past a wall
/// that has already closed, the roof is refused by name; so is a wall
/// that leans outward and itself stands back behind the overhang of its
/// higher eave (MODEL-017).
#[test]
fn a_wall_that_leans_outward_is_refused_where_the_sweep_cannot_follow_it() {
    use tectora_roof::{Knot, Profile, RoofError, Wall, roof};
    let k = |z, slope| Knot { z, slope };
    let refused = |what: &str, ws: &[Wall], want: &str| match roof(ws) {
        Err(RoofError::NotCovered(why)) => assert!(why.contains(want), "{what}: {why}"),
        other => panic!("{what}: {:?}", other.map(|r| r.area())),
    };
    let e = || (eave(45.0, 3.0), 0.0);

    // A notch from the top comes within 2 m of the bottom wall. Its
    // corner comes down by `√2 / tan 80°` per metre of height and the
    // bottom wall up by 1, so they meet at `3 + 2 / 1.249 = 4.6` and the
    // roof parts in two; the bottom wall leans back out by 1.5 m from
    // 4.8, which would join the two parts again.
    let bottom = Profile::new(vec![k(3.0, 1.0), k(4.8, -1.5), k(5.8, 1.0)]).unwrap();
    let n = || (eave(80.0, 3.0), 0.0);
    let notch = walls(
        &[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 8.0),
            (16.0, 8.0),
            (10.0, 2.0),
            (4.0, 8.0),
            (0.0, 8.0),
        ],
        &[(bottom, 0.0), e(), e(), n(), n(), e(), e()],
    );
    refused("notch", &notch, "has parted");

    // The chamfer wall at the origin has closed (between the gable on
    // `x = 0` and the bottom wall, which comes in by 3 per metre, its
    // plane ends in a point at `3 + 1 / (3 - √2) = 3.63`) when the bottom
    // wall, 2.1 m in at 3.7, leans back out to 0.1 m: the roof would
    // come out past the chamfer.
    let flat = Profile::new(vec![k(3.0, 3.0), k(3.7, -1.0), k(5.7, 1.0)]).unwrap();
    let chamfer = walls(
        &[
            (1.0, 0.0),
            (10.0, 0.0),
            (10.0, 10.0),
            (0.0, 10.0),
            (0.0, 1.0),
        ],
        &[(flat, 0.0), e(), e(), (gable(), 0.0), e()],
    );
    refused("chamfer", &chamfer, "has closed");

    // A step in the eaves: the wall of the high part that the low eave
    // runs into leans back out above its eave, by a little or by more.
    let lo = || (eave(45.0, 3.0), 0.5);
    let hi = || (eave(45.0, 6.0), 0.5);
    let step = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 4.0),
        (6.0, 4.0),
        (6.0, 8.0),
        (0.0, 8.0),
    ];
    for back in [0.05, 0.099, 0.101, 0.3, 0.6] {
        let p = Profile::new(vec![k(6.0, 1.0), k(6.6, -back / 0.6), k(7.2, 1.0)]).unwrap();
        let ws = walls(&step, &[lo(), lo(), lo(), (p, 0.5), hi(), lo()]);
        refused(&format!("step, back {back}"), &ws, "leaning outward");
    }
    // A wall that leans back out past its own wall line (overhang 0.5,
    // 0.6 m in at 4.1, back by 0.102 m or more) is one a lower eave runs
    // into all the same: without the lean the lower roof runs 0.65 m²
    // under its overhang.
    let l = || (eave(30.0, 3.0), 0.5);
    let ell = [
        (0.0, 0.0),
        (16.0, 0.0),
        (16.0, 10.0),
        (8.0, 10.0),
        (8.0, 16.0),
        (0.0, 16.0),
    ];
    for s in [0.16, 0.17, 0.5] {
        let p = Profile::new(vec![k(3.5, 1.0), k(4.1, -s), k(4.7, 1.0)]).unwrap();
        let ws = walls(
            &ell,
            &[l(), l(), l(), (p, 0.5), (eave(45.0, 3.5), 0.5), l()],
        );
        refused(&format!("ell, slope -{s}"), &ws, "leaning outward");
    }
    // The same wall as a gable with a half-hip at 7 that leans back
    // from 8.
    let g = Profile::new(vec![k(7.0, 1.0), k(8.0, -1.0), k(8.8, 1.0)]).unwrap();
    let mut ws = walls(&step, &[lo(), lo(), lo(), (g, 0.5), hi(), lo()]);
    ws[3].eave_wall = false;
    refused("half-hip", &ws, "leaning outward");
}

/// MODEL-023, found by the review of 2026-12-15: a leaning face that lies
/// in the overhang of a higher eave is refused by name. The house is an L,
/// `[0, 6] x [0, 4]` with `[4, 6] x [4, 5]`; the wall on `x = 4` has its
/// eave at 2 and runs into the wall on `y = 4`, whose eave is at 3 with an
/// overhang of 0.5, so that wall stands back. The wall on `x = 0` round
/// its outside corner rises at 45° from 3, stands upright from 3.2 and
/// leans out to 3.4: its leaning face crosses the overhang strip of the
/// wall that stands back, where the roof is put together from the sweep
/// of that overhang, which keeps no leaning face to check or to keep
/// objects clear of.
#[test]
fn a_leaning_face_in_the_overhang_of_a_higher_eave_is_refused() {
    use tectora_roof::{Knot, Profile, RoofError};
    let k = |z, slope| Knot { z, slope };
    let pts = [
        (0.0, 0.0),
        (6.0, 0.0),
        (6.0, 5.0),
        (4.0, 5.0),
        (4.0, 4.0),
        (0.0, 4.0),
    ];
    for e in [2.0, 2.5] {
        let lean = Profile::new(vec![k(3.0, 1.0), k(3.2, 0.0), k(3.4, -0.5), k(3.6, 1.0)]).unwrap();
        let main = || (eave(45.0, 3.0), 0.5);
        let defs = [
            main(),
            main(),
            main(),
            (eave(45.0, e), 0.3),
            main(),
            (lean, 0.0),
        ];
        match build(&pts, &defs) {
            Err(RoofError::NotCovered(why)) => assert_eq!(
                why,
                "a wall leaning outward on a roof with a lower roof under an overhang"
            ),
            other => panic!("eave {e}: {:?}", other.map(|r| r.area())),
        }
    }
}

/// An overhang that reaches the facing wall of a notch within `DRAWN_EPS`
/// meets it (MODEL-002): the notch closes whether the overhang is drawn
/// 3 mm short of the wall, on it or 3 mm past it. 45 degrees, every eave
/// at `6 - overhang`, so every plane is at 6 on its wall line.
///
/// One: a house `[0, 6] x [0, 8]` with a notch `[1, 1.5] x [0, 0.75]` in
/// its south wall; overhangs from `(0, 0)` anticlockwise 2.5, 0, 0, 0.5,
/// 0.5, 0, 0.5, 0.5. The east side of the notch reaches the west side's
/// wall line `x = 1`: the eave lines of the two sides lie on each other
/// and the back has none. Of the west side's eave line `x = 1` there stays
/// the step `y` -2.5 to -0.5 between the south walls' eave lines; its
/// eave is at 6, and the south plane `z = 6 + y` (both south walls are in
/// it, eaves at 3.5 and 5.5) comes up to its line at `z = 5.5`, before it
/// starts: it has no plane. So the roof is the hip roof of `[0, 6] x
/// [0, 8]` from 6 up, ridge `(3, 3)-(3, 5)` at 9, run out to the eave
/// outline `[-0.5, 6] x [-0.5, 8.5]` and the west overhang strip `[-0.5,
/// 1] x [-2.5, -0.5]`. Eaves 1.5 + 9 + 5 + 8 + 6.5 = 30; hips `3.5·√3`
/// twice (west) and `3·√3` twice (east, from the wall line `x = 6`
/// without overhang); verges along `x = -0.5` and `x = 1` from `z` 3.5 to
/// 5.5, `2·√2` each, and at the east wall from 5.5 to 6, `0.5·√2` each;
/// plan `6.5·9 + 1.5·2 = 61.5`, area `61.5·√2`.
///
/// Two: a house `[0, 6] x [0, 8]` with a notch `[4.5, 6] x [0.5, 1]` in
/// its east wall; overhangs 1.5, 0.01, 0.5, 0.01, 0, 1.5, 0.3, 0.01. The
/// south side's eave line reaches the north side's wall line `y = 1`. Of
/// the north side's eave line there stays `x` 6.01 to 7.5 beyond the
/// south-east wall's eave line; the east plane `z = 12 - x` (eave 4.5 at
/// `x = 7.5`) comes up to `x = 6.01` at 5.99, where that stretch has gone
/// and the south-east wall's plane, the same plane, starts: the north
/// side has no plane. The roof is again the hip roof of `[0, 6] x [0, 8]`
/// from 6 up, run out to the eave outline `[-0.01, 6.01] x [-1.5, 8.3]`
/// and the east overhang `[6.01, 7.5] x [1, 8.3]`. Eaves 6.02 + 8.02 +
/// 1.01 + 6.31 + 7.3 = 28.66; hips `3.01·√3` three times and `3.3·√3`
/// (north-east, from `(6.3, 8.3, 5.7)`); verges `1.49·√2` three times
/// (`x = -0.01` and `x = 6.01` from 4.5 to 5.99, `y = 1` from 4.5 to
/// 5.99), `0.29·√2` and `1.2·√2`; plan `6.02·9.8 + 1.49·7.3 = 69.873`,
/// area `69.873·√2`.
#[test]
fn an_overhang_that_reaches_the_facing_wall_closes_the_notch_within_drawn_eps() {
    let (r2, r3) = (2f64.sqrt(), 3f64.sqrt());
    struct One {
        name: &'static str,
        pts: Vec<(f64, f64)>,
        over: Vec<f64>,
        reach: usize,
        eave: f64,
        hip: f64,
        verge: f64,
        plan: f64,
    }
    let roofs = [
        One {
            name: "south notch",
            pts: vec![
                (0.0, 0.0),
                (1.0, 0.0),
                (1.0, 0.75),
                (1.5, 0.75),
                (1.5, 0.0),
                (6.0, 0.0),
                (6.0, 8.0),
                (0.0, 8.0),
            ],
            over: vec![2.5, 0.0, 0.0, 0.5, 0.5, 0.0, 0.5, 0.5],
            reach: 3,
            eave: 30.0,
            hip: (2.0 * 3.5 + 2.0 * 3.0) * r3,
            verge: (2.0 * 2.0 + 2.0 * 0.5) * r2,
            plan: 61.5,
        },
        One {
            name: "east notch",
            pts: vec![
                (0.0, 0.0),
                (6.0, 0.0),
                (6.0, 0.5),
                (4.5, 0.5),
                (4.5, 1.0),
                (6.0, 1.0),
                (6.0, 8.0),
                (0.0, 8.0),
            ],
            over: vec![1.5, 0.01, 0.5, 0.01, 0.0, 1.5, 0.3, 0.01],
            reach: 2,
            eave: 28.66,
            hip: (3.0 * 3.01 + 3.3) * r3,
            verge: (3.0 * 1.49 + 0.29 + 1.2) * r2,
            plan: 69.873,
        },
    ];
    let mut r = Report::default();
    for one in &roofs {
        for off in [-0.003, 0.0, 0.003] {
            let n = one.pts.len();
            let defs: Vec<_> = (0..n)
                .map(|i| {
                    let o = one.over[i] + if i == one.reach { off } else { 0.0 };
                    // The eave as drawn: the overhang 3 mm off does not move it.
                    (eave(45.0, 6.0 - one.over[i]), o)
                })
                .collect();
            // Every starting wall, and the mirror image from every wall.
            let mirrored: Vec<(f64, f64)> = (0..n)
                .map(|i| (-one.pts[n - 1 - i].0, one.pts[n - 1 - i].1))
                .collect();
            let mdefs: Vec<_> = (0..n).map(|i| defs[(2 * n - 2 - i) % n].clone()).collect();
            for (hand, pts, defs) in [("drawn", &one.pts, &defs), ("mirrored", &mirrored, &mdefs)] {
                for start in 0..n {
                    let mut c =
                        Case::new(format!("{} {hand} off {off} from wall {start}", one.name));
                    let mut ws = walls(pts, defs);
                    ws.rotate_left(start);
                    match tectora_roof::roof(&ws) {
                        Ok(roof) => {
                            c.len(&roof, Ridge, 2.0);
                            c.len(&roof, Eave, one.eave);
                            c.len(&roof, Hip, one.hip);
                            c.eq(
                                "verges",
                                roof.length(VergeLeft) + roof.length(VergeRight),
                                one.verge,
                            );
                            c.only(&roof, &[Ridge, Eave, Hip, VergeLeft, VergeRight]);
                            c.eq("area", roof.area(), one.plan * r2);
                            c.eq("ridge z", max_z(&roof), 9.0);
                        }
                        Err(e) => c.eq(&format!("{e:?}"), 1.0, 0.0),
                    }
                    r.add(c);
                }
            }
        }
    }
    r.finish("an_overhang_that_reaches_the_facing_wall_closes_the_notch_within_drawn_eps");
}
