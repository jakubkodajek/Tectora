//! Roof windows, chimneys and roof openings stay on the roof (Jakub,
//! 2026-11-28: "a window and similar things must not go outside the roof").
//!
//! [no source: Tectora's own editor rule; DACAD accepts such objects and
//! the core reports one wholly off the roof with `WindowOffRoof`,
//! `ChimneyOffRoof` or `OpeningOffRoof`.] The roof results are unchanged:
//! this only refuses an edit that would put an object (partly) beyond the
//! calculated roof, in the editor and in every MCP write alike.
//!
//! An object is on the roof when its plan outline lies within the plan of
//! the bare roof's faces (the calculated roof without dormers, chimneys,
//! openings and windows, overhangs included), up to [`SLACK`] for rounding
//! along the eave and verge lines, and up to hairline gaps: the facets of a
//! curved roof (apse, rounded corner, many-sided cone) do not share their
//! apex exactly (up to 0.8 mm), so the union of the faces has slivers
//! between them; a piece of the object off the roof thinner than
//! [`MIN_WIDTH`] (the core's 2 cm point tolerance) is such a gap, not an
//! edge. A tower's shaft is not roof: an object within it is off the roof.
//! A dormer is judged against the towers' shafts only (Jakub, 2026-11-30,
//! audit r22 UX-2102): a new or moved dormer whose calculated roof runs
//! into a shaft is refused; one the job already has keeps calculating with
//! the `objects_overlap` warning. The other way round, a new or moved
//! tower whose shaft would stand over a chimney, window, opening or dormer
//! is refused (`tower_over_object`, owner decision 1 of audit r23). For
//! the shafts only an overlap the job did not have, or a bigger one, is
//! refused (owner decision 2 of audit r23): a stored overlap stays
//! editable (moves, turns and copies of its building, heights, materials).
//! Only what a write introduces is judged:
//! an object that the job already had as it is stays, even when a later
//! change of the walls leaves it off the roof (the warning says so), and a
//! roof that is not calculated, or calculated with an error, judges nothing.

use geo::{Area, BooleanOps, MultiPolygon};
use serde::Serialize;

use super::position::{bare_roof, outline};
use super::transform::{ItemKind, ItemRef};
use crate::check::to_geo;
use crate::model::Project;

/// Plan area of an object that may lie beyond the roof's outline, m²
/// (1 cm²: the rounding of a corner placed on the eave or a verge).
pub const SLACK: f64 = 1e-4;

/// How much an overlap of an object and a shaft the job already had may
/// change before it counts as bigger, m²: a copied or turned building has
/// its corners rounded to the millimetre, which moves a dormer's roof
/// against its tower's shaft by a few cm² (audit r23 design 1).
pub const GROWTH_SLACK: f64 = 0.01;

/// Width below which a piece of an object off the roof is a gap between
/// faces, m (the core's point tolerance, 2 cm). An object past the eave or
/// verge by less than this is on the roof.
pub const MIN_WIDTH: f64 = 0.02;

/// A window, chimney or opening a write would put (partly) off the roof,
/// a dormer it would put into a tower's shaft, or an object a tower set by
/// the write would stand over.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct OffRoof {
    #[serde(flatten)]
    pub item: ItemRef,
    /// The part of its plan area off the roof, m².
    pub off_area: f64,
    /// The tower whose shaft the object stands in, when that is why it is
    /// off the roof.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tower: Option<usize>,
    /// The write sets tower `tower` over this object (a new or moved
    /// tower, refused `tower_over_object`), not the object into a shaft.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_tower: bool,
}

/// The area of the pieces of `m` that are wider than [`MIN_WIDTH`]: a
/// piece's mean width is twice its area over its perimeter.
fn solid_area(m: &MultiPolygon<f64>) -> f64 {
    let ring = |r: &geo::LineString<f64>| -> f64 {
        r.0.windows(2)
            .map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y))
            .sum()
    };
    m.0.iter()
        .map(|poly| {
            let area = poly.unsigned_area();
            let perimeter = ring(poly.exterior()) + poly.interiors().iter().map(ring).sum::<f64>();
            if perimeter > 0.0 && 2.0 * area / perimeter >= MIN_WIDTH {
                area
            } else {
                0.0
            }
        })
        .sum()
}

/// The objects of `after` that `before` did not have where they are: new
/// ones and moved or reshaped ones (compared by their plan, so a deletion
/// that shifts the list does not count as a change of the ones after it,
/// and a chimney's new top height is no move).
fn introduced(before: Option<&Project>, after: &Project) -> Vec<ItemRef> {
    let mut out = Vec::new();
    let mut add = |kind: ItemKind, n: usize, had: &dyn Fn(usize) -> bool| {
        out.extend(
            (0..n)
                .filter(|&i| !had(i))
                .map(|index| ItemRef { kind, index }),
        );
    };
    add(ItemKind::Window, after.windows.len(), &|i| {
        before.is_some_and(|b| b.windows.contains(&after.windows[i]))
    });
    add(ItemKind::Chimney, after.chimneys.len(), &|i| {
        before.is_some_and(|b| {
            b.chimneys
                .iter()
                .any(|c| c.corners == after.chimneys[i].corners)
        })
    });
    add(ItemKind::Dormer, after.dormers.len(), &|i| {
        before.is_some_and(|b| b.dormers.contains(&after.dormers[i]))
    });
    add(ItemKind::RoofOpening, after.roof_openings.len(), &|i| {
        before.is_some_and(|b| {
            b.roof_openings
                .iter()
                .any(|c| c.corners == after.roof_openings[i].corners)
        })
    });
    out
}

/// The towers of `after` that `before` did not have where they stand: new
/// and moved, turned or widened ones, compared by their footprint (a tier,
/// a height or a material changes no shaft).
fn introduced_towers(before: Option<&Project>, after: &Project) -> Vec<usize> {
    let had: Vec<Vec<crate::geom::Point2>> = before
        .map(|b| {
            b.towers
                .iter()
                .map(crate::tower::Tower::footprint)
                .collect()
        })
        .unwrap_or_default();
    (0..after.towers.len())
        .filter(|&i| {
            let fp = after.towers[i].footprint();
            !had.contains(&fp)
        })
        .collect()
}

/// The plan of dormer `index` of `project` as the calculation gives it
/// (its faces, and its outline where the producer keeps one), calculated
/// with the walls and this dormer alone; empty when it does not exist or
/// is not calculated.
fn dormer_plan(project: &Project, index: usize) -> Vec<Vec<crate::geom::Point2>> {
    let Some(d) = project.dormers.get(index) else {
        return Vec::new();
    };
    let mut alone = project.clone();
    alone.dormers = vec![d.clone()];
    alone.towers.clear();
    alone.windows.clear();
    alone.chimneys.clear();
    alone.roof_openings.clear();
    let geos = crate::calc::generate_project(&alone);
    geos.iter()
        .flat_map(|g| {
            (g.faces.iter())
                .filter(|f| f.edge == usize::MAX && f.pitch_deg < 89.9 && f.polygon.len() >= 3)
                .map(|f| {
                    (f.polygon.iter())
                        .map(|q| crate::geom::Point2::new(q[0], q[1]))
                        .collect::<Vec<_>>()
                })
                .chain(g.footprints.iter().cloned())
        })
        .filter(|s| s.len() >= 3 && s.iter().all(|p| p.x.is_finite() && p.y.is_finite()))
        .collect()
}

/// How much of an object's plan lies within the towers' shafts.
#[derive(Debug, Clone, Default)]
struct Overlap {
    /// Solid area within any shaft, m².
    total: f64,
    /// Solid area within each tower's shaft, m², by tower index.
    shares: Vec<(usize, f64)>,
}

impl Overlap {
    /// The tower holding the largest share.
    fn tower(&self) -> Option<usize> {
        (self.shares.iter())
            .filter(|s| s.1 > SLACK)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|s| s.0)
    }

    fn share(&self, tower: usize) -> f64 {
        (self.shares.iter())
            .find(|s| s.0 == tower)
            .map_or(0.0, |s| s.1)
    }
}

/// One side of a write (the job before or after it): the bare roof, which
/// is calculated when first needed, the towers' shafts, and the overlaps
/// worked out so far (each a calculation for a dormer).
struct Side<'a> {
    p: &'a Project,
    bare: std::cell::OnceCell<Vec<crate::roof::RoofGeometry>>,
    /// Every tower's shaft (the objects are judged against these).
    shafts: Vec<(usize, MultiPolygon<f64>)>,
    /// The shafts of the towers without problems (the dormers'), as
    /// before audit r23.
    sound: Vec<usize>,
    seen: std::cell::RefCell<std::collections::HashMap<ItemRef, Overlap>>,
}

impl<'a> Side<'a> {
    fn new(p: &'a Project) -> Self {
        let mut shafts = Vec::new();
        let mut sound = Vec::new();
        for (i, t) in p.towers.iter().enumerate() {
            let fp = t.footprint();
            if fp.len() >= 3 {
                shafts.push((i, MultiPolygon::new(vec![to_geo(&fp)])));
                if t.problems().is_empty() {
                    sound.push(i);
                }
            }
        }
        Side {
            p,
            bare: std::cell::OnceCell::new(),
            shafts,
            sound,
            seen: std::cell::RefCell::new(std::collections::HashMap::new()),
        }
    }

    fn bare(&self) -> &[crate::roof::RoofGeometry] {
        self.bare.get_or_init(|| bare_roof(self.p))
    }

    fn count(&self, kind: ItemKind) -> usize {
        match kind {
            ItemKind::Window => self.p.windows.len(),
            ItemKind::Chimney => self.p.chimneys.len(),
            ItemKind::RoofOpening => self.p.roof_openings.len(),
            ItemKind::Dormer => self.p.dormers.len(),
            _ => 0,
        }
    }

    /// The plan of `item`: a dormer's calculated roof, the outline of the
    /// others (a window's in its face); `None` when it has none.
    fn plan(&self, item: ItemRef) -> Option<MultiPolygon<f64>> {
        if item.kind == ItemKind::Dormer {
            let mut m = MultiPolygon::<f64>::new(Vec::new());
            for s in dormer_plan(self.p, item.index) {
                m = m.union(&MultiPolygon::new(vec![to_geo(&s)]));
            }
            return (!m.0.is_empty()).then_some(m);
        }
        let pts = outline(self.p, self.bare(), item)?;
        (pts.len() >= 3).then(|| MultiPolygon::new(vec![to_geo(&pts)]))
    }

    /// How much of `item` lies within the shafts (none without towers).
    fn overlap(&self, item: ItemRef) -> Overlap {
        if let Some(o) = self.seen.borrow().get(&item) {
            return o.clone();
        }
        let shafts: Vec<&(usize, MultiPolygon<f64>)> = (self.shafts.iter())
            .filter(|(i, _)| item.kind != ItemKind::Dormer || self.sound.contains(i))
            .collect();
        let o = if shafts.is_empty() {
            Overlap::default()
        } else {
            self.plan(item).map_or_else(Overlap::default, |plan| {
                let mut all = MultiPolygon::<f64>::new(Vec::new());
                let mut shares = Vec::new();
                for (i, s) in shafts {
                    all = all.union(s);
                    shares.push((*i, solid_area(&plan.intersection(s))));
                }
                Overlap {
                    total: solid_area(&plan.intersection(&all)),
                    shares,
                }
            })
        };
        self.seen.borrow_mut().insert(item, o.clone());
        o
    }
}

/// Whether the write makes `item`'s overlap with the shafts (`now`, m²,
/// in `after`) one the job did not have, or a bigger one (audit r23 design
/// 1): against the same object when `before` has as many of its kind (a
/// move, a turn, an edit in place), else against the largest overlap of
/// that kind in `before` (a copied building, a deletion that shifted the
/// list). For a new job (`before` `None`) every overlap is new. The
/// `before` side is calculated only here, so an edit that makes no
/// overlap costs no more.
fn grew(before: Option<&Side>, after: &Side, item: ItemRef, now: f64) -> bool {
    if now <= SLACK {
        return false;
    }
    let Some(b) = before else {
        return true;
    };
    let n = b.count(item.kind);
    let had = if n == after.count(item.kind) {
        b.overlap(item).total
    } else {
        (0..n)
            .map(|index| {
                b.overlap(ItemRef {
                    kind: item.kind,
                    index,
                })
                .total
            })
            .fold(0.0, f64::max)
    };
    now > had + GROWTH_SLACK
}

/// Whether the plan boxes of `a` and `b` meet, `margin` m apart at most.
fn boxes_meet(a: &[crate::geom::Point2], b: &[crate::geom::Point2], margin: f64) -> bool {
    let bbox = |s: &[crate::geom::Point2]| {
        s.iter().fold(
            [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ],
            |r, p| [r[0].min(p.x), r[1].min(p.y), r[2].max(p.x), r[3].max(p.y)],
        )
    };
    let (a, b) = (bbox(a), bbox(b));
    a[0] - margin <= b[2] && b[0] - margin <= a[2] && a[1] - margin <= b[3] && b[1] - margin <= a[3]
}

/// The plan points whose box holds dormer `d` wherever its roof runs: the
/// eave outline of its host building (the one nearest to its start, as the
/// calculation's departures take it), and its own wall points. A dormer's
/// roof runs from its front walls up the slope to the main roof, often
/// several metres, so its walls alone miss a tower over its back (audit
/// r24 HUNT-2301); the host's box still keeps a tower on another house
/// from calculating every dormer.
fn host_box(project: &Project, d: &crate::model::Dormer) -> Vec<crate::geom::Point2> {
    let mut pts: Vec<_> = d.edges.iter().map(|e| e.start).collect();
    pts.push(d.end);
    let at = d.edges.first().map_or(d.end, |e| e.start);
    let host = (0..project.parts.len()).min_by(|&a, &b| {
        crate::engine::outline_distance(&project.parts[a], at)
            .total_cmp(&crate::engine::outline_distance(&project.parts[b], at))
    });
    if let Some(k) = host {
        pts.extend(
            crate::check::eave_outline(&project.parts[k])
                .into_iter()
                .flatten(),
        );
    }
    pts.retain(|p| p.x.is_finite() && p.y.is_finite());
    pts
}

/// The tower whose shaft dormer `index` of `project` runs into (the one
/// holding most of it), with the plan area the dormer has within the
/// shafts (m²): `None` when the job has no tower or the dormer stays clear
/// of every shaft (up to [`SLACK`] and hairline pieces, as for the other
/// objects).
pub fn dormer_in_shaft(project: &Project, index: usize) -> Option<(usize, f64)> {
    dormer_into_shaft(None, project, index)
}

/// [`dormer_in_shaft`] for an edit from `before`: `None` also when the
/// dormer's overlap with the shafts is one `before` already had and the
/// edit does not make it bigger (audit r23 HUNT-2202: a stored overlap
/// stays editable; the dormer bar and dialog ask this).
pub fn dormer_into_shaft(
    before: Option<&Project>,
    after: &Project,
    index: usize,
) -> Option<(usize, f64)> {
    if after.towers.is_empty() {
        return None;
    }
    let item = ItemRef {
        kind: ItemKind::Dormer,
        index,
    };
    let a = Side::new(after);
    let o = a.overlap(item);
    let b = before.map(Side::new);
    if !grew(b.as_ref(), &a, item, o.total) {
        return None;
    }
    o.tower().map(|t| (t, o.total))
}

/// The first object that the write from `before` to `after` puts (partly)
/// off the calculated roof (see the module), the first dormer it puts
/// into a tower's shaft, or the first object a new or moved tower would
/// stand over (`by_tower`), or `None`. Only an overlap of an object and a
/// shaft that the job did not have, or a bigger one, is refused (audit r23
/// design 1): moving, turning or copying a building whose tower already
/// stands over a dormer, or narrowing that dormer, passes. `before` is
/// `None` for a new job: then everything is judged.
pub fn object_off_roof(before: Option<&Project>, after: &Project) -> Option<OffRoof> {
    let judged = introduced(before, after);
    let towers = if after.towers.is_empty() {
        Vec::new()
    } else {
        introduced_towers(before, after)
    };
    if judged.is_empty() && towers.is_empty() {
        return None;
    }
    let a = Side::new(after);
    let b = before.map(Side::new);
    // Dormers against the shafts only, before the roof is calculated for
    // the others (each a calculation of its own, only in a job with towers).
    if !after.towers.is_empty() {
        for &item in judged.iter().filter(|it| it.kind == ItemKind::Dormer) {
            let o = a.overlap(item);
            if grew(b.as_ref(), &a, item, o.total) {
                return Some(OffRoof {
                    item,
                    off_area: o.total,
                    tower: o.tower(),
                    by_tower: false,
                });
            }
        }
    }
    let objects: Vec<ItemRef> = (judged.iter().copied())
        .filter(|it| it.kind != ItemKind::Dormer)
        .collect();
    if !objects.is_empty()
        && let Some(off) = objects_off(&a, b.as_ref(), &objects)
    {
        return Some(off);
    }
    // A new or moved tower over an object of the job (owner decision 1 of
    // audit r23): every object it would cover, new or not, unless the job
    // had that overlap already (a tower moved with its building).
    for t in towers {
        let Some((_, shaft)) = a.shafts.iter().find(|(i, _)| *i == t) else {
            continue;
        };
        let fp: Vec<crate::geom::Point2> = (shaft.0.iter())
            .flat_map(|poly| poly.exterior().0.iter())
            .map(|c| crate::geom::Point2::new(c.x, c.y))
            .collect();
        for kind in [
            ItemKind::Chimney,
            ItemKind::Window,
            ItemKind::RoofOpening,
            ItemKind::Dormer,
        ] {
            for index in 0..a.count(kind) {
                let item = ItemRef { kind, index };
                if kind == ItemKind::Dormer {
                    // Each dormer test is a calculation: only those near.
                    let Some(d) = after.dormers.get(index) else {
                        continue;
                    };
                    if !a.sound.contains(&t) || !boxes_meet(&host_box(after, d), &fp, 2.0) {
                        continue;
                    }
                }
                let o = a.overlap(item);
                let share = o.share(t);
                if share > SLACK && grew(b.as_ref(), &a, item, o.total) {
                    return Some(OffRoof {
                        item,
                        off_area: share,
                        tower: Some(t),
                        by_tower: true,
                    });
                }
            }
        }
    }
    None
}

/// The first of `judged` (windows, chimneys, openings of `a`) off the
/// calculated roof: against the roof with the shafts cut out when the write
/// makes the object's overlap with a shaft new or bigger, else against the
/// roof as it is (a stored overlap stays editable).
fn objects_off(a: &Side, b: Option<&Side>, judged: &[ItemRef]) -> Option<OffRoof> {
    let bare = a.bare();
    if bare.is_empty() || bare.iter().any(|g| g.error.is_some()) {
        return None;
    }
    let mut roof = MultiPolygon::<f64>::new(Vec::new());
    for f in bare.iter().flat_map(|g| &g.faces) {
        if f.polygon.len() < 3 {
            continue;
        }
        let plan: Vec<_> = f
            .polygon
            .iter()
            .map(|q| crate::geom::Point2::new(q[0], q[1]))
            .collect();
        roof = roof.union(&MultiPolygon::new(vec![to_geo(&plan)]));
    }
    if roof.unsigned_area() <= 0.0 {
        return None;
    }
    let mut cut = roof.clone();
    for (_, s) in &a.shafts {
        cut = cut.difference(s);
    }
    judged.iter().copied().find_map(|item| {
        let pts = outline(a.p, bare, item)?;
        if pts.len() < 3 {
            return None;
        }
        let obj = MultiPolygon::new(vec![to_geo(&pts)]);
        let into_shaft = !a.shafts.is_empty() && {
            let o = a.overlap(item);
            grew(b, a, item, o.total)
        };
        let off = obj.difference(if into_shaft { &cut } else { &roof });
        let off_area = solid_area(&off);
        (off_area > SLACK).then(|| OffRoof {
            item,
            off_area,
            tower: into_shaft
                .then(|| {
                    (a.shafts.iter())
                        .find(|(_, s)| off.intersection(s).unsigned_area() > SLACK)
                        .map(|&(i, _)| i)
                })
                .flatten(),
            by_tower: false,
        })
    })
}

fn kind_name(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Window => "roof window",
        ItemKind::Chimney => "chimney",
        ItemKind::Dormer => "dormer",
        _ => "roof opening",
    }
}

/// The refusal of `off` as the MCP tools and the save say it: starts with
/// `object_off_roof:` or, for a tower set over an object,
/// `tower_over_object:`.
pub fn off_roof_message(off: &OffRoof) -> String {
    if off.by_tower {
        return format!(
            "tower_over_object: tower {} would stand over {} {} ({:.2} m²); move the tower or the object",
            off.tower.unwrap_or(0),
            kind_name(off.item.kind),
            off.item.index,
            off.off_area
        );
    }
    if off.item.kind == ItemKind::Dormer {
        return format!(
            "object_off_roof: dormer {} would run {:.2} m² into the shaft of tower {}; a dormer must stay clear of a tower's shaft: move it or make it narrower",
            off.item.index,
            off.off_area,
            off.tower.unwrap_or(0)
        );
    }
    let within = off
        .tower
        .map(|t| format!(" (inside the shaft of tower {t})"))
        .unwrap_or_default();
    format!(
        "object_off_roof: {} {} would lie {:.2} m² off the roof{within}; place it within the roof's outline",
        kind_name(off.item.kind),
        off.item.index,
        off.off_area
    )
}

/// [`object_off_roof`] as a refusal for a write (MCP `commit`, the app's
/// save), with the object named as the MCP tools name it.
pub fn check_objects_write(before: Option<&Project>, after: &Project) -> Result<(), String> {
    match crate::model::guarded(|| object_off_roof(before, after))
        .ok()
        .flatten()
    {
        Some(off) => Err(off_roof_message(&off)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point2;
    use crate::model::{Chimney, RoofWindow};

    /// The 12 x 8 m gable example, 40°, 0.5 m overhang: the roof's plan runs
    /// from x = -0.5 to 12.5 and y = -0.5 to 8.5.
    fn gable() -> Project {
        crate::examples::find("gable")
            .expect("gable example")
            .project()
    }

    fn square(x: f64, y: f64, s: f64) -> Chimney {
        Chimney {
            corners: vec![
                Point2::new(x, y),
                Point2::new(x + s, y),
                Point2::new(x + s, y + s),
                Point2::new(x, y + s),
            ],
            height: 9.0,
        }
    }

    #[test]
    fn an_object_within_the_roof_passes_one_across_its_edge_is_refused() {
        let before = gable();
        let mut p = before.clone();
        p.chimneys.push(square(8.0, 5.5, 0.6));
        assert_eq!(object_off_roof(Some(&before), &p), None);
        // Across the verge at x = 12.5: 0.3 x 0.6 m off.
        p.chimneys[0] = square(12.2, 5.5, 0.6);
        let off = object_off_roof(Some(&before), &p).expect("refused");
        assert_eq!(
            off.item,
            ItemRef {
                kind: ItemKind::Chimney,
                index: 0
            }
        );
        assert!((off.off_area - 0.18).abs() < 1e-3, "{}", off.off_area);
        assert!(
            check_objects_write(Some(&before), &p)
                .unwrap_err()
                .starts_with("object_off_roof")
        );
    }

    #[test]
    fn windows_and_openings_are_judged_by_their_outline_in_the_face() {
        let before = gable();
        let mut p = before.clone();
        p.windows.push(RoofWindow {
            x: 3.0,
            y: 1.5,
            width: 0.78,
            height: 1.18,
        });
        assert_eq!(object_off_roof(Some(&before), &p), None);
        // Its right side beyond the verge.
        p.windows[0].x = 12.0;
        assert_eq!(
            object_off_roof(Some(&before), &p).map(|o| o.item.kind),
            Some(ItemKind::Window)
        );
        p.windows[0].x = 3.0;
        // Wholly outside the building.
        p.roof_openings.push(square(20.0, 20.0, 1.0));
        assert_eq!(
            object_off_roof(Some(&before), &p).map(|o| o.item),
            Some(ItemRef {
                kind: ItemKind::RoofOpening,
                index: 0
            })
        );
    }

    #[test]
    fn only_what_the_write_introduces_is_judged() {
        let mut had = gable();
        had.chimneys.push(square(20.0, 20.0, 1.0));
        // A job that already has an object off the roof stays editable,
        // also that object's top height.
        let mut p = had.clone();
        p.parts[0].edges[0].pitch_deg = 35.0;
        p.chimneys[0].height = 12.0;
        assert_eq!(object_off_roof(Some(&had), &p), None);
        // Moving it further is judged.
        p.chimneys[0] = square(21.0, 20.0, 1.0);
        assert!(object_off_roof(Some(&had), &p).is_some());
        // Deleting an object before it does not make it new.
        let mut two = gable();
        two.chimneys = vec![square(8.0, 5.5, 0.6), square(20.0, 20.0, 1.0)];
        let mut fewer = two.clone();
        fewer.chimneys.remove(0);
        assert_eq!(object_off_roof(Some(&two), &fewer), None);
        // A new job is judged whole.
        assert!(object_off_roof(None, &had).is_some());
    }

    #[test]
    fn a_job_without_a_calculated_roof_judges_nothing() {
        let mut p = gable();
        p.parts.clear();
        p.chimneys.push(square(8.0, 5.5, 0.6));
        assert_eq!(object_off_roof(None, &p), None);
    }

    #[test]
    fn a_corner_exactly_on_the_eave_is_on_the_roof() {
        let before = gable();
        let mut p = before.clone();
        p.chimneys.push(square(2.0, -0.5, 0.6));
        assert_eq!(object_off_roof(Some(&before), &p), None);
    }

    fn example(id: &str) -> Project {
        crate::examples::find(id).expect("example").project()
    }

    fn window(x: f64, y: f64) -> RoofWindow {
        RoofWindow {
            x,
            y,
            width: 0.78,
            height: 1.18,
        }
    }

    /// The 12 x 8 hip roof with its east wall bent into an apse of 4 m: the
    /// facets do not share their apex, the union of the faces has slivers
    /// (review 2026-11-28 MATH-001).
    fn apse() -> Project {
        let mut p = example("hip");
        crate::edit::arcs::bend_wall(&mut p.parts[0], 1, 4.0, None).expect("apse");
        p
    }

    #[test]
    fn objects_wholly_on_a_curved_roof_are_not_refused_for_a_hairline_gap() {
        let before = apse();
        let (mut chimneys, mut windows) = (0, 0);
        for i in 0..8 {
            for j in -7..8 {
                let (x, y) = (12.3 + f64::from(i) * 0.4, 4.0 + f64::from(j) * 0.4 - 0.3);
                let far = [(0.0, 0.0), (0.6, 0.0), (0.0, 0.6), (0.6, 0.6)]
                    .iter()
                    .map(|(dx, dy)| (x + dx - 12.0).hypot(y + dy - 4.0))
                    .fold(0.0, f64::max);
                if far >= 3.6 {
                    continue;
                }
                let mut p = before.clone();
                p.chimneys.push(square(x, y, 0.6));
                assert_eq!(object_off_roof(Some(&before), &p), None, "chimney {x} {y}");
                chimneys += 1;
                let mut p = before.clone();
                p.windows.push(window(x, y));
                assert_eq!(object_off_roof(Some(&before), &p), None, "window {x} {y}");
                windows += 1;
            }
        }
        assert!(chimneys > 40 && windows > 40);
    }

    #[test]
    fn a_rounded_corner_takes_objects_and_the_eave_still_refuses() {
        let mut before = example("hip");
        crate::edit::arcs::round_corner(&mut before.parts[0], 1, 2.0, None).expect("corner");
        for (x, y) in [(10.5, 0.9), (10.2, 0.6), (10.8, 1.2), (9.6, 1.5)] {
            let mut p = before.clone();
            p.chimneys.push(square(x, y, 0.6));
            assert_eq!(object_off_roof(Some(&before), &p), None, "{x} {y}");
        }
        // Past the eave of the straight south side (-0.5 m): 0.3 m off.
        let mut p = before.clone();
        p.chimneys.push(square(5.0, -0.8, 0.6));
        let off = object_off_roof(Some(&before), &p).expect("refused");
        assert!((off.off_area - 0.18).abs() < 1e-3, "{}", off.off_area);
        // And past the curved eave of the apse.
        let apse = apse();
        let mut p = apse.clone();
        p.chimneys.push(square(16.2, 3.7, 0.6));
        assert!(object_off_roof(Some(&apse), &p).is_some());
    }

    #[test]
    fn a_hip_and_an_l_judge_across_their_hips_and_valley() {
        let hip = example("hip");
        let mut p = hip.clone();
        // On the hip line from the corner and across the south-east hip.
        p.chimneys.push(square(0.3, 0.3, 0.6));
        p.chimneys.push(square(11.0, 0.6, 0.6));
        p.windows.push(window(6.0, 3.7));
        assert_eq!(object_off_roof(Some(&hip), &p), None);
        p.chimneys.push(square(12.3, -0.3, 0.6));
        let off = object_off_roof(Some(&hip), &p).expect("refused at the corner");
        assert_eq!(off.item.index, 2);
        assert!((off.off_area - 0.09 * 3.0).abs() < 0.2, "{}", off.off_area);

        let l = example("l-shape");
        let mut p = l.clone();
        // Across the valley at the inner corner (7, 7), and the far wing.
        p.chimneys.push(square(6.7, 6.7, 0.6));
        p.chimneys.push(square(3.0, 11.0, 0.6));
        assert_eq!(object_off_roof(Some(&l), &p), None);
        // The notch of the L (x > 7.5, y > 7.5) is no roof.
        p.chimneys.push(square(9.0, 9.0, 0.6));
        let off = object_off_roof(Some(&l), &p).expect("refused in the notch");
        assert_eq!(off.item.index, 2);
        assert!((off.off_area - 0.36).abs() < 1e-3, "{}", off.off_area);
    }

    #[test]
    fn a_roof_that_does_not_calculate_judges_nothing_even_with_an_object_far_off() {
        let mut p = gable();
        // Two walls: no closed loop, the core ends with an error.
        p.parts[0].edges.truncate(2);
        p.chimneys.push(square(50.0, 50.0, 1.0));
        assert_eq!(object_off_roof(None, &p), None);
        assert_eq!(check_objects_write(None, &p), Ok(()));
    }

    /// Audit r22 TEST-2103 (mutant N01): a chimney 5 cm past the eave of
    /// the gable example (eave line at y = -0.5) is off the roof; 1 cm past
    /// is the tolerated rounding.
    #[test]
    fn a_chimney_five_centimetres_over_the_eave_is_off_the_roof() {
        let before = gable();
        let sq = |y: f64| Chimney {
            corners: vec![
                Point2::new(3.0, y),
                Point2::new(4.0, y),
                Point2::new(4.0, y + 1.0),
                Point2::new(3.0, y + 1.0),
            ],
            height: 9.0,
        };
        let mut p = before.clone();
        p.chimneys.push(sq(-0.55));
        let off = object_off_roof(Some(&before), &p).expect("5 cm over the eave is refused");
        assert!((off.off_area - 0.05).abs() < 1e-3, "{}", off.off_area);
        p.chimneys[0] = sq(-0.51);
        assert_eq!(object_off_roof(Some(&before), &p), None);
    }

    /// The 10 x 8 m hip roof, 40°, eave 3 m, with a square tower 2 m at
    /// (5, 1.6) (shaft y 0.6 to 2.6) and a gable dormer 1.6 m wide whose
    /// front wall stands at y = 0.3 starting at `x`.
    fn tower_and_dormer(x: f64) -> (Project, Project) {
        use crate::edit::dormers::{DormerKind, build_dormer, default_params};
        let edge = |x: f64, y: f64| crate::edit::plain_edge(Point2::new(x, y), 40.0, 3.0, 0.0);
        let mut before = Project::new("Tower");
        before.parts.push(crate::model::RoofPart::new(
            "House",
            vec![
                edge(0.0, 0.0),
                edge(10.0, 0.0),
                edge(10.0, 8.0),
                edge(0.0, 8.0),
            ],
        ));
        before.towers.push(crate::tower::Tower::pyramid(
            Point2::new(5.0, 1.6),
            2.0,
            8.0,
            3.0,
        ));
        let mut after = before.clone();
        let mut d = default_params(DormerKind::Gable, Point2::new(x, 0.3), 0.0, 4.26);
        d.width = 1.6;
        after.dormers.push(build_dormer(&d));
        (before, after)
    }

    /// Audit r22 UX-2102 (Jakub, 2026-11-30: refused, not warned): a new
    /// dormer whose roof runs into a tower's shaft is refused with the
    /// tower named, though its front wall stands in front of the shaft; the
    /// same dormer beside the shaft is not, and one the job already has
    /// stays.
    #[test]
    fn a_dormer_running_into_a_towers_shaft_is_refused() {
        let (before, after) = tower_and_dormer(4.2);
        let off = object_off_roof(Some(&before), &after).expect("refused");
        assert_eq!(off.item.kind, ItemKind::Dormer);
        assert_eq!(off.tower, Some(0));
        assert!(off.off_area > 0.01, "{}", off.off_area);
        let e = check_objects_write(Some(&before), &after).unwrap_err();
        assert!(e.starts_with("object_off_roof: dormer 0"), "{e}");
        assert!(e.contains("tower 0"), "{e}");
        // Already in the job: other edits go on.
        let mut later = after.clone();
        later.parts[0].edges[0].pitch_deg = 42.0;
        assert_eq!(object_off_roof(Some(&after), &later), None);
        // Beside the shaft.
        let (before, after) = tower_and_dormer(0.8);
        assert_eq!(object_off_roof(Some(&before), &after), None);
        // Without the tower nothing is judged for a dormer.
        let mut bare = after.clone();
        bare.towers.clear();
        let mut none = before.clone();
        none.towers.clear();
        assert_eq!(object_off_roof(Some(&none), &bare), None);
    }

    #[test]
    fn an_object_in_a_towers_shaft_is_off_the_roof_and_the_message_names_the_tower() {
        let mut before = gable();
        before.towers.push(crate::tower::Tower::pyramid(
            Point2::new(6.0, 2.0),
            2.0,
            4.0,
            2.0,
        ));
        let mut p = before.clone();
        p.chimneys.push(square(5.8, 1.8, 0.4));
        let off = object_off_roof(Some(&before), &p).expect("in the shaft");
        assert_eq!(off.tower, Some(0));
        assert!((off.off_area - 0.16).abs() < 1e-3, "{}", off.off_area);
        let e = check_objects_write(Some(&before), &p).unwrap_err();
        assert!(e.starts_with("object_off_roof: chimney 0"), "{e}");
        assert!(e.contains("tower 0"), "{e}");
        // Half in, half out of the shaft.
        p.chimneys[0] = square(6.8, 1.6, 0.6);
        assert!(object_off_roof(Some(&before), &p).is_some());
        // Beside the shaft is roof.
        p.chimneys[0] = square(8.0, 1.6, 0.6);
        assert_eq!(object_off_roof(Some(&before), &p), None);
    }
    /// `tower_and_dormer(x)` with the tower added after the dormer (allowed
    /// before audit r23, and a job saved then holds it): the dormer at 4.2
    /// runs about 2.2 m² into the shaft.
    fn dormer_under_tower(x: f64) -> Project {
        let (_, after) = tower_and_dormer(x);
        after
    }

    fn moved(p: &Project, m: crate::edit::transform::PlanMap, copies: u32) -> Project {
        let mut q = p.clone();
        assert!(!crate::edit::transform::transform_part(&mut q, 0, m, copies).is_empty());
        q
    }

    /// Audit r23 HUNT-2202 / TEST-2202 (owner decision 2): a job whose
    /// tower already stands over a dormer stays editable: moving, turning
    /// or copying the building, its height, a material of the dormer and a
    /// narrower dormer pass; only a wider overlap is refused.
    #[test]
    fn a_stored_overlap_of_a_dormer_and_a_shaft_keeps_the_job_editable() {
        use crate::edit::transform::PlanMap;
        let job = dormer_under_tower(4.2);
        assert!(dormer_in_shaft(&job, 0).is_some_and(|(_, a)| a > 1.0));
        let moves = [
            PlanMap::Move { dx: 1.0, dy: 0.0 },
            PlanMap::Rotate {
                centre: Point2::new(5.0, 4.0),
                deg: 90.0,
            },
        ];
        for m in moves {
            let after = moved(&job, m, 0);
            assert_eq!(object_off_roof(Some(&job), &after), None, "{m:?}");
        }
        let copied = moved(&job, PlanMap::Move { dx: 20.0, dy: 0.0 }, 1);
        assert_eq!(copied.dormers.len(), 2);
        assert_eq!(object_off_roof(Some(&job), &copied), None, "copy");
        let mut higher = job.clone();
        crate::edit::height::set_part_height(&mut higher, 0, 9.0).expect("height");
        assert_eq!(object_off_roof(Some(&job), &higher), None, "height");
        let mut material = job.clone();
        for e in &mut material.dormers[0].edges {
            e.material = 2;
        }
        assert_ne!(material.dormers[0], job.dormers[0]);
        assert_eq!(object_off_roof(Some(&job), &material), None, "material");
        // Narrower (the advice of the refusal) passes, wider is refused.
        let narrow = {
            use crate::edit::dormers::{DormerKind, build_dormer, default_params};
            let mut d = default_params(DormerKind::Gable, Point2::new(4.2, 0.3), 0.0, 4.26);
            d.width = 1.0;
            let mut p = job.clone();
            p.dormers[0] = build_dormer(&d);
            p
        };
        assert_eq!(object_off_roof(Some(&job), &narrow), None, "narrower");
        let wide = {
            use crate::edit::dormers::{DormerKind, build_dormer, default_params};
            let mut d = default_params(DormerKind::Gable, Point2::new(4.2, 0.3), 0.0, 4.26);
            d.width = 2.4;
            let mut p = job.clone();
            p.dormers[0] = build_dormer(&d);
            p
        };
        let off = object_off_roof(Some(&job), &wide).expect("wider is refused");
        assert_eq!(off.item.kind, ItemKind::Dormer);
        assert!(!off.by_tower);
    }

    /// Audit r23 HUNT-2202: a chimney or a window a tower already stands
    /// over does not stop the building from moving; a new chimney into the
    /// shaft is still refused.
    #[test]
    fn a_stored_overlap_of_a_chimney_or_window_and_a_shaft_does_not_block_a_move() {
        use crate::edit::transform::PlanMap;
        let mut job = gable();
        job.chimneys.push(square(5.8, 1.8, 0.4));
        job.windows.push(window(8.0, 1.5));
        job.towers.push(crate::tower::Tower::pyramid(
            Point2::new(6.0, 2.0),
            2.0,
            4.0,
            2.0,
        ));
        job.towers.push(crate::tower::Tower::pyramid(
            Point2::new(8.4, 2.0),
            1.6,
            4.0,
            2.0,
        ));
        let after = moved(&job, PlanMap::Move { dx: 1.0, dy: 0.5 }, 0);
        assert_eq!(object_off_roof(Some(&job), &after), None);
        let mut more = job.clone();
        more.parts[0].edges[0].pitch_deg = 35.0;
        assert_eq!(object_off_roof(Some(&job), &more), None);
        // A second chimney into the shaft: the job had one chimney with
        // 0.16 m² in it, this one has 0.36 m².
        let mut new = job.clone();
        new.chimneys.push(square(5.7, 1.7, 0.6));
        let off = object_off_roof(Some(&job), &new).expect("new chimney in a shaft");
        assert_eq!(off.item.index, 1);
        assert_eq!(off.tower, Some(0));
    }

    /// Audit r23 UX-2201 (owner decision 1): a tower set or moved over a
    /// chimney, window, opening or dormer of the job is refused with the
    /// object named; beside them it is not, and a tower moved together
    /// with its building passes.
    #[test]
    fn a_tower_set_over_an_object_is_refused_and_names_it() {
        use crate::edit::transform::PlanMap;
        let mut job = gable();
        job.chimneys.push(square(2.0, 2.0, 0.6));
        job.windows.push(window(5.0, 1.5));
        job.roof_openings.push(square(8.0, 1.5, 0.8));
        let tower = |x: f64, y: f64| crate::tower::Tower::pyramid(Point2::new(x, y), 2.0, 4.0, 2.0);
        for (x, y, kind, index) in [
            (2.3, 2.3, ItemKind::Chimney, 0),
            (5.4, 2.0, ItemKind::Window, 0),
            (8.4, 1.9, ItemKind::RoofOpening, 0),
        ] {
            let mut p = job.clone();
            p.towers.push(tower(x, y));
            let off = object_off_roof(Some(&job), &p).expect("refused");
            assert!(off.by_tower, "{kind:?}");
            assert_eq!(off.item, ItemRef { kind, index });
            assert_eq!(off.tower, Some(0));
            let e = check_objects_write(Some(&job), &p).unwrap_err();
            assert!(
                e.starts_with("tower_over_object: tower 0 would stand over"),
                "{e}"
            );
        }
        // Beside every object.
        let mut clear = job.clone();
        clear.towers.push(tower(3.0, 6.5));
        assert_eq!(object_off_roof(Some(&job), &clear), None);
        // Moved onto the chimney later.
        let mut onto = clear.clone();
        onto.towers[0].center = Point2::new(2.3, 2.3);
        assert!(object_off_roof(Some(&clear), &onto).is_some_and(|o| o.by_tower));
        // A tier or material change of a tower standing over a chimney is no move.
        let mut over = job.clone();
        over.towers.push(tower(2.3, 2.3));
        let mut tier = over.clone();
        tier.towers[0].base_height = 5.0;
        assert_eq!(object_off_roof(Some(&over), &tier), None);
        // The building moved with its tower and objects.
        let after = moved(&over, PlanMap::Move { dx: 3.0, dy: 0.0 }, 0);
        assert_eq!(object_off_roof(Some(&over), &after), None);
        // Over a dormer.
        let (no_tower, _) = tower_and_dormer(4.2);
        let mut dormer_only = dormer_under_tower(4.2);
        dormer_only.towers.clear();
        let _ = no_tower;
        let with = dormer_under_tower(4.2);
        let off = object_off_roof(Some(&dormer_only), &with).expect("tower over a dormer");
        assert!(off.by_tower);
        assert_eq!(
            off.item,
            ItemRef {
                kind: ItemKind::Dormer,
                index: 0
            }
        );
        assert!(
            check_objects_write(Some(&dormer_only), &with)
                .unwrap_err()
                .contains("would stand over dormer 0")
        );
    }

    /// Audit r23 TEST-2202 (mutant D2): a dormer reaching 0.2 m² into a
    /// shaft is refused, one 0.1 m clear of it is not.
    #[test]
    fn a_dormer_just_reaching_into_a_shaft_is_refused() {
        let (before, into) = tower_and_dormer(2.6);
        let off = object_off_roof(Some(&before), &into).expect("refused");
        assert!((off.off_area - 0.204).abs() < 0.01, "{}", off.off_area);
        let (before, clear) = tower_and_dormer(2.4);
        assert_eq!(object_off_roof(Some(&before), &clear), None);
    }

    /// Audit r24 HUNT-2301 / TEST-2301: a tower over the back of a deep
    /// dormer, more than 2 m behind its front walls, is refused as one over
    /// its front is; a tower on another building is not.
    #[test]
    fn a_tower_over_the_back_of_a_deep_dormer_is_refused() {
        use crate::edit::dormers::{self, DormerKind};
        let e = |x: f64, y: f64| crate::edit::plain_edge(Point2::new(x, y), 40.0, 3.0, 0.0);
        let mut job = Project::new("Deep dormer");
        job.parts.push(crate::RoofPart::new(
            "House",
            vec![e(0.0, 0.0), e(10.0, 0.0), e(10.0, 8.0), e(0.0, 8.0)],
        ));
        let mut d = dormers::default_params(DormerKind::Gable, Point2::new(3.0, 0.3), 0.0, 4.26);
        d.width = 4.0;
        job.dormers.push(dormers::build_dormer(&d));
        let back = (dormer_plan(&job, 0).iter().flatten())
            .map(|q| q.y)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(back > 0.3 + 2.0 + 0.8, "the dormer reaches y = {back}");
        let t = crate::tower::Tower::pyramid(Point2::new(5.0, back - 0.7), 0.6, 9.0, 2.0);
        let mut with = job.clone();
        with.towers.push(t.clone());
        let off = object_off_roof(Some(&job), &with).expect("the tower over the dormer's back");
        assert!(off.by_tower);
        assert_eq!(
            off.item,
            ItemRef {
                kind: ItemKind::Dormer,
                index: 0
            }
        );
        // The same tower on a second building far off is not judged.
        let mut far = job.clone();
        far.parts.push(crate::RoofPart::new(
            "Shed",
            vec![e(40.0, 0.0), e(50.0, 0.0), e(50.0, 8.0), e(40.0, 8.0)],
        ));
        let mut beside = far.clone();
        beside.towers.push(crate::tower::Tower::pyramid(
            Point2::new(45.0, 4.0),
            0.6,
            9.0,
            2.0,
        ));
        assert_eq!(object_off_roof(Some(&far), &beside), None);
    }

    /// Audit r24 TEST-2302 (mutant T4: the overlap compared with the
    /// largest of the kind instead of the same object): chimney 0 already
    /// stands 0.16 m² in a shaft; chimney 1, clear so far, moved 0.08 m²
    /// into it is refused, though that is below chimney 0's overlap.
    #[test]
    fn a_second_chimney_moved_a_little_into_a_shaft_is_refused() {
        let mut job = gable();
        job.chimneys.push(square(5.8, 1.8, 0.4));
        job.chimneys.push(square(2.0, 2.0, 0.4));
        job.towers.push(crate::tower::Tower::pyramid(
            Point2::new(6.0, 2.0),
            2.0,
            4.0,
            2.0,
        ));
        let mut moved = job.clone();
        moved.chimneys[1] = square(6.8, 2.0, 0.4);
        let off = object_off_roof(Some(&job), &moved).expect("chimney 1 moved into the shaft");
        assert_eq!(
            off.item,
            ItemRef {
                kind: ItemKind::Chimney,
                index: 1
            }
        );
    }
}
