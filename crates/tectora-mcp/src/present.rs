//! The shape of the answers: rounding, the warnings and calculation errors
//! in words, the quantities, heights and object counts of a job.

use serde_json::{Value, json};
use tectora_core::edit::Patches;
use tectora_core::quantities::{area_by_pitch_in, dacad_line_totals_of, roof_totals_of};
use tectora_core::roof::RoofGeometry;
use tectora_core::store::StoreError;
use tectora_core::{Project, RoofPart};

use crate::Server;

pub(crate) fn round(v: f64, digits: i32) -> f64 {
    let f = 10f64.powi(digits);
    // `+ 0.0`: a total a hair below zero (a roof an object took away
    // completely) rounds to -0.0, which JSON writes as "-0.0".
    (v * f).round() / f + 0.0
}

/// The objects on and off the roof by kind, as the Results panel counts
/// them (from the core's `*_off_roof` warnings and `dormer_not_calculated`): `{total, on_roof,
/// off_roof: [indices]}` per kind.
pub(crate) fn object_counts(
    p: &tectora_core::Project,
    geos: &[tectora_core::roof::RoofGeometry],
) -> Value {
    use std::collections::BTreeSet;
    use tectora_core::check::WarningKind as K;
    let mut off: [BTreeSet<usize>; 4] = Default::default();
    for w in geos.iter().flat_map(|g| &g.warnings) {
        let (slot, i) = match w.kind {
            // A dormer left out of the result is off it too, as the
            // Results panel counts it (audit r22 HUNT-2101).
            K::DormerOffRoof | K::DormerNotCalculated => (0, w.dormer),
            // So is a chimney or opening whose corners run together.
            K::ChimneyOffRoof | K::ChimneyTooSmall => (1, w.item),
            K::WindowOffRoof => (2, w.item),
            K::OpeningOffRoof | K::OpeningTooSmall => (3, w.item),
            _ => continue,
        };
        if let Some(i) = i {
            off[slot].insert(i);
        }
    }
    let counts = [
        p.dormers.len(),
        p.chimneys.len(),
        p.windows.len(),
        p.roof_openings.len(),
    ];
    let row = |k: usize| {
        let o: Vec<usize> = off[k].iter().copied().filter(|&i| i < counts[k]).collect();
        json!({ "total": counts[k], "on_roof": counts[k] - o.len(), "off_roof": o })
    };
    json!({ "dormers": row(0), "chimneys": row(1), "windows": row(2), "roof_openings": row(3) })
}

/// Every object's placement (`edit::position`) merged with its facts
/// (`edit::facts`: host face, measured from eave or pitch break, plan and
/// slope area, a chimney's height above the roof, a window's outline, a
/// chimney's or opening's box), both on one roof without objects. `null`
/// for an object on no face.
pub(crate) fn placements_with_facts(p: &tectora_core::Project, bare: &[RoofGeometry]) -> Value {
    use tectora_core::edit::{facts, position};
    let pl = position::placements_on(p, bare);
    let fa = facts::facts_on(p, bare);
    let merge = |a: &[Option<position::Placement>], b: &[Option<facts::ObjectFacts>]| -> Value {
        a.iter()
            .enumerate()
            .map(|(i, x)| {
                let mut v = json!(x);
                if let (Some(o), Some(f)) = (v.as_object_mut(), b.get(i).and_then(|f| f.as_ref()))
                    && let Value::Object(extra) = json!(f)
                {
                    o.extend(extra);
                }
                v
            })
            .collect()
    };
    json!({
        "dormers": merge(&pl.dormers, &fa.dormers),
        "chimneys": merge(&pl.chimneys, &fa.chimneys),
        "roof_openings": merge(&pl.roof_openings, &fa.roof_openings),
        "windows": merge(&pl.windows, &fa.windows),
    })
}

/// Edge table the agent can reason about (lengths are derived).
pub(crate) fn describe_part(part: &RoofPart) -> Value {
    let n = part.edges.len();
    let edges: Vec<Value> = part
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let b = part.edges[(i + 1) % n].start;
            let mut v = json!({
                "index": i,
                "from": [e.start.x, e.start.y],
                "to": [b.x, b.y],
                "length": round(e.start.distance(b), 3),
                "type": if e.is_gable() { "gable" } else { "eave" },
                "eave_height": e.eave_height,
                "overhang": e.overhang,
            });
            if !e.is_gable() {
                v["pitch_deg"] = json!(e.pitch_deg);
            }
            if let Some(h) = &e.half_hip {
                v["half_hip"] = json!(h);
            }
            if !e.breaks.is_empty() {
                v["breaks"] = json!(e.breaks);
            }
            if e.priority > 0 {
                v["priority"] = json!(e.priority);
            }
            if e.material != tectora_core::model::DEFAULT_MATERIAL {
                v["material"] = json!(e.material);
            }
            // The wall bar's "Clad gable" and a direction change's angle
            // (UI/MCP parity: both are shown and edited in the editor).
            if e.clad {
                v["clad"] = json!(true);
            }
            if let Some(d) = e.direction_rad {
                v["direction_change"] = json!(true);
                v["direction_deg"] = json!(round(d.to_degrees().rem_euclid(360.0), 3));
            }
            v
        })
        .collect();
    json!({ "name": part.name, "building_height": part.building_height(), "edges": edges })
}

/// A plausibility warning of a calculated roof (`tectora_core::check`),
/// with what it means for whoever reads the result.
pub fn warning(w: &tectora_core::check::RoofWarning) -> Value {
    use tectora_core::check::WarningKind;
    let message = match w.kind {
        WarningKind::OutsideOutline => format!(
            "part of the roof lies up to {:.2} m outside the eave outline; check pitches and overhangs",
            w.value
        ),
        WarningKind::OverlappingFaces => format!(
            "roof faces pass through or overlap each other over {:.2} m2; quantities may be wrong",
            w.value
        ),
        WarningKind::AreaMismatch => format!(
            "reported area differs from the roof faces by {:.1} %; check the area",
            w.value * 100.0
        ),
        WarningKind::Covered => "no face of this part's roof is left after joining it with the other parts: another part covers it (a building drawn inside or on top of another); move or delete one of them".to_string(),
        WarningKind::CutExceedsFace => format!(
            "more is deducted from a roof face than the face has ({:.2} m2 below zero), so the roof area is too small: usually a roof window larger than its face (cm typed as m, width and height swapped) or joined buildings; check the windows and the joins",
            w.value
        ),
        WarningKind::DormerOffRoof => format!(
            "dormer {} (0-based) sits on no roof face, so it is left out of the result (no area, lines or material); move it onto the roof or delete it",
            w.dormer.unwrap_or(0)
        ),
        WarningKind::WindowOffRoof => format!(
            "roof window {} (0-based) sits on no roof face, so nothing is deducted for it and it is not in the result; move it onto the roof or delete it",
            w.item.unwrap_or(0)
        ),
        WarningKind::ChimneyOffRoof => format!(
            "chimney {} (0-based) lies on no roof face, so it cuts nothing and is not in the result; move it onto the roof or delete it",
            w.item.unwrap_or(0)
        ),
        WarningKind::OpeningOffRoof => format!(
            "roof opening {} (0-based) lies on no roof face, so it cuts nothing and is not in the result; move it onto the roof or delete it",
            w.item.unwrap_or(0)
        ),
        WarningKind::ChimneyTooSmall => format!(
            "chimney {} (0-based) is narrower than 1 mm (its corners run together once corners within 1 mm are taken as one), so it cuts nothing and is not in the result; enter its real size or delete it",
            w.item.unwrap_or(0)
        ),
        WarningKind::OpeningTooSmall => format!(
            "roof opening {} (0-based) is narrower than 1 mm (its corners run together once corners within 1 mm are taken as one), so it cuts nothing and is not in the result; enter its real size or delete it",
            w.item.unwrap_or(0)
        ),
        WarningKind::NotCalculatedByCore => "the standard calculation stops on this roof (or could not run), so Tectora calculated it with its own engine; the roof of a building that stands clear of the others passed Tectora's self-check (planar faces at their pitches, every wall's eave height, the plan covered, every line on a face), buildings that touch each other are joined without that check. The figures are not the standard result; tell the user to look at the roof".to_string(),
        WarningKind::PlaneOverWall => {
            let (outer, inner) = (w.edges.first().map_or(0, |e| *e), w.edges.get(1).map_or(0, |e| *e));
            format!(
                "the roof plane of edge {outer} (0-based) is parallel to that of edge {inner} (same direction and pitch) and lies {:.2} m higher, so it runs on past edge {inner}'s eave as one plane: the part in front has no ridge of its own. If it should have one (a wing with a cross gable), make its side walls eaves and its front wall a gable or a hip",
                w.value
            )
        }
        WarningKind::MergedPlanes => {
            let (outer, inner) = (w.edges.first().map_or(0, |e| *e), w.edges.get(1).map_or(0, |e| *e));
            format!(
                "the roof planes of edges {outer} and {inner} (0-based) lie in one plane ({:.1} cm apart), so Tectora calculated them as one face, with edge {outer}'s eave in that plane; the standard calculation stops with an error on such a roof or leaves a step of those few centimetres. Tell the user; no change needed unless the planes were meant to differ",
                w.value * 100.0
            )
        }
        WarningKind::WingJoined => format!(
            "the roof of this building did not close in one calculation (a wing with eaves too low to reach the house's roof), so the wing with edges {:?} (0-based) was calculated as a building of its own against the house and the two roofs joined; the standard calculation stops with an error on this building. Tell the user",
            w.edges
        ),
        WarningKind::DormerNotCalculated => format!(
            "dormer {} (0-based) stops the roof calculation on its own (e.g. it reaches over a valley into another wing or past a roof edge), so the roof was calculated without it: its area, lines and material are missing. Tell the user; move or shrink the dormer",
            w.dormer.unwrap_or(0)
        ),
        WarningKind::GablesLowered => format!(
            "the gable walls with edges {:?} (0-based) stood higher than every eave of this building, where the standard calculation leaves the roof open; they were calculated at its highest eave, {:.2} m (for a single building this changes no figure; joined to another building the verge can differ by a few cm). Pass it on; setting those gables' eave_height to {:.2} removes the notice",
            w.edges, w.value, w.value
        ),
        WarningKind::HiddenUnderNeighbour => format!(
            "{:.2} m2 of this building's roof lies inside another building's walls, under that building's roof: hidden in its attic, yet counted in the area (usually the overhang of a wall standing on the other building's wall, where the join does not end the roof at that wall). The result is the standard calculation's and is kept. Tell the user; setting that wall's overhang to 0 removes the hidden piece",
            w.value
        ),
        WarningKind::UncoveredPlan => format!(
            "{:.2} m2 of plan within this building's walls and overhangs has no roof face of any building over it, so the roof area is too small (the join of the roofs lost faces, e.g. two pyramid roofs in a row). The result is the standard calculation's and is kept. Tell the user to check the roof at the join",
            w.value
        ),
        WarningKind::RoofOpenTop => format!(
            "{:.2} m2 of this building's plan has no roof face over it: the roof does not close at the top, so area and lines are incomplete (usually a pitch break too steep to meet above: 90°, or a top over 100 m). Tell the user; lower that break's pitch (update_edges breaks)",
            w.value
        ),
        WarningKind::DoubledLine => format!(
            "roof lines of the joined roofs lie on top of each other, so {:.2} m is counted twice and one of the two lines usually has a code the roof does not have (a hip reported once more as an oblique verge where two hip roofs with different eave heights touch); the result is kept as calculated. Tell the user to check the line lengths at the join",
            w.value
        ),
        WarningKind::FarFromOrigin => format!(
            "a notice: this building and the buildings joined with it span {:.1} km; each group is calculated in single precision from its own lowest corner, so at that size the area is exact to about 1 % (where the job lies on the plan does not matter). A building this size is usually a typing error: tell the user and check the wall lengths",
            w.value / 1000.0
        ),
        WarningKind::NoRoofArea if !w.towers.is_empty() => format!(
            "the roof of this building has no area (0.00 m2): the shaft of {} covers the whole building and took all of its roof; make the tower smaller (cm typed as m?) or move it",
            towers_named(&w.towers)
        ),
        WarningKind::NoRoofArea => "the roof of this building has no area (0.00 m2): a chimney or roof opening larger than the roof took all of it (cm typed as m), or every eave is at about 100 m, where the calculation closes the faces empty; check the chimneys, openings and eave heights".to_string(),
        WarningKind::ObjectsOverlap => format!(
            "{:.0} pair(s) of objects on this roof lie on top of each other in plan (windows, chimneys, roof openings, dormers, tower shafts, also a dormer running into a shaft); each is still deducted and its lines counted in full. Usually one object was added twice: delete the duplicate; a dormer in a shaft: move it clear of the tower",
            w.value
        ),
        WarningKind::DormerAboveRoof => format!(
            "a dormer rises {:.2} m above the highest point of the roof it sits on: its roof misses the roof face before the ridge, so the area and line lengths are too large; lower the dormer's pitch or eave height",
            w.value
        ),
        WarningKind::InsideAnother => "this building's walls lie wholly within another building's walls and its roof, outside the other roof's planes, still adds area and lines; check whether it is a copy left on its original or a building added twice. A building that marks part of a roof face (for example another material) is meant: keep it and give it the pitch and eave height of the roof around it".to_string(),
        WarningKind::MergedMaterials => {
            let (kept, lost) = (w.edges.first(), w.edges.get(1));
            format!(
                "edges {} and {} (0-based) are in line with the same eave height and overhang but have different roof materials; the calculation joins them into one roof plane in the material of edge {}, so edge {}'s material is not in the area per material. Tell the user: their area per material is not what they set",
                kept.map_or(0, |e| *e),
                lost.map_or(0, |e| *e),
                kept.map_or(0, |e| *e),
                lost.map_or(0, |e| *e),
            )
        }
        WarningKind::ManualFaceCrosses => format!(
            "hand-drawn face {} (0-based) has an outline that crosses itself (its corners are not in order around the face), so its area counts the difference of its two lobes, not the face; the area is kept as counted. Tell the user and set the face again with set_manual, corners in order",
            w.face.unwrap_or(0)
        ),
        WarningKind::ManualFacesOverlap => format!(
            "hand-drawn faces {} and {} (0-based) lie on each other over {:.2} m2 of plan, so that plan is counted twice in the area (a face drawn twice, or one traced inside another); the areas are kept as counted. Tell the user; if it is a mistake, remove or reshape one of them with set_manual",
            w.face.unwrap_or(0),
            w.other_face.unwrap_or(0),
            w.value
        ),
        WarningKind::ManualFaceOverRoof => format!(
            "note: hand-drawn face {} (0-based) lies over {:.2} m2 of the calculated roof in plan, and its area is added to the roof's. Right for a roof drawn by hand on top of the main roof (a dormer or porch roof); if it traces a roof that is already calculated, tell the user",
            w.face.unwrap_or(0),
            w.value
        ),
        WarningKind::TowerBaseBelowRoof => format!(
            "the roof of {} starts {:.2} m below this building's roof around its shaft (its base_height is under the roof, e.g. after the building was raised), so part of the tower's roof lies inside this roof yet is counted in full, and its shaft has no walls above the roof; raise the tower's base_height (set_tower) or tell the user",
            towers_named(&w.towers),
            w.value
        ),
        WarningKind::RetriesSkipped => "the standard calculation stopped on this building, and the job is too large for Tectora to try it again without single dormers (or with high gables lowered), so the building keeps the error, which may not name the real cause; often one dormer stops the roof: check this building's dormers (move or delete one and calculate again), or tell the user".to_string(),
        WarningKind::LineLengthNegative => format!(
            "the {} lines of this building come to {:.3} m net: a chimney, opening or tower shaft a few millimetres longer than the roof line its edge lies on takes off its whole edge, so the total is below zero (the standard calculation's rule, the figures are kept). Tell the user to check that object's size",
            w.code.as_deref().unwrap_or("?"),
            w.value
        ),
        WarningKind::TowerEaveBelowRoof => format!(
            "the eave of {} lies {:.2} m below this building's roof around it: its overhang carries the tower's first tier down and out under this roof, so that part of the tower's roof lies inside this roof yet is counted in full; reduce the tower's overhang or raise its base_height (set_tower), or tell the user",
            towers_named(&w.towers),
            w.value
        ),
        WarningKind::BreakOnGable => format!(
            "gable edges {:?} (0-based) have pitch breaks and no half-hip: the calculation takes the first break as a half-hip at its height, so the gable is hipped above it (the figures are kept). Tell the user; remove the breaks (update_edges breaks: null) or give the gable a half_hip if that was meant",
            w.edges
        ),
        WarningKind::BreakBelowHalfHip => format!(
            "gable edges {:?} (0-based) have a pitch break at or below their half-hip: the break is not used (the figures are kept); a new one like it is refused. Tell the user; move the break above the half-hip or remove it (update_edges breaks)",
            w.edges
        ),
        WarningKind::StackedAtEave => format!(
            "edges {:?} (0-based) have a pitch break or half-hip at the eave height (less than 2.5 cm above it): the standard calculation then gives no eave line on these walls, so the eave length is missing from the results (the roof is kept as calculated); a new one like it is refused. Tell the user; raise it above the eave or remove it (update_edges)",
            w.edges
        ),
        WarningKind::GableInLine => {
            let (gable, eave) = (w.edges.first(), w.edges.get(1));
            format!(
                "gable edge {} (0-based) lies in line with eave edge {}: at their shared corner the gable's roof edge stands above the eave, so the roof planes never meet and no roof is calculated. Tell the user; make both walls eaves or both gables (update_edges gable), or move the corner between them so the walls are no longer in line",
                gable.map_or(0, |e| *e),
                eave.map_or(0, |e| *e)
            )
        }
        WarningKind::JoinCorrected => {
            // What the repairs above the join did, each said only when it
            // happened (round 4 ERR-402: rule 5a recodes, it adds nothing).
            let mut what = Vec::new();
            if w.value > 0.0 {
                what.push(format!(
                    "measured {:.2} m2 of a roof face the join left open from the face's outline",
                    w.value
                ));
            }
            if let Some(c) = w.code.as_deref() {
                what.push(format!("added the missing roof edges {c} (the join had left them without a code although no other roof lies on them)"));
            }
            if let Some(c) = w.recoded.as_deref() {
                what.push(format!("counted as ridge ({c}) a ridge the join had booked as two shed tops (P) because it passes just above the neighbour's roof, so the shed-top length falls and the ridge length rises"));
            }
            let what = if what.is_empty() {
                "corrected the result".to_string()
            } else {
                what.join(", and ")
            };
            format!(
                "a notice: where the buildings are joined, Tectora {what}; the figures given already hold this correction, nothing needs changing. Pass it on; the user may compare the roof at the join with the plan"
            )
        }
        WarningKind::NoEaveWall => "no wall of this building carries a roof plane: every wall is a gable without a half-hip, so the roof cannot close. Make the walls the roof rises from eaves (update_edges gable: false), e.g. the long sides of a gable roof".to_string(),
        WarningKind::ManualFaceTooFewCorners => format!(
            "hand-drawn face {} (0-based) has {:.0} corner(s), fewer than three, so it has no area and is left out of the result. Tell the user; set it again with set_manual (three corners or more) or remove it",
            w.face.unwrap_or(0),
            w.value
        ),
        WarningKind::MergedWalls => {
            let (kept, ignored) = (w.edges.first(), w.edges.get(1));
            format!(
                "edges {} and {} (0-based) are in line with the same eave height and overhang, so they are calculated as one wall with the pitch and pitch breaks of edge {}; edge {}'s own pitch or pitch breaks are ignored. To keep them, give the walls different eave heights or overhangs, or use one pitch for both",
                kept.map_or(0, |e| *e),
                ignored.map_or(0, |e| *e),
                kept.map_or(0, |e| *e),
                ignored.map_or(0, |e| *e),
            )
        }
    };
    let mut v = json!({ "kind": w.kind, "value": w.value, "message": message });
    if !w.edges.is_empty() {
        v["edges"] = json!(w.edges);
    }
    if let Some(d) = w.dormer {
        v["dormer"] = json!(d);
    }
    if let Some(i) = w.item {
        v["item"] = json!(i);
    }
    if let Some(f) = w.face {
        v["face"] = json!(f);
    }
    if let Some(f) = w.other_face {
        v["other_face"] = json!(f);
    }
    if !w.towers.is_empty() {
        v["towers"] = json!(w.towers);
    }
    if let Some(c) = &w.code {
        v["code"] = json!(c);
    }
    if let Some(c) = &w.recoded {
        v["recoded"] = json!(c);
    }
    v
}

/// "tower 2 (0-based)" or "towers 0, 3 (0-based)".
pub(crate) fn towers_named(towers: &[usize]) -> String {
    let list: Vec<String> = towers.iter().map(usize::to_string).collect();
    let noun = if towers.len() == 1 { "tower" } else { "towers" };
    format!("{noun} {} (0-based)", list.join(", "))
}

/// The roof line codes `line_details` filters by (DACAD's codes as
/// `RoofLine::dacad_code` gives them; O and W also match their kinds).
pub(crate) const LINE_CODES: [&str; 15] = [
    "T", "F", "G", "K", "O", "OL", "OR", "OS", "P", "c", "S", "W", "WV", "WH", "WS",
];

/// Why the calculation gave no roof for a part, in English and without
/// the calculation's own (German) text: the AI passes it on to the user.
pub fn calc_error(e: &tectora_core::roof::CalcError) -> Value {
    calc_error_in(e, None, &[])
}

/// [`calc_error`] of the building `part` with the calculation's
/// `warnings` for it: a building none of whose walls carries a roof plane
/// (all gables, no half-hip) is told so instead of the advice about
/// pitches and lengths, which cannot help (audit r24 HUNT-2305); so is a
/// building the core warns of a gable in line with an eave
/// ([`tectora_core::check::gable_in_line_beside`] decides when the walls
/// are the cause), naming both walls (bug report #3 of 2026-12-12; review
/// MATH-004 / ARCH-003: the core's warning is the one condition).
pub fn calc_error_in(
    e: &tectora_core::roof::CalcError,
    part: Option<&tectora_core::RoofPart>,
    warnings: &[tectora_core::check::RoofWarning],
) -> Value {
    use tectora_core::check::WarningKind;
    use tectora_core::roof::CalcErrorKind;
    let in_line = || {
        (warnings.iter())
            .find(|w| w.kind == WarningKind::GableInLine)
            .cloned()
    };
    if let Some(w) = part
        .and_then(tectora_core::check::no_eave_wall)
        .or_else(in_line)
    {
        let mut v = json!({ "kind": e.kind, "message": warning(&w)["message"] });
        if !e.parts.is_empty() {
            v["failing_parts"] = json!(e.parts);
        }
        return v;
    }
    let message = match e.kind {
        CalcErrorKind::OpenFaces => {
            "the roof cannot be calculated: its faces do not close; adjust the pitch or length of the wall changed last (a very low pitch or a pitch break above the ridge often does it)"
        }
        CalcErrorKind::NoSolution => {
            "no roof fits these walls and pitches; check pitches and eave heights (very different pitches on neighbouring walls often have no solution)"
        }
        CalcErrorKind::NonConvexOpening => {
            "a chimney or roof opening is not convex, so no roof is calculated; give it no inward corners or split it"
        }
        CalcErrorKind::Cut => {
            "two roof planes never meet, so no roof is calculated; check pitches and short walls"
        }
        CalcErrorKind::Geometry => {
            "the roof geometry is invalid (a wall too short or an extreme pitch), so no roof is calculated"
        }
        CalcErrorKind::NoEnd => {
            "the roof calculation does not finish for this roof; undo the last change or adjust the pitches"
        }
    };
    // The sentences add up: each says something the others do not
    // (review ERR-005: the second used to overwrite the first).
    let mut text = message.to_string();
    let mut v = json!({ "kind": e.kind });
    // A tower's shaft is cut out like a chimney: name the tower, not a
    // chimney the job may not have (audit 2026-11-28 ERR-005).
    if !e.towers.is_empty() {
        v["towers"] = json!(e.towers);
        if e.kind == CalcErrorKind::NonConvexOpening {
            text = format!(
                "the shaft of {} is not convex where it is cut out of the roof, so no roof is calculated; change its corner radius or number of sides",
                towers_named(&e.towers)
            );
        }
    }
    if let [outer, inner] = e.edges[..] {
        v["edges"] = json!(e.edges);
        text.push_str(&format!(
            ". The roof planes of edges {outer} and {inner} (0-based) are parallel (same direction and pitch) and edge {outer}'s lies in or a little below edge {inner}'s, so they never meet: raise edge {outer}'s eave, make the side walls beside edge {outer} gables (one shared plane), or, for a wing with its own ridge, make its side walls eaves and its front wall a gable or a hip"
        ));
    }
    // Which buildings end with the error on their own too: fix those; the
    // others are calculated without them (review ARCH-002).
    if !e.parts.is_empty() {
        v["failing_parts"] = json!(e.parts);
        text.push_str(
            ". The building(s) in failing_parts (indices) fail on their own; the other buildings are calculated without them",
        );
    }
    v["message"] = text.into();
    v
}

/// Refuses an export while a building has no roof or input is left out:
/// its figures would be missing from the sheet, as the editor's Export is
/// blocked then too.
pub(crate) fn export_ready(project: &Project) -> Result<(), String> {
    // No building and no hand-drawn face: no figures, as `store_result`
    // and the CLI say (HUNT-305 item 4).
    if project.parts.is_empty() && project.manual_faces.is_empty() && project.towers.is_empty() {
        return Err("not exported: the job has no building, so there are no figures to export; nothing was written".into());
    }
    let Some(t) = roof_trouble(project) else {
        return Ok(());
    };
    // Its own sentence, nothing of the write path's "Saved, but … revert"
    // (ERR-008): nothing was saved, and there is nothing to revert.
    let mut why: Vec<String> = Vec::new();
    for e in t["roof_errors"].as_array().into_iter().flatten() {
        why.push(format!(
            "building {} has no roof ({}: {})",
            e["part"],
            e["error"]["kind"].as_str().unwrap_or("error"),
            e["error"]["message"].as_str().unwrap_or("")
        ));
    }
    for p in t["problems"].as_array().into_iter().flatten() {
        let edge = p["edge"]
            .as_u64()
            .map(|e| format!(", wall {e}"))
            .unwrap_or_default();
        why.push(format!(
            "{} {}{edge} is left out ({})",
            p["item"].as_str().unwrap_or("item"),
            p["index"],
            p["code"].as_str().unwrap_or("problem")
        ));
    }
    for c in t["cut_exceeds_face"].as_array().into_iter().flatten() {
        why.push(format!(
            "building {}: {}",
            c["part"],
            c["message"]
                .as_str()
                .unwrap_or("a face lost more than it has")
        ));
    }
    Err(format!(
        "not exported: {}. Fix the job first (calc lists the details); nothing was written.",
        why.join("; ")
    ))
}

/// The buildings without a roof after a write, and the input problems that
/// left a building out, so an AI learns at once that its change broke a
/// roof instead of reading "Saved" (review ERR-003). Empty when all is well.
pub(crate) fn roof_trouble(project: &Project) -> Option<Value> {
    roof_trouble_of(&tectora_core::openings::generate_project(project), project)
}

/// [`roof_trouble`] of roofs already calculated.
pub(crate) fn roof_trouble_of(geos: &[RoofGeometry], project: &Project) -> Option<Value> {
    let errors: Vec<Value> = geos
        .iter()
        .enumerate()
        .filter_map(|(i, g)| {
            g.error.as_ref().map(|e| {
                json!({ "part": i, "name": project.parts.get(i).map(|p| p.name.as_str()), "error": calc_error_in(e, project.parts.get(i), &g.warnings) })
            })
        })
        .collect();
    let problems: Vec<Value> = project
        .problems()
        .iter()
        .map(|p| serde_json::to_value(p).unwrap_or(Value::Null))
        .collect();
    // A face that lost more than it has: a negative area reaches the totals
    // (HUNTC-003).
    let cut: Vec<Value> = geos
        .iter()
        .enumerate()
        .flat_map(|(i, g)| {
            g.warnings
                .iter()
                .filter(|w| w.kind == tectora_core::check::WarningKind::CutExceedsFace)
                .map(move |w| {
                    let mut v = warning(w);
                    v["part"] = json!(i);
                    v
                })
        })
        .collect();
    if errors.is_empty() && problems.is_empty() && cut.is_empty() {
        return None;
    }
    let mut out = json!({
        "message": "Saved, but some roofs are not calculated or have a negative face; fix them (or revert this change) before you continue",
        "roof_errors": errors,
        "problems": problems,
    });
    if !cut.is_empty() {
        out["cut_exceeds_face"] = Value::Array(cut);
    }
    Some(out)
}

/// A library error for an AI client, with its stable code in front where
/// the client is to act on it: `revert_stale` (look at the history again)
/// and `busy` (another program holds the job's lock; nothing was done, try
/// again in a moment, audit 2026-11-23 ERR-1002), `revert_out_of_limits`
/// (the earlier version is outside the limits; the job is unchanged) and
/// `revert_out_of_limits_damaged` (the same, while the job file itself
/// cannot be read, audit 2026-11-23 ARCH-1503), `revert_outside` (a
/// revert of the whole review while another program saved the job
/// unlogged, ADR 0007).
pub(crate) fn coded(e: StoreError) -> String {
    match e {
        StoreError::RevertStale { .. }
        | StoreError::RevertOutside { .. }
        | StoreError::Busy(_)
        | StoreError::TooMany { .. }
        | StoreError::RevertOutOfLimits { .. }
        | StoreError::RevertOutOfLimitsDamaged { .. }
        | StoreError::CheckOpen { .. }
        | StoreError::FixRoundsUsed(_)
        | StoreError::CheckFileLimit { .. } => {
            format!("{}: {e}", e.code())
        }
        e => e.to_string(),
    }
}

/// A file error of a tool as text that begins with its code (`not_a_file:
/// /path/x.pdf: not a regular file …`), as [`coded`] gives the check
/// session's refusals: the AI reads why, and the log keeps the core's code
/// instead of guessing it from the text, which begins with a path (review
/// 2026-12-12 ARCH-002). A detail that already begins with its code is
/// left as it is.
pub(crate) fn coded_file(e: tectora_core::store::FileError) -> String {
    if e.detail
        .strip_prefix(e.code)
        .is_some_and(|r| r.starts_with(':'))
    {
        e.detail
    } else {
        format!("{}: {}", e.code, e.detail)
    }
}

/// A revert that wrote over a job file another program had made
/// unreadable says so, for the AI to tell the user (audit 2026-11-23
/// ERR-1502).
pub(crate) fn replaced_note(out: &mut Value, repaired: bool) {
    if repaired {
        out["replaced_unreadable_file"] = json!(true);
        out["note"] = json!(
            "the job file could not be read (another program had damaged it or nested it too deep); it was replaced with the restored version: tell the user"
        );
    }
}

impl Server {
    /// The job's quantities for an answer, or null with a note when the
    /// roof takes too long to calculate here ([`Server::roof_of`]).
    pub(crate) fn quantities_into(&self, out: &mut Value, project: &Project) {
        match self.roof_of(project) {
            Some(geos) => out["quantities"] = quantities_of(&geos, project),
            None => {
                out["quantities"] = Value::Null;
                out["calculation_note"] = json!(
                    "the roof of this job takes too long to calculate here, so no figures are given. Call calc on it (it has its own limit) and tell the user."
                );
            }
        }
    }
}

/// [`quantities`] of roofs already calculated: one request calculates the
/// roof once and hands it to every total (review ARCH-006).
pub(crate) fn quantities_of(geos: &[RoofGeometry], project: &Project) -> Value {
    let t = roof_totals_of(geos, project);
    let codes = dacad_line_totals_of(geos, project);
    let groups = tectora_core::quantities::line_group_totals(&codes, &t);
    let mut q = json!({
        "roof_area_m2": round(t.roof_area, 2),
        "ridge_height_m": round(t.ridge_height, 2),
        "hip_count": t.hip_count,
        "valley_count": t.valley_count,
        "lines_by_dacad_code_m": codes,
        // The app's O and W rows: the sums of their codes above (audit r24
        // ARCH-2304).
        "line_groups_m": groups,
        "area_by_pitch_m2": area_by_pitch_in(geos, project)
            .iter()
            .map(|&(p, a)| json!({ "pitch_deg": p, "area": a }))
            .collect::<Vec<_>>(),
        "area_by_material_m2": t
            .area_by_material
            .iter()
            .map(|&(m, a)| json!({ "material": m, "name": project.material_label(m), "area": round(a, 2) }))
            .collect::<Vec<_>>(),
    });
    // With more than one material: the lines each one's offer needs.
    let by_line = tectora_core::quantities::lines_by_material_in(geos, project);
    if by_line.len() > 1 {
        q["lines_by_material_m"] = by_line
            .into_iter()
            .map(|(m, lines)| json!({ "material": m, "name": project.material_label(m), "lines_by_dacad_code_m": lines }))
            .collect();
    }
    q["heights_m"] = heights(geos, project);
    q
}

/// The heights a section drawing labels, per part
/// ([`tectora_core::quantities::heights_of`]), as `calc` lists them.
pub(crate) fn heights(geos: &[RoofGeometry], project: &Project) -> Value {
    tectora_core::quantities::heights_of(geos, project)
        .into_iter()
        .map(|h| {
            json!({
                "part": h.part,
                "name": h.name,
                "eaves": h.eaves,
                "pitch_breaks": h.pitch_breaks,
                "top": h.top.map_or(Value::Null, |t| json!(round(t, 2))),
            })
        })
        .collect()
}

pub(crate) fn patches_json(patches: &Patches) -> Value {
    json!(
        patches
            .iter()
            .map(|(k, p)| json!({ "edge": k, "set": p }))
            .collect::<Vec<_>>()
    )
}
