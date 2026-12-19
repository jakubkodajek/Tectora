//! The work bound (INP-004) on Tectora's own roof core (`tectora-roof`
//! through `tectora_core::own`, `Engine::Own`). Hostile jobs inside every
//! count limit kept the own core busy for minutes in a release build
//! (measured 2026-12-18): 128 copies of a 10-wall building turned on each
//! other 33 s, 12 copies of a 100-wall building 159 s, 200 dormers on
//! each other 15 s, 500 dormers on one roof 11 s; the kernel had no bound.
//! Counted, not timed: these tests measure steps.

use tectora_core::calc::{Engine, generate_project_with};
use tectora_core::geom::Point2;
use tectora_core::model::{Chimney, DEFAULT_MATERIAL, EdgeDef, Project, RoofPart};
use tectora_core::result::OpeningKind;
use tectora_core::work::{LIMIT, TooComplex, bounded_by};

fn edge(x: f64, y: f64, pitch: f64, overhang: f64) -> EdgeDef {
    EdgeDef {
        start: Point2::new(x, y),
        pitch_deg: pitch,
        eave_height: 3.0,
        overhang,
        half_hip: None,
        breaks: Vec::new(),
        priority: 0,
        direction_rad: None,
        clad: false,
        source: None,
        material: DEFAULT_MATERIAL,
    }
}

/// `n` copies of a `walls`-wall round building, each turned 0.01 rad: a
/// job saved onto itself, or one MCP rotate with many copies.
fn stacked(n: usize, walls: usize) -> Project {
    let mut p = Project::new("stacked");
    for k in 0..n {
        let edges = (0..walls)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / walls as f64 + k as f64 * 0.01;
                edge(5.0 * a.cos(), 5.0 * a.sin(), 35.0, 0.5)
            })
            .collect();
        p.parts.push(RoofPart::new(format!("P{k}"), edges));
    }
    p
}

/// `n` gable dormers on a 20 x 12 m gable roof, each 1 cm beside the last:
/// a dormer copied onto itself many times.
fn dormers_on_each_other(n: usize) -> Project {
    let mut p = Project::new("dormers");
    let mut edges: Vec<EdgeDef> = [(0.0, 0.0), (20.0, 0.0), (20.0, 12.0), (0.0, 12.0)]
        .iter()
        .map(|&(x, y)| edge(x, y, 35.0, 0.5))
        .collect();
    edges[1].pitch_deg = 90.0;
    edges[3].pitch_deg = 90.0;
    p.parts.push(RoofPart::new("H", edges));
    for k in 0..n {
        let x = 5.0 + k as f64 * 0.01;
        let mut walls = vec![
            edge(x, 2.2, 45.0, 0.0),
            edge(x, 1.0, 90.0, 0.0),
            edge(x + 0.8, 1.0, 45.0, 0.0),
        ];
        for w in &mut walls {
            w.eave_height = 3.8;
        }
        p.dormers.push(tectora_core::Dormer {
            edges: walls,
            end: Point2::new(x + 0.8, 2.2),
            host_wall: None,
        });
    }
    p
}

/// One building of `n` walls in a star, its points 30 m and its notches
/// 5 m out: one long sweep.
fn star(n: usize) -> Project {
    let mut p = Project::new("star");
    let edges = (0..n)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / n as f64;
            let r = if i % 2 == 0 {
                30.0
            } else {
                5.0 + (i % 7) as f64 * 0.3
            };
            let pitch = 20.0 + (i % 13) as f64 * 4.0;
            edge(r * a.cos(), r * a.sin(), pitch, 0.2 + (i % 3) as f64 * 0.6)
        })
        .collect();
    p.parts.push(RoofPart::new("star", edges));
    p
}

/// `n` separate 10 x 8 m buildings in rows of 20 (a terraced estate).
fn separate(n: usize) -> Project {
    let mut p = Project::new("estate");
    for i in 0..n {
        let (x, y) = ((i % 20) as f64 * 15.0, (i / 20) as f64 * 12.0);
        let edges = [(0.0, 0.0), (10.0, 0.0), (10.0, 8.0), (0.0, 8.0)]
            .iter()
            .map(|&(dx, dy)| edge(x + dx, y + dy, 35.0, 0.5))
            .collect();
        p.parts.push(RoofPart::new(format!("P{i}"), edges));
    }
    p
}

/// A gable roof of `len` x 12 m at 35 degrees, its eaves along x at 3 m,
/// gables at both ends, every overhang 0.5 m.
fn long_house(len: f64) -> Project {
    let mut p = Project::new("long");
    let mut edges: Vec<EdgeDef> = [(0.0, 0.0), (len, 0.0), (len, 12.0), (0.0, 12.0)]
        .iter()
        .map(|&(x, y)| edge(x, y, 35.0, 0.5))
        .collect();
    edges[1].pitch_deg = 90.0;
    edges[3].pitch_deg = 90.0;
    p.parts.push(RoofPart::new("H", edges));
    p
}

/// A gable dormer 0.8 m wide and 1.2 m deep with its front at `y`, on the
/// south face of `long_house`: eaves at 45 degrees, 0.3 m above the house
/// roof at its front.
fn gable_dormer(x: f64, y: f64) -> tectora_core::Dormer {
    let mut walls = vec![
        edge(x, y + 1.2, 45.0, 0.0),
        edge(x, y, 90.0, 0.0),
        edge(x + 0.8, y, 45.0, 0.0),
    ];
    for w in &mut walls {
        w.eave_height = 3.0 + (y + 0.5) * 35f64.to_radians().tan() + 0.3;
    }
    tectora_core::Dormer {
        edges: walls,
        end: Point2::new(x + 0.8, y + 1.2),
        host_wall: None,
    }
}

/// `n` separate dormers (the most the limits allow is 500) on one roof,
/// in two rows 2.5 m apart, each 1.6 m from the next.
fn many_dormers(n: usize) -> Project {
    let per = n.div_ceil(2);
    let mut p = long_house(per as f64 * 1.6 + 2.0);
    for k in 0..n {
        let (row, i) = (k / per, k % per);
        p.dormers
            .push(gable_dormer(1.0 + i as f64 * 1.6, 1.0 + row as f64 * 2.5));
    }
    p
}

/// `n` separate dormers and, behind each, a 0.5 x 0.5 m chimney, in one
/// row on one roof.
fn dormers_and_chimneys(n: usize) -> Project {
    let mut p = long_house(n as f64 * 1.6 + 2.0);
    for i in 0..n {
        let x = 1.0 + i as f64 * 1.6;
        p.dormers.push(gable_dormer(x, 1.0));
        p.chimneys.push(Chimney {
            corners: vec![
                Point2::new(x, 4.0),
                Point2::new(x + 0.5, 4.0),
                Point2::new(x + 0.5, 4.5),
                Point2::new(x, 4.5),
            ],
            height: 10.0,
        });
    }
    p
}

/// The roof's area and its dormer and chimney openings, by the own core
/// within the bound, with the steps it took.
fn counted(p: &Project) -> ((f64, usize, usize), u64) {
    let (r, used) = bounded_by(LIMIT, || generate_project_with(p, Engine::Own));
    let geos = r.unwrap_or_else(|_| panic!("{}: too complex", p.name));
    assert!(
        geos.iter()
            .all(|g| g.calculated_by == Engine::Own && g.error.is_none()),
        "{}: not by the own core",
        p.name
    );
    let of = |kind: OpeningKind| {
        geos.iter()
            .flat_map(|g| &g.openings)
            .filter(|o| o.kind == kind)
            .count()
    };
    let area = geos.iter().flat_map(|g| &g.faces).map(|f| f.area).sum();
    (
        (area, of(OpeningKind::Dormer), of(OpeningKind::Chimney)),
        used,
    )
}

/// What one `gable_dormer` adds to the roof, by hand. Its cheek planes
/// rise `z = h + u` at 45 degrees from its eaves, `u` in from a cheek (0
/// to 0.4 m), and the house's south plane under it is
/// `z = h - 0.3 + s tan 35`, `s` back from its front. The dormer lies above
/// it for `s < (u + 0.3) / tan 35` (at most 0.9997 m, inside its 1.2 m
/// cheeks): `2 x (0.08 + 0.12) / tan 35 = 0.4 / tan 35` m² of plan, which
/// it roofs at 45 degrees and the house loses at 35:
/// `0.4 / tan 35 x (sqrt 2 - 1 / cos 35) = 0.110504` m².
fn one_dormer_adds() -> f64 {
    let a = 35f64.to_radians();
    0.4 / a.tan() * (2f64.sqrt() - 1.0 / a.cos())
}

/// 500 separate dormers on one roof, the most the limits allow, finish
/// well under the bound by the own core (they took 350 million steps
/// before the joins of a roof with many objects were filed by place).
/// Separate dormers do not touch: each takes from the roof and adds to it
/// what it does alone. The house alone is 403 x 13 m in plan at 35
/// degrees, 403 * 13 / cos 35; each dormer adds `one_dormer_adds`, and one
/// on a short house lists its openings: 6450.889967 m² by hand.
#[test]
fn five_hundred_dormers_on_one_roof_finish_under_the_bound() {
    let house = |len: f64| (len + 1.0) * 13.0 / 35f64.to_radians().cos();
    let delta = one_dormer_adds();
    assert!((delta - 0.110_504).abs() < 1e-6, "{delta}");
    let ((one, dormer, _), _) = counted(&many_dormers(1));
    assert!(
        (one - (house(3.6) + delta)).abs() <= 1e-9 * one,
        "one dormer: area {one}, want {}",
        house(3.6) + delta
    );
    let p = many_dormers(500);
    p.check_limits().expect("inside every count limit");
    let ((area, dormers, _), used) = counted(&p);
    assert!(used < LIMIT, "{used} steps");
    assert_eq!(dormers, 500 * dormer);
    let want = house(402.0) + 500.0 * delta;
    assert!((want - 6_450.889_967).abs() < 1e-6, "{want}");
    assert!(
        (area - want).abs() <= 1e-6 * want,
        "area {area}, want {want}"
    );
}

/// 250 dormers and 250 chimneys on one roof finish under the bound by the
/// own core, each adding what it adds alone (as above, one row: the house
/// is 402 x 12 m). Each chimney, 0.5 x 0.5 m in the south plane clear of
/// its dormer, takes `0.25 / cos 35` m²: 6346.965607 m² by hand.
#[test]
fn dormers_and_chimneys_by_the_hundred_finish_under_the_bound() {
    let house = |len: f64| (len + 1.0) * 13.0 / 35f64.to_radians().cos();
    let delta = one_dormer_adds() - 0.25 / 35f64.to_radians().cos();
    let ((one, dormer, chimney), _) = counted(&dormers_and_chimneys(1));
    assert!(
        (one - (house(3.6) + delta)).abs() <= 1e-9 * one,
        "one dormer and chimney: area {one}, want {}",
        house(3.6) + delta
    );
    let p = dormers_and_chimneys(250);
    p.check_limits().expect("inside every count limit");
    let ((area, dormers, chimneys), used) = counted(&p);
    assert!(used < LIMIT, "{used} steps");
    assert_eq!((dormers, chimneys), (250 * dormer, 250 * chimney));
    let want = house(402.0) + 250.0 * delta;
    assert!((want - 6_346.965_607).abs() < 1e-6, "{want}");
    assert!(
        (area - want).abs() <= 1e-6 * want,
        "area {area}, want {want}"
    );
}

#[test]
fn hostile_jobs_stop_at_the_bound_on_the_own_core() {
    // Each takes the own core well over the small bound used here; a
    // release build took 59 million steps (0.3 s) for 16 stacked copies,
    // 14 million for 50 dormers on each other and 32 million for the star.
    for p in [stacked(16, 10), dormers_on_each_other(50), star(200)] {
        p.check_limits().expect("inside every count limit");
        // The own core alone: it stops where its steps pass the bound.
        let (r, used) = bounded_by(5_000_000, || {
            tectora_core::own::generate_project(&p).is_ok()
        });
        assert_eq!((r, used), (Err(TooComplex), 5_000_000), "{}", p.name);
        // And the whole calculation by the own core stops there as on the
        // port's path: no second calculation after it.
        let (r, used) = bounded_by(5_000_000, || generate_project_with(&p, Engine::Own).len());
        assert_eq!((r, used), (Err(TooComplex), 5_000_000), "{}", p.name);
    }
    // In the app the same: `work::calculate` answers too complex.
    let r = tectora_core::work::calculate(|| generate_project_with(&stacked(200, 10), Engine::Own));
    assert_eq!(r.err(), Some(tectora_core::work::Refusal::TooComplex));
}

#[test]
fn ordinary_jobs_stay_far_below_the_bound_on_the_own_core() {
    // A few stacked copies and the largest estate the limits allow (200
    // buildings, 9.2 million steps: each line of the joined roof asks
    // every building's box) calculate with a small part of the bound, by
    // the own core itself; the largest roof of the captured DACAD sets
    // took 3 million steps (1.2 % of the bound).
    for p in [stacked(3, 10), separate(200)] {
        p.check_limits().unwrap();
        let (r, used) = bounded_by(LIMIT, || {
            tectora_core::own::generate_project(&p).map(|g| g.len())
        });
        assert_eq!(r.map(|r| r.ok()), Ok(Some(p.parts.len())), "{}", p.name);
        assert!(used < LIMIT / 20, "{}: {used} steps", p.name);
    }
    for name in [
        "gable", "hip", "half-hip", "pyramid", "shed", "l-shape", "t-shape", "u-shape",
    ] {
        let p = tectora_core::examples::find(name).expect(name).project();
        let (r, used) = bounded_by(LIMIT, || generate_project_with(&p, Engine::Own));
        let geos = r.unwrap_or_else(|_| panic!("{name}: too complex"));
        assert!(
            geos.iter().all(|g| g.calculated_by == Engine::Own),
            "{name}: not by the own core"
        );
        assert!(used < LIMIT / 250, "{name}: {used}");
    }
}

/// The count is no input of the roof: every roof the own core gives is the
/// same, to the bit, with the bound running and without it.
#[test]
fn the_count_changes_no_roof_that_finishes() {
    let mut projects: Vec<Project> = [
        "gable", "hip", "half-hip", "pyramid", "shed", "l-shape", "t-shape", "u-shape",
    ]
    .iter()
    .map(|name| tectora_core::examples::find(name).expect(name).project())
    .collect();
    projects.extend([
        stacked(3, 10),
        separate(20),
        dormers_on_each_other(3),
        star(40),
    ]);
    let mut calculated = 0;
    for p in &projects {
        let free = tectora_core::own::generate_project(p);
        let (counted, used) = bounded_by(LIMIT, || tectora_core::own::generate_project(p));
        let counted = counted.expect("within the bound");
        assert!(used > 0, "{}: nothing counted", p.name);
        let json = |r: &Result<_, tectora_core::own::OwnError>| match r {
            Ok(g) => serde_json::to_string::<Vec<tectora_core::result::RoofGeometry>>(g).unwrap(),
            Err(e) => e.to_string(),
        };
        assert_eq!(json(&free), json(&counted), "{}", p.name);
        calculated += usize::from(free.is_ok());
    }
    assert!(calculated >= 10, "only {calculated} roofs calculated");
}

/// A small seeded generator: the same cases on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[self.below(xs.len())]
    }
}

/// A job of one to three buildings with degenerate walls: points on each
/// other (walls without length, with a direction), corners on a straight
/// line or nearly, pitches at the limits and around 90 degrees, pitch
/// breaks and half-hips, overhangs from none to 10 m, outlines from 2 cm
/// to 99 km and near the largest coordinate, a few dormers and chimneys,
/// some of them without area.
fn degenerate(r: &mut Rng) -> Project {
    use tectora_core::model::{Chimney, HalfHip, PitchBreak};
    let wall = |r: &mut Rng, x: f64, y: f64| {
        let pitch = if r.below(12) == 0 {
            r.pick(&[100.0, 135.0, 178.0, 90.0001])
        } else {
            r.pick(&[30.0, 45.0, 90.0, 2.0, 89.9999, 2.0000001, 60.0, 35.0])
        };
        let mut e = edge(x, y, pitch, r.pick(&[0.0, 0.5, 0.5, 1e-9, 3.0, 10.0, 0.25]));
        e.eave_height = r.pick(&[3.0, 3.0, 0.0, 3.01, 2.0, 5.0, 3.000_000_1]);
        e.priority = r.pick(&[0, 0, 0, 1]);
        e.clad = r.below(8) == 0;
        if r.below(5) == 0 {
            e.half_hip = Some(HalfHip {
                height: e.eave_height + r.pick(&[0.0, 1.0, 2.0, 1e-9, 50.0]),
                pitch_deg: r.pick(&[30.0, 60.0, 90.0, 2.0]),
            });
        }
        if r.below(5) == 0 {
            let mut h = e.eave_height;
            for _ in 0..r.below(4) {
                h += r.pick(&[0.5, 1.0, 0.05, 2.0, 100.0]);
                e.breaks.push(PitchBreak {
                    height: h,
                    pitch_deg: r.pick(&[10.0, 70.0, 90.0, 45.0, 2.0, 178.0]),
                });
            }
        }
        if r.below(10) == 0 {
            e.direction_rad = Some(r.unit() * 7.0 - 0.5);
        }
        e
    };
    let mut p = Project::new("degenerate");
    for k in 0..1 + r.below(3) {
        let scale = r.pick(&[10.0, 10.0, 10.0, 1.0, 0.02, 1000.0, 99_000.0]);
        let (cx, cy) = if r.below(4) == 0 {
            (99_990.0 - scale, -99_990.0 + scale)
        } else {
            (0.0, 0.0)
        };
        let n = 3 + r.below(10);
        let mut pts: Vec<(f64, f64)> = match r.below(6) {
            0 => vec![(0.0, 0.0), (1.0, 0.0), (1.0, 0.6), (0.0, 0.6)],
            1 | 2 => (0..n)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / n as f64;
                    let rr = 0.3 + r.unit() * 0.7;
                    (rr * a.cos(), rr * a.sin())
                })
                .collect(),
            3 => vec![
                (0.0, 0.0),
                (1.0, 0.0),
                (1.0, 0.4),
                (0.4, 0.4),
                (0.4, 1.0),
                (0.0, 1.0),
            ],
            4 => (0..n).map(|_| (r.unit(), r.unit())).collect(),
            _ => (0..n)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / n as f64;
                    ((a.cos() * 4.0).round() / 4.0, (a.sin() * 4.0).round() / 4.0)
                })
                .collect(),
        };
        for _ in 0..r.below(3) {
            let k = r.below(pts.len());
            let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
            let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            match r.below(4) {
                0 => pts.insert(k, a),
                1 => pts.insert(k + 1, mid),
                2 => pts.insert(k + 1, (mid.0 + 1e-9, mid.1)),
                _ => pts.insert(k, (a.0 + 1e-8, a.1)),
            }
        }
        if r.below(6) == 0 {
            pts.reverse();
        }
        let shift = r.pick(&[0.0, 0.0, 0.3, 1e-9, 5.0]) * k as f64;
        let mut edges: Vec<EdgeDef> = pts
            .iter()
            .map(|&(x, y)| wall(r, cx + x * scale + shift, cy + y * scale))
            .collect();
        let n = edges.len();
        for i in 0..n {
            let (a, b) = (edges[i].start, edges[(i + 1) % n].start);
            if a.distance(b) < 0.01 && edges[i].direction_rad.is_none() {
                let c = edges[(i + n - 1) % n].start;
                let along = (a.y - c.y).atan2(a.x - c.x);
                edges[i].direction_rad = Some(match r.below(3) {
                    0 => along + std::f64::consts::FRAC_PI_2,
                    1 => along,
                    _ => r.unit() * 6.3,
                });
            }
        }
        p.parts.push(RoofPart::new(format!("P{k}"), edges));
    }
    for _ in 0..(if r.below(3) == 0 { r.below(3) } else { 0 }) {
        let (x, y) = (r.unit() * 8.0, r.unit() * 4.0);
        let w = r.pick(&[1.0, 0.0, 1e-9, 2.0]);
        let mut edges = vec![wall(r, x, y + 1.5), wall(r, x, y), wall(r, x + w, y)];
        edges[1].pitch_deg = r.pick(&[90.0, 110.0, 45.0]);
        p.dormers.push(tectora_core::Dormer {
            edges,
            end: Point2::new(x + w, y + 1.5),
            host_wall: (r.below(2) == 0).then(|| {
                [
                    Point2::new(0.0, 0.0),
                    Point2::new(r.pick(&[10.0, 0.0]), 0.0),
                ]
            }),
        });
    }
    for _ in 0..r.below(3) {
        let (x, y) = (r.unit() * 10.0, r.unit() * 6.0);
        let s = r.pick(&[0.5, 0.5, 0.5, 0.0, 0.02, 20.0]);
        let corners = match r.below(3) {
            0 => vec![(x, y), (x + s, y), (x, y + s)],
            1 => vec![(x, y), (x + s, y), (x + s, y + s), (x, y + s)],
            _ => vec![(x, y), (x + s, y), (x + s, y + s), (x + 1e-7, y + s)],
        };
        p.chimneys.push(Chimney {
            corners: corners
                .into_iter()
                .map(|(x, y)| Point2::new(x, y))
                .collect(),
            height: 10.0,
        });
    }
    p
}

/// No degenerate input panics the own core: every case gives a roof, a
/// refusal by name or the bound's stop. A release build of this generator
/// ran 65 000 cases (seeds 1 to 7) without a panic or a case over a
/// second; this runs a slice of them in every test run.
#[test]
fn no_degenerate_input_panics_the_own_core() {
    let mut finished = 0;
    for i in 0..600u64 {
        let mut r = Rng(0x9e37_79b9_7f4a_7c15 ^ i.wrapping_mul(0x2545_f491_4f6c_dd1d) | 1);
        for _ in 0..4 {
            r.next();
        }
        let p = degenerate(&mut r);
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            bounded_by(20_000_000, || {
                tectora_core::own::generate_project(&p).is_ok()
            })
            .0
        }));
        match caught {
            Ok(Ok(true)) => finished += 1,
            Ok(_) => {}
            Err(e) => {
                let msg = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_string()))
                    .unwrap_or_default();
                panic!(
                    "case {i} panicked: {msg}\n{}",
                    serde_json::to_string(&p).unwrap_or_default()
                );
            }
        }
    }
    // The generator reaches the kernel, not only the adapter's refusals.
    assert!(finished >= 20, "only {finished} roofs finished");
}

/// [`star`] with every wall at 35 degrees and no overhang: a roof of one
/// pitch, so its area is its plan over `cos 35°`.
fn plain_star(n: usize) -> Project {
    let mut p = star(n);
    for e in &mut p.parts[0].edges {
        e.pitch_deg = 35.0;
        e.overhang = 0.0;
    }
    p
}

/// A building of 300 walls in a star finishes under the bound: joining
/// its lines, taking out its seams and chaining its faces' outlines ask
/// only the pieces nearby (measured 2026-12-19: 409.6 million steps
/// before, refused, in 0.47 s; 61 million after).
#[test]
fn a_star_of_three_hundred_walls_finishes_under_the_bound() {
    let (r, used) = bounded_by(LIMIT, || tectora_core::own::generate_project(&star(300)));
    assert!(r.is_ok_and(|g| g.is_ok()), "star(300): {used} steps");
    assert!(used < LIMIT, "star(300): {used} steps");
    // By hand: every face at 35 degrees over the outline without
    // overhangs, so the area is the outline's (the triangles from the
    // centre, `r_i·r_(i+1)·sin(2π/300)/2`) over `cos 35°`.
    let p = plain_star(300);
    let pts: Vec<(f64, f64)> = p.parts[0]
        .edges
        .iter()
        .map(|e| (e.start.x, e.start.y))
        .collect();
    let n = pts.len();
    let plan: f64 = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let (ra, rb) = (a.0.hypot(a.1), b.0.hypot(b.1));
            ra * rb * (std::f64::consts::TAU / n as f64).sin() / 2.0
        })
        .sum();
    let (r, used) = bounded_by(LIMIT, || tectora_core::own::generate_project(&p));
    let geos = r.expect("within the bound").expect("calculated");
    let area: f64 = geos.iter().flat_map(|g| &g.faces).map(|f| f.area).sum();
    let want = plan / 35f64.to_radians().cos();
    assert!(
        (area - want).abs() <= 1e-6 * want,
        "area {area} want {want}"
    );
    assert!(used < LIMIT, "plain star(300): {used} steps");
}

// ---------------------------------------------------------------- memory

/// The bytes the test thread holds, counted by the allocator of this test
/// binary: tests run on threads of their own, so each sees its own.
mod live {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    thread_local! {
        static LIVE: Cell<i64> = const { Cell::new(0) };
        static PEAK: Cell<i64> = const { Cell::new(0) };
    }

    fn add(n: i64) {
        let _ = LIVE.try_with(|l| {
            let v = l.get() + n;
            l.set(v);
            let _ = PEAK.try_with(|p| p.set(p.get().max(v)));
        });
    }

    pub struct Counting;

    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc(l) };
            if !p.is_null() {
                add(l.size() as i64);
            }
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            unsafe { System.dealloc(p, l) };
            add(-(l.size() as i64));
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            let q = unsafe { System.realloc(p, l, n) };
            if !q.is_null() {
                add(n as i64 - l.size() as i64);
            }
            q
        }
    }

    /// `f`'s result and the most bytes it held on this thread at once.
    pub fn peak<T>(f: impl FnOnce() -> T) -> (T, i64) {
        let start = LIVE.with(Cell::get);
        PEAK.with(|p| p.set(start));
        let out = f();
        (out, PEAK.with(Cell::get) - start)
    }
}

#[global_allocator]
static COUNTING: live::Counting = live::Counting;

/// One 1500 m square hip roof and 199 of 120 m in rows of 15 beside it,
/// 10 m apart: inside every count limit, and every face over many squares
/// of the joined roof's grids. The own core held 206 MB at once for 200
/// buildings of 120 m (2026-12-19), filed by every square their faces
/// reach; each grid is bounded now, and the job is held in a tenth of
/// that. Every building is a pyramid of equal 35-degree planes, its plan
/// one overhang (0.5 m) out all round: `(side + 1)² / cos 35` each,
/// `(199 x 121² + 1501²) / cos 35` = 5166560 / cos 35 = 6307205.1593 m² by hand.
#[test]
fn an_estate_of_large_buildings_is_held_in_bounded_memory() {
    let square = |x: f64, y: f64, side: f64| {
        [(0.0, 0.0), (side, 0.0), (side, side), (0.0, side)]
            .iter()
            .map(|&(dx, dy)| edge(x + dx, y + dy, 35.0, 0.5))
            .collect::<Vec<_>>()
    };
    let mut p = Project::new("large estate");
    p.parts
        .push(RoofPart::new("huge", square(0.0, -1510.0, 1500.0)));
    for i in 0..199 {
        let (x, y) = ((i % 15) as f64 * 130.0, (i / 15) as f64 * 130.0);
        p.parts
            .push(RoofPart::new(format!("P{i}"), square(x, y, 120.0)));
    }
    p.check_limits().expect("inside every count limit");
    let ((r, used), bytes) =
        live::peak(|| bounded_by(LIMIT, || tectora_core::own::generate_project(&p)));
    let geos = r.expect("within the bound").expect("by the own core");
    assert!(used < LIMIT / 10, "{used} steps");
    assert!(bytes < 48 << 20, "{} MB held at once", bytes >> 20);
    let area: f64 = geos.iter().flat_map(|g| &g.faces).map(|f| f.area).sum();
    let want = (199.0 * 121f64.powi(2) + 1501f64.powi(2)) / 35f64.to_radians().cos();
    assert!((want - 6_307_205.159_3).abs() < 1e-3, "{want}");
    assert!(
        (area - want).abs() <= 1e-9 * want,
        "area {area}, want {want}"
    );
}

/// MODEL-018 (CODE-001): a comb of 200 hip roofs of 100 x 2 m, 5 m apart
/// on y = 5i, every line's run in x over every other's. The join looks
/// for lines side by side among the lines whose runs in x overlap; it
/// held every such pair at once, (200 x 9)² / 2 of them, and holds one
/// line's at a time now: 38 MB at once before (2026-12-19), under 10 MB
/// now, the rest the job's own data. Each roof is a hip roof of 35
/// degrees with its plan one overhang (0.5 m) out all round, 101 x 3 m:
/// `200 x 303 / cos 35` m² by hand.
#[test]
fn a_comb_of_long_buildings_is_held_in_bounded_memory() {
    let mut p = Project::new("comb");
    for i in 0..200 {
        let y = 5.0 * i as f64;
        let edges = [(0.0, 0.0), (100.0, 0.0), (100.0, 2.0), (0.0, 2.0)]
            .iter()
            .map(|&(x, dy)| edge(x, y + dy, 35.0, 0.5))
            .collect();
        p.parts.push(RoofPart::new(format!("P{i}"), edges));
    }
    p.check_limits().expect("inside every count limit");
    let ((r, used), bytes) =
        live::peak(|| bounded_by(LIMIT, || tectora_core::own::generate_project(&p)));
    let geos = r.expect("within the bound").expect("by the own core");
    assert!(used < LIMIT, "{used} steps");
    assert!(bytes < 16 << 20, "{} MB held at once", bytes >> 20);
    let area: f64 = geos.iter().flat_map(|g| &g.faces).map(|f| f.area).sum();
    let want = 200.0 * 303.0 / 35f64.to_radians().cos();
    assert!(
        (area - want).abs() <= 1e-9 * want,
        "area {area}, want {want}"
    );
}

/// `n` hipped dormers of `walls` walls on `long_house(40)`, each 1 cm
/// beside the last: a front bowed out in `walls - 2` walls at 45 degrees
/// between two cheeks at 45 degrees, its eaves 0.4 m above the roof at
/// its front. A dormer of many walls copied onto itself.
fn many_sided_dormers(n: usize, walls: usize) -> Project {
    let mut p = long_house(40.0);
    let front = walls - 2;
    for k in 0..n {
        let x = 10.0 + k as f64 * 0.01;
        let h = 3.0 + 1.5 * 35f64.to_radians().tan() + 0.4;
        let mut edges = vec![edge(x, 3.0, 45.0, 0.0)];
        for i in 0..front {
            let a = std::f64::consts::PI * i as f64 / front as f64;
            edges.push(edge(x + 1.0 - a.cos(), 1.5 - 0.5 * a.sin(), 45.0, 0.0));
        }
        edges.push(edge(x + 2.0, 1.5, 45.0, 0.0));
        for e in &mut edges {
            e.eave_height = h;
        }
        p.dormers.push(tectora_core::Dormer {
            edges,
            end: Point2::new(x + 2.0, 3.0),
            host_wall: None,
        });
    }
    p
}

/// INP-004: the dormer's run, the plan its roof is kept in and the strips
/// it leaves are counted: dormers of many walls on each other stop at the
/// bound, by the own core alone and by the whole calculation.
#[test]
fn many_sided_dormers_on_each_other_stop_at_the_bound() {
    let p = many_sided_dormers(16, 120);
    p.check_limits().expect("inside every count limit");
    let (r, used) = bounded_by(2_000_000, || {
        tectora_core::own::generate_project(&p).is_ok()
    });
    assert_eq!((r, used), (Err(TooComplex), 2_000_000));
    // One such dormer is an ordinary roof (44.6 million steps, 2026-12-19).
    let one = many_sided_dormers(1, 120);
    let (r, used) = bounded_by(LIMIT, || tectora_core::own::generate_project(&one).is_ok());
    assert_eq!(r, Ok(true), "one dormer of 120 walls");
    assert!(used < LIMIT / 4, "{used} steps");
}
