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
