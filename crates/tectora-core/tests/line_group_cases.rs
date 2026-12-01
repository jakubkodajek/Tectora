//! The O (verge) and W (abutment) rows of the results are the sums of the
//! line codes as they are listed, so OL + OR always reads as the O row
//! (audit r24 ARCH-2304 on top of r23 MATH-2203). The job here is one where
//! the rounded raw total differs from that sum (audit r25 TEST-2402, mutant
//! Q1: `line_group_totals` returning the rounded raw total).

use tectora_core::Project;

/// The round-22 job `chim_mixed`: a gable 10 x 8 m at 30 / 50 degrees, a
/// 1 m chimney on the ridge. OL = OR = 10.2846 m raw, listed 10.28 each,
/// so the O row is 20.56; the raw verge total 20.5692 rounds to 20.57.
#[test]
fn the_o_row_is_the_sum_of_the_listed_codes_where_the_raw_total_rounds_otherwise() {
    let p: Project = serde_json::from_str(include_str!("support/chim_mixed.json")).unwrap();
    let v = tectora_core::report::calc(&p);
    let ol = v["codes"]["OL"].as_f64().unwrap();
    let or = v["codes"]["OR"].as_f64().unwrap();
    let raw = v["totals"]["verge_length"].as_f64().unwrap();
    assert!(
        ((raw * 100.0).round() / 100.0 - (ol + or)).abs() > 0.005,
        "a job where the two differ: raw {raw}, OL {ol} OR {or}"
    );
    let o = v["code_groups"]["O"].as_f64().unwrap();
    assert!(
        (o - (ol + or)).abs() < 1e-9,
        "O row {o}, OL + OR {}",
        ol + or
    );
}
