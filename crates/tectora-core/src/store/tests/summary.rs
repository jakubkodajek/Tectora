//! The library's cards, listing and scan.

use super::*;

/// Audit 2026-11-22 TEST-603: the test store waits long enough for a
/// card's figures on a loaded machine.
#[test]
fn the_test_store_waits_for_figures_under_load() {
    assert!(temp_store("budget").summary_budget >= std::time::Duration::from_secs(30));
}

/// Audit 2026-11-22 HUNT-305 item 5: a job of hand-drawn faces only has
/// a thumbnail on its card.
#[test]
fn the_card_of_a_job_of_faces_only_has_a_thumbnail() {
    let store = temp_store("card-faces");
    let mut p = Project::new("Faces");
    p.manual_faces.push(crate::model::ManualFace {
        points: vec![
            crate::geom::Point2::new(0.0, 0.0),
            crate::geom::Point2::new(4.0, 0.0),
            crate::geom::Point2::new(4.0, 4.0),
        ],
        pitch_deg: 30.0,
        label: String::new(),
    });
    let id = store.save(None, &p).unwrap();
    let s = store.summarize(&id).unwrap();
    assert_eq!(s.outlines, vec![vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0]]]);
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 TEST-404 (N13): a card whose calculation failed is
/// without a roof but not "too complex"; only the work bound says that.
#[test]
fn a_card_refused_for_a_failure_is_not_too_complex() {
    let p = examples::find("hip").unwrap().project();
    let ((area, lines, failed, differs), too_complex) =
        refused_card(&p, &crate::work::Refusal::Failed("boom".into()));
    assert!(!too_complex);
    assert_eq!(
        (area, lines.len(), failed, differs),
        (0.0, 0, p.parts.len(), false)
    );
    assert!(refused_card(&p, &crate::work::Refusal::TooComplex).1);
}

/// Audit 2026-11-22 TEST-504: the card `summarize` hands out for a job
/// whose calculation failed is without a roof but not "too complex"
/// (testing `refused_card` alone let `summarize` mark it so again).
#[test]
fn a_listed_job_whose_calculation_fails_is_not_too_complex() {
    let store = temp_store("card-failed");
    let mut p = examples::find("hip").unwrap().project();
    p.name = CARD_FAILS.into();
    let id = store.save(None, &p).unwrap();
    let card = store.summarize(&id).unwrap();
    assert!(!card.figures_pending);
    assert!(!card.too_complex, "a failure is not the work bound");
    assert_eq!(card.parts_failed, p.parts.len());
    assert_eq!(card.roof_area, 0.0);
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 ARCH-402: a job at the face and corner limits (500
/// hand-drawn faces of 500 corners, 200 buildings) gives a card of at
/// most `MAX_CARD_POINTS` points that still spans the whole job.
#[test]
fn the_card_of_a_job_at_the_face_and_corner_limits_is_bounded() {
    use crate::geom::Point2;
    use crate::model::{MAX_OBJECTS, MAX_PART_WALLS, MAX_PARTS, ManualFace};
    // The outlines only: the figures are not waited for.
    let store = temp_store("card-bound").with_summary_budget(SUMMARY_BUDGET);
    let ring = |cx: f64, cy: f64, r: f64, n: usize| -> Vec<Point2> {
        (0..n)
            .map(|i| {
                let a = i as f64 / n as f64 * std::f64::consts::TAU;
                Point2::new(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect()
    };
    for (name, faces, corners) in [
        ("round", MAX_OBJECTS, MAX_PART_WALLS),
        ("small", MAX_OBJECTS, 3),
    ] {
        let mut p = examples::find("hip").unwrap().project();
        let part = p.parts[0].clone();
        while p.parts.len() < MAX_PARTS {
            p.parts.push(part.clone());
        }
        for i in 0..faces {
            p.manual_faces.push(ManualFace {
                points: ring(i as f64 * 30.0, 0.0, 10.0, corners),
                pitch_deg: 30.0,
                label: String::new(),
            });
        }
        let id = store.save(Some(name.into()), &p).unwrap();
        let card = store.summarize(&id).unwrap();
        let points: usize = card.outlines.iter().map(Vec::len).sum();
        assert!(points <= MAX_CARD_POINTS, "{name}: {points} points");
        assert!(card.outlines.iter().all(|o| o.len() >= 3), "{name}");
        // HUNT-505: the rectangular buildings keep their 4 corners.
        assert_eq!(card.outlines[0].len(), 4, "{name}: {:?}", card.outlines[0]);
        let max_x = card
            .outlines
            .iter()
            .flatten()
            .map(|p| p[0])
            .fold(f64::MIN, f64::max);
        let far = (faces - 1) as f64 * 30.0 + 10.0;
        assert!(
            (max_x - far).abs() < 1.0,
            "{name}: the card spans to {max_x}, not {far}"
        );
        let text = serde_json::to_string(&card.outlines).unwrap();
        assert!(text.len() < 200_000, "{name}: {} bytes", text.len());
    }
    // A small job keeps every point.
    let p = examples::find("hip").unwrap().project();
    assert_eq!(card_outlines(&p), outlines(&p));
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit r2 ARCH-006: a job of towers only has a thumbnail: each
/// tower's shaft, as it is cut out of a roof.
#[test]
fn a_job_of_towers_only_has_a_thumbnail() {
    let mut p = Project::new("t");
    let t = crate::edit::towers::preset(
        crate::edit::towers::TowerPreset::Cone,
        crate::geom::Point2::new(3.0, 4.0),
        2.0,
        8.0,
    );
    p.towers.push(t.clone());
    let o = card_outlines(&p);
    assert_eq!(o.len(), 1, "{o:?}");
    assert!(o[0].len() >= 4);
    let fp = t.footprint();
    assert!(o[0].iter().all(|q| {
        fp.iter()
            .any(|f| (f.x - q[0]).abs() < 1e-9 && (f.y - q[1]).abs() < 1e-9)
    }));
}

/// Audit 2026-11-22 HUNT-505: one face over the point budget turned
/// every rectangle of a card (and the building) into a triangle while
/// most of the budget stayed unused; small outlines are kept whole and
/// only the large ones are thinned.
#[test]
fn a_card_over_its_point_budget_keeps_rectangles_whole() {
    let square = |x: f64| vec![[x, 0.0], [x + 1.0, 0.0], [x + 1.0, 1.0], [x, 1.0]];
    let building = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 8.0], [0.0, 8.0]];
    let mut squares = vec![building.clone()];
    squares.extend((0..500).map(|i| square(i as f64 * 2.0)));
    let card = bounded_outlines(squares, MAX_CARD_POINTS);
    assert_eq!(card[0], building);
    assert!(
        card.iter().all(|o| o.len() == 4),
        "a rectangle lost a corner"
    );
    let points: usize = card.iter().map(Vec::len).sum();
    assert!(points <= MAX_CARD_POINTS, "{points}");
    // The box of the ones left out still reaches the last square.
    let max_x = card.iter().flatten().map(|p| p[0]).fold(f64::MIN, f64::max);
    assert_eq!(max_x, 999.0);
    // Large outlines share what the small ones leave.
    let ring = |n: usize| -> Vec<[f64; 2]> { (0..n).map(|i| [i as f64, 1.0]).collect() };
    let mut mixed = vec![building.clone()];
    mixed.extend((0..5).map(|_| ring(400)));
    let card = bounded_outlines(mixed, MAX_CARD_POINTS);
    assert_eq!(card[0], building);
    let points: usize = card.iter().map(Vec::len).sum();
    assert!((1900..=MAX_CARD_POINTS).contains(&points), "{points}");
    assert_eq!(card.len(), 6);
}

/// Audit 2026-11-22 HUNT-601: outlines of 5 to 8 points over the
/// card's budget lost a corner (a rectangle with a point on one side
/// became a triangle, an L shape a skewed quadrilateral) while a fifth
/// of the budget stayed unused. 400 of them now keep their shape.
#[test]
fn a_card_over_its_point_budget_keeps_small_outlines_whole() {
    let rect5 = |x: f64| {
        vec![
            [x, 0.0],
            [x + 5.0, 0.0],
            [x + 10.0, 0.0],
            [x + 10.0, 8.0],
            [x, 8.0],
        ]
    };
    let ell = |x: f64| {
        vec![
            [x, 0.0],
            [x + 10.0, 0.0],
            [x + 10.0, 4.0],
            [x + 4.0, 4.0],
            [x + 4.0, 8.0],
            [x, 8.0],
        ]
    };
    let ell7 = |x: f64| {
        let mut o = ell(x);
        o.insert(1, [x + 5.0, 0.0]);
        o
    };
    let bbox = |o: &[[f64; 2]]| {
        o.iter()
            .fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
                [
                    b[0].min(p[0]),
                    b[1].min(p[1]),
                    b[2].max(p[0]),
                    b[3].max(p[1]),
                ]
            })
    };
    let area = |o: &[[f64; 2]]| {
        (0..o.len())
            .map(|i| {
                let (a, b) = (o[i], o[(i + 1) % o.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f64>()
            .abs()
            / 2.0
    };
    type Make<'a> = &'a dyn Fn(f64) -> Vec<[f64; 2]>;
    let kinds: [(&str, Make); 4] = [
        ("rect5", &rect5),
        ("L", &ell),
        ("L7", &ell7),
        ("mixed", &|x: f64| {
            if (x as usize / 20).is_multiple_of(2) {
                rect5(x)
            } else {
                ell7(x)
            }
        }),
    ];
    for (name, make) in kinds {
        for n in [399, 400, 401, 500] {
            let input: Vec<Vec<[f64; 2]>> = (0..n).map(|i| make(i as f64 * 20.0)).collect();
            let card = bounded_outlines(input.clone(), MAX_CARD_POINTS);
            let points: usize = card.iter().map(Vec::len).sum();
            assert!(points <= MAX_CARD_POINTS, "{name} {n}: {points}");
            // Each drawn outline has the shape it was given: its box
            // and its area (a lost corner changes the area).
            // Only the box around the ones left out, last, is none of
            // the input outlines.
            for (k, o) in card.iter().enumerate() {
                match input.iter().find(|i| bbox(i) == bbox(o)) {
                    Some(i) => assert!(
                        (area(o) - area(i)).abs() < 1e-9,
                        "{name} {n}: {o:?} of {i:?}"
                    ),
                    None => assert!(k + 1 == card.len() && o.len() == 4, "{name} {n}: {o:?}"),
                }
            }
            // All drawn when their corners fit the budget (a
            // rectangle's side point is no corner).
            let corners = match name {
                "rect5" => 4,
                "L" | "L7" => 6,
                _ => 5,
            };
            if n * corners <= MAX_CARD_POINTS - 4 {
                assert_eq!(card.len(), n, "{name} {n}: all drawn");
            } else {
                assert!(
                    points >= MAX_CARD_POINTS - 4 - 8,
                    "{name} {n}: {points} used"
                );
            }
            let max_x = card.iter().flatten().map(|p| p[0]).fold(f64::MIN, f64::max);
            assert_eq!(max_x, (n - 1) as f64 * 20.0 + 10.0, "{name} {n}: extent");
        }
    }
}

#[test]
fn scan_reports_unreadable_files_instead_of_hiding_them() {
    let store = temp_store("scan");
    let id = store
        .save(None, &crate::examples::find("gable").unwrap().project())
        .unwrap();
    fs::write(store.dir.join("broken.tectora"), "{").unwrap();
    let (ok, broken) = store.scan().unwrap();
    assert_eq!(
        ok.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
        [id.as_str()]
    );
    assert_eq!(broken.len(), 1);
    assert_eq!(broken[0].id, "broken");
    assert_eq!(broken[0].code, "unreadable");
    assert_eq!(store.list().len(), 1);
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn cached_summary_follows_saves_files_and_deletes() {
    let store = temp_store("cache");
    let mut p = examples::find("gable").unwrap().project();
    let id = store.save_as(None, &p, USER_ACTOR, "create").unwrap();
    let first = store.summarize(&id).unwrap();
    assert_eq!((first.files, first.dormers), (0, 0));
    assert!(first.pitch_range.is_some());
    p.job.customer = "Novák".into();
    store
        .save_as(Some(id.clone()), &p, "claude", "set customer")
        .unwrap();
    let s = store.summarize(&id).unwrap();
    assert_eq!(s.job.customer, "Novák");
    assert_eq!(s.last_activity.unwrap().actor, "claude");
    store.add_attachment(&id, "plan.pdf", b"%PDF").unwrap();
    assert_eq!(store.summarize(&id).unwrap().files, 1);
    store.delete(&id, USER_ACTOR, "test").unwrap();
    assert!(store.summarize(&id).is_err());
    assert!(store.list().is_empty());
    let _ = fs::remove_dir_all(&store.dir);
}

/// `n` overlapping rectangles with 8 pitch breaks on every wall: within
/// every limit, but slow to join (ARCH-001's reproducer).
fn slow_project(n: usize) -> Project {
    let breaks: Vec<serde_json::Value> = (0..8)
            .map(|k| serde_json::json!({"height": 3.2 + k as f64 * 0.15, "pitch_deg": 40.0 - k as f64 * 3.0}))
            .collect();
    let edge = |x: f64, y: f64| serde_json::json!({"start": {"x": x, "y": y}, "pitch_deg": 40.0, "eave_height": 3.0, "overhang": 0.5, "breaks": breaks});
    let parts: Vec<serde_json::Value> = (0..n)
            .map(|i| {
                let (x, y) = (i as f64 * 0.5, i as f64 * 0.3);
                serde_json::json!({"name": format!("B{i}"), "edges": [edge(x, y), edge(x + 10.0, y), edge(x + 10.0, y + 8.0), edge(x, y + 8.0)]})
            })
            .collect();
    let p = serde_json::json!({"schema_version": 2, "name": "slow", "parts": parts});
    Project::from_json(&p.to_string()).unwrap()
}

#[test]
fn a_slow_job_is_listed_at_once_without_its_figures() {
    // ARCH-001: one job within the limits blocked listing for minutes.
    let store = temp_store("slow-scan").with_summary_budget(std::time::Duration::from_millis(100));
    let slow = slow_project(4);
    assert!(slow.check_limits().is_ok());
    let slow_id = store.save(None, &slow).unwrap();
    let fast_id = store
        .save(None, &examples::find("gable").unwrap().project())
        .unwrap();
    let start = std::time::Instant::now();
    let (ok, broken) = store.scan().unwrap();
    let took = start.elapsed();
    assert!(
        took < std::time::Duration::from_secs(2),
        "listing took {took:?}"
    );
    assert!(broken.is_empty());
    let by = |id: &str| ok.iter().find(|s| s.id == id).cloned().expect("listed");
    let s = by(&slow_id);
    assert!(s.figures_pending && s.roof_area == 0.0, "{s:?}");
    assert_eq!((s.parts, s.outlines.len()), (4, 4));
    let f = by(&fast_id);
    assert!(!f.figures_pending && f.roof_area > 0.0, "{f:?}");
    // A second listing does not wait for it again.
    let start = std::time::Instant::now();
    assert!(
        store
            .list()
            .iter()
            .any(|s| s.id == slow_id && s.figures_pending)
    );
    assert!(start.elapsed() < std::time::Duration::from_secs(1));
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn figures_left_to_the_background_show_up_in_a_later_listing() {
    let store = temp_store("late-figures").with_summary_budget(std::time::Duration::ZERO);
    let id = store
        .save(None, &examples::find("hip").unwrap().project())
        .unwrap();
    let expected = roof_area(&store.load(&id).unwrap());
    let start = std::time::Instant::now();
    loop {
        let s = store.summarize(&id).unwrap();
        if !s.figures_pending {
            assert!((s.roof_area - expected).abs() < 1e-9);
            assert!(!s.lines.is_empty());
            break;
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(60),
            "never filled in"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = fs::remove_dir_all(&store.dir);
}

/// A wall for the listing tests below.
fn card_edge(x: f64, y: f64, pitch: f64, eave: f64, overhang: f64) -> serde_json::Value {
    serde_json::json!({
        "start": { "x": x, "y": y }, "pitch_deg": pitch,
        "eave_height": eave, "overhang": overhang,
    })
}

/// Audit 2026-11-22 TEST-301: a job out of the limits is calculated
/// not at all, hand-drawn faces or not: its card has no roof.
#[test]
fn the_card_of_a_job_out_of_the_limits_with_a_face_has_no_roof() {
    let store = temp_store("card-limits-face");
    let mut p = examples::find("hip").unwrap().project();
    p.parts[0].edges[0].start.x = 1.0e7;
    p.manual_faces.push(crate::model::ManualFace {
        points: vec![
            crate::geom::Point2::new(20.0, 0.0),
            crate::geom::Point2::new(26.0, 0.0),
            crate::geom::Point2::new(26.0, 4.0),
        ],
        pitch_deg: 30.0,
        label: String::new(),
    });
    let id = store.save(None, &p).unwrap();
    let s = store.summarize(&id).unwrap();
    assert_eq!(
        s.coverage(),
        Some(crate::quantities::RoofCoverage::None),
        "{s:?}"
    );
    let mut faces_only = p.clone();
    faces_only.parts.clear();
    faces_only.manual_faces[0].points[0].x = 1.0e7;
    let id = store.save(None, &faces_only).unwrap();
    let s = store.summarize(&id).unwrap();
    assert_eq!(
        s.coverage(),
        Some(crate::quantities::RoofCoverage::None),
        "{s:?}"
    );
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn the_listing_marks_a_roof_the_core_refused_as_not_calculated() {
    // ERRU-005: a refused roof was listed as 0.00 m², like an empty one.
    let store = temp_store("card-refused");
    let walls: Vec<_> = [(0.0, 0.0), (12.0, 0.0), (12.0, 8.0), (0.0, 8.0)]
        .iter()
        .map(|&(x, y)| card_edge(x, y, 35.0, 3.0, 0.5))
        .collect();
    let corners: Vec<_> = [
        (4.0, 3.0),
        (6.0, 3.0),
        (6.0, 4.0),
        (5.0, 4.0),
        (5.0, 5.0),
        (4.0, 5.0),
    ]
    .iter()
    .map(|&(x, y)| serde_json::json!({ "x": x, "y": y }))
    .collect();
    let p = serde_json::json!({
        "schema_version": 2, "name": "refused",
        "parts": [{ "name": "A", "edges": walls }],
        "chimneys": [{ "corners": corners, "height": 9.0 }],
    });
    let id = store
        .save(None, &Project::from_json(&p.to_string()).unwrap())
        .unwrap();
    let s = store.summarize(&id).unwrap();
    assert!(!s.figures_pending, "{s:?}");
    assert_eq!((s.parts, s.parts_failed), (1, 1), "{s:?}");
    let ok = store
        .save(None, &examples::find("hip").unwrap().project())
        .unwrap();
    assert_eq!(store.summarize(&ok).unwrap().parts_failed, 0);
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn the_listing_marks_a_job_with_one_building_without_roof_as_partly_calculated() {
    // ERRU-005: the other buildings' area was listed as if complete. The
    // two buildings of `a_building_the_core_fails_on_alone_leaves_the_others_their_roofs`.
    let store = temp_store("card-partial");
    let mut hh = card_edge(6.0, 12.8, 90.0, 3.0, 0.5);
    hh["half_hip"] = serde_json::json!({ "height": 5.0, "pitch_deg": 50.0 });
    let p = serde_json::json!({
        "schema_version": 2, "name": "partial",
        "parts": [
            { "name": "A", "edges": [
                card_edge(0.0, 0.0, 30.0, 3.0, 0.6), card_edge(6.2, 0.0, 90.0, 3.0, 0.6),
                card_edge(6.2, 5.9, 30.0, 3.0, 0.6), card_edge(0.0, 5.9, 90.0, 3.0, 0.6),
            ] },
            { "name": "B", "edges": [
                card_edge(2.2, 5.9, 45.0, 3.0, 0.0), card_edge(6.0, 5.9, 30.0, 2.5, 0.0),
                hh, card_edge(2.2, 12.8, 90.0, 3.5, 0.5),
            ] },
        ],
    });
    let id = store
        .save(None, &Project::from_json(&p.to_string()).unwrap())
        .unwrap();
    let s = store.summarize(&id).unwrap();
    assert!(!s.figures_pending, "{s:?}");
    assert_eq!((s.parts, s.parts_failed), (2, 1), "{s:?}");
    assert!(s.roof_area > 0.0, "{s:?}");
    let _ = fs::remove_dir_all(&store.dir);
}

/// Owner decision 7 of audit round 22: a tower left out of the figures
/// for its input (an overhang the model takes but the tower cannot
/// carry) marks the card as partly calculated, as a building without
/// a roof does.
#[test]
fn the_listing_marks_a_job_with_an_uncalculated_tower_as_partly_calculated() {
    let store = temp_store("card-tower");
    let house: Vec<_> = [(0.0, 0.0), (10.0, 0.0), (10.0, 8.0), (0.0, 8.0)]
        .iter()
        .map(|&(x, y)| card_edge(x, y, 35.0, 3.0, 0.5))
        .collect();
    let tower = |overhang: f64| {
        serde_json::json!({ "center": { "x": 5.0, "y": 4.0 }, "shape": "rectangle",
            "width": 2.0, "base_height": 9.0, "overhang": overhang,
            "tiers": [{ "rise": 2.0, "top_width": 0.0, "material": 2 }] })
    };
    let job = |overhang: f64| {
        serde_json::json!({ "schema_version": 2, "name": "tower",
            "parts": [{ "name": "A", "edges": house }], "towers": [tower(overhang)] })
    };
    let bad = Project::from_json(&job(11.0).to_string()).unwrap();
    assert!(!bad.towers[0].problems().is_empty());
    let id = store.save(None, &bad).unwrap();
    let s = store.summarize(&id).unwrap();
    assert_eq!(s.towers_failed, 1, "{s:?}");
    assert_eq!(s.coverage(), Some(crate::quantities::RoofCoverage::Partial));
    let good = Project::from_json(&job(0.0).to_string()).unwrap();
    let id = store.save(None, &good).unwrap();
    let s = store.summarize(&id).unwrap();
    assert_eq!(s.towers_failed, 0, "{s:?}");
    assert_eq!(
        s.coverage(),
        Some(crate::quantities::RoofCoverage::Complete)
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-21 ERR-001: a building left out of the calculation
/// for its input (here a corner doubled 1 mm away) has no roof either;
/// the house's area alone was listed as the job's complete roof.
#[test]
fn the_listing_counts_a_building_left_out_for_its_input_as_without_roof() {
    let store = temp_store("card-left-out");
    let house: Vec<_> = [(0.0, 0.0), (10.0, 0.0), (10.0, 8.0), (0.0, 8.0)]
        .iter()
        .map(|&(x, y)| card_edge(x, y, 35.0, 3.0, 0.5))
        .collect();
    let garage: Vec<_> = [
        (20.0, 0.0),
        (26.0, 0.0),
        (26.0, 0.001),
        (26.0, 6.0),
        (20.0, 6.0),
    ]
    .iter()
    .map(|&(x, y)| card_edge(x, y, 35.0, 3.0, 0.5))
    .collect();
    let p = serde_json::json!({
        "schema_version": 2, "name": "left out",
        "parts": [{ "name": "A", "edges": house }, { "name": "B", "edges": garage }],
    });
    let p = Project::from_json(&p.to_string()).unwrap();
    assert!(
        p.problems()
            .iter()
            .any(|q| q.index == 1 && q.code == "zero_length_wall")
    );
    let id = store.save(None, &p).unwrap();
    let s = store.summarize(&id).unwrap();
    assert!(!s.figures_pending, "{s:?}");
    assert_eq!((s.parts, s.parts_failed), (2, 1), "{s:?}");
    assert!(s.roof_area > 0.0, "{s:?}");
    let _ = fs::remove_dir_all(&store.dir);
}
