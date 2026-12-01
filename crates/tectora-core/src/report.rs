//! The roof calculation as the desktop app shows it: geometry and
//! quantities per part, totals, DACAD line codes, and the problems that
//! kept a part from being calculated.

use serde_json::{Value, json};

use crate::Project;
use crate::quantities::{dacad_line_totals_of, manual_quantities, part_quantities};
use crate::result::RoofQuantities;

/// One tower in the report: its roof ([`crate::tower::TowerResult`], `null`
/// for a tower with problems), the roof area and the area of its vertical
/// walls, and where its shaft meets the roofs.
pub fn tower_report(
    t: &crate::tower::Tower,
    r: Option<&crate::tower::TowerResult>,
    project: &Project,
    geos: &[crate::result::RoofGeometry],
) -> Value {
    match r {
        None => json!({ "label": t.label, "result": null }),
        Some(r) => {
            let shaft = crate::tower::shaft(t, project, geos);
            json!({
                "label": t.label,
                "result": r,
                "roof_area": r.roof_area(),
                "wall_area": r.wall_area(),
                "shaft": shaft,
            })
        }
    }
}

/// Roof geometry and quantities for every part, the area of each
/// hand-drawn face (`manual_faces`, already in the totals), plus totals. A part the
/// engine could not take has empty geometry; `problems` says why, and a
/// DACAD error the calculation ended with is in each part's
/// `geometry.error`.
pub fn calc(project: &Project) -> Value {
    calc_of(project, &crate::calc::generate_project(project))
}

/// [`calc`] of roofs already calculated (`openings::generate_project`), so
/// a caller that needs them for more calculates them once.
pub fn calc_of(project: &Project, geos: &[crate::result::RoofGeometry]) -> Value {
    let mut total = RoofQuantities::default();
    let parts: Vec<Value> = project
        .parts
        .iter()
        .zip(geos)
        .map(|(part, geometry)| {
            // Net of the core's negative lines, as the totals.
            let q = part_quantities(geometry);
            total.add(&q);
            json!({ "name": part.name, "geometry": geometry, "quantities": q })
        })
        .collect();
    // Lines and faces added by hand (DACAD: Dachlinieneingabe, Neue Dachfläche).
    total.add(&manual_quantities(project));
    // Towers and turrets (`tower`): their roofs in the totals, each one's
    // tiers, lines and shaft to list and draw.
    let tower_results = crate::tower::results(project);
    total.add(&crate::tower::quantities_of(&tower_results));
    let towers: Vec<Value> = project
        .towers
        .iter()
        .zip(&tower_results)
        .map(|(t, r)| tower_report(t, r.as_ref(), project, geos))
        .collect();
    // Each hand-drawn face's area, to list beside the parts' (already in
    // the totals; display only).
    let manual_faces: Vec<Value> = project
        .manual_faces
        .iter()
        .map(|f| json!({ "label": f.label, "pitch_deg": f.pitch_deg, "area": f.area() }))
        .collect();
    let codes = dacad_line_totals_of(geos, project);
    let groups = crate::quantities::line_group_totals(&codes, &total);
    let mut out = json!({
        "parts": parts,
        "manual_faces": manual_faces,
        "towers": towers,
        "totals": total,
        "codes": codes,
        // The O and W rows' totals (audit r24 ARCH-2304).
        "code_groups": groups,
        "problems": project.problems(),
        // Each object's distances from the eave and the sides of its face
        // (editor dimension lines; `edit::position`).
        "placements": crate::edit::position::placements_with(project, Some(geos)),
        // Every roof line's heights, slope and faces, for the editor's line
        // details on hover (display only; `lineinfo`).
        "line_details": crate::lineinfo::line_details_of(project, geos),
    });
    // Warnings that belong to no building (a crossing hand-drawn face in a
    // job without one, ERR-1901).
    let job = crate::check::job_warnings(project, geos);
    if !job.is_empty() {
        out["warnings"] = serde_json::to_value(job).unwrap_or(Value::Null);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::examples;

    #[test]
    fn reports_input_problems_per_edge() {
        let mut p = examples::find("gable").unwrap().project();
        p.parts[0].edges[1].pitch_deg = 0.0;
        p.parts[0].edges[2].overhang = -0.5;
        let v = calc(&p);
        let problems = v["problems"].as_array().unwrap();
        assert_eq!(problems.len(), 2);
        assert_eq!(problems[0]["code"], "pitch_range");
        assert_eq!(problems[0]["item"], "part");
        assert_eq!(problems[0]["edge"], 1);
        assert_eq!(problems[1]["code"], "overhang_negative");
        // The part is not calculated.
        assert_eq!(
            v["parts"][0]["geometry"]["faces"].as_array().unwrap().len(),
            0
        );
    }

    #[test]
    fn the_hand_drawn_faces_are_listed_and_the_listed_areas_add_up_to_the_total() {
        // UX-009: the Results area list had no row for a hand-drawn face
        // although it counts in the total.
        let mut p = examples::find("gable").unwrap().project();
        let alone = calc(&p)["totals"]["roof_area"].as_f64().unwrap();
        let pt = crate::geom::Point2::new;
        p.manual_faces.push(crate::model::ManualFace {
            points: vec![pt(20.0, 0.0), pt(22.0, 0.0), pt(22.0, 3.0)],
            pitch_deg: 60.0,
            label: "Stříška".into(),
        });
        p.manual_faces.push(crate::model::ManualFace {
            points: vec![pt(30.0, 0.0), pt(34.0, 0.0), pt(34.0, 2.0), pt(30.0, 2.0)],
            pitch_deg: 0.0,
            label: String::new(),
        });
        let v = calc(&p);
        let faces = v["manual_faces"].as_array().unwrap();
        assert_eq!(faces.len(), 2);
        assert_eq!(faces[0]["label"], "Stříška");
        assert_eq!(faces[0]["pitch_deg"], 60.0);
        assert!((faces[0]["area"].as_f64().unwrap() - 6.0).abs() < 1e-9);
        assert!((faces[1]["area"].as_f64().unwrap() - 8.0).abs() < 1e-9);
        let total = v["totals"]["roof_area"].as_f64().unwrap();
        // The total is what it was plus the faces: display data only.
        assert!((total - alone - 14.0).abs() < 1e-9, "{total} vs {alone}");
        let listed: f64 = v["parts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["quantities"]["roof_area"].as_f64().unwrap())
            .chain(faces.iter().map(|f| f["area"].as_f64().unwrap()))
            .sum();
        assert!((listed - total).abs() < 1e-9, "{listed} vs {total}");
        // Without hand-drawn faces the list is empty.
        let none = calc(&examples::find("gable").unwrap().project());
        assert_eq!(none["manual_faces"], json!([]));
    }

    #[test]
    fn a_chimney_or_opening_without_area_is_a_problem() {
        // ERR-002: four corners on one point, as width 0 gives them.
        let mut p = examples::find("gable").unwrap().project();
        let dot = crate::model::Chimney {
            corners: vec![crate::geom::Point2::new(2.0, 2.0); 4],
            height: 6.0,
        };
        p.chimneys.push(dot.clone());
        p.roof_openings.push(dot);
        let codes: Vec<(String, String)> = p
            .problems()
            .iter()
            .map(|x| (format!("{:?}", x.item), x.code.to_string()))
            .collect();
        assert_eq!(
            codes,
            [
                ("Chimney".to_string(), "bad_size".to_string()),
                ("Opening".to_string(), "bad_size".to_string())
            ]
        );
        // A small real one (2 cm x 2 cm) is fine.
        p.roof_openings.clear();
        p.chimneys[0] = crate::edit::probe::chimney_from_rect(2.0, 2.0, 0.02, 0.02, 0.0, 6.0);
        assert!(p.problems().is_empty(), "{:?}", p.problems());
    }

    /// The editor's line card reads its figures from the calculation
    /// result: every line of the roof is there, with the length the
    /// results count.
    #[test]
    fn the_calc_result_carries_every_lines_details() {
        let p = examples::find("hip").unwrap().project();
        let geos = crate::calc::generate_project(&p);
        let v = calc_of(&p, &geos);
        let d = v["line_details"].as_array().expect("line_details in calc");
        assert_eq!(d.len(), geos[0].lines.len());
        for l in d {
            assert!(l["counted_length"].as_f64().is_some(), "{l}");
            assert!(!l["faces"].as_array().unwrap().is_empty(), "{l}");
        }
    }

    #[test]
    fn a_valid_project_has_no_problems() {
        let p = examples::find("gable").unwrap().project();
        let v = calc(&p);
        assert!(v["problems"].as_array().unwrap().is_empty());
        assert!(v["totals"]["roof_area"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn part_lines_are_net_of_deductions_like_the_totals() {
        // MATH-004: a chimney on the ridge books a negative ridge line
        // (DACAD's minus line); the part's figures must match the totals.
        let mut p = Project::new("chimney");
        p.parts.push(crate::examples::standard_roof(
            crate::examples::StandardRoof::Gable,
            12.0,
            8.0,
            40.0,
            3.0,
            0.5,
        ));
        let pt = crate::geom::Point2::new;
        p.chimneys.push(crate::model::Chimney {
            corners: vec![pt(5.0, 3.5), pt(6.0, 3.5), pt(6.0, 4.5), pt(5.0, 4.5)],
            height: 8.0,
        });
        let geos = crate::calc::generate_project(&p);
        assert!(
            !geos[0].minus_lines.is_empty(),
            "the case books a minus line"
        );
        let v = calc(&p);
        let part = &v["parts"][0]["quantities"];
        let total = &v["totals"];
        for key in [
            "ridge_length",
            "eave_length",
            "verge_length",
            "abutment_length",
        ] {
            let (a, b) = (part[key].as_f64().unwrap(), total[key].as_f64().unwrap());
            assert!((a - b).abs() < 1e-9, "{key}: part {a}, total {b}");
        }
    }

    /// Audit r24 ARCH-2304: the Results O and W rows come from the core,
    /// each the sum of its codes as `codes` lists them (to the cent), so a
    /// row equals the sum of the parts shown under it.
    #[test]
    fn the_o_and_w_rows_are_the_sums_of_their_listed_codes() {
        let mut p = examples::find("gable").unwrap().project();
        p.chimneys.push(crate::model::Chimney {
            corners: [(5.0, 1.0), (5.6, 1.0), (5.6, 1.6), (5.0, 1.6)]
                .map(|(x, y)| crate::geom::Point2::new(x, y))
                .to_vec(),
            height: 9.0,
        });
        let v = calc(&p);
        let codes = &v["codes"];
        for (group, subs) in crate::quantities::LINE_GROUPS {
            let sum: f64 = subs.iter().filter_map(|c| codes[*c].as_f64()).sum();
            let got = v["code_groups"][group].as_f64().unwrap();
            assert!(
                (got - (sum * 100.0).round() / 100.0).abs() < 1e-9,
                "{group}: {got} {sum}"
            );
            assert!(got > 0.0, "{group}: {v}");
        }
    }
}
