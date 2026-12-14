//! The editing tools: walls, transforms, objects, dormers, towers,
//! hand-drawn lines and faces, helpers, history, the library and files.

use std::path::PathBuf;

use serde_json::{Value, json};
use tectora_core::geom::Point2;
use tectora_core::store::{Store, now_ms};

use crate::Server;
use crate::tools::tools;

fn setup() -> (Server, String) {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-more-{}-{}-{n}",
        now_ms(),
        std::process::id()
    ));
    let mut s = Server::new(Store::new(dir).unwrap());
    let r = s
        .call_tool(
            "create_standard_roof",
            &json!({ "name": "Test", "type": "gable", "length": 10, "width": 8, "pitch_deg": 40, "summary": "start" }),
        )
        .unwrap();
    let id = r["id"].as_str().unwrap().to_string();
    (s, id)
}

/// Stores `windows` as the job's roof windows straight in the library:
/// a job saved before objects were kept on the roof (edit::onroof) may
/// still carry a window beside it, which no tool can place any more.
fn save_windows(s: &mut Server, id: &str, windows: Value) {
    let mut p = s.store.load(id).unwrap();
    p.windows = serde_json::from_value(windows).unwrap();
    s.store.save(Some(id.to_string()), &p).unwrap();
}

fn call(s: &mut Server, name: &str, args: Value) -> Value {
    s.call_tool(name, &args)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn moving_a_window_onto_a_face_too_small_for_it_is_refused_on_a_flat_roof() {
    // HUNTC-003: saved with a roof area of -160 m2 and no warning.
    let (mut s, id) = setup();
    call(
        &mut s,
        "set_roof_options",
        json!({ "id": id, "flat_roof": true, "summary": "flat" }),
    );
    save_windows(
        &mut s,
        &id,
        json!([{ "x": 40, "y": 40, "width": 1.45, "height": 90 }]),
    );
    let e = s
        .call_tool(
            "transform_items",
            &json!({ "id": id, "summary": "m", "op": "move", "dx": -38, "dy": -38,
                     "items": [{ "kind": "window", "index": 0 }] }),
        )
        .unwrap_err();
    assert!(e.contains("larger than"), "{e}");
    assert_eq!(s.store.load(&id).unwrap().windows[0].x, 40.0);
    let e = s
        .call_tool(
            "set_openings",
            &json!({ "id": id, "summary": "w", "windows": [{ "x": 40, "y": 40, "width": 0, "height": 1 }] }),
        )
        .unwrap_err();
    // set_openings' own field check (from the editor-parity work)
    // answers first; the write check covers the other tools.
    assert!(e.contains("positive size") || e.contains("between"), "{e}");
}

#[test]
fn creating_tools_refuse_what_the_editor_refuses() {
    // ARCH-007, HUNTIO-012.
    let (mut s, id) = setup();
    for (tool, args) in [
        (
            "create_standard_roof",
            json!({ "name": "A", "type": "gable", "length": 10, "width": 8, "pitch_deg": 1, "summary": "s" }),
        ),
        (
            "create_standard_roof",
            json!({ "name": "A", "type": "gable", "length": 10, "width": 8, "pitch_deg": 30, "eave_height": -3, "summary": "s" }),
        ),
        (
            "create_standard_roof",
            json!({ "name": " ", "type": "gable", "length": 10, "width": 8, "pitch_deg": 30, "summary": "s" }),
        ),
        (
            "update_job",
            json!({ "id": id, "name": "  ", "summary": "s" }),
        ),
        (
            "update_job",
            json!({ "id": id, "customer": ["x"], "summary": "s" }),
        ),
        (
            "update_edges",
            json!({ "id": id, "part": 0, "changes": [{ "index": -1, "pitch_deg": 30 }], "summary": "s" }),
        ),
        (
            "update_edges",
            json!({ "id": id, "part": 0, "changes": [{ "index": 0, "gable": "yes" }], "summary": "s" }),
        ),
        (
            "add_shape_part",
            json!({ "id": id, "shape": "hip", "length": 6, "width": 5, "overhang": -1, "summary": "s" }),
        ),
    ] {
        assert!(s.call_tool(tool, &args).is_err(), "{tool} {args}");
    }
    let r = call(
        &mut s,
        "update_job",
        json!({ "id": id, "name": "Test", "summary": "same" }),
    );
    assert_eq!(r["saved"], false, "{r}");
}

#[test]
fn huge_counts_are_refused_before_anything_is_built() {
    // ARCH-003: `sides: 1e12` aborted the server (out of memory).
    let (mut s, id) = setup();
    for (tool, want, args) in [
        (
            "add_shape_part",
            "3 to 64 sides",
            json!({ "id": id, "shape": "regular_polygon", "sides": 1_000_000_000_000u64, "side": 1, "summary": "s" }),
        ),
        (
            "transform_part",
            "at most 50 copies",
            json!({ "id": id, "part": 0, "op": "move", "dx": 20, "dy": 0, "copies": 100_000, "summary": "s" }),
        ),
        (
            "add_dormer",
            "0 to 30",
            json!({ "id": id, "kind": "round", "start": [2, 0], "width": 2, "segments": 1_000_000, "summary": "s" }),
        ),
    ] {
        let e = s.call_tool(tool, &args).unwrap_err();
        assert!(e.contains(want), "{tool}: {e}");
    }
    let p = s.store.load(&id).unwrap();
    assert_eq!((p.parts.len(), p.dormers.len()), (1, 0));
}

#[test]
fn a_direction_change_moves_with_its_corner_and_can_be_turned() {
    let (mut s, id) = setup();
    call(
        &mut s,
        "edit_walls",
        json!({ "id": id, "summary": "m", "operations": [{ "op": "insert_direction_change", "index": 0 }] }),
    );
    let p = s.store.load(&id).unwrap();
    let (marker, wall) = (&p.parts[0].edges[0], &p.parts[0].edges[1]);
    assert!(marker.direction_rad.is_some() && wall.direction_rad.is_none());
    assert_eq!(marker.pitch_deg, wall.pitch_deg);
    assert_eq!(marker.start, wall.start);
    call(
        &mut s,
        "edit_walls",
        json!({ "id": id, "summary": "m", "operations": [{ "op": "move_point", "index": 1, "x": -1.0, "y": -0.5 }] }),
    );
    let p = s.store.load(&id).unwrap();
    assert_eq!(
        p.parts[0].edges[0].start,
        Point2::new(-1.0, -0.5),
        "the marker follows its corner"
    );
    assert_eq!(p.parts[0].edges[1].start, Point2::new(-1.0, -0.5));
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "summary": "d", "changes": [{ "index": 0, "direction_deg": 450 }] }),
    );
    let d = s.store.load(&id).unwrap().parts[0].edges[0]
        .direction_rad
        .unwrap();
    assert!((d - std::f64::consts::FRAC_PI_2).abs() < 1e-12, "{d}");
    let err = s
        .call_tool(
            "update_edges",
            &json!({ "id": id, "summary": "d", "changes": [{ "index": 1, "direction_deg": 90 }] }),
        )
        .unwrap_err();
    assert!(err.contains("direction change"), "{err}");
}

#[test]
fn a_pitch_for_all_walls_keeps_the_gables_and_a_chimney_aligns_to_its_wall() {
    let (mut s, id) = setup();
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "summary": "p", "changes": [{ "all": true, "pitch_deg": 30 }] }),
    );
    let p = s.store.load(&id).unwrap();
    assert_eq!(p.parts[0].edges.iter().filter(|e| e.is_gable()).count(), 2);
    assert!(
        p.parts[0]
            .edges
            .iter()
            .filter(|e| !e.is_gable())
            .all(|e| e.pitch_deg == 30.0)
    );
    call(
        &mut s,
        "set_openings",
        json!({ "id": id, "summary": "c",
        "chimneys": [{ "x": 4, "y": 1, "width": 0.6, "depth": 0.6, "height": 6, "rotation_deg": 20 }] }),
    );
    call(
        &mut s,
        "transform_items",
        json!({ "id": id, "summary": "a", "op": "align", "items": [{ "kind": "chimney", "index": 0 }] }),
    );
    let c = &s.store.load(&id).unwrap().chimneys[0].corners;
    let a = (c[1].y - c[0].y)
        .atan2(c[1].x - c[0].x)
        .to_degrees()
        .rem_euclid(90.0);
    assert!(a < 1e-6 || (90.0 - a) < 1e-6, "{a}");
    let err = s
        .call_tool("transform_items", &json!({ "id": id, "summary": "a", "op": "align", "items": [{ "kind": "window", "index": 0 }] }))
        .unwrap_err();
    assert!(err.contains("only chimneys"), "{err}");
}

#[test]
fn a_pitch_over_90_is_refused_as_in_the_wall_bar() {
    // UX-010: 95 typed for 45 used to make a plane leaning out.
    let (mut s, id) = setup();
    let before = s.store.load(&id).unwrap();
    for pitch in [95.0, 90.0, 178.0] {
        let err = s
            .call_tool(
                "update_edges",
                &json!({ "id": id, "summary": "p", "changes": [{ "index": 0, "pitch_deg": pitch }] }),
            )
            .unwrap_err();
        assert!(err.contains("below 90"), "{pitch}: {err}");
    }
    assert_eq!(s.store.load(&id).unwrap().parts, before.parts);
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "summary": "p", "changes": [{ "index": 0, "pitch_deg": 89.5 }] }),
    );
    assert_eq!(s.store.load(&id).unwrap().parts[0].edges[0].pitch_deg, 89.5);
}

#[test]
fn all_walls_to_eaves_take_the_given_pitch() {
    // ERR-020: the former gables kept a hard-coded 40°.
    let (mut s, id) = setup();
    assert!(
        s.store.load(&id).unwrap().parts[0]
            .edges
            .iter()
            .any(|e| e.is_gable())
    );
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "summary": "hip", "changes": [{ "all": true, "gable": false, "pitch_deg": 30 }] }),
    );
    let p = s.store.load(&id).unwrap();
    let pitches: Vec<f64> = p.parts[0].edges.iter().map(|e| e.pitch_deg).collect();
    assert!(pitches.iter().all(|&a| a == 30.0), "{pitches:?}");
    // A pitch alone for all walls still leaves gables alone.
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "summary": "g", "changes": [{ "index": 1, "gable": true }] }),
    );
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "summary": "p", "changes": [{ "all": true, "pitch_deg": 25 }] }),
    );
    assert!(s.store.load(&id).unwrap().parts[0].edges[1].is_gable());
}

#[test]
fn a_gable_can_be_clad() {
    let (mut s, id) = setup();
    let p = s.store.load(&id).unwrap();
    let g = p.parts[0]
        .edges
        .iter()
        .position(|e| e.is_gable())
        .expect("a gable");
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "summary": "c", "changes": [{ "index": g, "clad": true }] }),
    );
    assert!(s.store.load(&id).unwrap().parts[0].edges[g].clad);
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "summary": "c", "changes": [{ "index": g, "clad": false }] }),
    );
    assert!(!s.store.load(&id).unwrap().parts[0].edges[g].clad);
}

#[test]
fn update_opening_resizes_a_rotated_chimney_an_opening_and_a_window() {
    // A chimney placed along a 20° wall: its corners are rounded to mm,
    // which the old rectangle test refused, so it could not be resized.
    let (mut s, id) = setup();
    call(
        &mut s,
        "set_openings",
        json!({ "id": id, "summary": "c",
        "chimneys": [{ "x": 4, "y": 1, "width": 0.6, "depth": 0.6, "height": 6, "rotation_deg": 20 }],
        "roof_openings": [{ "corners": [[2, 1], [2, 2], [3, 2], [3, 1]] }],
        "windows": [{ "x": 6, "y": 1, "width": 0.78, "height": 1.18 }] }),
    );
    let r = call(
        &mut s,
        "update_opening",
        json!({ "id": id, "summary": "w", "kind": "chimney", "index": 0, "width": 1.2, "height": 7 }),
    );
    assert!(
        (r["box"]["width"].as_f64().unwrap() - 1.2).abs() < 2e-3,
        "{r}"
    );
    assert!(
        (r["box"]["depth"].as_f64().unwrap() - 0.6).abs() < 2e-3,
        "{r}"
    );
    assert!(
        (r["box"]["rotation_deg"].as_f64().unwrap() - 20.0).abs() < 0.1,
        "{r}"
    );
    let p = s.store.load(&id).unwrap();
    assert_eq!(p.chimneys[0].corners[0], Point2::new(4.0, 1.0));
    assert_eq!(p.chimneys[0].height, 7.0);
    // A clockwise opening keeps its corner order and grows across its
    // first side, away from the box corner (3, 1).
    call(
        &mut s,
        "update_opening",
        json!({ "id": id, "summary": "o", "kind": "roof_opening", "index": 0, "depth": 1.5 }),
    );
    let p = s.store.load(&id).unwrap();
    assert_eq!(
        p.roof_openings[0].corners,
        [(1.5, 1.0), (1.5, 2.0), (3.0, 2.0), (3.0, 1.0)].map(|(x, y)| Point2::new(x, y))
    );
    call(
        &mut s,
        "update_opening",
        json!({ "id": id, "summary": "f", "kind": "window", "index": 0, "width": 1.14 }),
    );
    assert_eq!(s.store.load(&id).unwrap().windows[0].width, 1.14);
    for (args, want) in [
        (
            json!({ "kind": "chimney", "index": 0, "width": 0 }),
            "at least 0.01",
        ),
        (
            json!({ "kind": "chimney", "index": 3, "width": 1 }),
            "does not exist",
        ),
        (
            json!({ "kind": "roof_opening", "index": 0, "height": 2 }),
            "no height",
        ),
        (
            json!({ "kind": "window", "index": 0, "depth": 2 }),
            "up the slope",
        ),
        (
            json!({ "kind": "window", "index": 0, "width": 40, "height": 20 }),
            "larger",
        ),
    ] {
        let mut a = args.clone();
        a["id"] = json!(id);
        a["summary"] = json!("x");
        let e = s.call_tool("update_opening", &a).unwrap_err();
        assert!(e.contains(want), "{args}: {e}");
    }
}

#[test]
fn transform_items_moves_copies_and_follows_the_roof() {
    let (mut s, id) = setup();
    call(
        &mut s,
        "set_openings",
        json!({ "id": id, "summary": "c",
        "chimneys": [{ "x": 4, "y": 1, "width": 0.6, "depth": 0.6, "height": 6 }] }),
    );
    // 40° roof rising towards y = 4: 1 m north lifts the top by tan 40°.
    let r = call(
        &mut s,
        "transform_items",
        json!({ "id": id, "summary": "m",
        "items": [{ "kind": "chimney", "index": 0 }], "op": "move", "dy": 1 }),
    );
    assert_eq!(r["items"], json!([{ "kind": "chimney", "index": 0 }]));
    let p = s.store.load(&id).unwrap();
    assert_eq!(p.chimneys[0].corners[0], Point2::new(4.0, 2.0));
    assert!((p.chimneys[0].height - (6.0 + 40f64.to_radians().tan())).abs() < 2e-3);
    let r = call(
        &mut s,
        "transform_items",
        json!({ "id": id, "summary": "c",
        "items": [{ "kind": "chimney", "index": 0 }], "op": "rotate", "deg": 90, "copies": 1 }),
    );
    assert_eq!(r["items"][0]["index"], 1);
    assert_eq!(s.store.load(&id).unwrap().chimneys.len(), 2);
    assert!(
        s.call_tool(
            "transform_items",
            &json!({ "id": id, "summary": "x",
        "items": [{ "kind": "dormer", "index": 3 }], "op": "move", "dx": 1 })
        )
        .is_err()
    );
}

#[test]
fn every_tool_has_a_schema_and_a_handler() {
    let (mut s, _) = setup();
    for t in tools().as_array().unwrap() {
        let name = t["name"].as_str().unwrap();
        assert!(t["inputSchema"]["type"] == "object", "{name}");
        // A call with no arguments is an error message or a result, never "unknown tool".
        if let Err(e) = s.call_tool(name, &json!({})) {
            assert!(!e.starts_with("unknown tool"), "{name}: {e}");
        }
    }
}

#[test]
fn walls_transform_and_shapes() {
    let (mut s, id) = setup();
    call(
        &mut s,
        "edit_walls",
        json!({ "id": id, "summary": "s", "operations": [
            { "op": "insert_point", "after": 0, "x": 5, "y": 0 },
            { "op": "move_point", "index": 1, "x": 5, "y": -1 },
            { "op": "delete_point", "index": 1 },
            { "op": "set_length", "index": 0, "length": 12 },
            { "op": "shift_wall", "index": 2, "distance": 1 },
            { "op": "rename", "name": "House" }
        ]}),
    );
    let p = s.store.load(&id).unwrap();
    assert_eq!(p.parts[0].name, "House");
    assert_eq!(p.parts[0].edges.len(), 4);
    assert_eq!(p.parts[0].edges[1].start, Point2::new(12.0, 0.0));
    call(
        &mut s,
        "transform_part",
        json!({ "id": id, "op": "mirror", "deg": 90, "centre": [-1, 0], "copies": 1, "summary": "s" }),
    );
    call(
        &mut s,
        "add_shape_part",
        json!({ "id": id, "shape": "regular_polygon", "sides": 6, "side": 3, "at": [0, 20], "summary": "s" }),
    );
    call(
        &mut s,
        "add_shape_part",
        json!({ "id": id, "shape": "hip", "length": 6, "width": 5, "summary": "s" }),
    );
    let p = s.store.load(&id).unwrap();
    assert_eq!(p.parts.len(), 4);
    assert!(p.parts[1].edges.iter().all(|e| e.start.x <= -2.0 + 1e-9));
    assert_eq!(p.parts[2].edges.len(), 6);
    call(
        &mut s,
        "delete_items",
        json!({ "id": id, "items": [{ "kind": "part", "index": 3 }, { "kind": "part", "index": 2 }], "summary": "s" }),
    );
    assert_eq!(s.store.load(&id).unwrap().parts.len(), 2);
    call(
        &mut s,
        "clear_roof",
        json!({ "id": id, "summary": "Start over" }),
    );
    let p = s.store.load(&id).unwrap();
    assert!(p.parts.is_empty() && p.dormers.is_empty());
    let r = s.call_tool("clear_roof", &json!({ "id": id, "summary": "again" }));
    assert!(r.is_err(), "nothing left to clear");
}

#[test]
fn delete_items_deletes_exactly_the_listed_items_in_any_order() {
    // ERR-001 / TEST-001: a repeated item between other kinds removed
    // the neighbouring building too.
    let (mut s, id) = setup();
    for (k, at) in [(1, 20), (2, 40), (3, 60)] {
        call(
            &mut s,
            "add_shape_part",
            json!({ "id": id, "shape": "hip", "length": 6, "width": 5, "at": [0, at], "summary": format!("part {k}") }),
        );
    }
    call(
        &mut s,
        "set_openings",
        json!({ "id": id, "summary": "windows",
            "windows": [
                { "x": 2, "y": 1, "width": 0.8, "height": 1.0 },
                { "x": 4, "y": 1, "width": 0.8, "height": 1.0 },
                { "x": 6, "y": 1, "width": 0.8, "height": 1.0 }] }),
    );
    let names = |p: &tectora_core::model::Project| -> Vec<String> {
        p.parts.iter().map(|x| x.name.clone()).collect()
    };
    let before = s.store.load(&id).unwrap();
    assert_eq!((before.parts.len(), before.windows.len()), (4, 3));
    let item = |k: &str, i: usize| json!({ "kind": k, "index": i });
    call(
        &mut s,
        "delete_items",
        json!({ "id": id, "items": [item("part", 1), item("window", 1), item("part", 1)], "summary": "s" }),
    );
    let p = s.store.load(&id).unwrap();
    let mut want = names(&before);
    want.remove(1);
    assert_eq!(names(&p), want);
    assert_eq!(p.windows.len(), 2);
    // Ascending order deletes the same two.
    call(
        &mut s,
        "delete_items",
        json!({ "id": id, "items": [item("part", 0), item("part", 2)], "summary": "s" }),
    );
    assert_eq!(s.store.load(&id).unwrap().parts.len(), 1);
    // An item that does not exist saves nothing.
    let log = s.store.activity(&id).len();
    assert!(
        s.call_tool(
            "delete_items",
            &json!({ "id": id, "items": [item("dormer", 5)], "summary": "s" })
        )
        .is_err()
    );
    assert_eq!(s.store.activity(&id).len(), log);
}

#[test]
fn moving_a_window_cannot_save_a_window_larger_than_its_face() {
    // HUNTC-003: -160 m2 roofs were saved by a move.
    let (mut s, id) = setup();
    // A window beside the roof (a job from before objects were kept on
    // the roof); it deducts nothing.
    save_windows(
        &mut s,
        &id,
        json!([{ "x": 40, "y": 40, "width": 1.45, "height": 60 }]),
    );
    let before = s.store.load(&id).unwrap();
    let err = s
        .call_tool(
            "transform_items",
            &json!({ "id": id, "op": "move", "dx": -38, "dy": -38, "summary": "move",
                "items": [{ "kind": "window", "index": 0 }] }),
        )
        .unwrap_err();
    assert!(err.contains("larger than"), "{err}");
    assert_eq!(s.store.load(&id).unwrap(), before, "nothing saved");
}

#[test]
fn no_tool_puts_a_window_chimney_or_opening_off_the_roof() {
    // Jakub 2026-11-28: objects must not go outside the roof. The 10 x 8 m
    // gable roof with its 0.5 m overhang runs from -0.5 to 10.5 in x.
    let (mut s, id) = setup();
    let e = s
        .call_tool(
            "set_openings",
            &json!({ "id": id, "summary": "c",
                "chimneys": [{ "x": 10.2, "y": 5, "width": 0.6, "depth": 0.6, "height": 9 }] }),
        )
        .unwrap_err();
    assert!(e.starts_with("object_off_roof: chimney 0"), "{e}");
    call(
        &mut s,
        "set_openings",
        json!({ "id": id, "summary": "c",
            "chimneys": [{ "x": 8, "y": 5, "width": 0.6, "depth": 0.6, "height": 9 }],
            "roof_openings": [{ "corners": [[2, 5], [3, 5], [3, 6], [2, 6]] }],
            "windows": [{ "x": 3, "y": 1, "width": 0.78, "height": 1.18 }] }),
    );
    let before = s.store.load(&id).unwrap();
    for (kind, dx) in [("chimney", 3.0), ("roof_opening", -3.0), ("window", 8.0)] {
        let e = s
            .call_tool(
                "transform_items",
                &json!({ "id": id, "op": "move", "dx": dx, "dy": 0, "summary": "move",
                    "items": [{ "kind": kind, "index": 0 }] }),
            )
            .unwrap_err();
        assert!(e.starts_with("object_off_roof"), "{kind}: {e}");
    }
    let e = s
        .call_tool(
            "place_item",
            &json!({ "id": id, "kind": "window", "index": 0, "from_eave": 6, "summary": "place" }),
        )
        .unwrap_err();
    // Past the ridge (the face is 5.2 m deep along the slope).
    assert!(!e.is_empty());
    assert_eq!(s.store.load(&id).unwrap(), before, "nothing saved");
    // Within the roof it moves.
    call(
        &mut s,
        "transform_items",
        json!({ "id": id, "op": "move", "dx": 1, "dy": 0, "summary": "move",
            "items": [{ "kind": "chimney", "index": 0 }] }),
    );
}

#[test]
fn a_window_a_job_already_has_off_the_roof_can_be_moved_onto_it() {
    let (mut s, id) = setup();
    save_windows(
        &mut s,
        &id,
        json!([{ "x": 30, "y": 30, "width": 0.78, "height": 1.18 }]),
    );
    // Other edits of the job go on around it.
    call(
        &mut s,
        "set_openings",
        json!({ "id": id, "summary": "c",
            "chimneys": [{ "x": 8, "y": 5, "width": 0.6, "depth": 0.6, "height": 9 }] }),
    );
    call(
        &mut s,
        "transform_items",
        json!({ "id": id, "op": "move", "dx": -27, "dy": -29, "summary": "back",
            "items": [{ "kind": "window", "index": 0 }] }),
    );
    assert_eq!(s.store.load(&id).unwrap().windows[0].x, 3.0);
}

#[test]
fn a_mirror_with_more_than_one_copy_is_refused() {
    // HUNTC-001: copies 2 saved the building twice on the same spot.
    let (mut s, id) = setup();
    let before = s.store.load(&id).unwrap();
    let err = s
        .call_tool(
            "transform_part",
            &json!({ "id": id, "op": "mirror", "deg": 90, "centre": [12, 4], "copies": 2, "summary": "x" }),
        )
        .unwrap_err();
    assert!(err.contains("mirror adds at most 1"), "{err}");
    assert_eq!(s.store.load(&id).unwrap(), before);
}

#[test]
fn a_bad_item_does_not_block_edits_of_other_items_and_messages_count_from_zero() {
    // HUNTC-005 / ERR-007.
    let (mut s, id) = setup();
    // A window of size 0 is refused where it is made, by its 0-based index.
    let err = s
        .call_tool(
            "set_openings",
            &json!({ "id": id, "summary": "w", "windows": [
                { "x": 2, "y": 1, "width": 0.8, "height": 1.2 },
                { "x": 3, "y": 1, "width": 0, "height": 1.2 }] }),
        )
        .unwrap_err();
    assert!(err.contains("window index 1"), "{err}");
    assert!(s.store.load(&id).unwrap().windows.is_empty());
    // A zero-length wall saves (only that building is left out) ...
    call(
        &mut s,
        "add_shape_part",
        json!({ "id": id, "shape": "hip", "length": 6, "width": 5, "at": [0, 20], "summary": "second" }),
    );
    // (written as an outline: edit_walls' move_point merges a corner
    // dropped onto its neighbour, as the plan does)
    call(
        &mut s,
        "set_outline",
        json!({ "id": id, "part": 0, "summary": "collapse a wall",
            "points": [[0, 0], [0, 0], [10, 8], [0, 8]] }),
    );
    // ... and does not block the height of the other building.
    call(
        &mut s,
        "set_part_height",
        json!({ "id": id, "part": 1, "height": 4.5, "summary": "second building" }),
    );
    // The offer refusal names the faulty building as get_project and calc do.
    let err = s
        .call_tool("store_result", &json!({ "id": id, "summary": "x" }))
        .unwrap_err();
    assert!(err.contains("Part index 0, edge index"), "{err}");
}

#[test]
fn export_plan_says_why_png_is_not_available() {
    // ARCH-009: the PNG is drawn by the app's web view only.
    let (mut s, id) = setup();
    let err = s
        .call_tool(
            "export_plan",
            &json!({ "id": id, "format": "png", "summary": "x" }),
        )
        .unwrap_err();
    assert!(err.contains("svg") && err.contains("app"), "{err}");
}

#[test]
fn set_manual_refuses_a_negative_length_and_a_near_vertical_face() {
    // MATH-005 / MATH-006.
    let (mut s, id) = setup();
    let before = s.store.load(&id).unwrap();
    let line =
        |l: f64| json!({ "lines": [{ "a": [0, 0, 0], "b": [1, 0, 0], "code": "T", "length": l }] });
    let face = |d: f64| json!({ "faces": [{ "points": [[20, 0], [24, 0], [24, 3], [20, 3]], "pitch_deg": d }] });
    for (extra, want) in [
        (line(-50.0), "length"),
        (face(89.9999), "pitch_deg"),
        (face(90.0), "pitch_deg"),
        (face(-1.0), "pitch_deg"),
    ] {
        let mut args = json!({ "id": id, "summary": "x" });
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let err = s.call_tool("set_manual", &args).unwrap_err();
        assert!(err.contains(want), "{err}");
    }
    assert_eq!(s.store.load(&id).unwrap(), before);
    call(
        &mut s,
        "set_manual",
        json!({ "id": id, "summary": "x", "lines": [{ "a": [0, 0, 0], "b": [1, 0, 0], "code": "T", "length": 0 }],
            "faces": [{ "points": [[20, 0], [24, 0], [24, 3], [20, 3]], "pitch_deg": 89.9 }] }),
    );
}

/// Audit 2026-11-24 HUNT-1801: a bow tie is refused, nothing is saved;
/// a stored one is warned about by `calc` with its face index.
#[test]
fn set_manual_refuses_a_face_whose_outline_crosses_itself_and_calc_warns_about_a_stored_one() {
    let (mut s, id) = setup();
    let before = s.store.load(&id).unwrap();
    let log = s.store.activity(&id).len();
    let err = s
        .call_tool(
            "set_manual",
            &json!({ "id": id, "summary": "x",
                "faces": [{ "points": [[20, 0], [30, 10], [30, 0], [20, 10]], "pitch_deg": 30 }] }),
        )
        .unwrap_err();
    assert!(
        err.contains("face 0") && err.contains("crosses itself"),
        "{err}"
    );
    assert_eq!(s.store.load(&id).unwrap(), before);
    assert_eq!(s.store.activity(&id).len(), log);
    // A file that already holds one (an older Tectora wrote it).
    let mut p = before.clone();
    p.manual_faces.push(tectora_core::model::ManualFace {
        points: [(20.0, 0.0), (30.0, 10.0), (30.0, 0.0), (20.0, 10.0)]
            .iter()
            .map(|&(x, y)| tectora_core::geom::Point2::new(x, y))
            .collect(),
        pitch_deg: 30.0,
        label: String::new(),
    });
    s.store.save(Some(id.clone()), &p).unwrap();
    let r = call(&mut s, "calc", json!({ "id": id }));
    let w: Vec<&Value> = r["parts"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|part| part["warnings"].as_array().into_iter().flatten())
        .filter(|w| w["kind"] == "manual_face_crosses")
        .collect();
    assert_eq!(w.len(), 1, "{r}");
    assert_eq!(w[0]["face"], 0);
    assert!(w[0]["message"].as_str().unwrap().contains("crosses itself"));
}

/// Audit 2026-11-24 ERR-1901: a stored bow tie in a job of hand-drawn
/// faces only is warned about by `calc` beside the parts.
#[test]
fn calc_warns_about_a_crossing_face_in_a_job_without_a_building() {
    let (mut s, id) = setup();
    let mut p = s.store.load(&id).unwrap();
    p.parts.clear();
    p.dormers.clear();
    p.windows.clear();
    p.chimneys.clear();
    p.roof_openings.clear();
    p.manual_faces = vec![tectora_core::model::ManualFace {
        points: [(0.0, 0.0), (10.0, 4.0), (10.0, 0.0), (0.0, 10.0)]
            .iter()
            .map(|&(x, y)| tectora_core::geom::Point2::new(x, y))
            .collect(),
        pitch_deg: 30.0,
        label: String::new(),
    }];
    s.store.save(Some(id.clone()), &p).unwrap();
    let r = call(&mut s, "calc", json!({ "id": id }));
    assert_eq!(r["parts"].as_array().unwrap().len(), 0, "{r}");
    let w = r["warnings"].as_array().expect("job-level warnings");
    assert_eq!(w.len(), 1, "{r}");
    assert_eq!(w[0]["kind"], "manual_face_crosses");
    assert_eq!(w[0]["face"], 0);
    assert!(w[0]["message"].as_str().unwrap().contains("crosses itself"));
}

/// Audit 2026-11-24 HUNT-1902: a face that touches itself at a corner,
/// nearly (0.5 mm), folds an edge back or lies on one line is refused
/// like a bow tie, nothing saved.
#[test]
fn set_manual_refuses_a_face_that_touches_or_folds_over_itself() {
    let (mut s, id) = setup();
    let before = s.store.load(&id).unwrap();
    let log = s.store.activity(&id).len();
    for pts in [
        json!([[20, 0], [22, 2], [24, 4], [24, 0], [22, 2], [20, 4]]),
        json!([[20, 0], [22, 2], [24, 4], [24, 0], [22.0005, 2], [20, 4]]),
        json!([
            [20, 0],
            [24, 0],
            [24, 3],
            [22, 3],
            [22, 0],
            [20, 0],
            [20, 3]
        ]),
        json!([[20, 0], [22, 0], [24, 0.0005]]),
        // A corner on the middle of another edge, and 0.5 mm off it
        // (TEST-2006).
        json!([[20, 0], [22, 1], [26, 3], [24, 0], [20, 2]]),
        json!([[20, 0], [22.0005, 1], [26, 3], [24, 0], [20, 2]]),
    ] {
        let err = s
            .call_tool(
                "set_manual",
                &json!({ "id": id, "summary": "x", "faces": [{ "points": pts, "pitch_deg": 30 }] }),
            )
            .unwrap_err();
        assert!(
            err.contains("face 0") && err.contains("crosses itself"),
            "{pts}: {err}"
        );
    }
    assert_eq!(s.store.load(&id).unwrap(), before);
    assert_eq!(s.store.activity(&id).len(), log);
}

#[test]
fn a_hand_drawn_face_becomes_a_building_in_one_save() {
    let (mut s, id) = setup();
    let mut p = s.store.load(&id).unwrap();
    let parts = p.parts.len();
    p.manual_faces.push(tectora_core::model::ManualFace {
        points: [(30.0, 0.0), (40.0, 0.0), (40.0, 6.0), (30.0, 6.0)]
            .iter()
            .map(|&(x, y)| tectora_core::geom::Point2::new(x, y))
            .collect(),
        pitch_deg: 30.0,
        label: String::new(),
    });
    s.store.save(Some(id.clone()), &p).unwrap();
    let log = s.store.activity(&id).len();
    call(
        &mut s,
        "face_to_part",
        json!({ "id": id, "index": 0, "pitch_deg": 35, "eave_height": 3, "overhang": 0.4, "summary": "Garage traced as a face" }),
    );
    let p = s.store.load(&id).unwrap();
    assert!(p.manual_faces.is_empty());
    assert_eq!(p.parts.len(), parts + 1);
    assert_eq!(p.parts[parts].name, format!("Part {}", parts + 1));
    assert_eq!(s.store.activity(&id).len(), log + 1, "one change");
    // Reverting it brings the face back and removes the part.
    s.call_tool(
        "revert_last_change",
        &json!({ "id": id, "summary": "The garage stays a face" }),
    )
    .unwrap();
    let p = s.store.load(&id).unwrap();
    assert_eq!((p.manual_faces.len(), p.parts.len()), (1, parts));
    assert!(
        s.call_tool(
            "face_to_part",
            &json!({ "id": id, "index": 5, "summary": "x" })
        )
        .is_err()
    );
}

#[test]
fn a_part_index_that_is_not_a_whole_number_is_refused_not_applied_to_part_0() {
    // ERR-007: `"part": "1"` edited the first building.
    let (mut s, id) = setup();
    let before = s.store.load(&id).unwrap();
    for bad in [json!("1"), json!(-1), json!(1.5)] {
        let err = s
            .call_tool(
                "update_edges",
                &json!({ "id": id, "part": bad, "changes": [{ "all": true, "pitch_deg": 25 }], "summary": "x" }),
            )
            .unwrap_err();
        assert!(err.contains("part"), "{err}");
    }
    assert_eq!(s.store.load(&id).unwrap(), before);
}

#[test]
fn a_roof_that_cannot_be_calculated_is_not_stored_as_an_offer() {
    // DR-001: update_job status=offer and store_result saved 0 m².
    let (mut s, id) = setup();
    call(
        &mut s,
        "set_openings",
        json!({ "id": id, "summary": "chimney",
            "chimneys": [{ "corners": [[3, 3], [4, 3], [3.5, 3.4], [4, 4], [3, 4]] }] }),
    );
    let before = s.store.load(&id).unwrap();
    for (tool, extra) in [
        ("update_job", json!({ "status": "offer" })),
        ("store_result", json!({})),
    ] {
        let mut args = json!({ "id": id, "summary": "x" });
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let err = s.call_tool(tool, &args).unwrap_err();
        assert!(err.contains("cannot be calculated"), "{tool}: {err}");
    }
    assert_eq!(s.store.load(&id).unwrap(), before);
}

#[test]
fn a_misspelled_argument_is_refused_instead_of_saving_nothing() {
    // ERR-008: `pitch` for `pitch_deg` answered "Saved" with no change.
    let (mut s, id) = setup();
    let log = s.store.activity(&id).len();
    let err = s
        .call_tool(
            "update_edges",
            &json!({ "id": id, "changes": [{ "all": true, "pitch": 25 }], "summary": "x" }),
        )
        .unwrap_err();
    assert!(err.contains("`changes[0].pitch`"), "{err}");
    let err = s
        .call_tool(
            "update_job",
            &json!({ "id": id, "state": "offer", "summary": "x" }),
        )
        .unwrap_err();
    assert!(err.contains("`state`"), "{err}");
    assert_eq!(s.store.activity(&id).len(), log, "nothing saved");
}

#[test]
fn a_window_is_placed_by_its_distances_from_the_eave_and_the_side() {
    let (mut s, id) = setup();
    call(
        &mut s,
        "set_openings",
        json!({ "id": id, "windows": [{ "x": 3, "y": 1, "width": 1.14, "height": 1.4 }], "summary": "Window" }),
    );
    let r = call(
        &mut s,
        "place_item",
        json!({ "id": id, "kind": "window", "index": 0, "from_eave": 1.5, "from_left": 2.0, "summary": "Window 1.5 m from the eave" }),
    );
    let pl = &r["placement"];
    assert!(
        (pl["from_eave"].as_f64().unwrap() - 1.5).abs() < 1e-5,
        "{r}"
    );
    assert!(
        (pl["from_left"].as_f64().unwrap() - 2.0).abs() < 1e-5,
        "{r}"
    );
    let listed = call(&mut s, "get_project", json!({ "id": id }));
    let w = &listed["placements"]["windows"][0];
    assert!(
        (w["from_eave"].as_f64().unwrap() - 1.5).abs() < 1e-5,
        "{listed}"
    );
    for bad in [
        json!({ "id": id, "kind": "window", "index": 0, "from_eave": 1.5, "from_left": 2.0, "summary": "same" }),
        json!({ "id": id, "kind": "window", "index": 3, "from_eave": 1.0, "summary": "none" }),
        json!({ "id": id, "kind": "manual_line", "index": 0, "from_eave": 1.0, "summary": "line" }),
        json!({ "id": id, "kind": "window", "index": 0, "from_left": 1.0, "from_right": 1.0, "summary": "both" }),
    ] {
        assert!(s.call_tool("place_item", &bad).is_err(), "{bad}");
    }
}

#[test]
fn a_building_height_carries_the_roof_and_keeps_a_lower_eave() {
    // Jakub (2026-11-14): the building height is not the eave height.
    let (mut s, id) = setup();
    let p0 = s.store.load(&id).unwrap();
    let eave = p0.parts[0].edges[0].eave_height;
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "part": 0, "changes": [{ "index": 0, "eave_height": eave - 0.5 }], "summary": "Lower eave" }),
    );
    call(
        &mut s,
        "set_part_height",
        json!({ "id": id, "part": 0, "height": eave + 1.0, "summary": "Higher building" }),
    );
    let p = s.store.load(&id).unwrap();
    assert_eq!(p.parts[0].height, Some(eave + 1.0));
    let e = &p.parts[0].edges;
    let lowest = e
        .iter()
        .map(|e| e.eave_height)
        .fold(f64::INFINITY, f64::min);
    assert!((lowest - (eave + 0.5)).abs() < 1e-9, "{lowest}");
    assert!(
        e[1..]
            .iter()
            .all(|w| (w.eave_height - (eave + 1.0)).abs() < 1e-9),
        "{e:?}"
    );
    for bad in [
        json!({ "id": id, "part": 0, "height": eave + 1.0, "summary": "same" }),
        json!({ "id": id, "part": 0, "height": 3, "eave_height": 3, "summary": "both" }),
        json!({ "id": id, "part": 0, "height": -2, "summary": "below ground" }),
    ] {
        assert!(s.call_tool("set_part_height", &bad).is_err(), "{bad}");
    }
}

#[test]
fn moves_new_outlines_and_helpers_keep_the_building_height() {
    // Review ARCH-001 / TEST-002: these dropped or changed the height
    // the user typed, so the next height entry moved every eave wrongly.
    let (mut s, id) = setup();
    let eave = s.store.load(&id).unwrap().parts[0].edges[0].eave_height;
    call(
        &mut s,
        "set_part_height",
        json!({ "id": id, "part": 0, "height": eave + 0.4, "summary": "Walls higher than the eave" }),
    );
    let h = Some(eave + 0.4);
    call(
        &mut s,
        "transform_part",
        json!({ "id": id, "part": 0, "op": "move", "dx": 1, "dy": 0, "copies": 1, "summary": "Move and copy" }),
    );
    let p = s.store.load(&id).unwrap();
    assert_eq!(p.parts[0].height, h);
    assert_eq!(p.parts[1].height, h, "the copy keeps it too");
    call(
        &mut s,
        "transform_part",
        json!({ "id": id, "part": 1, "op": "rotate", "deg": 90, "summary": "Turn" }),
    );
    assert_eq!(s.store.load(&id).unwrap().parts[1].height, h);
    call(
        &mut s,
        "set_outline",
        json!({ "id": id, "part": 0, "points": [[0, 0], [9, 0], [9, 7], [0, 7]], "summary": "New outline" }),
    );
    assert_eq!(s.store.load(&id).unwrap().parts[0].height, h);
    // A helper that sets eaves on a building without a stored height
    // stores the height it showed first.
    let mut p = s.store.load(&id).unwrap();
    p.parts[0].height = None;
    let shown = p.parts[0].building_height();
    s.store.save(Some(id.clone()), &p).unwrap();
    call(
        &mut s,
        "roof_helper",
        json!({ "id": id, "part": 0, "edge": 0, "tool": "build_up", "thickness": 0.2, "eave": "vertical", "apply": true, "summary": "Build-up" }),
    );
    let p = s.store.load(&id).unwrap();
    assert_eq!(p.parts[0].height, shown);
}

#[test]
fn one_tool_call_calculates_the_roof_once() {
    // Review ARCH-006: a write calculated it 6 times, get_project up to 9.
    let (mut s, id) = setup();
    let runs = |s: &mut Server, name: &str, args: Value| {
        let before = tectora_core::openings::core_runs();
        call(s, name, args);
        tectora_core::openings::core_runs() - before
    };
    assert_eq!(runs(&mut s, "get_project", json!({ "id": id })), 1);
    assert_eq!(runs(&mut s, "calc", json!({ "id": id })), 1);
    // The write needs one run for the design, which `commit` reuses for
    // the quantities and the roof trouble.
    let n = runs(
        &mut s,
        "add_part",
        json!({ "id": id, "summary": "Wing",
            "part": { "name": "Wing", "points": [[12, 0], [18, 0], [18, 5], [12, 5]], "defaults": { "pitch_deg": 35 } } }),
    );
    assert_eq!(n, 1, "a write");
}

#[test]
fn a_write_that_leaves_a_building_without_roof_says_so_and_calc_names_it() {
    // Review ERR-003 / ARCH-002.
    let (mut s, id) = setup();
    let r = call(
        &mut s,
        "add_part",
        json!({ "id": id, "summary": "Wing with a 4 mm jog",
            "part": { "name": "Wing", "points": [[6, 4], [14, 4], [14, 4.004], [14, 10], [6, 10]], "defaults": { "pitch_deg": 35 } } }),
    );
    let t = &r["roof_trouble"];
    assert_eq!(t["problems"][0]["code"], "zero_length_wall", "{r}");
    let ok = call(&mut s, "calc", json!({ "id": id }));
    assert!(
        ok["parts"][0]["error"].is_null(),
        "the first building keeps its roof: {ok}"
    );
    // calc says the wing was left out, it is not just 0 m².
    assert_eq!(ok["problems"][0]["code"], "zero_length_wall", "{ok}");
    // Exports wait, as the editor's Export does (review: MCP parity).
    for (tool, args) in [
        ("export_list", json!({ "id": id })),
        ("export_plan", json!({ "id": id, "summary": "Export" })),
    ] {
        let err = s.call_tool(tool, &args).expect_err(tool);
        assert!(err.contains("not exported"), "{tool}: {err}");
    }
}

#[test]
fn a_building_height_sets_every_wall_in_one_save_and_changes_the_join() {
    let (mut s, id) = setup();
    call(
        &mut s,
        "add_part",
        json!({ "id": id, "summary": "Wing",
            "part": { "name": "Wing", "points": [[6, 4], [14, 4], [14, 10], [6, 10]], "defaults": { "pitch_deg": 35 } } }),
    );
    let before = s.store.load(&id).unwrap();
    let roofs = tectora_core::engine::generate(&before).unwrap();
    let log = s.store.activity(&id).len();
    call(
        &mut s,
        "set_part_height",
        json!({ "id": id, "part": 1, "eave_height": 1.8, "summary": "The wing is lower" }),
    );
    let p = s.store.load(&id).unwrap();
    assert!(p.parts[1].edges.iter().all(|e| e.eave_height == 1.8));
    assert_eq!(p.parts[0], before.parts[0]);
    assert_eq!(s.store.activity(&id).len(), log + 1, "one change");
    let after = tectora_core::engine::generate(&p).unwrap();
    let area = |g: &tectora_core::roof::RoofGeometry| g.faces.iter().map(|f| f.area).sum::<f64>();
    assert!(
        (area(&roofs[0]) - area(&after[0])).abs() > 0.01,
        "the main roof is joined anew"
    );
    for bad in [
        json!({ "id": id, "part": 1, "eave_height": 1.8, "summary": "same" }),
        json!({ "id": id, "part": 9, "eave_height": 3, "summary": "no part" }),
        json!({ "id": id, "part": 1, "eave_height": -1, "summary": "below ground" }),
        json!({ "id": id, "part": 1, "eave_height": 5000, "summary": "cm for m" }),
        json!({ "id": id, "part": 1, "summary": "no height" }),
    ] {
        assert!(s.call_tool("set_part_height", &bad).is_err(), "{bad}");
    }
    assert_eq!(
        s.store.activity(&id).len(),
        log + 1,
        "refused calls save nothing"
    );
}

#[test]
fn a_dormer_is_placed_by_its_wall_height_or_depth_as_in_the_dialog() {
    let (mut s, id) = setup();
    let r = call(
        &mut s,
        "add_dormer",
        json!({ "id": id, "kind": "shed", "start": [4, 1], "front_pitch_deg": 10, "wall_height": 1.2, "summary": "s" }),
    );
    let sec = &r["dormer"]["section"];
    assert_eq!(sec["wall_height"], 1.2, "{sec}");
    let depth = sec["depth"].as_f64().unwrap();
    assert!(depth > 0.0, "{sec}");
    let r = call(
        &mut s,
        "update_dormer",
        json!({ "id": id, "index": 0, "depth": depth * 2.0, "summary": "s" }),
    );
    let got = r["dormer"]["section"]["depth"].as_f64().unwrap();
    assert!((got - depth * 2.0).abs() < 2e-3, "{got} vs {}", depth * 2.0);
    let p = call(&mut s, "get_project", json!({ "id": id }));
    assert_eq!(
        p["dormers"][0]["section"]["depth"],
        r["dormer"]["section"]["depth"]
    );
    for bad in [
        json!({ "id": id, "index": 0, "depth": 2, "wall_height": 1, "summary": "s" }),
        json!({ "id": id, "index": 0, "eave_height": 5, "wall_height": 1, "summary": "s" }),
        json!({ "id": id, "index": 0, "ridge_length": 2, "summary": "s" }),
        json!({ "id": id, "index": 0, "wall_height": -1, "summary": "s" }),
        // MATH-001: an infinite eave was saved as null and broke the job.
        json!({ "id": id, "index": 0, "kind": "half_hip", "half_hip_pitch_deg": 0, "ridge_length": 1, "summary": "s" }),
    ] {
        assert!(s.call_tool("update_dormer", &bad).is_err(), "{bad}");
    }
    call(&mut s, "get_project", json!({ "id": id }));
}

#[test]
fn a_dormer_takes_front_and_side_overhangs_and_a_back_width() {
    let (mut s, id) = setup();
    let r = call(
        &mut s,
        "add_dormer",
        json!({ "id": id, "kind": "trapezoid", "start": [4, 1], "overhang": 0.3, "summary": "s" }),
    );
    assert_eq!(r["dormer"]["overhang"], 0.3);
    assert_eq!(r["dormer"]["side_overhang"], 0.3);
    let r = call(
        &mut s,
        "update_dormer",
        json!({ "id": id, "index": 0, "front_overhang": 0.5, "side_overhang": 0.15, "wall_height": 1.2, "back_width": 1.0, "summary": "s" }),
    );
    let d = &r["dormer"];
    assert_eq!(d["overhang"], 0.5, "{d}");
    assert_eq!(d["side_overhang"], 0.15, "{d}");
    let sec = &d["section"];
    assert!(
        (sec["back_width"].as_f64().unwrap() - 1.0).abs() < 2e-3,
        "{sec}"
    );
    assert!(
        (sec["wall_height"].as_f64().unwrap() - 1.2).abs() < 2e-3,
        "{sec}"
    );
    let p = call(&mut s, "get_project", json!({ "id": id }));
    assert_eq!(p["dormers"][0]["side_overhang"], 0.15);
    for bad in [
        json!({ "id": id, "index": 0, "side_overhang": -0.1, "summary": "s" }),
        json!({ "id": id, "index": 0, "back_width": 1.0, "pitch_deg": 40, "summary": "s" }),
        json!({ "id": id, "index": 0, "back_width": 9.0, "summary": "s" }),
        json!({ "id": id, "index": 0, "kind": "gable", "back_width": 1.0, "summary": "s" }),
    ] {
        assert!(s.call_tool("update_dormer", &bad).is_err(), "{bad}");
    }
}

#[test]
fn dormers_manual_lines_and_options() {
    let (mut s, id) = setup();
    let r = call(
        &mut s,
        "add_dormer",
        json!({ "id": id, "kind": "hip", "start": [4, 1], "summary": "s" }),
    );
    assert_eq!(r["dormer"]["kind"], "hip");
    assert!(r["dormer"]["eave_height"].as_f64().unwrap() > 3.0);
    let r = call(
        &mut s,
        "update_dormer",
        json!({ "id": id, "index": 0, "kind": "shed", "width": 3, "summary": "s" }),
    );
    assert_eq!(r["dormer"]["kind"], "shed");
    assert_eq!(r["dormer"]["width"], 3.0);
    call(
        &mut s,
        "set_manual",
        json!({ "id": id, "summary": "s",
        "lines": [{ "a": [0, 0], "b": [10, 0, 3], "code": "T" }],
        "faces": [{ "points": [[0, 0], [1, 0], [1, 1]] }] }),
    );
    let p = s.store.load(&id).unwrap();
    assert_eq!(p.manual_faces[0].pitch_deg, 30.0);
    call(
        &mut s,
        "set_roof_options",
        json!({ "id": id, "flat_roof": true, "material_names": ["Bramac", ""], "summary": "s" }),
    );
    let p = s.store.load(&id).unwrap();
    assert!(p.flat_roof);
    assert_eq!(p.material_names, vec!["Bramac"]);
}

#[test]
fn helpers_preview_and_apply() {
    let (mut s, id) = setup();
    // Edge 0 is the south eave of the 10 x 8 gable roof.
    let r = call(
        &mut s,
        "roof_helper",
        json!({ "id": id, "edge": 0, "tool": "triangle", "width": 4, "ridge": 6 }),
    );
    assert_eq!(r["saved"], false);
    assert_eq!(s.store.load(&id).unwrap().parts[0].edges[0].pitch_deg, 40.0);
    let r = call(
        &mut s,
        "roof_helper",
        json!({ "id": id, "edge": 0, "tool": "parallel", "target": "pitch",
        "steps": [{ "field": "ridge", "value": 7.5 }], "apply": true, "summary": "Ridge 7.5 m" }),
    );
    assert_eq!(r["saved"], true);
    assert_eq!(r["patches"].as_array().unwrap().len(), 2);
    let r = call(
        &mut s,
        "roof_helper",
        json!({ "id": id, "edge": 0, "tool": "point", "target": "pitch" }),
    );
    assert!(!r["roof_points"].as_array().unwrap().is_empty());
    let r = call(
        &mut s,
        "roof_helper",
        json!({ "id": id, "edge": 0, "tool": "round_roof", "apply": true, "summary": "Round roof" }),
    );
    assert!(r["arc"]["segments"].as_u64().unwrap() >= 1);
    let p = s.store.load(&id).unwrap();
    assert!(!p.parts[0].edges[0].breaks.is_empty());
    call(
        &mut s,
        "roof_helper",
        json!({ "id": id, "edge": 0, "tool": "build_up", "thickness": 0.2 }),
    );
}

#[test]
fn library_files_bundle_and_stored_result() {
    let (mut s, id) = setup();
    let dir = s.store.dir.clone();
    let drawing = dir.join("plan.pdf");
    std::fs::write(&drawing, b"%PDF").unwrap();
    call(
        &mut s,
        "attach_file",
        json!({ "id": id, "path": drawing, "summary": "Drawing" }),
    );
    assert_eq!(
        call(&mut s, "list_files", json!({ "id": id }))[0]["name"],
        "plan.pdf"
    );
    call(
        &mut s,
        "update_job",
        json!({ "id": id, "status": "offer", "summary": "Offer sent" }),
    );
    let r = call(&mut s, "calc", json!({ "id": id }));
    assert_eq!(
        r["stored_result"]["differences"].as_array().unwrap().len(),
        0
    );
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "changes": [{ "index": 0, "pitch_deg": 45 }], "summary": "s" }),
    );
    let r = call(&mut s, "calc", json!({ "id": id }));
    assert!(
        !r["stored_result"]["differences"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        s.call_tool(
            "export_job",
            &json!({ "id": id, "path": dir.join("x.txt"), "summary": "s" })
        )
        .is_err()
    );
    let out = call(&mut s, "export_job", json!({ "id": id, "summary": "s" }))["path"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(out.ends_with(".tectorajob"));
    let again = call(&mut s, "export_job", json!({ "id": id, "summary": "s" }))["path"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(out, again, "an existing export is never replaced");
    let list = call(
        &mut s,
        "export_list",
        json!({ "id": id, "stamp": "08.11.2026 12:00" }),
    )["list"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        list.contains("STREŠNÉ PLOCHY")
            && list.contains("LÍNIE")
            && list.contains("08.11.2026 12:00"),
        "{list}"
    );
    let sheet = call(&mut s, "export_plan", json!({ "id": id, "summary": "s" }))["path"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(sheet.ends_with(".pdf"));
    assert!(std::fs::read(&sheet).unwrap().starts_with(b"%PDF-"));
    let svg = call(
        &mut s,
        "export_plan",
        json!({ "id": id, "format": "svg", "name": "plan", "summary": "s" }),
    )["path"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(svg.ends_with("plan.svg"));
    // The legend of line names, as the app's Export dialog gives it (UX-013).
    let named = call(
        &mut s,
        "export_plan",
        json!({ "id": id, "format": "svg", "name": "named", "summary": "s",
                "line_names": { "T": "Okapy", "F": "Hřebeny" } }),
    )["path"]
        .as_str()
        .unwrap()
        .to_string();
    let text = std::fs::read_to_string(&named).unwrap();
    assert!(text.contains("T Okapy"), "{text}");
    for bad in [
        json!({ "id": id, "format": "exe", "summary": "s" }),
        json!({ "id": id, "name": "../x", "summary": "s" }),
        json!({ "id": id, "summary": "s", "line_names": { "T": "x".repeat(61) } }),
        json!({ "id": id, "summary": "s", "line_names": ["T"] }),
    ] {
        assert!(s.call_tool("export_plan", &bad).is_err());
    }
    let new_id = call(
        &mut s,
        "import_job",
        json!({ "path": out, "summary": "Received job" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        call(&mut s, "list_files", json!({ "id": new_id }))
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let copy = call(
        &mut s,
        "duplicate_project",
        json!({ "id": id, "name": "Copy", "summary": "A variant" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(s.store.load(&copy).unwrap().result_snapshot.is_none());
    let fresh = call(
        &mut s,
        "duplicate_project",
        json!({ "id": id, "name": "New job", "job": { "customer": "Dvořák" }, "with_files": false, "summary": "Start from a past roof" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    let p = s.store.load(&fresh).unwrap();
    assert_eq!(
        (p.name.as_str(), p.job.customer.as_str()),
        ("New job", "Dvořák")
    );
    assert!(
        call(&mut s, "list_files", json!({ "id": fresh }))
            .as_array()
            .unwrap()
            .is_empty()
    );
    let found = call(
        &mut s,
        "list_projects",
        json!({ "query": "DVORAK", "sort": "name" }),
    );
    let found = &found["projects"];
    assert_eq!(found.as_array().unwrap().len(), 1);
    assert_eq!(found[0]["id"], fresh.as_str());
    assert!(found[0]["pitch_range_deg"].is_array());
    call(
        &mut s,
        "delete_project",
        json!({ "id": fresh, "summary": "s" }),
    );
    assert!(
        call(&mut s, "get_history", json!({ "id": id }))
            .as_array()
            .unwrap()
            .len()
            >= 2
    );
    // Nothing accepted in the app yet: the agent's changes wait for review.
    let history = call(&mut s, "get_history", json!({ "id": id }));
    assert_eq!(history[0]["pending_review"], true);
    let review = call(&mut s, "get_review", json!({ "id": id }));
    assert!(review["pending"]["count"].as_u64().unwrap() >= 2);
    let last = s.store.activity(&id).last().unwrap().ts_ms;
    s.store.mark_reviewed(&id, last).unwrap();
    let review = call(&mut s, "get_review", json!({ "id": id }));
    assert!(review["pending"].is_null());
    assert_eq!(review["accepted_ms"], last);
    call(
        &mut s,
        "delete_project",
        json!({ "id": copy, "summary": "s" }),
    );
    assert!(!s.store.exists(&copy));
    assert!(
        call(&mut s, "get_schema", json!({}))["$defs"]
            .get("EdgeDef")
            .is_some()
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn attach_file_takes_only_regular_documents_and_images() {
    // ARCH-001: devices, folders and private files without a document
    // extension (`~/.ssh/id_rsa`) were copied into the job.
    let (mut s, id) = setup();
    let dir = s.store.dir.join("outside");
    std::fs::create_dir_all(&dir).unwrap();
    let key = dir.join("id_rsa");
    std::fs::write(&key, b"PRIVATE").unwrap();
    let script = dir.join("plan.pdf.command");
    std::fs::write(&script, b"#!/bin/sh").unwrap();
    let mut bad = vec![dir.clone(), key, script];
    if cfg!(unix) {
        bad.push(PathBuf::from("/dev/null"));
    }
    for path in bad {
        let r = s.call_tool(
            "attach_file",
            &json!({ "id": id, "path": path, "summary": "Drawing" }),
        );
        assert!(r.is_err(), "{}: {r:?}", path.display());
    }
    let plan = dir.join("plan.pdf");
    std::fs::write(&plan, b"%PDF").unwrap();
    // A write without a summary is refused (ARCH-005).
    assert!(
        s.call_tool("attach_file", &json!({ "id": id, "path": plan }))
            .is_err()
    );
    let r = call(
        &mut s,
        "attach_file",
        json!({ "id": id, "path": plan, "summary": "The drawing the roof was made from" }),
    );
    assert_eq!(r["name"], "plan.pdf");
    assert_eq!(r["from"], dir.display().to_string());
    assert_eq!(s.store.attachments(&id).len(), 1);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn every_write_tool_requires_a_summary() {
    // ARCH-005: AGENTS.md, every MCP write carries a one-sentence summary.
    const READ_ONLY: &[&str] = &[
        "tectora_guide",
        "get_settings",
        "list_projects",
        "get_project",
        "calc",
        "calc_breakdown",
        "line_details",
        "show_project",
        "get_history",
        "get_review",
        "list_examples",
        "list_files",
        "export_list",
        "list_bug_reports",
        "read_bug_report",
        "get_schema",
        "list_deleted",
        "roof_helper",
        "roof_at",
        "list_drawings",
        "drawing_info",
        "view_drawing",
        "drawing_lines",
        "measure_drawing",
        "drawing_dimensions",
        "trace_outline",
        "check_roof",
        // The check session's status (plan `check-session`): a read.
        "get_check",
    ];
    let tools = crate::tools::tools();
    let mut missing = Vec::new();
    for t in tools.as_array().unwrap() {
        let name = t["name"].as_str().unwrap();
        if READ_ONLY.contains(&name) {
            continue;
        }
        let required = t["inputSchema"]["required"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if !required.iter().any(|r| r == "summary") {
            missing.push(name.to_string());
        }
    }
    assert!(
        missing.is_empty(),
        "writes without a required summary: {missing:?}"
    );
}

#[test]
fn an_empty_or_blank_summary_is_refused_by_every_write_tool() {
    // Re-check of ARCH-005: `"summary": ""` and `"  "` were accepted.
    let (mut s, id) = setup();
    let before = s.store.load(&id).unwrap();
    let log = s.store.activity(&id).len();
    let tools = crate::tools::tools();
    let writes: Vec<&str> = tools
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| {
            t["inputSchema"]["required"]
                .as_array()
                .is_some_and(|r| r.iter().any(|r| r == "summary"))
        })
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(writes.len() > 20, "{writes:?}");
    for name in writes {
        for blank in ["", "   ", "\n\t "] {
            let e = s
                .call_tool(name, &json!({ "id": id, "summary": blank }))
                .expect_err(name);
            assert!(
                e.contains("`summary`") && e.contains("empty"),
                "{name}: {e}"
            );
        }
    }
    let e = s
        .call_tool(
            "update_edges",
            &json!({ "id": id, "summary": " ", "changes": [{ "index": 0, "pitch_deg": 30 }] }),
        )
        .unwrap_err();
    assert!(e.contains("summary"), "{e}");
    assert_eq!(s.store.load(&id).unwrap(), before, "nothing written");
    assert_eq!(s.store.activity(&id).len(), log, "nothing logged");
    // A real sentence still works.
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "summary": "Flatter wall 1", "changes": [{ "index": 0, "pitch_deg": 30 }] }),
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn deleted_jobs_and_files_go_to_the_trash_and_come_back() {
    // ARCH-004: delete_project and remove_file deleted for good.
    let (mut s, id) = setup();
    let plan = s.store.dir.join("plan.pdf");
    std::fs::write(&plan, b"%PDF").unwrap();
    call(
        &mut s,
        "attach_file",
        json!({ "id": id, "path": plan, "summary": "Drawing" }),
    );
    assert!(
        s.call_tool("delete_project", &json!({ "id": id })).is_err(),
        "no summary"
    );
    assert!(s.store.exists(&id));
    let r = call(
        &mut s,
        "remove_file",
        json!({ "id": id, "name": "plan.pdf", "summary": "Wrong drawing" }),
    );
    let file_entry = r["trash"]["entry"].as_str().unwrap().to_string();
    assert!(s.store.attachments(&id).is_empty());
    let r = call(
        &mut s,
        "delete_project",
        json!({ "id": id, "summary": "The user asked to remove the old draft" }),
    );
    let job_entry = r["trash"]["entry"].as_str().unwrap().to_string();
    assert!(!s.store.exists(&id));
    let deleted = call(&mut s, "list_deleted", json!({}));
    let entries: Vec<&str> = deleted
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["entry"].as_str().unwrap())
        .collect();
    assert!(entries.contains(&job_entry.as_str()) && entries.contains(&file_entry.as_str()));
    assert_eq!(
        deleted[0]["summary"],
        "The user asked to remove the old draft"
    );
    let r = call(
        &mut s,
        "restore_project",
        json!({ "entry": job_entry, "summary": "Deleted by mistake" }),
    );
    assert_eq!(r["id"], id.as_str());
    assert!(s.store.exists(&id));
    assert!(!s.store.activity(&id).is_empty(), "history comes back too");
    call(
        &mut s,
        "restore_project",
        json!({ "entry": file_entry, "summary": "Needed after all" }),
    );
    assert_eq!(s.store.attachments(&id).len(), 1);
    assert!(
        call(&mut s, "list_deleted", json!({}))
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        s.call_tool(
            "restore_project",
            &json!({ "entry": "../x", "summary": "s" })
        )
        .is_err()
    );
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn a_damaged_or_newer_job_is_named_as_such_not_missing() {
    // ERR-008: the store's reason was replaced by "no design with id".
    let (mut s, _) = setup();
    std::fs::write(s.store.dir.join("damaged.tectora"), "{ \"name\": ").unwrap();
    std::fs::write(
        s.store.dir.join("newer.tectora"),
        r#"{"schema_version": 999, "name": "x", "parts": []}"#,
    )
    .unwrap();
    let e = s
        .call_tool("get_project", &json!({ "id": "damaged" }))
        .unwrap_err();
    assert!(e.contains("damaged") && e.contains("unreadable"), "{e}");
    let e = s
        .call_tool(
            "update_edges",
            &json!({ "id": "newer", "changes": [], "summary": "s" }),
        )
        .unwrap_err();
    assert!(
        e.contains("newer Tectora") && e.contains("newer_format"),
        "{e}"
    );
    let e = s
        .call_tool("get_project", &json!({ "id": "nope" }))
        .unwrap_err();
    assert!(e.contains("list_projects"), "{e}");
    let list = call(&mut s, "list_projects", json!({}));
    let broken = list["broken"].as_array().unwrap();
    let ids: Vec<&str> = broken.iter().map(|b| b["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["damaged", "newer"]);
    assert_eq!(list["projects"].as_array().unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&s.store.dir);
}

#[test]
fn set_tower_adds_a_turret_from_a_preset_and_calc_counts_it() {
    let (mut s, id) = setup();
    let before = call(&mut s, "calc", json!({ "id": id }));
    let r = call(
        &mut s,
        "set_tower",
        json!({ "id": id, "summary": "věž", "preset": "onion", "center": [5, 4],
                "width": 2, "base_height": 15 }),
    );
    assert_eq!(r["index"], 0);
    let area = r["roof_area_m2"].as_f64().unwrap();
    assert!(area > 1.0, "{r}");
    let t = &s.store.load(&id).unwrap().towers[0];
    assert_eq!(t.tiers.len(), 4);
    let g = call(&mut s, "get_project", json!({ "id": id }));
    assert_eq!(
        g["towers"][0]["tiers"].as_array().unwrap().len(),
        4,
        "{}",
        g["towers"]
    );
    // Change one in place: a cone instead, the rest kept.
    let r = call(
        &mut s,
        "set_tower",
        json!({ "id": id, "summary": "kužel", "index": 0, "preset": "cone" }),
    );
    assert_eq!(r["index"], 0);
    let p = s.store.load(&id).unwrap();
    assert_eq!(p.towers.len(), 1);
    assert_eq!(p.towers[0].base_height, 15.0);
    let after = call(&mut s, "calc", json!({ "id": id }));
    let roof = |v: &Value| v["total"]["roof_area_m2"].as_f64().unwrap();
    let cone = r["roof_area_m2"].as_f64().unwrap();
    // The roof gained the cone and lost the shaft's hole (< 2 × 2 m / cos 40°).
    let gained = roof(&after) - roof(&before);
    let t = &after["towers"][0];
    assert_eq!(t["tiers"].as_array().unwrap().len(), 1);
    assert!(
        (t["roof_area_m2"].as_f64().unwrap() - cone).abs() < 0.01,
        "{t}"
    );
    assert_eq!(t["shaft"]["base_below_roof"], false);
    assert!(
        gained < cone && gained > cone - 4.0 / 40f64.to_radians().cos() - 0.01,
        "{gained} {cone}"
    );
}

#[test]
fn set_tower_sizes_a_preset_to_the_width_given_with_it() {
    // Audit ARCH-003: the cone was sized to the old width.
    let (mut s, id) = setup();
    call(
        &mut s,
        "set_tower",
        json!({ "id": id, "summary": "a", "center": [5, 4], "width": 1, "base_height": 15 }),
    );
    call(
        &mut s,
        "set_tower",
        json!({ "id": id, "summary": "b", "index": 0, "preset": "cone", "width": 4 }),
    );
    let t = &s.store.load(&id).unwrap().towers[0];
    assert_eq!(t.width, 4.0);
    assert!((t.tiers[0].rise - 5.0).abs() < 1e-9, "{:?}", t.tiers);
}

#[test]
fn set_tower_refuses_a_bad_tower_and_saves_nothing() {
    let (mut s, id) = setup();
    let e = s
        .call_tool(
            "set_tower",
            &json!({ "id": id, "summary": "x", "center": [5, 4], "width": 2, "base_height": 15,
                     "tiers": [{ "rise": 1, "top_width": 1, "bulge": 5 }] }),
        )
        .unwrap_err();
    assert!(e.contains("tower_"), "{e}");
    assert!(s.store.load(&id).unwrap().towers.is_empty());
    let e = s
        .call_tool(
            "set_tower",
            &json!({ "id": id, "summary": "x", "index": 2, "width": 3 }),
        )
        .unwrap_err();
    assert!(e.contains("does not exist"), "{e}");
}

/// Audit (towers) "to check": a tier's material is taken as a wall's
/// is: a material number from 1; 0 (counted as tiles before) and what
/// is no material number are refused and nothing is saved.
#[test]
fn set_tower_takes_a_tier_material_as_walls_do() {
    let (mut s, id) = setup();
    for bad in [json!(0), json!(-1), json!(256), json!(2.5), json!("2")] {
        let e = s
            .call_tool(
                "set_tower",
                &json!({ "id": id, "summary": "x", "center": [5, 4], "width": 2, "base_height": 15,
                         "tiers": [{ "rise": 1, "top_width": 0, "material": bad }] }),
            )
            .unwrap_err();
        assert!(e.contains("material"), "{bad}: {e}");
        assert!(s.store.load(&id).unwrap().towers.is_empty(), "{bad}");
    }
    call(
        &mut s,
        "set_tower",
        json!({ "id": id, "summary": "x", "center": [5, 4], "width": 2, "base_height": 15,
                "tiers": [{ "rise": 1, "top_width": 0, "material": 4 }] }),
    );
    assert_eq!(s.store.load(&id).unwrap().towers[0].tiers[0].material, 4);
}

/// Audit r2 MATH-006: `calc` lists a rectangular tower's tier with the
/// pitch and area of both pairs of sides, as `calc_breakdown` does.
#[test]
fn calc_lists_both_pitches_of_a_rectangular_towers_tier() {
    let (mut s, id) = setup();
    call(
        &mut s,
        "set_tower",
        json!({ "id": id, "summary": "t", "center": [5, 4], "width": 3, "depth": 2, "base_height": 15,
                "tiers": [{ "rise": 3, "top_width": 0 }] }),
    );
    let c = call(&mut s, "calc", json!({ "id": id }));
    let tier = &c["towers"][0]["tiers"][0];
    assert_eq!(tier["pitch_deg"], json!(63.43), "{tier}");
    assert_eq!(tier["depth_sides"]["pitch_deg"], json!(71.57), "{tier}");
    assert_eq!(tier["depth_sides"]["area_m2"], json!(9.49), "{tier}");
}

/// Audit r2 UX-001: `set_tower` takes the eave `overhang`, and the
/// eave and area grow with it.
#[test]
fn set_tower_takes_an_overhang() {
    let (mut s, id) = setup();
    let flush = call(
        &mut s,
        "set_tower",
        json!({ "id": id, "summary": "t", "preset": "cone", "center": [5, 4], "width": 4, "base_height": 15 }),
    );
    let wide = call(
        &mut s,
        "set_tower",
        json!({ "id": id, "summary": "t", "index": 0, "overhang": 0.5 }),
    );
    assert_eq!(s.store.load(&id).unwrap().towers[0].overhang, 0.5);
    let a = |v: &Value| v["roof_area_m2"].as_f64().unwrap();
    assert!(a(&wide) > a(&flush) + 5.0, "{wide} vs {flush}");
    let e = s
        .call_tool(
            "set_tower",
            &json!({ "id": id, "summary": "t", "index": 0, "overhang": -1 }),
        )
        .unwrap_err();
    assert!(e.contains("(tower_overhang)"), "{e}");
}

/// Audit r2 UX-003: `delete_items` of a part deletes the towers on it,
/// and a standard roof replacing the part keeps only those that still
/// stand on a building.
#[test]
fn deleting_or_replacing_a_part_takes_its_towers_along() {
    let (mut s, id) = setup();
    for c in [[5, 4], [9, 7]] {
        call(
            &mut s,
            "set_tower",
            json!({ "id": id, "summary": "t", "center": c, "width": 1, "base_height": 15 }),
        );
    }
    call(
        &mut s,
        "add_shape_part",
        json!({ "id": id, "shape": "gable", "length": 6, "width": 6, "pitch_deg": 40,
                "replace_part": 0, "at": [0, 0], "summary": "smaller" }),
    );
    let p = s.store.load(&id).unwrap();
    assert_eq!(p.towers.len(), 1, "{:?}", p.towers);
    assert_eq!(p.towers[0].center.x, 5.0);
    call(
        &mut s,
        "delete_items",
        json!({ "id": id, "items": [{ "kind": "part", "index": 0 }], "summary": "gone" }),
    );
    let p = s.store.load(&id).unwrap();
    assert!(p.parts.is_empty() && p.towers.is_empty(), "{:?}", p.towers);
}

/// Toolbar check C5: a hand-drawn line typed 100 000 m long (a lost
/// decimal comma) is an input notice naming the line in `calc` and
/// `get_project`, and the roof is still calculated.
#[test]
fn an_unusually_long_hand_drawn_line_is_an_input_notice() {
    let (mut s, id) = setup();
    call(
        &mut s,
        "set_manual",
        json!({ "id": id, "summary": "lines", "lines": [
            { "a": [1, 1], "b": [3, 1], "code": "G", "length": 2.5 },
            { "a": [1, 2], "b": [3, 2], "code": "G", "length": 100000 }] }),
    );
    let c = call(&mut s, "calc", json!({ "id": id }));
    let want = json!([{ "kind": "unusual_line_length", "line": 1, "value": 100000.0 }]);
    assert_eq!(c["input_notices"], want, "{c}");
    assert!(c["parts"][0].get("error").is_none(), "{c}");
    let p = call(&mut s, "get_project", json!({ "id": id }));
    assert_eq!(p["input_notices"], want);
}

/// Toolbar check C7: `set_manual` refuses a line whose ends lie on one
/// point, which the editor cannot draw; a job that already holds one keeps
/// it through the next `set_manual`.
#[test]
fn a_hand_drawn_line_without_length_is_refused_unless_the_job_has_it() {
    let (mut s, id) = setup();
    let e = s
        .call_tool(
            "set_manual",
            &json!({ "id": id, "summary": "dot", "lines": [{ "a": [2, 2, 4], "b": [2, 2, 4], "length": 3 }] }),
        )
        .unwrap_err();
    assert!(e.contains("line 0") && e.contains("one point"), "{e}");
    assert!(s.store.load(&id).unwrap().manual_lines.is_empty());
    // A job from before keeps its line and stays editable.
    let mut p = s.store.load(&id).unwrap();
    p.manual_lines.push(tectora_core::model::ManualLine {
        a: [2.0, 2.0, 4.0],
        b: [2.0, 2.0, 4.0],
        code: "M".into(),
        length: None,
        label: String::new(),
    });
    s.store.save(Some(id.clone()), &p).unwrap();
    call(
        &mut s,
        "set_manual",
        json!({ "id": id, "summary": "one more", "lines": [
            { "a": [2, 2, 4], "b": [2, 2, 4] },
            { "a": [1, 1, 4], "b": [3, 1, 4] }] }),
    );
    assert_eq!(s.store.load(&id).unwrap().manual_lines.len(), 2);
}

/// Toolbar check C3: a standard roof replacing a part without `at` takes
/// that part's place, not 0,0 on top of another building.
#[test]
fn a_replacing_standard_roof_without_at_takes_the_old_place() {
    let (mut s, id) = setup();
    call(
        &mut s,
        "add_shape_part",
        json!({ "id": id, "shape": "gable", "length": 10, "width": 8, "pitch_deg": 40, "at": [30, -5], "summary": "second" }),
    );
    for (shape, extra) in [
        ("hip", json!({ "length": 6, "width": 5 })),
        ("regular_polygon", json!({ "sides": 6, "side": 3 })),
    ] {
        let mut args = json!({ "id": id, "shape": shape, "pitch_deg": 35, "replace_part": 1, "summary": "replace" });
        for (k, v) in extra.as_object().unwrap() {
            args[k] = v.clone();
        }
        call(&mut s, "add_shape_part", args);
        let p = s.store.load(&id).unwrap();
        assert_eq!(p.parts.len(), 2);
        let min = |f: fn(&Point2) -> f64| {
            p.parts[1]
                .edges
                .iter()
                .map(|e| f(&e.start))
                .fold(f64::INFINITY, f64::min)
        };
        assert!(
            (min(|q| q.x) - 30.0).abs() < 1e-9 && (min(|q| q.y) + 5.0).abs() < 1e-9,
            "{shape}: {:?}",
            p.parts[1].outline()
        );
    }
}

/// Toolbar check C2: `delete_items` of a part removes the roof windows,
/// chimneys and openings on its roof, keeps those on another part, says
/// what went with the part, and an index listed beside the part counts in
/// the job as it was.
#[test]
fn deleting_a_part_removes_the_objects_on_its_roof_and_says_so() {
    let (mut s, id) = setup();
    call(
        &mut s,
        "add_shape_part",
        json!({ "id": id, "shape": "gable", "length": 10, "width": 8, "pitch_deg": 40, "at": [30, 0], "summary": "second" }),
    );
    call(
        &mut s,
        "set_openings",
        json!({ "id": id, "summary": "windows",
            "windows": [
                { "x": 2, "y": 1, "width": 0.8, "height": 1.0 },
                { "x": 32, "y": 1, "width": 0.8, "height": 1.0 },
                { "x": 5, "y": 1, "width": 0.8, "height": 1.0 }],
            "chimneys": [
                { "corners": [[34, 5], [34.6, 5], [34.6, 5.6], [34, 5.6]], "height": 9 },
                { "corners": [[4, 5], [4.6, 5], [4.6, 5.6], [4, 5.6]], "height": 9 }] }),
    );
    let r = call(
        &mut s,
        "delete_items",
        json!({ "id": id, "items": [{ "kind": "part", "index": 0 }, { "kind": "chimney", "index": 0 }], "summary": "gone" }),
    );
    assert_eq!(r["removed_with_parts"]["windows"], json!([0, 2]), "{r}");
    assert_eq!(r["removed_with_parts"]["chimneys"], json!([1]), "{r}");
    let p = s.store.load(&id).unwrap();
    assert_eq!(p.parts.len(), 1);
    assert_eq!(p.windows.len(), 1);
    assert_eq!(p.windows[0].x, 32.0);
    assert!(p.chimneys.is_empty(), "{:?}", p.chimneys);
}

/// Audit r2 ARCH-002: the tier limit of a job is refused with its own
/// code, which the guide names.
#[test]
fn the_tier_limit_of_a_job_has_its_own_code() {
    let (mut s, id) = setup();
    for k in 0..17 {
        call(
            &mut s,
            "set_tower",
            json!({ "id": id, "summary": "t", "preset": "baroque", "center": [1 + k % 8, 1 + k / 8], "width": 1, "base_height": 15 }),
        );
    }
    let e = s
        .call_tool(
            "set_tower",
            &json!({ "id": id, "summary": "t", "preset": "baroque", "center": [5, 7], "width": 1, "base_height": 15 }),
        )
        .unwrap_err();
    assert!(e.contains("(tower_tiers_limit)"), "{e}");
    assert!(crate::GUIDE.contains("tower_tiers_limit"));
}

/// Audit ERR-002: `clear_roof` removes the towers too, also when they
/// are all that is drawn.
#[test]
fn clear_roof_removes_the_towers() {
    let (mut s, id) = setup();
    call(
        &mut s,
        "set_tower",
        json!({ "id": id, "summary": "t", "preset": "onion", "center": [5, 4], "width": 2, "base_height": 15 }),
    );
    call(
        &mut s,
        "clear_roof",
        json!({ "id": id, "summary": "Start over" }),
    );
    let p = s.store.load(&id).unwrap();
    assert!(p.parts.is_empty() && p.towers.is_empty(), "{:?}", p.towers);
    let c = call(&mut s, "calc", json!({ "id": id }));
    assert!(c.get("towers").is_none(), "{c}");
    // A tower alone is something to clear.
    call(
        &mut s,
        "set_tower",
        json!({ "id": id, "summary": "t", "center": [5, 4], "width": 2, "base_height": 15 }),
    );
    call(
        &mut s,
        "clear_roof",
        json!({ "id": id, "summary": "again" }),
    );
    assert!(s.store.load(&id).unwrap().towers.is_empty());
}

/// Audit MATH-013: `line_details` lists the towers' lines (with tower
/// and tier), so its counted lengths add up to `calc`'s line totals.
#[test]
fn line_details_add_up_to_calc_with_a_tower() {
    let (mut s, id) = setup();
    call(
        &mut s,
        "set_tower",
        json!({ "id": id, "summary": "t", "center": [5, 4], "width": 2, "base_height": 15,
                "tiers": [{ "rise": 1, "top_width": 1 }, { "rise": 1, "top_width": 0 }] }),
    );
    let c = call(&mut s, "calc", json!({ "id": id }));
    let d = call(&mut s, "line_details", json!({ "id": id }));
    let lines = d["lines"].as_array().unwrap();
    assert!(
        lines
            .iter()
            .any(|l| l["tower"] == 0 && l["tier"] == 1 && l["code"] == "G"),
        "{d}"
    );
    let codes = c["total"]["lines_by_dacad_code_m"]
        .as_object()
        .unwrap_or_else(|| panic!("{c}"));
    for (code, total) in codes {
        let sum: f64 = lines
            .iter()
            .filter(|l| l["code"] == code.as_str())
            .map(|l| l["counted_length"].as_f64().unwrap())
            .sum();
        assert!(
            (sum - total.as_f64().unwrap()).abs() < 0.011,
            "{code}: {sum} vs {total}"
        );
    }
    // A building's lines only: the tower's are none of the part's.
    let d = call(&mut s, "line_details", json!({ "id": id, "part": 0 }));
    assert!(
        d["lines"]
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l.get("tower").is_none())
    );
    // The code filter applies to them as well.
    let d = call(&mut s, "line_details", json!({ "id": id, "code": "G" }));
    assert!(
        d["lines"]
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l["code"] == "G")
    );
    assert!(
        d["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["tower"] == 0)
    );
}

#[test]
fn edit_walls_rounds_a_corner_and_bends_a_wall_into_an_apse() {
    let (mut s, id) = setup();
    let n0 = s.store.load(&id).unwrap().parts[0].edges.len();
    call(
        &mut s,
        "edit_walls",
        json!({ "id": id, "summary": "oblouk", "part": 0,
                "operations": [{ "op": "round_corner", "index": 1, "radius": 2 }] }),
    );
    let n1 = s.store.load(&id).unwrap().parts[0].edges.len();
    assert!(n1 > n0, "{n0} -> {n1}");
    call(
        &mut s,
        "edit_walls",
        json!({ "id": id, "summary": "apsida", "part": 0,
                "operations": [{ "op": "bend_wall", "index": 0, "bulge": 2, "segments": 8 }] }),
    );
    let n2 = s.store.load(&id).unwrap().parts[0].edges.len();
    assert_eq!(n2, n1 + 7);
    let c = call(&mut s, "calc", json!({ "id": id }));
    assert!(c["total"]["roof_area_m2"].as_f64().unwrap() > 0.0, "{c}");
    assert_eq!(c["towers"], Value::Null);
}

/// Audit r2 UX-010: set_tower takes a tier's pitch in place of its
/// rise, as the tower dialog's pitch column.
#[test]
fn set_tower_takes_a_tier_pitch_for_its_rise() {
    let (mut s, id) = setup();
    call(
        &mut s,
        "set_tower",
        json!({ "id": id, "summary": "kužel", "center": [5, 4], "width": 4, "base_height": 12,
                "tiers": [{ "pitch_deg": 45, "top_width": 2 }, { "rise": 1, "top_width": 0 }] }),
    );
    let t = s.store.load(&id).unwrap().towers[0].clone();
    assert!((t.tiers[0].rise - 1.0).abs() < 1e-4, "{:?}", t.tiers);
    let e = s
        .call_tool(
            "set_tower",
            &json!({ "id": id, "summary": "x", "center": [5, 4], "width": 4, "base_height": 12,
                     "tiers": [{ "pitch_deg": 90, "top_width": 0 }] }),
        )
        .unwrap_err();
    assert!(e.contains("(tower_tier_pitch)"), "{e}");
}

/// Audit r2: copies of towers or of a building with towers over the
/// tiers of all towers are refused with `tower_tiers_limit`, nothing saved.
#[test]
fn copies_over_the_tower_tier_limit_are_refused_with_its_code() {
    let (mut s, id) = setup();
    let mut p = s.store.load(&id).unwrap();
    let t = tectora_core::edit::towers::preset(
        tectora_core::edit::towers::TowerPreset::Baroque,
        Point2::new(5.0, 4.0),
        2.0,
        9.0,
    );
    let per = t.tiers.len();
    p.towers = vec![t; tectora_core::tower::MAX_TIERS_TOTAL / per];
    s.store.save(Some(id.clone()), &p).unwrap();
    let before = s.store.load(&id).unwrap();
    let e = s
        .call_tool(
            "transform_part",
            &json!({ "id": id, "summary": "kopie", "op": "move", "dx": 20, "copies": 1 }),
        )
        .unwrap_err();
    assert!(e.contains("(tower_tiers_limit)"), "{e}");
    let e = s
        .call_tool(
            "transform_items",
            &json!({ "id": id, "summary": "kopie", "op": "move", "dx": 3, "copies": 1,
                     "items": [{ "kind": "tower", "index": 0 }] }),
        )
        .unwrap_err();
    assert!(e.contains("(tower_tiers_limit)"), "{e}");
    assert_eq!(s.store.load(&id).unwrap(), before);
}

/// Audit r2 UX-007: an AI straightens an arc and changes another one;
/// a wall of no arc is refused with `arc_none` and nothing is saved.
#[test]
fn edit_walls_straightens_and_reshapes_an_arc() {
    let (mut s, id) = setup();
    let n0 = s.store.load(&id).unwrap().parts[0].edges.len();
    call(
        &mut s,
        "edit_walls",
        json!({ "id": id, "summary": "oblouk", "part": 0,
                "operations": [{ "op": "bend_wall", "index": 0, "bulge": 2, "segments": 8 }] }),
    );
    call(
        &mut s,
        "edit_walls",
        json!({ "id": id, "summary": "jiný oblouk", "part": 0,
                "operations": [{ "op": "reshape_arc", "index": 3, "bulge": 1, "segments": 4 }] }),
    );
    assert_eq!(s.store.load(&id).unwrap().parts[0].edges.len(), n0 + 3);
    call(
        &mut s,
        "edit_walls",
        json!({ "id": id, "summary": "rovně", "part": 0,
                "operations": [{ "op": "straighten_arc", "index": 2 }] }),
    );
    let p = s.store.load(&id).unwrap();
    assert_eq!(p.parts[0].edges.len(), n0);
    let e = s
        .call_tool(
            "edit_walls",
            &json!({ "id": id, "summary": "nic", "part": 0,
            "operations": [{ "op": "straighten_arc", "index": 0 }] }),
        )
        .unwrap_err();
    assert!(e.contains("(arc_none)"), "{e}");
    assert_eq!(s.store.load(&id).unwrap(), p);
}

/// Audit r3 UX-004: a rounded corner gets another radius with
/// `change_corner_radius`, and straightened it is the sharp corner again.
#[test]
fn edit_walls_changes_a_corner_radius_and_restores_the_corner() {
    let (mut s, id) = setup();
    let start = s.store.load(&id).unwrap().parts[0].outline();
    call(
        &mut s,
        "edit_walls",
        json!({ "id": id, "summary": "zaoblení", "part": 0,
                "operations": [{ "op": "round_corner", "index": 2, "radius": 2 }] }),
    );
    call(
        &mut s,
        "edit_walls",
        json!({ "id": id, "summary": "jiný poloměr", "part": 0,
                "operations": [{ "op": "change_corner_radius", "index": 3, "radius": 3 }] }),
    );
    call(
        &mut s,
        "edit_walls",
        json!({ "id": id, "summary": "roh", "part": 0,
                "operations": [{ "op": "straighten_arc", "index": 3 }] }),
    );
    let back = s.store.load(&id).unwrap().parts[0].outline();
    assert_eq!(back.len(), start.len(), "{back:?}");
    assert!(
        back.iter().zip(&start).all(|(a, b)| a.distance(*b) < 1e-3),
        "{back:?}"
    );
    let e = s
        .call_tool(
            "edit_walls",
            &json!({ "id": id, "summary": "nic", "part": 0,
            "operations": [{ "op": "change_corner_radius", "index": 0, "radius": 1 }] }),
        )
        .unwrap_err();
    assert!(e.contains("(arc_none)"), "{e}");
    assert!(crate::GUIDE.contains("change_corner_radius"));
}

/// The editor's arc (commands::arc_edit) refuses an arc that makes the
/// outline cross itself; does MCP edit_walls answer the same?
#[test]
fn the_editor_and_edit_walls_agree_on_an_arc_that_crosses_the_outline() {
    let (mut s, id) = setup();
    s.call_tool(
        "edit_walls",
        &json!({ "id": id, "summary": "a", "part": 0,
        "operations": [{ "op": "bend_wall", "index": 0, "bulge": -5 }] }),
    )
    .unwrap();
    let p = s.store.load(&id).unwrap();
    let n = p.parts[0].edges.len();
    let top = n - 2;
    let ui = tectora_core::commands::arc_edit(
        &p,
        0,
        tectora_core::commands::ArcEdit::BendWall {
            index: top,
            bulge: -5.0,
            segments: None,
        },
    );
    let mcp = s.call_tool(
        "edit_walls",
        &json!({ "id": id, "summary": "b", "part": 0,
        "operations": [{ "op": "bend_wall", "index": top, "bulge": -5 }] }),
    );
    assert_eq!(ui.is_ok(), mcp.is_ok(), "the editor and MCP differ");
}

/// set_tower's own fields: shape, depth, sides, corner radius, turn,
/// label, tiers with materials; transform_items and delete_items of a tower.
#[test]
fn set_tower_takes_every_field_and_towers_are_items() {
    let (mut s, id) = setup();
    s.call_tool("set_tower", &json!({ "id": id, "summary": "t", "center": [5, 4], "width": 2, "base_height": 12,
        "shape": "rectangle", "depth": 1.5, "corner_radius": 0.2, "rotation_deg": 30, "label": "Zvonice",
        "tiers": [{ "rise": 1, "top_width": 1.2, "material": 3 }, { "rise": 2, "top_width": 0, "bulge": -0.05 }] })).unwrap();
    let t = s.store.load(&id).unwrap().towers[0].clone();
    assert_eq!(
        (t.depth, t.corner_radius, t.rotation_deg, t.label.as_str()),
        (Some(1.5), 0.2, 30.0, "Zvonice")
    );
    assert_eq!(
        (t.tiers[0].rise, t.tiers[0].top_width, t.tiers[0].material),
        (1.0, 1.2, 3)
    );
    assert_eq!((t.tiers[1].bulge, t.tiers[1].material), (-0.05, 2));
    s.call_tool("set_tower", &json!({ "id": id, "summary": "t", "index": 0, "shape": "polygon", "sides": 6, "width": 2.4, "center": [5.5, 4] })).unwrap();
    let t = s.store.load(&id).unwrap().towers[0].clone();
    assert_eq!(
        (t.shape, t.sides, t.width, t.center.x),
        (tectora_core::tower::TowerShape::Polygon, 6, 2.4, 5.5)
    );
    s.call_tool("transform_items", &json!({ "id": id, "summary": "m", "items": [{ "kind": "tower", "index": 0 }], "op": "move", "dx": 1, "dy": 0 })).unwrap();
    assert_eq!(s.store.load(&id).unwrap().towers[0].center.x, 6.5);
    s.call_tool(
        "delete_items",
        &json!({ "id": id, "summary": "d", "items": [{ "kind": "tower", "index": 0 }] }),
    )
    .unwrap();
    assert!(s.store.load(&id).unwrap().towers.is_empty());
}

/// Audit r24 HUNT-2307, UX-2306, UX-2307: a job whose name makes an id
/// longer than the exports folder takes exports under the id cut at a
/// `-`; importing its bundle twice adds a copy named "… (2)" beside the
/// first and says so; the app's top bar names the job, not the file path.
#[test]
fn a_long_job_exports_and_its_bundle_imported_twice_is_a_named_copy() {
    let (mut s, _) = setup();
    let name = "Rodinný dům Novák, Hlavní 12, Brno-Líšeň – přístavba garáže a zastřešení terasy, varianta B s vikýři a komínem";
    let id = call(
        &mut s,
        "create_standard_roof",
        json!({ "name": name, "type": "gable", "length": 10, "width": 8, "pitch_deg": 40, "summary": "start" }),
    )["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(id.len() > 100, "{id}");
    let out = call(&mut s, "export_job", json!({ "id": id, "summary": "s" }))["path"]
        .as_str()
        .unwrap()
        .to_string();
    let file = PathBuf::from(&out);
    let stem = file.file_stem().unwrap().to_str().unwrap();
    assert!(stem.len() <= 100 && id.starts_with(stem), "{out}");
    let sheet = call(
        &mut s,
        "export_plan",
        json!({ "id": id, "format": "svg", "summary": "s" }),
    );
    assert!(sheet["path"].as_str().is_some(), "{sheet}");
    let e = s
        .call_tool(
            "export_job",
            &json!({ "id": id, "name": "x".repeat(101), "summary": "s" }),
        )
        .unwrap_err();
    assert!(e.contains("at most 100"), "{e}");
    // The job itself is in this library: the import is a copy beside it.
    let first = call(
        &mut s,
        "import_job",
        json!({ "path": out, "summary": "Received" }),
    );
    assert_eq!(first["name"], format!("{name} (2)"));
    assert_eq!(first["copy_of"], id.as_str());
    assert!(
        first["note"]
            .as_str()
            .unwrap()
            .contains("same name and number"),
        "{first}"
    );
    let live = s.store.live().unwrap();
    assert_eq!(
        live.name.as_deref(),
        Some(format!("{name} (2)").as_str()),
        "{live:?}"
    );
    assert!(!live.message.contains(".tectorajob"), "{live:?}");
    let again = call(
        &mut s,
        "import_job",
        json!({ "path": out, "summary": "Again" }),
    );
    assert_eq!(again["name"], format!("{name} (3)"));
    assert_eq!(again["copy_of"], id.as_str());
    assert_ne!(again["id"], first["id"]);
    assert_eq!(
        s.store.load(&id).unwrap().name,
        name,
        "the first is untouched"
    );
}

/// Audit r24 ARCH-2304: `calc` gives the O and W rows' totals the app
/// shows, each the sum of its codes' listed totals.
#[test]
fn calc_gives_the_o_and_w_rows_as_the_sum_of_their_codes() {
    let (mut s, id) = setup();
    call(
        &mut s,
        "set_openings",
        json!({ "id": id, "chimneys": [{ "x": 4, "y": 1, "width": 0.6, "depth": 0.6, "height": 6 }], "summary": "s" }),
    );
    let r = call(&mut s, "calc", json!({ "id": id }));
    let q = &r["total"];
    let codes = &q["lines_by_dacad_code_m"];
    let groups = &q["line_groups_m"];
    for (group, subs) in [("O", ["OL", "OR", "OS"]), ("W", ["WV", "WS", "WH"])] {
        let sum: f64 = subs.iter().filter_map(|c| codes[*c].as_f64()).sum();
        let got = groups[group]
            .as_f64()
            .unwrap_or_else(|| panic!("{group}: {q}"));
        assert!(
            (got - (sum * 100.0).round() / 100.0).abs() < 1e-9,
            "{group}: {got} vs {sum}: {q}"
        );
        assert!(got > 0.0, "{group}: {q}");
    }
}

/// The index of the setup roof's first gable, made a half-hip gable
/// (4.5 m, 50°) over MCP.
fn half_hip_gable(s: &mut Server, id: &str) -> usize {
    let g = s.store.load(id).unwrap().parts[0]
        .edges
        .iter()
        .position(|e| e.is_gable())
        .expect("a gable");
    call(
        s,
        "update_edges",
        json!({ "id": id, "summary": "hh", "changes": [{ "index": g, "half_hip": { "height": 4.5, "pitch_deg": 50 } }] }),
    );
    assert!(
        s.store.load(id).unwrap().parts[0].edges[g]
            .half_hip
            .is_some()
    );
    g
}

#[test]
fn a_pitch_that_makes_a_half_hip_gable_an_eave_drops_the_half_hip() {
    // MATH-2502: `pitch_deg` alone turned the gable into an eave but kept
    // the half-hip hidden in the file, which then refused every eave
    // height above it as `half_hip_below_eave`. The app's Eave button
    // drops it; so does MCP now.
    let (mut s, id) = setup();
    let g = half_hip_gable(&mut s, &id);
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "summary": "eave", "changes": [{ "index": g, "pitch_deg": 40 }] }),
    );
    let e = &s.store.load(&id).unwrap().parts[0].edges[g];
    assert!(!e.is_gable(), "{e:?}");
    assert_eq!(e.pitch_deg, 40.0);
    assert!(e.half_hip.is_none(), "{e:?}");
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "summary": "h", "changes": [{ "all": true, "eave_height": 5 }] }),
    );
    let p = s.store.load(&id).unwrap();
    assert!(p.parts[0].edges.iter().all(|e| e.eave_height == 5.0));
}

#[test]
fn a_pitch_sent_with_gable_true_keeps_the_half_hip() {
    let (mut s, id) = setup();
    let g = half_hip_gable(&mut s, &id);
    call(
        &mut s,
        "update_edges",
        json!({ "id": id, "summary": "g", "changes": [{ "index": g, "pitch_deg": 40, "gable": true }] }),
    );
    let e = &s.store.load(&id).unwrap().parts[0].edges[g];
    assert!(e.is_gable(), "{e:?}");
    assert_eq!(
        e.half_hip.as_ref().map(|h| (h.height, h.pitch_deg)),
        Some((4.5, 50.0))
    );
}

/// MATH-004 (2026-12-13 r1): a pointed dormer placed with defaults has its
/// eave on the roof (front wall height 0), as the editor's dormer dialog
/// places it, not the gable dormer's eave 1 m above the roof.
#[test]
fn a_pointed_dormer_placed_with_defaults_has_its_eave_on_the_roof() {
    let (mut s, id) = setup();
    let r = call(
        &mut s,
        "add_dormer",
        json!({ "id": id, "kind": "pointed", "start": [4, 0], "summary": "s" }),
    );
    let wall = r["dormer"]["section"]["wall_height"].as_f64().unwrap();
    assert!(wall.abs() < 0.01, "{}", r["dormer"]);
    // A given eave height or section target still wins.
    let r = call(
        &mut s,
        "add_dormer",
        json!({ "id": id, "kind": "pointed", "start": [1, 0], "wall_height": 0.5, "summary": "s" }),
    );
    assert_eq!(
        r["dormer"]["section"]["wall_height"], 0.5,
        "{}",
        r["dormer"]
    );
}

/// MATH-004 verifier (2026-12-13 r1): a second dormer added at the same
/// start takes its default eave from the roof, not from the first dormer.
#[test]
fn a_second_dormer_at_the_same_start_takes_its_eave_from_the_roof() {
    let (mut s, id) = setup();
    let a = call(
        &mut s,
        "add_dormer",
        json!({ "id": id, "kind": "gable", "start": [4, 0], "summary": "s" }),
    );
    let b = call(
        &mut s,
        "add_dormer",
        json!({ "id": id, "kind": "gable", "start": [4, 0], "summary": "s" }),
    );
    assert_eq!(a["dormer"]["eave_height"], b["dormer"]["eave_height"]);
}
