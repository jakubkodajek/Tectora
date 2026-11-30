//! The eave outline of a building and the measurements of a calculated
//! roof against it.

use super::*;

/// The measurements the checks compare with their tolerances.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Measures {
    /// Largest distance of a roof corner outside the eave outline, m.
    pub outside: f64,
    /// Plan area where two faces pass through each other or coincide, m².
    pub overlap: f64,
    /// Relative difference of reported to polygon area of the roof faces.
    pub area: f64,
}

/// The eave outline as pieces: the walls' own polygon and, for every wall,
/// the strip between the wall and its line moved out by the overhang, cut
/// where it meets the neighbouring walls' lines (mitred). On a convex
/// building their union is the walls pushed out by their overhangs; where
/// walls fold around a notch the strips overlap instead of the mitred
/// outline crossing itself. Zero-length walls (direction markers) are left
/// out; where two walls in line have different overhangs the outline steps
/// from one to the other at their common corner.
pub fn eave_outline(part: &RoofPart) -> Vec<Vec<Point2>> {
    let mut p = part.clone();
    p.normalize_ccw();
    let n = p.edges.len();
    // Each wall: its corners and its line moved out (to the right of a
    // counter-clockwise wall).
    let walls: Vec<(Point2, Point2, Point2, Point2)> = (0..n)
        .filter_map(|i| {
            let a = p.edges[i].start;
            let b = p.edges[(i + 1) % n].start;
            let len = a.distance(b);
            (len > 1e-6).then(|| {
                let u = Point2::new((b.x - a.x) / len, (b.y - a.y) / len);
                let ov = p.edges[i].overhang;
                (a, b, Point2::new(a.x + u.y * ov, a.y - u.x * ov), u)
            })
        })
        .collect();
    let m = walls.len();
    let mut pieces = vec![p.outline()];
    if m < 3 {
        return pieces;
    }
    // Where line `i` meets line `j` (j follows i): on line i.
    let meet = |i: usize, j: usize| -> Point2 {
        let (_, corner, p0, u0) = walls[i];
        let (_, _, p1, u1) = walls[j];
        let den = u0.x * u1.y - u0.y * u1.x;
        if den.abs() < 1e-9 {
            // In line (or folding back): leave line i at the corner.
            let t = (corner.x - p0.x) * u0.x + (corner.y - p0.y) * u0.y;
            return Point2::new(p0.x + u0.x * t, p0.y + u0.y * t);
        }
        let t = ((p1.x - p0.x) * u1.y - (p1.y - p0.y) * u1.x) / den;
        Point2::new(p0.x + u0.x * t, p0.y + u0.y * t)
    };
    for (i, &(a, b, p1, u1)) in walls.iter().enumerate() {
        let start = meet((i + m - 1) % m, i);
        // The start on line i itself: where line i-1 meets it, or for walls
        // in line the foot of the corner on line i.
        let start = {
            let t = (start.x - p1.x) * u1.x + (start.y - p1.y) * u1.y;
            Point2::new(p1.x + u1.x * t, p1.y + u1.y * t)
        };
        let end = meet(i, (i + 1) % m);
        pieces.push(vec![a, b, end, start]);
    }
    pieces
}

/// Measures a calculated roof against `outline`, the pieces of the eave
/// outlines ([`eave_outline`]) of every building it may cover.
pub fn measure(outline: &[Vec<Point2>], geo: &RoofGeometry) -> Measures {
    let mut m = Measures::default();
    if outline.iter().all(|piece| piece.len() < 3) {
        return m;
    }
    let faces: Vec<&RoofFace> = roof_faces(geo).collect();
    for p in faces.iter().flat_map(|f| f.polygon.iter()) {
        let q = Point2::new(p[0], p[1]);
        let d = outline
            .iter()
            .map(|piece| outside_by(piece, q))
            .fold(f64::INFINITY, f64::min);
        m.outside = m.outside.max(d);
    }
    let plans: Vec<MultiPolygon<f64>> = faces
        .iter()
        .map(|f| MultiPolygon::new(vec![to_geo(&plan(f))]))
        .collect();
    let planes: Vec<Option<[f64; 3]>> = faces.iter().map(|f| plane_of(&f.polygon)).collect();
    for i in 0..faces.len() {
        for j in i + 1..faces.len() {
            let (Some(pi), Some(pj)) = (planes[i], planes[j]) else {
                continue;
            };
            for piece in plans[i].intersection(&plans[j]) {
                let a = piece.unsigned_area();
                if a < MIN_PIECE {
                    continue;
                }
                if crossing(&piece, pi, pj) {
                    m.overlap += a;
                }
            }
        }
    }
    // Every face that reports an area, also one without an outline: the
    // calculation can give a face one or two corners and tens of square
    // metres (a pitch break at the ridge height; audit MATH-001), and that
    // area is in the roof total.
    let (mut reported, mut polygons) = (0.0, 0.0);
    for f in area_faces(geo) {
        reported += f.area + f.deducted;
        if f.polygon.len() >= 3 {
            polygons += area3(&f.polygon);
        }
    }
    if polygons > 0.0 {
        m.area = (reported - polygons).abs() / polygons;
    }
    m
}
