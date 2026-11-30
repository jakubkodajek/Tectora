//! The drawing tools.

use serde_json::{Value, json};
use tectora_core::store::{Store, now_ms};

use crate::Server;
use crate::tools::drawings::base64;

/// Audit ERR-005: the overlay summary carried the calculation's German
/// text ("Main: Nicht konvexer Schornstein/Öffnung wird ignoriert!").
#[test]
fn overlay_calc_errors_are_english_sentences() {
    use tectora_core::roof::{CalcError, CalcErrorKind};
    let e = CalcError {
        kind: CalcErrorKind::NonConvexOpening,
        code: None,
        message_id: Some(2597),
        message: "Nicht konvexer Schornstein/Öffnung wird ignoriert!".into(),
        parts: Vec::new(),
        edges: Vec::new(),
        towers: Vec::new(),
    };
    let line = crate::tools::drawings::calc_error_line("Main", &e);
    assert!(
        line.starts_with("Main: a chimney or roof opening is not convex"),
        "{line}"
    );
    assert!(line.is_ascii() && !line.contains("Nicht"), "{line}");
}

#[test]
fn shallow_corners_finds_nearly_straight_corners() {
    // A rectangle with an extra corner on the bottom edge that turns by
    // about 1.1°: only that corner is reported.
    let p = [[0.0, 0.0], [5.0, 0.1], [10.0, 0.0], [10.0, 5.0], [0.0, 5.0]];
    assert_eq!(crate::tools::drawings::shallow_corners(&p, 3.0), vec![1]);
    assert!(crate::tools::drawings::shallow_corners(&p[..2], 3.0).is_empty());
}

#[test]
fn face_plane_gives_the_slope() {
    // Rises 0.5 per metre along y, eave at z 3.
    let p = crate::tools::drawings::face_plane(&[
        [0.0, 0.0, 3.0],
        [4.0, 0.0, 3.0],
        [4.0, 2.0, 4.0],
        [0.0, 2.0, 4.0],
    ])
    .unwrap();
    assert!(p[0].abs() < 1e-12 && (p[1] - 0.5).abs() < 1e-12 && (p[2] - 3.0).abs() < 1e-12);
    assert!(
        crate::tools::drawings::face_plane(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0]])
            .is_none()
    );
}

#[test]
fn select_texts_filters_and_sorts_labels() {
    let t = |text: &str, x: f64, y: f64| tectora_drawing::TextItem {
        text: text.into(),
        at: [x, y],
        size: 2.2,
        angle_deg: 0.0,
        end: [x, y],
    };
    let items = [
        t("30,0°", 50.0, 80.0),
        t("OP.21b", 10.0, 10.0),
        t("+14,565", 90.0, 10.5),
        t("+17,238", 20.0, 10.0),
    ];
    let all = crate::tools::drawings::select_texts(items.iter().collect(), &[]);
    let names: Vec<&str> = all.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(names, ["OP.21b", "+17,238", "+14,565", "30,0°"]);
    let some =
        crate::tools::drawings::select_texts(items.iter().collect(), &["+".into(), "°".into()]);
    let names: Vec<&str> = some.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(names, ["+17,238", "+14,565", "30,0°"]);
}

/// A one-page A4 PDF with a 100 × 50 mm rectangle (1:1 lines).
fn rect_pdf() -> Vec<u8> {
    let mm = 72.0 / 25.4;
    let content = format!(
        "1 w {} {} {} {} re S",
        20.0 * mm,
        217.0 * mm,
        100.0 * mm,
        50.0 * mm
    );
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents 4 0 R /Resources << >> >>",
            210.0 * mm,
            297.0 * mm
        ),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend(b"xref\n0 5\n0000000000 65535 f \n");
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend(
        format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    out
}

fn call(s: &mut Server, name: &str, args: Value) -> Value {
    let r = s
        .handle(&json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": { "name": name, "arguments": args } }))
        .unwrap();
    r["result"].clone()
}

fn text(r: &Value) -> Value {
    serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap()
}

/// Audit 2026-11-21 ARCH-002: a named pipe called `*.pdf` held the
/// drawing tools until the worker's deadline.
#[cfg(unix)]
#[test]
fn a_named_pipe_is_no_drawing_and_is_refused_at_once() {
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-fifo-{}-{}",
        now_ms(),
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let pipe = dir.join("pipe.pdf");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .is_ok_and(|s| s.success());
    if !made {
        eprintln!("mkfifo not available, skipped");
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let lib = dir.clone();
    std::thread::spawn(move || {
        let mut s = Server::new(Store::new(lib).unwrap());
        let r = s.call_tool(
            "drawing_info",
            &json!({ "path": pipe.display().to_string() }),
        );
        let _ = tx.send(r.map(|_| ()).map_err(|e| format!("{e:?}")));
    });
    let r = rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("refused without waiting for a writer");
    let e = r.unwrap_err();
    assert!(e.contains("not a regular file"), "{e}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reads_measures_and_renders_a_drawing() {
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-drawing-{}-{}",
        now_ms(),
        std::process::id()
    ));
    let mut s = Server::new(Store::new(dir.clone()).unwrap());
    let pdf = dir.join("plan.pdf");
    std::fs::write(&pdf, rect_pdf()).unwrap();
    let path = pdf.display().to_string();

    let info = text(&call(&mut s, "drawing_info", json!({ "path": path })));
    assert_eq!(info["pages"][0]["paper"], "A4");

    // The 100 mm edge read as "5000" at 1:50 matches; "5300" does not.
    let m = text(&call(
        &mut s,
        "measure_drawing",
        json!({
            "path": path, "from": [20.5, 30.4], "to": [119.6, 29.8], "scale": 50, "expected_mm": 5000
        }),
    ));
    assert_eq!(m["matches"], true, "{m}");
    assert_eq!(m["implied_scale"], 50.0);
    assert_eq!(m["real_m"], 5.0);
    let bad = text(&call(
        &mut s,
        "measure_drawing",
        json!({
            "path": path, "from": [20.5, 30.4], "to": [119.6, 29.8], "scale": 50, "expected_mm": 5300
        }),
    ));
    assert_eq!(bad["matches"], false);

    let lines = text(&call(
        &mut s,
        "drawing_lines",
        json!({ "path": path, "region": [0, 0, 210, 297], "min_length_mm": 60 }),
    ));
    assert_eq!(lines["lines"].as_array().unwrap().len(), 2);
    let labels = text(&call(
        &mut s,
        "drawing_lines",
        json!({ "path": path, "region": [0, 0, 210, 297], "limit": 0, "text_contains": ["+"] }),
    ));
    assert_eq!(labels["lines"], json!([]));
    assert_eq!(labels["texts_total"], 0);
    let e = call(
        &mut s,
        "drawing_lines",
        json!({ "path": path, "region": [0, 0, 210, 297], "text_contains": "+" }),
    );
    assert_eq!(e["isError"], true);

    let view = call(
        &mut s,
        "view_drawing",
        json!({ "path": path, "region": [10, 20, 120, 70], "max_px": 600 }),
    );
    assert_eq!(view["content"][0]["type"], "image");
    assert_eq!(view["content"][0]["mimeType"], "image/png");
    assert!(
        view["content"][0]["data"]
            .as_str()
            .unwrap()
            .starts_with("iVBOR"),
        "PNG signature in base64"
    );
    let meta: Value = serde_json::from_str(view["content"][1]["text"].as_str().unwrap()).unwrap();
    assert_eq!(meta["image_px"], json!([600, 350]));

    // The rectangle traced from rough corners, in metres at 1:50, and
    // moved inward by 0.5 m (e.g. eave line -> wall line).
    let t = text(&call(
        &mut s,
        "trace_outline",
        json!({ "path": path, "points": [[20.6, 30.5], [119.5, 29.6], [120.4, 79.5], [19.8, 80.3]], "scale": 50 }),
    ));
    assert_eq!(t["snapped"], json!([true, true, true, true]), "{t}");
    assert_eq!(t["area_m2"], 12.5);
    assert_eq!(t["outline_m"][0], json!([0.0, 0.0]));
    let mut edges: Vec<f64> = t["edges_m"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    edges.sort_by(f64::total_cmp);
    assert_eq!(edges, vec![2.5, 2.5, 5.0, 5.0]);
    let mut dirs: Vec<f64> = t["edge_directions_deg"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    dirs.sort_by(f64::total_cmp);
    assert_eq!(dirs, vec![0.0, 90.0, 180.0, 270.0], "{t}");
    assert!(t.get("warning").is_none(), "{t}");
    let inner = text(&call(
        &mut s,
        "trace_outline",
        json!({ "path": path, "points": [[20.6, 30.5], [119.5, 29.6], [120.4, 79.5], [19.8, 80.3]], "scale": 50, "offset_m": -0.5 }),
    ));
    assert_eq!(inner["area_m2"], 6.0, "{inner}");
    let e = call(
        &mut s,
        "trace_outline",
        json!({ "path": path, "points": [[0, 0], [1, 1]] }),
    );
    assert_eq!(e["isError"], true);
    let e = call(
        &mut s,
        "trace_outline",
        json!({ "path": path, "points": [[20, 30], [120, 30], [120, 80]], "offset_m": 1 }),
    );
    assert_eq!(e["isError"], true, "offset needs a scale");

    // The rectangle has no dimension lines.
    let dims = text(&call(
        &mut s,
        "drawing_dimensions",
        json!({ "path": path, "scale": 50 }),
    ));
    assert_eq!(dims["chains"], json!([]));

    // Bad input is an error, not a crash.
    let e = call(&mut s, "view_drawing", json!({ "path": path, "page": 3 }));
    assert_eq!(e["isError"], true);
    let e = call(&mut s, "drawing_info", json!({ "path": "relative.pdf" }));
    assert_eq!(e["isError"], true);
    std::fs::write(dir.join("not.pdf"), b"hello").unwrap();
    let e = call(
        &mut s,
        "drawing_info",
        json!({ "path": dir.join("not.pdf").display().to_string() }),
    );
    assert_eq!(e["isError"], true);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn base64_matches_rfc4648_vectors() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
}
