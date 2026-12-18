//! A job inside every limit whose roof the calculation used to put
//! thousands of kilometres from its building (own-core fuzz case 7692: an
//! 86 km triangle and, inside it, a 1 m building of 13 walls with pitches
//! of 2 and 135 degrees). The plan checks then asked the polygon library
//! for gigabytes, and a failed allocation aborts the process: the app or
//! the MCP server died, and `guarded` cannot catch an abort. Its own test
//! binary, so an abort fails this test only.

use tectora_core::Project;

#[test]
fn a_job_whose_roof_lands_far_beyond_its_building_calculates_with_an_error_instead_of_aborting() {
    let p = Project::from_json(include_str!("support/far_faces.json")).unwrap();
    p.check_limits().expect("inside every limit");
    let v = tectora_core::commands::calc(&p).expect("an answer, not a refusal");
    let parts = v["parts"].as_array().expect("parts");
    assert_eq!(parts.len(), 2, "{v}");
    // The triangle keeps its roof; the small building says what is wrong.
    assert!(parts[0]["geometry"]["error"].is_null(), "{}", parts[0]);
    assert_eq!(
        parts[1]["geometry"]["error"]["kind"], "geometry",
        "{}",
        parts[1]
    );
}

/// Review of PR #91: a 7 x 8 m house whose 17-degree face runs on past
/// the 5 m eaves of its other walls. The core's roof reaches 35 m past the
/// walls (warned as `outside_outline`), and it is the roof the job keeps:
/// only a roof beyond any reach of its building is refused.
#[test]
fn a_low_face_running_far_past_a_higher_eave_keeps_the_cores_roof() {
    let p = Project::from_json(include_str!("support/far_low_face.json")).unwrap();
    let geos = tectora_core::calc::generate_project(&p);
    assert!(geos[0].error.is_none(), "{:?}", geos[0].error);
    let area: f64 = geos[0].faces.iter().map(|f| f.area).sum();
    assert!((area - 490.44).abs() < 0.01, "{area}");
}

/// A 4 x 8 m building with one wall leaning out at 178 degrees, the
/// steepest the walls allow: its plane runs about 160 m out and the roof
/// stays.
#[test]
fn a_wall_leaning_out_at_the_largest_pitch_keeps_the_cores_roof() {
    use tectora_core::geom::Point2;
    use tectora_core::model::{DEFAULT_MATERIAL, EdgeDef, RoofPart};
    let edge = |x: f64, y: f64, pitch_deg: f64, eave_height: f64| EdgeDef {
        start: Point2::new(x, y),
        pitch_deg,
        eave_height,
        overhang: 0.5,
        half_hip: None,
        breaks: Vec::new(),
        priority: 0,
        direction_rad: None,
        clad: false,
        source: None,
        material: DEFAULT_MATERIAL,
    };
    let mut p = Project::new("lean");
    p.parts.push(RoofPart::new(
        "A",
        vec![
            edge(0.0, 0.0, 178.0, 3.0),
            edge(4.0, 0.0, 60.0, 6.0),
            edge(4.0, 8.0, 60.0, 3.0),
            edge(0.0, 8.0, 60.0, 3.0),
        ],
    ));
    p.check_limits().unwrap();
    let core = tectora_core::engine::generate(&p).expect("the core's roof");
    let reach: f64 = core[0]
        .faces
        .iter()
        .flat_map(|f| &f.polygon)
        .map(|q| q[0].abs().max(q[1].abs()))
        .fold(0.0, f64::max);
    assert!(reach > 100.0, "{reach}");
    let geos = tectora_core::calc::generate_project(&p);
    assert!(geos[0].error.is_none(), "{:?}", geos[0].error);
    assert_eq!(geos[0].faces.len(), core[0].faces.len());
}
