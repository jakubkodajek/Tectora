//! The rounding of the answers.

/// Audit HUNTC-004: an area of -0.00002 m2 was reported as "-0.0".
#[test]
fn a_total_a_hair_below_zero_is_zero_not_minus_zero() {
    let v = crate::present::round(-0.0000209, 2);
    assert_eq!(serde_json::json!(v).to_string(), "0.0");
    assert_eq!(crate::present::round(-0.006, 2), -0.01);
    assert_eq!(crate::present::round(152.734, 2), 152.73);
}

/// MODEL-024: a wall taken without its overhang reaches the AI with its
/// kind, its walls (0-based, as the core gives them) and an English
/// sentence that calls it a notice; a dormer's wall is told by its dormer.
#[test]
fn a_wall_left_without_its_overhang_is_told_as_a_notice() {
    use tectora_core::check::{RoofWarning, WarningKind};
    let w = RoofWarning {
        edges: vec![2, 5],
        ..RoofWarning::new(WarningKind::OverhangLeftOut, 0.5)
    };
    let v = crate::present::warning(&w);
    assert_eq!(v["kind"], "overhang_left_out");
    assert_eq!(v["edges"], serde_json::json!([2, 5]));
    assert_eq!(v["value"], 0.5);
    let text = v["message"].as_str().unwrap();
    assert!(text.contains("edges [2, 5] (0-based)"), "{text}");
    assert!(
        text.contains("0.50 m") && text.contains("A notice"),
        "{text}"
    );
    let d = RoofWarning {
        dormer: Some(1),
        ..RoofWarning::new(WarningKind::OverhangLeftOut, 0.3)
    };
    let v = crate::present::warning(&d);
    assert_eq!(v["dormer"], 1);
    assert!(v.get("edges").is_none());
    let text = v["message"].as_str().unwrap();
    assert!(
        text.starts_with("dormer 1 (0-based)") && text.contains("0.30 m"),
        "{text}"
    );
}

/// MODEL-020 (CODE-001): the part of a dormer beside its building is told
/// as a width along its front, by its dormer, never as a height.
#[test]
fn a_dormer_beside_its_building_is_told_as_a_width() {
    use tectora_core::check::{RoofWarning, WarningKind};
    let w = RoofWarning {
        dormer: Some(2),
        ..RoofWarning::new(WarningKind::DormerBesideBuilding, 0.6)
    };
    let v = crate::present::warning(&w);
    assert_eq!(v["kind"], "dormer_beside_building");
    assert_eq!(v["dormer"], 2);
    let text = v["message"].as_str().unwrap();
    assert!(
        text.starts_with("dormer 2 (0-based)") && text.contains("0.60 m of its front"),
        "{text}"
    );
    assert!(!text.contains("above") && !text.contains("pitch"), "{text}");
}
