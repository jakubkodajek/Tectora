//! A job in its eight axis poses for the orientation tests (audit
//! 2026-12-13 round 2, plan D2): exact quarter turns about the origin and
//! a mirror in x, the wall order reversed so every wall keeps its roof,
//! and the figures a job gives (area per building, line totals per
//! building and code, warning kinds).

use std::collections::BTreeMap;

use tectora_core::Project;
use tectora_core::check::WarningKind;
use tectora_core::geom::Point2;
use tectora_core::model::EdgeDef;
use tectora_core::roof::RoofGeometry;

fn turn(p: Point2, q: usize) -> Point2 {
    let mut v = p;
    for _ in 0..q % 4 {
        v = Point2::new(-v.y + 0.0, v.x + 0.0);
    }
    v
}

fn mirror(p: Point2) -> Point2 {
    Point2::new(-p.x + 0.0, p.y)
}

/// A wall chain mapped by `m`; with `flip` the chain is reversed so each
/// wall keeps its roof (wall i ran from p_i to p_i+1, it now runs from
/// m(p_i+1) to m(p_i)). A direction marker turns with the map.
fn chain(
    edges: &[EdgeDef],
    end: Point2,
    m: &dyn Fn(Point2) -> Point2,
    angle: &dyn Fn(f64) -> f64,
    flip: bool,
) -> (Vec<EdgeDef>, Point2) {
    let map = |e: &EdgeDef, s: Point2, extra: f64| {
        let mut e = e.clone();
        e.start = m(s);
        e.source = None;
        e.direction_rad = e
            .direction_rad
            .map(|d| (angle(d) + extra).rem_euclid(std::f64::consts::TAU));
        e
    };
    if !flip {
        return (edges.iter().map(|e| map(e, e.start, 0.0)).collect(), m(end));
    }
    let pts: Vec<Point2> = edges.iter().map(|e| e.start).chain([end]).collect();
    let n = edges.len();
    let out = (0..n)
        .map(|j| {
            let k = n - 1 - j;
            map(&edges[k], pts[k + 1], std::f64::consts::PI)
        })
        .collect();
    (out, m(pts[0]))
}

/// `p` mapped by the plan map `m` (which flips orientation when `flip`).
fn mapped(
    p: &Project,
    m: &dyn Fn(Point2) -> Point2,
    angle: &dyn Fn(f64) -> f64,
    flip: bool,
) -> Project {
    let alongs = if flip && !p.windows.is_empty() {
        tectora_core::edit::transform::window_alongs(p)
    } else {
        Vec::new()
    };
    let mut q = p.clone();
    for part in &mut q.parts {
        let first = part
            .edges
            .first()
            .map_or(Point2::new(0.0, 0.0), |e| e.start);
        part.edges = chain(&part.edges, first, m, angle, flip).0;
    }
    for d in &mut q.dormers {
        let (edges, end) = chain(&d.edges, d.end, m, angle, flip);
        d.edges = edges;
        d.end = end;
        d.host_wall = d
            .host_wall
            .map(|[a, b]| if flip { [m(b), m(a)] } else { [m(a), m(b)] });
    }
    for c in q.chimneys.iter_mut().chain(q.roof_openings.iter_mut()) {
        c.corners = c.corners.iter().map(|&v| m(v)).collect();
        if flip {
            c.corners.reverse();
        }
    }
    for (i, w) in q.windows.iter_mut().enumerate() {
        let corner = match alongs.get(i).copied().flatten() {
            Some(a) if flip => Point2::new(w.x + w.width * a.x, w.y + w.width * a.y),
            None if flip => {
                let c = m(Point2::new(w.x + w.width / 2.0, w.y + w.height / 2.0));
                w.x = c.x - w.width / 2.0;
                w.y = c.y - w.height / 2.0;
                continue;
            }
            _ => Point2::new(w.x, w.y),
        };
        let c = m(corner);
        w.x = c.x;
        w.y = c.y;
    }
    for l in &mut q.manual_lines {
        let (a, b) = (
            m(Point2::new(l.a[0], l.a[1])),
            m(Point2::new(l.b[0], l.b[1])),
        );
        l.a = [a.x, a.y, l.a[2]];
        l.b = [b.x, b.y, l.b[2]];
    }
    for f in &mut q.manual_faces {
        f.points = f.points.iter().map(|&v| m(v)).collect();
        if flip {
            f.points.reverse();
        }
    }
    for t in &mut q.towers {
        t.center = m(t.center);
        t.rotation_deg = angle(t.rotation_deg.to_radians())
            .to_degrees()
            .rem_euclid(360.0);
    }
    q
}

/// `p` turned about the origin by `quarter_turns` quarter turns
/// counter-clockwise, exactly ((x, y) -> (-y, x)).
pub fn turned(p: &Project, quarter_turns: usize) -> Project {
    let q = quarter_turns % 4;
    mapped(
        p,
        &|v| turn(v, q),
        &|a| a + q as f64 * std::f64::consts::FRAC_PI_2,
        false,
    )
}

/// `p` mirrored in x ((x, y) -> (-x, y)), each wall keeping its roof.
pub fn mirrored(p: &Project) -> Project {
    mapped(p, &mirror, &|a| std::f64::consts::PI - a, true)
}

/// Pose `k` of 0..8: `k % 4` quarter turns, mirrored first for `k >= 4`.
pub fn pose(p: &Project, k: usize) -> Project {
    if k >= 4 {
        turned(&mirrored(p), k % 4)
    } else {
        turned(p, k)
    }
}

/// `p` moved by `(dx, dy)`, every plan coordinate.
pub fn moved(p: &Project, dx: f64, dy: f64) -> Project {
    mapped(p, &|v| Point2::new(v.x + dx, v.y + dy), &|a| a, false)
}

pub fn area(g: &RoofGeometry) -> f64 {
    g.faces.iter().map(|f| f.area).sum::<f64>() + g.clad_area
}

pub fn lines(g: &RoofGeometry) -> BTreeMap<String, f64> {
    let mut out: BTreeMap<String, f64> = BTreeMap::new();
    for l in &g.lines {
        *out.entry(l.dacad_code().to_string()).or_default() += l.length();
    }
    for (code, len) in &g.minus_lines {
        *out.entry(code.clone()).or_default() -= len;
    }
    out.retain(|_, v| v.abs() > 1e-9);
    out
}

/// The warning kinds of a building, sorted, without `far_from_origin`
/// (which says where the job lies, not what it is).
pub fn kinds(g: &RoofGeometry) -> Vec<WarningKind> {
    let mut k: Vec<WarningKind> = g
        .warnings
        .iter()
        .map(|w| w.kind)
        .filter(|k| *k != WarningKind::FarFromOrigin)
        .collect();
    k.sort_by_key(|k| format!("{k:?}"));
    k.dedup();
    k
}

/// What a job gives, by building: area, line totals, warning kinds, and
/// whether it has an error.
pub type Figures = Vec<(f64, BTreeMap<String, f64>, Vec<WarningKind>, bool)>;

pub fn figures(geos: &[RoofGeometry]) -> Figures {
    geos.iter()
        .map(|g| (area(g), lines(g), kinds(g), g.error.is_some()))
        .collect()
}

/// `f` of a mirrored job as figures of the job itself: a mirror turns
/// every left verge (OL) into a right one (OR) and back.
pub fn unmirrored(f: &Figures) -> Figures {
    f.iter()
        .map(|(a, lines, kinds, err)| {
            let l = lines
                .iter()
                .map(|(c, v)| {
                    let c = match c.as_str() {
                        "OL" => "OR".to_string(),
                        "OR" => "OL".to_string(),
                        _ => c.clone(),
                    };
                    (c, *v)
                })
                .collect();
            (*a, l, kinds.clone(), *err)
        })
        .collect()
}

/// `Err` naming the first difference of `a` and `b` beyond `area_tol`
/// (m²) and `line_tol` (m).
pub fn same(a: &Figures, b: &Figures, area_tol: f64, line_tol: f64) -> Result<(), String> {
    if a.len() != b.len() {
        return Err(format!("{} against {} buildings", a.len(), b.len()));
    }
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        if x.3 != y.3 {
            return Err(format!("building {i}: error {} against {}", x.3, y.3));
        }
        if (x.0 - y.0).abs() > area_tol {
            return Err(format!("building {i}: area {:.4} against {:.4}", x.0, y.0));
        }
        let codes: std::collections::BTreeSet<&String> = x.1.keys().chain(y.1.keys()).collect();
        for c in codes {
            let (u, v) = (
                x.1.get(c).copied().unwrap_or(0.0),
                y.1.get(c).copied().unwrap_or(0.0),
            );
            if (u - v).abs() > line_tol {
                return Err(format!("building {i}: {c} {u:.4} against {v:.4}"));
            }
        }
        if x.2 != y.2 {
            return Err(format!(
                "building {i}: warnings {:?} against {:?}",
                x.2, y.2
            ));
        }
    }
    Ok(())
}

/// A job of `tests/fixtures/<dir>`.
pub fn fixture(dir: &str, name: &str) -> Project {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(dir)
        .join(format!("{name}.tectora"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    Project::from_json(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// `p` turned about the origin by `deg` degrees; with `mm` every plan
/// coordinate rounded to the millimetre (as a drawing stores it).
pub fn rotated(p: &Project, deg: f64, mm: bool) -> Project {
    let (s, c) = deg.to_radians().sin_cos();
    let r = |v: f64| {
        if mm {
            (v * 1000.0).round() / 1000.0 + 0.0
        } else {
            v
        }
    };
    mapped(
        p,
        &|v| Point2::new(r(v.x * c - v.y * s), r(v.x * s + v.y * c)),
        &|a| a + deg.to_radians(),
        false,
    )
}
