//! Where the app draws a check finding or an unsure reading in the plan
//! (plan `target/work/check-session/plan.md`, design 7 "Plan marks", PR B
//! step 8): `Store::check_status` gives every finding and every unsure
//! reading a `mark` computed in the core (no roof math in TypeScript):
//!
//! ```json
//! "mark": { "part": 0, "wall": 2, "at": [5.0, 0.0] }
//! "mark": { "object": { "kind": "chimney", "index": 0 }, "at": [x, y] }
//! "mark": null                       // a job-level finding
//! ```
//!
//! - a wall: its midpoint (the two ends of `wall_of`, the wall's start and
//!   the next wall's start);
//! - a reading: the mark of its wall (part and wall of the reading), else
//!   none;
//! - a `gone` target: the snapshot's position (`target.was`), so the user
//!   still sees where it was;
//! - every `at` finite and within `model::MAX_COORD`.
//!
//! The status is read as JSON (`serde_json::to_value`), so this file
//! compiles against PR A and fails on the missing `mark`.

mod check_marks {
    use serde_json::{Value, json};
    use tectora_core::Project;
    use tectora_core::checksession::{ChecklistItem, FindingTarget, NewFinding, Severity, Unit};
    use tectora_core::examples;
    use tectora_core::model::{Evidence, MAX_COORD, Reading, ReadingKind};
    use tectora_core::store::Store;

    const CHECKER: &str = "Claude (check)";

    fn temp_store(name: &str) -> Store {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "tectora-check-marks-{name}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        Store::new(dir).unwrap()
    }

    fn reading(id: u32, wall: usize, unsure: bool) -> Reading {
        Reading {
            id,
            kind: ReadingKind::EaveHeight,
            value: 3.0,
            text: "+3,000".into(),
            sheet: None,
            at_sheet_mm: None,
            part: Some(0),
            wall: Some(wall),
            pitch_deg: None,
            unsure,
            note: "covered by a dimension line".into(),
        }
    }

    /// The gable example (four walls, user-saved) with reading 7 on wall 1
    /// (sure) and reading 8 on wall 2 (unsure).
    fn job(store: &Store) -> (String, Project) {
        let mut p = examples::find("gable").unwrap().project();
        p.evidence = Some(Evidence {
            sheets: Vec::new(),
            readings: vec![reading(7, 1, false), reading(8, 2, true)],
            next_reading_id: 9,
        });
        let id = store.save(None, &p).unwrap();
        let p = store.load(&id).unwrap();
        (id, p)
    }

    fn finding(target: FindingTarget) -> NewFinding {
        NewFinding {
            severity: Severity::Error,
            checklist: ChecklistItem::Overhang,
            summary: "The overhang differs from the drawing.".into(),
            detail: String::new(),
            about: None,
            target,
            drawing: None,
            expected: Some(0.8),
            actual: Some(0.5),
            unit: Some(Unit::M),
        }
    }

    fn on_wall(wall: usize) -> FindingTarget {
        FindingTarget {
            part: Some(0),
            wall: Some(wall),
            ..FindingTarget::default()
        }
    }

    /// The midpoint of wall `w` of building 0 of `p`.
    fn midpoint(p: &Project, w: usize) -> [f64; 2] {
        let e = &p.parts[0].edges;
        let a = e[w].start;
        let b = e[(w + 1) % e.len()].start;
        [(a.x + b.x) / 2.0, (a.y + b.y) / 2.0]
    }

    fn status(store: &Store, id: &str) -> Value {
        serde_json::to_value(store.check_status(id).unwrap()).unwrap()
    }

    fn at_of(mark: &Value) -> [f64; 2] {
        let at = mark["at"]
            .as_array()
            .unwrap_or_else(|| panic!("mark without `at`: {mark}"));
        assert_eq!(at.len(), 2, "{mark}");
        let x = at[0].as_f64().unwrap_or_else(|| panic!("{mark}"));
        let y = at[1].as_f64().unwrap_or_else(|| panic!("{mark}"));
        assert!(
            x.is_finite() && y.is_finite() && x.abs() <= MAX_COORD && y.abs() <= MAX_COORD,
            "{mark}"
        );
        [x, y]
    }

    fn near(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
    }

    /// The finding with id `n` of the status.
    fn finding_of(st: &Value, n: u64) -> &Value {
        st["findings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == n)
            .unwrap_or_else(|| panic!("finding {n}: {st:#}"))
    }

    #[test]
    fn a_finding_on_a_wall_is_marked_at_the_walls_midpoint() {
        let store = temp_store("wall");
        let (id, p) = job(&store);
        let c = store.start_check(&id, CHECKER, "Checking").unwrap();
        let f = store
            .report_finding(&c.check.check_id, finding(on_wall(2)))
            .unwrap();
        let st = status(&store, &id);
        let mark = &finding_of(&st, u64::from(f.finding.id))["mark"];
        assert_eq!(mark["part"], 0, "{mark}");
        assert_eq!(mark["wall"], 2, "{mark}");
        assert!(near(at_of(mark), midpoint(&p, 2)), "{mark}");
    }

    #[test]
    fn a_job_level_finding_has_no_mark() {
        let store = temp_store("job-level");
        let (id, _) = job(&store);
        let c = store.start_check(&id, CHECKER, "Checking").unwrap();
        let f = store
            .report_finding(&c.check.check_id, finding(FindingTarget::default()))
            .unwrap();
        let st = status(&store, &id);
        let view = finding_of(&st, u64::from(f.finding.id));
        assert!(
            view.as_object().unwrap().contains_key("mark"),
            "the field is there, null for a job-level finding: {view}"
        );
        assert!(view["mark"].is_null(), "{view}");
    }

    #[test]
    fn a_finding_on_a_reading_is_marked_at_the_readings_wall() {
        let store = temp_store("reading");
        let (id, p) = job(&store);
        let c = store.start_check(&id, CHECKER, "Checking").unwrap();
        let target = FindingTarget {
            reading: Some(7),
            ..FindingTarget::default()
        };
        let f = store
            .report_finding(&c.check.check_id, finding(target))
            .unwrap();
        let st = status(&store, &id);
        let mark = &finding_of(&st, u64::from(f.finding.id))["mark"];
        assert!(near(at_of(mark), midpoint(&p, 1)), "{mark}");
    }

    /// Plan design 2: "the plan mark of a `Gone` wall or object is drawn at
    /// the snapshot's position".
    #[test]
    fn a_gone_wall_keeps_its_mark_at_the_snapshot_position() {
        let store = temp_store("gone");
        let (id, p) = job(&store);
        let c = store.start_check(&id, CHECKER, "Checking").unwrap();
        let f = store
            .report_finding(&c.check.check_id, finding(on_wall(3)))
            .unwrap();
        let was = midpoint(&p, 3);
        // The user takes the last wall out (the job keeps three).
        let mut less = p.clone();
        less.parts[0].edges.truncate(3);
        store.save(Some(id.clone()), &less).unwrap();
        let st = status(&store, &id);
        let view = finding_of(&st, u64::from(f.finding.id));
        assert_eq!(view["target_state"], "gone", "{view}");
        assert!(near(at_of(&view["mark"]), was), "{view}");
    }

    #[test]
    fn an_unsure_reading_is_marked_at_its_wall_without_any_check() {
        let store = temp_store("unsure");
        let (id, p) = job(&store);
        let st = status(&store, &id);
        assert_eq!(st["state"], "none", "{st:#}");
        let unsure = st["unsure"].as_array().unwrap();
        assert_eq!(unsure.len(), 1, "{st:#}");
        assert_eq!(unsure[0]["reading"], 8);
        assert!(near(at_of(&unsure[0]["mark"]), midpoint(&p, 2)), "{st:#}");
    }

    /// A finding whose snapshot was written at the edge of the stored range
    /// (a hand-edited file within its limits): the mark stays finite and
    /// within the coordinate limits, and nothing panics.
    #[test]
    fn a_mark_from_a_snapshot_at_the_limits_is_finite_and_in_range() {
        let store = temp_store("limits");
        let (id, _) = job(&store);
        let c = store.start_check(&id, CHECKER, "Checking").unwrap();
        store
            .report_finding(&c.check.check_id, finding(on_wall(3)))
            .unwrap();
        let path = store.activity_dir().join(format!("{id}.check.json"));
        let mut file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        // The wall index no longer exists in the job (gone) and its
        // snapshot sits at the largest stored value.
        file["findings"][0]["target"]["wall"] = json!(900_000);
        file["findings"][0]["target"]["was"]["wall"] =
            json!([[100_000.0, -100_000.0], [100_000.0, 100_000.0]]);
        std::fs::write(&path, serde_json::to_vec_pretty(&file).unwrap()).unwrap();
        let st = status(&store, &id);
        assert_eq!(st["file"], "ok", "the edited file is within its limits");
        let view = &st["findings"][0];
        assert_eq!(view["target_state"], "gone", "{view}");
        assert!(near(at_of(&view["mark"]), [100_000.0, 0.0]), "{view}");
    }

    // ------------------------------------- fix-b1 K9 (TEST-002, TEST-003)

    use tectora_core::checksession::{ObjectKind, ObjectTarget};
    use tectora_core::geom::Point2;
    use tectora_core::model::{Chimney, RoofWindow};

    fn square(x: f64, y: f64, s: f64) -> Chimney {
        Chimney {
            corners: vec![
                Point2::new(x, y),
                Point2::new(x + s, y),
                Point2::new(x + s, y + s),
                Point2::new(x, y + s),
            ],
            height: 10.0,
        }
    }

    /// The gable example with one dormer, chimney, roof opening, roof
    /// window and tower.
    fn job_with_objects(store: &Store) -> (String, Project) {
        let (id, mut p) = job(store);
        let e = |x: f64, y: f64| tectora_core::edit::plain_edge(Point2::new(x, y), 45.0, 2.5, 0.0);
        p.dormers.push(tectora_core::Dormer {
            edges: vec![e(7.0, 1.5), e(7.0, 3.0), e(9.0, 3.0)],
            end: Point2::new(9.0, 1.5),
            host_wall: None,
        });
        p.chimneys.push(square(3.0, 3.0, 1.0));
        p.roof_openings.push(square(5.0, 5.0, 0.5));
        p.windows.push(RoofWindow {
            x: 2.0,
            y: 1.0,
            width: 0.8,
            height: 1.2,
        });
        p.towers.push(tectora_core::tower::Tower::pyramid(
            Point2::new(20.0, 4.0),
            3.0,
            6.0,
            2.0,
        ));
        store.save(Some(id.clone()), &p).unwrap();
        let p = store.load(&id).unwrap();
        (id, p)
    }

    fn on_object(kind: ObjectKind) -> FindingTarget {
        FindingTarget {
            object: Some(ObjectTarget { kind, index: 0 }),
            ..FindingTarget::default()
        }
    }

    const KINDS: [(ObjectKind, &str); 5] = [
        (ObjectKind::Dormer, "dormer"),
        (ObjectKind::Chimney, "chimney"),
        (ObjectKind::Opening, "opening"),
        (ObjectKind::Window, "window"),
        (ObjectKind::Tower, "tower"),
    ];

    /// TEST-002: a finding on each object kind is marked at the object's
    /// plan position: a chimney's and an opening's corner mean, a window's
    /// plan point, a dormer's first wall start, a tower's centre.
    #[test]
    fn a_finding_on_each_object_kind_is_marked_at_its_position() {
        let store = temp_store("objects");
        let (id, p) = job_with_objects(&store);
        let c = store.start_check(&id, CHECKER, "Checking").unwrap();
        let mut ids = Vec::new();
        for (kind, _) in KINDS {
            let f = store
                .report_finding(&c.check.check_id, finding(on_object(kind)))
                .unwrap_or_else(|e| panic!("{kind:?}: {e}"));
            ids.push(u64::from(f.finding.id));
        }
        let want = [
            [p.dormers[0].edges[0].start.x, p.dormers[0].edges[0].start.y],
            [3.5, 3.5],
            [5.25, 5.25],
            [2.0, 1.0],
            [p.towers[0].center.x, p.towers[0].center.y],
        ];
        let st = status(&store, &id);
        for ((n, (_, name)), at) in ids.iter().zip(KINDS).zip(want) {
            let mark = &finding_of(&st, *n)["mark"];
            assert_eq!(mark["object"]["kind"], name, "{mark}");
            assert_eq!(mark["object"]["index"], 0, "{mark}");
            assert!(near(at_of(mark), at), "{name}: {mark}, want {at:?}");
        }
    }

    /// TEST-002: an object taken out of the job after the finding keeps
    /// its mark at the snapshot's position, dashed as gone.
    #[test]
    fn a_gone_object_keeps_its_mark_at_the_snapshot_position() {
        let store = temp_store("object-gone");
        let (id, mut p) = job_with_objects(&store);
        let c = store.start_check(&id, CHECKER, "Checking").unwrap();
        let f = store
            .report_finding(&c.check.check_id, finding(on_object(ObjectKind::Chimney)))
            .unwrap();
        p.chimneys.clear();
        store.save(Some(id.clone()), &p).unwrap();
        let st = status(&store, &id);
        let view = finding_of(&st, u64::from(f.finding.id));
        assert_eq!(view["target_state"], "gone", "{view}");
        assert!(near(at_of(&view["mark"]), [3.5, 3.5]), "{view}");
    }

    /// TEST-003: a finding and an unsure reading on the second building
    /// are marked at that building's wall, not at building 1's.
    #[test]
    fn a_finding_and_an_unsure_reading_on_the_second_building_are_marked_there() {
        let store = temp_store("second");
        let (id, mut p) = job(&store);
        let mut second = p.parts[0].clone();
        for e in &mut second.edges {
            e.start.x += 30.0;
        }
        second.name = "Garage".into();
        p.parts.push(second);
        let mut r = reading(9, 2, true);
        r.part = Some(1);
        p.evidence.as_mut().unwrap().readings.push(r);
        p.evidence.as_mut().unwrap().next_reading_id = 10;
        store.save(Some(id.clone()), &p).unwrap();
        let p = store.load(&id).unwrap();
        let c = store.start_check(&id, CHECKER, "Checking").unwrap();
        let target = FindingTarget {
            part: Some(1),
            wall: Some(2),
            ..FindingTarget::default()
        };
        let f = store
            .report_finding(&c.check.check_id, finding(target))
            .unwrap();
        let e = &p.parts[1].edges;
        let want = [
            (e[2].start.x + e[3].start.x) / 2.0,
            (e[2].start.y + e[3].start.y) / 2.0,
        ];
        assert!(!near(want, midpoint(&p, 2)), "the buildings' walls differ");
        let st = status(&store, &id);
        let mark = &finding_of(&st, u64::from(f.finding.id))["mark"];
        assert_eq!(mark["part"], 1, "{mark}");
        assert_eq!(mark["wall"], 2, "{mark}");
        assert!(near(at_of(mark), want), "{mark}");
        let u = st["unsure"]
            .as_array()
            .unwrap()
            .iter()
            .find(|u| u["reading"] == 9)
            .unwrap_or_else(|| panic!("{st:#}"));
        assert_eq!(u["mark"]["part"], 1, "{u}");
        assert!(near(at_of(&u["mark"]), want), "{u}");
    }
}
