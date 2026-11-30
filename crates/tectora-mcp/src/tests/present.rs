//! The rounding of the answers.

/// Audit HUNTC-004: an area of -0.00002 m2 was reported as "-0.0".
#[test]
fn a_total_a_hair_below_zero_is_zero_not_minus_zero() {
    let v = crate::present::round(-0.0000209, 2);
    assert_eq!(serde_json::json!(v).to_string(), "0.0");
    assert_eq!(crate::present::round(-0.006, 2), -0.01);
    assert_eq!(crate::present::round(152.734, 2), 152.73);
}
