//! The groups of a job's buildings that are calculated together (audit
//! 2026-12-13 round 2 D1, HUNT-101, ERR-103).
//!
//! Buildings whose eave outlines ([`crate::check::eave_outline`]: the
//! walls grown by each wall's overhang) overlap or lie within [`GAP`] of
//! each other are one group, transitively; a wall leaning outward
//! (over 90°) groups its building by its roof's reach (round 3 HUNT-201).
//! Every group is calculated as a
//! job of its own: a building that touches nothing does not change the
//! roofs of a joined pair, and a building that fails (or takes long to
//! fail) causes no work and no error for the others.

use crate::geom::Point2;
use crate::model::Project;
use crate::openings::inside;
use crate::result::RoofGeometry;

/// Eave outlines closer than this are one group, m.
pub(crate) const GAP: f64 = 0.05;

/// `[min x, min y, max x, max y]` of `pts`.
fn bbox(pts: &[Point2]) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in pts {
        b[0] = b[0].min(p.x);
        b[1] = b[1].min(p.y);
        b[2] = b[2].max(p.x);
        b[3] = b[3].max(p.y);
    }
    b
}

/// Whether boxes `a` and `b` come within `gap` of each other.
fn boxes_near(a: &[f64; 4], b: &[f64; 4], gap: f64) -> bool {
    a[0] <= b[2] + gap && b[0] <= a[2] + gap && a[1] <= b[3] + gap && b[1] <= a[3] + gap
}

/// Distance of `p` from the segment `a`-`b`.
fn seg_dist(p: Point2, a: Point2, b: Point2) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((p.x - a.x - t * dx).powi(2) + (p.y - a.y - t * dy).powi(2)).sqrt()
}

/// Whether segments `a`-`b` and `c`-`d` cross or touch.
fn segments_meet(a: Point2, b: Point2, c: Point2, d: Point2) -> bool {
    let side =
        |p: Point2, q: Point2, r: Point2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (d1, d2) = (side(c, d, a), side(c, d, b));
    let (d3, d4) = (side(a, b, c), side(a, b, d));
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

/// Whether polygons `a` and `b` overlap or come within [`GAP`].
fn pieces_near(a: &[Point2], b: &[Point2]) -> bool {
    if a.iter().any(|&p| inside(b, p)) || b.iter().any(|&p| inside(a, p)) {
        return true;
    }
    let (n, m) = (a.len(), b.len());
    (0..n).any(|i| {
        let (p, q) = (a[i], a[(i + 1) % n]);
        (0..m).any(|j| {
            let (r, s) = (b[j], b[(j + 1) % m]);
            segments_meet(p, q, r, s)
                || seg_dist(p, r, s) <= GAP
                || seg_dist(q, r, s) <= GAP
                || seg_dist(r, p, q) <= GAP
                || seg_dist(s, p, q) <= GAP
        })
    })
}

/// The longest reach the roof would have, m, before it clamps.
const MAX_REACH: f64 = 1.0e4;

/// How far `part`'s roof can reach beyond its eave box `b` (round 3
/// HUNT-201): 0 unless a wall, pitch break or half-hip leans outward
/// (pitch over 90°). The roof rises at most the box's diagonal times the
/// tangent of its steepest pitch under 90° (the diagonal when there is
/// none) above its highest eave; `h` is that rise plus how far the lowest
/// leaning plane starts under the highest eave, and a plane leaning at
/// `lean` reaches out `h / tan(180° − lean)` over that height; clamped to
/// [`MAX_REACH`].
fn reach(part: &crate::model::RoofPart, b: &[f64; 4]) -> f64 {
    let pitches = || {
        part.edges.iter().flat_map(|e| {
            std::iter::once(e.pitch_deg)
                .chain(e.breaks.iter().map(|k| k.pitch_deg))
                .chain(e.half_hip.iter().map(|h| h.pitch_deg))
                .filter(|p| p.is_finite())
        })
    };
    let lean = pitches().filter(|&p| p > 90.0 + 1e-9).fold(0.0, f64::max);
    if lean <= 0.0 {
        return 0.0;
    }
    let steep = pitches().filter(|&p| p < 90.0 - 1e-9).fold(0.0, f64::max);
    let span = (b[2] - b[0]).hypot(b[3] - b[1]);
    let rise = if steep > 0.0 {
        span * steep.to_radians().tan()
    } else {
        span
    };
    // A leaning plane starts at its own eave (or break, or half-hip) and
    // can lean out up to the highest eave of the building and its rise
    // above it (review of baa62a2: a low leaning wall under high walls).
    let finite = |h: &f64| h.is_finite();
    let top_eave = part
        .edges
        .iter()
        .map(|e| e.eave_height)
        .filter(finite)
        .fold(0.0, f64::max);
    let lowest_lean = part
        .edges
        .iter()
        .flat_map(|e| {
            std::iter::once((e.pitch_deg, e.eave_height))
                .chain(e.breaks.iter().map(|k| (k.pitch_deg, k.height)))
                .chain(e.half_hip.iter().map(|h| (h.pitch_deg, h.height)))
        })
        .filter(|&(p, h)| p > 90.0 + 1e-9 && h.is_finite())
        .map(|(_, h)| h)
        .fold(f64::INFINITY, f64::min);
    let spread = if lowest_lean.is_finite() {
        (top_eave - lowest_lean).max(0.0)
    } else {
        0.0
    };
    let h = rise + spread;
    let r = h / (180.0 - lean).to_radians().tan();
    if r.is_finite() {
        r.clamp(0.0, MAX_REACH)
    } else {
        MAX_REACH
    }
}

/// The groups of `project`'s buildings (indices into `project.parts`),
/// each in ascending order, ordered by their first building: buildings
/// whose eave outlines overlap or lie within [`GAP`] are in one group,
/// transitively; a building whose roof reaches out ([`reach`]) is in one
/// group with every building whose eave box comes within `GAP` and both
/// reaches. A building without a usable outline is a group alone.
pub(crate) fn join_groups(project: &Project) -> Vec<Vec<usize>> {
    let n = project.parts.len();
    let pieces: Vec<Vec<(Vec<Point2>, [f64; 4])>> = project
        .parts
        .iter()
        .map(|part| {
            crate::check::eave_outline(part)
                .into_iter()
                .filter(|p| p.len() >= 3 && p.iter().all(|v| v.x.is_finite() && v.y.is_finite()))
                .map(|p| {
                    let b = bbox(&p);
                    (p, b)
                })
                .collect()
        })
        .collect();
    let boxes: Vec<Option<[f64; 4]>> = pieces
        .iter()
        .map(|ps| {
            let all: Vec<Point2> = ps.iter().flat_map(|(p, _)| p.iter().copied()).collect();
            (!all.is_empty()).then(|| bbox(&all))
        })
        .collect();
    let reach: Vec<f64> = project
        .parts
        .iter()
        .zip(&boxes)
        .map(|(part, b)| b.map_or(0.0, |b| reach(part, &b)))
        .collect();
    let mut root: Vec<usize> = (0..n).collect();
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    for i in 0..n {
        let Some(bi) = boxes[i] else { continue };
        for j in i + 1..n {
            let Some(bj) = boxes[j] else { continue };
            let lean = reach[i] + reach[j];
            if !boxes_near(&bi, &bj, GAP + lean) {
                continue;
            }
            let (ri, rj) = (find(&mut root, i), find(&mut root, j));
            if ri == rj {
                continue;
            }
            if lean > 0.0 {
                // A roof that reaches out joins whatever its reach's box
                // meets: grouping more than needed is safe (before round 2
                // the whole job was one group), missing a join is not.
                root[ri.max(rj)] = ri.min(rj);
                continue;
            }
            crate::work::tick(pieces[i].len() * pieces[j].len());
            let near = pieces[i].iter().any(|(pa, ba)| {
                pieces[j]
                    .iter()
                    .any(|(pb, bb)| boxes_near(ba, bb, GAP) && pieces_near(pa, pb))
            });
            if near {
                root[ri.max(rj)] = ri.min(rj);
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut at: Vec<Option<usize>> = vec![None; n];
    for i in 0..n {
        let r = find(&mut root, i);
        match at[r] {
            Some(g) => groups[g].push(i),
            None => {
                at[r] = Some(groups.len());
                groups.push(vec![i]);
            }
        }
    }
    groups
}

/// A group of a job as a job of its own: its buildings in order, the
/// dormers whose nearest building ([`super::departure::nearest_part`] of
/// the whole job) is in the group, and every chimney, opening, window,
/// tower and hand-drawn line and face of the job (they cut only the roofs
/// they lie on, and keep their numbers). Returns the job and, for each of
/// its dormers, the dormer's index in `project`.
fn sub_project(
    project: &Project,
    group: &[usize],
    owner: &[Option<usize>],
) -> (Project, Vec<usize>) {
    let mut sub = project.clone();
    sub.parts = group
        .iter()
        .filter_map(|&i| project.parts.get(i).cloned())
        .collect();
    let ids: Vec<usize> = (0..project.dormers.len())
        .filter(|&d| {
            owner
                .get(d)
                .copied()
                .flatten()
                .is_some_and(|p| group.contains(&p))
        })
        .collect();
    sub.dormers = ids.iter().map(|&d| project.dormers[d].clone()).collect();
    (sub, ids)
}

/// `geo`, calculated as a building of the group `group` with the dormers
/// `dormers` of the job, with its building and dormer numbers turned into
/// the job's.
fn into_job(geo: &mut RoofGeometry, group: &[usize], dormers: &[usize]) {
    let part = |j: &mut usize| *j = group.get(*j).copied().unwrap_or(*j);
    geo.joined_with.iter_mut().for_each(part);
    if let Some(e) = geo.error.as_mut() {
        if e.parts.is_empty() && group.len() == 1 {
            // A building calculated alone failed on its own.
            e.parts = group.to_vec();
        } else {
            e.parts.iter_mut().for_each(part);
        }
    }
    for d in geo.warnings.iter_mut().filter_map(|w| w.dormer.as_mut()) {
        *d = dormers.get(*d).copied().unwrap_or(*d);
    }
}

/// The roofs of `project` (one per building, in order) with each group of
/// `groups` calculated alone by `calc(group number, group's job)` and put
/// back by building number.
pub(crate) fn assembled(
    project: &Project,
    groups: &[Vec<usize>],
    mut calc: impl FnMut(usize, &Project) -> Vec<RoofGeometry>,
) -> Vec<RoofGeometry> {
    let owners: Vec<Option<usize>> = project
        .dormers
        .iter()
        .map(|d| super::departure::nearest_part(project, d))
        .collect();
    let mut geos: Vec<RoofGeometry> = (0..project.parts.len())
        .map(|_| RoofGeometry::default())
        .collect();
    for (k, group) in groups.iter().enumerate() {
        let (sub, dormers) = sub_project(project, group, &owners);
        for (j, mut g) in calc(k, &sub).into_iter().enumerate() {
            into_job(&mut g, group, &dormers);
            if let Some(slot) = group.get(j).and_then(|&i| geos.get_mut(i)) {
                *slot = g;
            }
        }
    }
    geos
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{EdgeDef, RoofPart};

    fn rect(x: f64, y: f64, w: f64, h: f64, overhang: f64) -> RoofPart {
        let edge = |x: f64, y: f64| -> EdgeDef {
            serde_json::from_value(serde_json::json!({
                "start": { "x": x, "y": y }, "pitch_deg": 30.0,
                "eave_height": 3.0, "overhang": overhang,
            }))
            .unwrap()
        };
        RoofPart::new(
            "A",
            vec![
                edge(x, y),
                edge(x + w, y),
                edge(x + w, y + h),
                edge(x, y + h),
            ],
        )
    }

    fn job(parts: Vec<RoofPart>) -> Project {
        let mut p = Project::new("groups");
        p.parts = parts;
        p
    }

    #[test]
    fn buildings_within_five_centimetres_of_eave_are_one_group() {
        // Walls 1.0 m apart, overhangs 0.48 each: eaves 4 cm apart.
        let p = job(vec![
            rect(0.0, 0.0, 8.0, 6.0, 0.48),
            rect(9.0, 0.0, 6.0, 6.0, 0.48),
        ]);
        assert_eq!(join_groups(&p), vec![vec![0, 1]]);
        // Overhangs 0.47: eaves 6 cm apart.
        let p = job(vec![
            rect(0.0, 0.0, 8.0, 6.0, 0.47),
            rect(9.0, 0.0, 6.0, 6.0, 0.47),
        ]);
        assert_eq!(join_groups(&p), vec![vec![0], vec![1]]);
    }

    #[test]
    fn groups_are_transitive_and_ordered_by_their_first_building() {
        let p = job(vec![
            rect(0.0, 0.0, 5.0, 5.0, 0.0),
            rect(30.0, 0.0, 5.0, 5.0, 0.0),
            rect(10.0, 0.0, 5.0, 5.0, 0.0),
            rect(5.0, 0.0, 5.0, 5.0, 0.0),
        ]);
        assert_eq!(join_groups(&p), vec![vec![0, 2, 3], vec![1]]);
    }

    #[test]
    fn a_wall_leaning_towards_a_neighbour_joins_it() {
        // Round 3 HUNT-201: two plain buildings 1 m apart are two groups;
        // with a wall of 120° towards the other, its roof reaches over the
        // other one and they are one.
        let plain = job(vec![
            rect(0.0, 0.0, 8.0, 6.0, 0.3),
            rect(9.0, 0.0, 6.0, 6.0, 0.0),
        ]);
        assert_eq!(join_groups(&plain), vec![vec![0], vec![1]]);
        let mut lean = plain.clone();
        lean.parts[0].edges[1].pitch_deg = 120.0;
        assert_eq!(join_groups(&lean), vec![vec![0, 1]]);
        // A building far beyond its reach stays alone.
        let mut far = lean.clone();
        for e in &mut far.parts[1].edges {
            e.start = Point2::new(e.start.x + 500.0, e.start.y);
        }
        assert_eq!(join_groups(&far), vec![vec![0], vec![1]]);
    }

    #[test]
    fn a_low_wall_leaning_under_high_walls_reaches_from_its_own_eave() {
        // Review of baa62a2: walls at 8 m with a flat roof and one wall of
        // 120° at 3 m: that roof leans out over 5 m more than the roof's
        // own rise, and a neighbour 1.2 m off its eave box is reached.
        let mut lean = job(vec![
            rect(0.0, 0.0, 8.0, 6.0, 0.3),
            rect(9.5, 0.0, 6.0, 6.0, 0.0),
        ]);
        for (i, e) in lean.parts[0].edges.iter_mut().enumerate() {
            if i == 1 {
                e.pitch_deg = 120.0;
            } else {
                e.pitch_deg = 10.0;
                e.eave_height = 8.0;
            }
        }
        assert_eq!(join_groups(&lean), vec![vec![0, 1]]);
    }

    #[test]
    fn a_pitch_break_or_half_hip_leaning_out_joins_the_neighbour() {
        // Round 4 TEST-404: the lean is on a pitch break or a half-hip at
        // 120°, the walls themselves at 60°; the reach counts them as it
        // counts a wall (pinned as it is, mutant M6 of the review).
        let mut steep = job(vec![
            rect(0.0, 0.0, 8.0, 6.0, 0.3),
            rect(9.0, 0.0, 6.0, 6.0, 0.0),
        ]);
        for e in &mut steep.parts[0].edges {
            e.pitch_deg = 60.0;
        }
        assert_eq!(join_groups(&steep), vec![vec![0], vec![1]]);
        let mut broken = steep.clone();
        let e = &mut broken.parts[0].edges[1];
        e.breaks.push(crate::model::PitchBreak {
            height: e.eave_height + 1.0,
            pitch_deg: 120.0,
        });
        assert_eq!(join_groups(&broken), vec![vec![0, 1]]);
        let mut hipped = steep.clone();
        let e = &mut hipped.parts[0].edges[1];
        e.half_hip = Some(crate::model::HalfHip {
            height: e.eave_height + 1.0,
            pitch_deg: 120.0,
        });
        assert_eq!(join_groups(&hipped), vec![vec![0, 1]]);
        // Beyond the reach they stay apart.
        for p in [&mut broken, &mut hipped] {
            for e in &mut p.parts[1].edges {
                e.start = Point2::new(e.start.x + 500.0, e.start.y);
            }
            assert_eq!(join_groups(p), vec![vec![0], vec![1]]);
        }
    }

    #[test]
    fn a_building_inside_another_is_in_its_group() {
        let p = job(vec![
            rect(0.0, 0.0, 20.0, 20.0, 0.5),
            rect(5.0, 5.0, 4.0, 4.0, 0.0),
        ]);
        assert_eq!(join_groups(&p), vec![vec![0, 1]]);
    }
}
