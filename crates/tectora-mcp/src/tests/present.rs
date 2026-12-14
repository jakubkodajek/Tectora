//! The rounding of the answers.

/// Audit HUNTC-004: an area of -0.00002 m2 was reported as "-0.0".
#[test]
fn a_total_a_hair_below_zero_is_zero_not_minus_zero() {
    let v = crate::present::round(-0.0000209, 2);
    assert_eq!(serde_json::json!(v).to_string(), "0.0");
    assert_eq!(crate::present::round(-0.006, 2), -0.01);
    assert_eq!(crate::present::round(152.734, 2), 152.73);
}

/// Round 4 ERR-402: rule 5a recodes a ridge the join booked as shed tops;
/// its notice says so, names no added edge and no measured area when
/// nothing was measured.
#[test]
fn a_recoded_ridge_notice_says_ridge_and_no_measured_area() {
    use tectora_core::check::{RoofWarning, WarningKind};
    let w = RoofWarning {
        recoded: Some("F".into()),
        ..RoofWarning::new(WarningKind::JoinCorrected, 0.0)
    };
    let v = crate::present::warning(&w);
    let m = v["message"].as_str().unwrap();
    assert!(m.contains("ridge"), "{m}");
    assert!(m.contains("shed top"), "{m}");
    assert!(!m.contains("measured"), "{m}");
    assert!(!m.contains("added"), "{m}");
    assert_eq!(v["recoded"], "F");
    // Both kinds of repair, and an area.
    let w = RoofWarning {
        code: Some("OL".into()),
        recoded: Some("F".into()),
        ..RoofWarning::new(WarningKind::JoinCorrected, 1.5)
    };
    let m = crate::present::warning(&w)["message"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(m.contains("measured 1.50 m2"), "{m}");
    assert!(m.contains("added the missing roof edges OL"), "{m}");
    assert!(m.contains("ridge"), "{m}");
}

/// Review r4 CODE-001 (a): a negative measured area is not said, as the
/// results panel does not show it (`results.ts`: only a value above 0).
#[test]
fn a_join_notice_names_no_negative_measured_area() {
    use tectora_core::check::{RoofWarning, WarningKind};
    let w = RoofWarning {
        code: Some("OL".into()),
        ..RoofWarning::new(WarningKind::JoinCorrected, -0.4)
    };
    let m = crate::present::warning(&w)["message"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!m.contains("measured"), "{m}");
    assert!(m.contains("added the missing roof edges OL"), "{m}");
}
