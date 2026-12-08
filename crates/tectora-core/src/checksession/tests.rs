//! The check session's rules as pure functions (plan test plan,
//! `checksession/` units): start, report, finish with every refusal code
//! and every derived finding at and beside its tolerance, cancel, expiry,
//! the rounds, Accept and Revert all, limits and trims with the counters
//! kept, the target snapshot and its state, reading the file.

use super::*;
use crate::model::{Evidence, EvidenceSheet, Project, Reading, ReadingKind, SheetRole};

const MIN: u64 = 60_000;
const T0: u64 = 1_800_000_000_000;

/// The gable example with a roof plan at 1:100 and reading 7 (eave
/// height 3.0 m of wall 0) and an unsure reading 8 (overhang).
fn job() -> Project {
    let mut p = crate::examples::find("gable").unwrap().project();
    p.evidence = Some(Evidence {
        sheets: vec![EvidenceSheet {
            file: "roofplan.pdf".into(),
            page: 0,
            role: SheetRole::RoofPlan,
            title: String::new(),
            scale: Some(100.0),
            origin_sheet_mm: None,
        }],
        readings: vec![
            reading(7, ReadingKind::EaveHeight, 3.0, false),
            reading(8, ReadingKind::Overhang, 0.5, true),
        ],
        next_reading_id: 9,
    });
    p
}

fn reading(id: u32, kind: ReadingKind, value: f64, unsure: bool) -> Reading {
    Reading {
        id,
        kind,
        value,
        text: format!("{value}"),
        sheet: Some(0),
        at_sheet_mm: Some([100.0, 200.0]),
        part: Some(0),
        wall: Some(0),
        pitch_deg: None,
        unsure,
        note: String::new(),
    }
}

fn started(file: &mut CheckFile, now: u64) -> OpenCheck {
    file.start(
        "job",
        now,
        "Claude (check)",
        "Checking",
        "d".into(),
        "e".into(),
    )
    .unwrap()
}

fn finding(item: ChecklistItem, target: FindingTarget) -> NewFinding {
    NewFinding {
        severity: Severity::Error,
        checklist: item,
        summary: "The overhang differs.".into(),
        detail: String::new(),
        about: None,
        target,
        drawing: None,
        expected: Some(0.8),
        actual: Some(0.5),
        unit: Some(Unit::M),
    }
}

fn wall(part: usize, wall: usize) -> FindingTarget {
    FindingTarget {
        part: Some(part),
        wall: Some(wall),
        ..FindingTarget::default()
    }
}

/// Answers that pass: every item ok with a note (items in `findings`
/// answered finding), two dimensions at 1:100, no objects counted, both
/// readings re-read at their values, every earlier finding `resolved`.
fn answers(
    file: &CheckFile,
    p: &Project,
    findings: &[ChecklistItem],
    resolved: bool,
) -> FinishInput {
    FinishInput {
        summary: "Checked".into(),
        checklist: CHECKLIST
            .iter()
            .map(|&item| ChecklistAnswer {
                item,
                result: if findings.contains(&item) {
                    AnswerResult::Finding
                } else {
                    AnswerResult::Ok
                },
                note: format!("{} looked at", item.code()),
                sheet: None,
                dimensions: if item == ChecklistItem::Scale {
                    vec![
                        Dimension {
                            written_m: 10.0,
                            sheet_mm: 100.0,
                        },
                        Dimension {
                            written_m: 8.0,
                            sheet_mm: 80.0,
                        },
                    ]
                } else {
                    Vec::new()
                },
                counted: (item == ChecklistItem::Counts).then_some(Counted {
                    dormers: p.dormers.len() as u32,
                    windows: p.windows.len() as u32,
                    chimneys: p.chimneys.len() as u32,
                }),
            })
            .collect(),
        readings: p
            .evidence
            .as_ref()
            .unwrap()
            .readings
            .iter()
            .map(|r| Reread {
                id: r.id,
                value: Some(r.value),
                text: r.text.clone(),
                cannot_read: false,
                note: String::new(),
            })
            .collect(),
        rechecked: file
            .earlier_findings()
            .iter()
            .map(|f| RecheckAnswer {
                finding: f.id,
                resolved,
                note: "looked again".into(),
            })
            .collect(),
    }
}

/// One whole check at `now` with a finding on the overhang of wall 0;
/// earlier findings stay open.
fn check_with_finding(file: &mut CheckFile, p: &Project, now: u64) -> FinishOutcome {
    let o = started(file, now);
    file.report(
        now,
        &o.check_id,
        finding(ChecklistItem::Overhang, wall(0, 0)),
        p,
    )
    .unwrap();
    let a = answers(file, p, &[ChecklistItem::Overhang], false);
    file.finish(now, &o.check_id, a, p, false).unwrap()
}

// ------------------------------------------------------------- start

#[test]
fn a_started_check_has_a_handle_with_its_number_and_eight_hex_digits() {
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let (seq, hex) = o.check_id.split_once('-').unwrap();
    assert_eq!(seq, "c1");
    assert!(hex.len() == 8 && hex.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(f.next_check, 2);
    assert_eq!(f.locate(&o.check_id), Located::Open);
    assert_eq!(f.events.last().unwrap().kind, EventKind::CheckStarted);
}

#[test]
fn a_second_start_is_refused_check_open_and_a_handed_over_cycle_fix_rounds_used() {
    let mut f = CheckFile::default();
    started(&mut f, T0);
    let e = f
        .start(
            "job",
            T0 + MIN,
            "Codex (check)",
            "Again",
            String::new(),
            String::new(),
        )
        .unwrap_err();
    assert_eq!(e.code, "check_open");
    assert!(e.detail.contains("Claude (check)") && e.detail.contains("cancel_check"));
    let mut f = CheckFile::default();
    f.cycle.handed_over = true;
    let e = f
        .start(
            "job",
            T0,
            "Claude (check)",
            "Check",
            String::new(),
            String::new(),
        )
        .unwrap_err();
    assert_eq!(e.code, "fix_rounds_used");
}

// ------------------------------------------------------------ report

#[test]
fn a_finding_gets_a_rising_id_and_a_snapshot_and_a_bad_target_saves_nothing() {
    let p = job();
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let a = f
        .report(
            T0,
            &o.check_id,
            finding(ChecklistItem::Overhang, wall(0, 1)),
            &p,
        )
        .unwrap();
    assert_eq!(a.id, 1);
    assert!(a.target.was.wall.is_some() && a.target.was.wall_def.is_some());
    let before = f.clone();
    for t in [
        wall(0, 99),
        FindingTarget {
            part: Some(5),
            ..FindingTarget::default()
        },
        FindingTarget {
            reading: Some(99),
            ..FindingTarget::default()
        },
        FindingTarget {
            sheet: Some(3),
            ..FindingTarget::default()
        },
        FindingTarget {
            object: Some(ObjectTarget {
                kind: ObjectKind::Chimney,
                index: 0,
            }),
            ..FindingTarget::default()
        },
    ] {
        let e = f
            .report(T0, &o.check_id, finding(ChecklistItem::Outline, t), &p)
            .unwrap_err();
        assert_eq!(e.code, "finding_target");
    }
    assert_eq!(f, before, "a refused finding changes nothing");
    let b = f
        .report(
            T0,
            &o.check_id,
            finding(
                ChecklistItem::Readings,
                FindingTarget {
                    reading: Some(7),
                    ..FindingTarget::default()
                },
            ),
            &p,
        )
        .unwrap();
    assert_eq!(b.id, 2);
    assert_eq!(b.target.was.reading.as_ref().unwrap().value, 3.0);
}

#[test]
fn a_wall_without_a_part_is_a_wall_of_building_0() {
    let p = job();
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let t = FindingTarget {
        wall: Some(0),
        ..FindingTarget::default()
    };
    let a = f
        .report(T0, &o.check_id, finding(ChecklistItem::Overhang, t), &p)
        .unwrap();
    assert_eq!(a.target.part, Some(0));
}

#[test]
fn the_51st_finding_is_refused_and_a_closed_or_unknown_handle_too() {
    let p = job();
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    for _ in 0..MAX_FINDINGS_PER_CHECK {
        f.report(
            T0,
            &o.check_id,
            finding(ChecklistItem::Overhang, wall(0, 0)),
            &p,
        )
        .unwrap();
    }
    let e = f
        .report(
            T0,
            &o.check_id,
            finding(ChecklistItem::Overhang, wall(0, 0)),
            &p,
        )
        .unwrap_err();
    assert_eq!(e.code, "finding_limit");
    let e = f
        .report(
            T0,
            "c9-00000000",
            finding(ChecklistItem::Overhang, wall(0, 0)),
            &p,
        )
        .unwrap_err();
    assert_eq!(e.code, "check_unknown");
    f.cancel(T0, "Codex", "abandoned").unwrap();
    let e = f
        .report(
            T0,
            &o.check_id,
            finding(ChecklistItem::Overhang, wall(0, 0)),
            &p,
        )
        .unwrap_err();
    assert_eq!(e.code, "check_closed");
    assert!(e.detail.contains("cancelled"), "{e}");
}

#[test]
fn a_report_keeps_the_check_from_idling() {
    let p = job();
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    f.report(
        T0 + 20 * MIN,
        &o.check_id,
        finding(ChecklistItem::Overhang, wall(0, 0)),
        &p,
    )
    .unwrap();
    assert!(!f.expire(T0 + 45 * MIN), "called 25 minutes ago");
    assert!(f.expire(T0 + 51 * MIN), "called 31 minutes ago");
}

// ------------------------------------------------------------ finish

#[test]
fn finish_refuses_each_missing_answer_and_changes_nothing() {
    let p = job();
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    f.report(
        T0,
        &o.check_id,
        finding(ChecklistItem::Overhang, wall(0, 0)),
        &p,
    )
    .unwrap();
    let ok = |f: &CheckFile| answers(f, &p, &[ChecklistItem::Overhang], true);
    let item = |a: &mut FinishInput, i: ChecklistItem| -> usize {
        a.checklist.iter().position(|x| x.item == i).unwrap()
    };
    let mut cases: Vec<(FinishInput, &str)> = Vec::new();
    let mut a = ok(&f);
    a.checklist.retain(|x| x.item != ChecklistItem::RoofForm);
    cases.push((a, "checklist_incomplete"));
    let mut a = ok(&f);
    let i = item(&mut a, ChecklistItem::Outline);
    a.checklist[i].note = " \u{200b} ".into();
    cases.push((a, "checklist_incomplete"));
    let mut a = ok(&f);
    let i = item(&mut a, ChecklistItem::Overhang);
    a.checklist[i].result = AnswerResult::Ok;
    cases.push((a, "checklist_mismatch"));
    let mut a = ok(&f);
    let i = item(&mut a, ChecklistItem::Outline);
    a.checklist[i].result = AnswerResult::Finding;
    cases.push((a, "checklist_mismatch"));
    let mut a = ok(&f);
    let i = item(&mut a, ChecklistItem::Scale);
    a.checklist[i].dimensions.truncate(1);
    cases.push((a, "scale_evidence"));
    let mut a = ok(&f);
    let i = item(&mut a, ChecklistItem::Scale);
    a.checklist[i].dimensions[1].sheet_mm = -80.0;
    cases.push((a, "scale_evidence"));
    let mut a = ok(&f);
    let i = item(&mut a, ChecklistItem::Counts);
    a.checklist[i].counted = None;
    cases.push((a, "counts_missing"));
    let mut a = ok(&f);
    a.readings.retain(|r| r.id != 8);
    cases.push((a, "readings_unanswered"));
    let mut a = ok(&f);
    a.readings[0].value = None;
    a.readings[0].cannot_read = true;
    cases.push((a, "readings_unanswered"));
    let mut a = ok(&f);
    a.readings.push(Reread {
        id: 99,
        value: Some(1.0),
        text: String::new(),
        cannot_read: false,
        note: String::new(),
    });
    cases.push((a, "readings_unanswered"));
    let mut a = ok(&f);
    a.readings[0].value = Some(f64::NAN);
    cases.push((a, "out_of_range"));
    let mut a = ok(&f);
    let i = item(&mut a, ChecklistItem::Scale);
    a.checklist[i].dimensions[0].written_m = f64::INFINITY;
    cases.push((a, "out_of_range"));
    let mut a = ok(&f);
    a.rechecked.push(RecheckAnswer {
        finding: 999,
        resolved: true,
        note: String::new(),
    });
    cases.push((a, "finding_unknown"));
    let before = f.clone();
    for (a, code) in cases {
        let e = f.finish(T0, &o.check_id, a, &p, false).unwrap_err();
        assert_eq!(e.code, code, "{e}");
        assert_eq!(f, before, "{code}: nothing changes");
    }
}

#[test]
fn a_scale_answer_without_a_roof_plan_needs_no_dimensions() {
    let mut p = job();
    p.evidence.as_mut().unwrap().sheets[0].role = SheetRole::Section;
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut a = answers(&f, &p, &[], true);
    a.checklist[0].dimensions.clear();
    // Accepted (no `scale_evidence`); without a roof plan the scale is not
    // checked, so it ends incomplete (fix-m1 BUG-4; it read `passed`).
    assert_eq!(
        f.finish(T0, &o.check_id, a, &p, false).unwrap().result,
        "incomplete"
    );
}

/// The derived findings of a finish with `change` applied to passing
/// answers.
fn derived(change: impl FnOnce(&mut FinishInput)) -> Vec<Finding> {
    let p = job();
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut a = answers(&f, &p, &[], true);
    change(&mut a);
    f.finish(T0, &o.check_id, a, &p, false).unwrap().derived
}

#[test]
fn a_reread_value_is_compared_at_its_kinds_tolerance() {
    // Eave height: 0.02 m.
    assert!(derived(|a| a.readings[0].value = Some(3.019)).is_empty());
    let d = derived(|a| a.readings[0].value = Some(3.021));
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].code.as_deref(), Some("reading_mismatch"));
    assert_eq!(d[0].severity, Severity::Warning);
    assert_eq!(d[0].target.reading, Some(7));
    assert_eq!(d[0].expected, Some(3.021));
    assert_eq!(d[0].actual, Some(3.0));
    // A reading the checker cannot read makes none.
    assert!(
        derived(|a| {
            a.readings[0].value = None;
            a.readings[0].cannot_read = true;
            a.readings[0].note = "outlined text".into();
        })
        .is_empty()
    );
}

#[test]
fn the_measured_scale_is_compared_within_one_percent() {
    let dims = |a: &mut FinishInput, d: [(f64, f64); 2]| {
        a.checklist[0].dimensions = d
            .iter()
            .map(|&(written_m, sheet_mm)| Dimension {
                written_m,
                sheet_mm,
            })
            .collect();
    };
    // 1:100.5 and 1:99.6: within 1 % of 1:100 and of each other.
    assert!(derived(|a| dims(a, [(10.05, 100.0), (9.96, 100.0)])).is_empty());
    // 1:100.9 and 1:99.2: each within 1 % of 1:100, not of each other.
    assert_eq!(
        derived(|a| dims(a, [(10.09, 100.0), (9.92, 100.0)])).len(),
        1
    );
    // 1:101.5: off the evidence.
    let d = derived(|a| dims(a, [(10.15, 100.0), (10.15, 100.0)]));
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].code.as_deref(), Some("scale_mismatch"));
    assert_eq!(d[0].checklist, ChecklistItem::Scale);
    // 1:50 against 1:100: one finding, not one per dimension.
    assert_eq!(derived(|a| dims(a, [(5.0, 100.0), (4.0, 80.0)])).len(), 1);
}

#[test]
fn a_wrong_count_makes_one_finding_per_kind() {
    let d = derived(|a| {
        a.checklist[5].counted = Some(Counted {
            dormers: 2,
            windows: 1,
            chimneys: 0,
        });
    });
    assert_eq!(d.len(), 2);
    assert!(
        d.iter()
            .all(|f| f.code.as_deref() == Some("count_mismatch"))
    );
    assert_eq!(d[0].unit, Some(Unit::Count));
}

// ------------------------------------------------------------ rounds

#[test]
fn two_fix_rounds_then_the_job_is_handed_over() {
    let p = job();
    let mut f = CheckFile::default();
    let one = check_with_finding(&mut f, &p, T0);
    assert_eq!(one.result, "findings");
    assert_eq!(
        (one.cycle.fix_rounds_used, one.cycle.fix_rounds_left),
        (1, 1)
    );
    assert_eq!(one.next.code, "tell_user_fix");
    assert_eq!(f.gate(), Gate::Free);
    let two = check_with_finding(&mut f, &p, T0 + MIN);
    assert_eq!(
        (two.cycle.fix_rounds_used, two.cycle.fix_rounds_left),
        (2, 0)
    );
    assert_eq!(f.gate(), Gate::Free);
    let three = check_with_finding(&mut f, &p, T0 + 2 * MIN);
    assert!(three.cycle.handed_over);
    assert_eq!(three.cycle.fix_rounds_left, 0);
    assert_eq!(three.next.code, "tell_user_handed_over");
    assert_eq!(f.gate(), Gate::HandedOver);
    assert_eq!(three.findings_open, 3);
}

#[test]
fn a_recheck_that_resolves_everything_passes_and_resets_the_cycle() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    let o = started(&mut f, T0 + MIN);
    assert_eq!(f.earlier_findings().len(), 1);
    let a = answers(&f, &p, &[], true);
    let out = f.finish(T0 + MIN, &o.check_id, a, &p, false).unwrap();
    assert_eq!(out.result, "passed");
    assert_eq!(out.next.code, "tell_user_passed");
    assert_eq!(f.cycle.checks_finished, 0);
    assert!(f.findings.iter().all(|x| x.archived));
    assert_eq!(
        f.findings[0]
            .recheck
            .as_ref()
            .map(|r| (r.check, r.resolved)),
        Some((2, true))
    );
}

#[test]
fn a_finding_the_user_dismissed_is_not_open() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    f.findings[0].decision = Some(Decision {
        decision: DecisionKind::Dismissed,
        ts_ms: T0,
    });
    assert_eq!(f.open_findings().count(), 0);
    let o = started(&mut f, T0 + MIN);
    assert!(f.earlier_findings().is_empty());
    let a = answers(&f, &p, &[], true);
    assert_eq!(
        f.finish(T0 + MIN, &o.check_id, a, &p, false)
            .unwrap()
            .result,
        "passed"
    );
}

#[test]
fn cancelled_and_expired_checks_change_no_counter() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    let cycle = f.cycle.clone();
    let o = started(&mut f, T0 + MIN);
    f.report(
        T0 + MIN,
        &o.check_id,
        finding(ChecklistItem::Outline, wall(0, 1)),
        &p,
    )
    .unwrap();
    f.cancel(T0 + MIN, "Codex", "chat closed").unwrap();
    assert_eq!(f.cycle, cycle);
    let last = f.findings.last().unwrap();
    assert!(last.unfinished_check && !f.is_open_finding(last));
    assert_eq!(f.checks.last().unwrap().ended_by.as_deref(), Some("Codex"));
    started(&mut f, T0 + 2 * MIN);
    assert!(f.expire(T0 + 2 * MIN + CHECK_IDLE_MS));
    assert_eq!(f.cycle, cycle);
    assert_eq!(f.checks.last().unwrap().end, CheckEnd::Expired);
    assert_eq!(
        f.cancel(T0, "Codex", "none").unwrap_err().code,
        "check_none"
    );
}

#[test]
fn the_counters_survive_the_trim_of_the_lists() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    for i in 0..30 {
        let o = started(&mut f, T0 + i * MIN);
        f.report(
            T0 + i * MIN,
            &o.check_id,
            finding(ChecklistItem::Outline, wall(0, 0)),
            &p,
        )
        .unwrap();
        f.cancel(T0 + i * MIN, "Codex", "ended").unwrap();
    }
    assert_eq!(f.checks.len(), MAX_CHECKS_KEPT);
    assert_eq!(f.next_check, 32);
    assert_eq!(f.next_finding, 32);
    assert_eq!(f.cycle.checks_finished, 1);
    assert!(f.events.len() <= MAX_EVENTS);
    assert!(f.problem().is_none(), "{:?}", f.problem());
}

#[test]
fn the_trim_drops_archived_findings_first_and_never_the_open_checks() {
    let p = job();
    let mut f = CheckFile::default();
    let mut now = T0;
    while f.findings.len() < MAX_FINDINGS_KEPT {
        let o = started(&mut f, now);
        for _ in 0..40 {
            f.report(
                now,
                &o.check_id,
                finding(ChecklistItem::Outline, wall(0, 0)),
                &p,
            )
            .unwrap();
        }
        f.cancel(now, "Codex", "ended").unwrap();
        now += MIN;
    }
    f.findings[0].archived = true;
    let o = started(&mut f, now);
    for _ in 0..MAX_FINDINGS_PER_CHECK {
        f.report(
            now,
            &o.check_id,
            finding(ChecklistItem::Outline, wall(0, 0)),
            &p,
        )
        .unwrap();
    }
    assert_eq!(f.findings.len(), MAX_FINDINGS_KEPT);
    assert!(f.findings.iter().all(|x| !x.archived));
    let seq = f.open.as_ref().unwrap().seq;
    assert_eq!(
        f.findings.iter().filter(|x| x.check == seq).count(),
        MAX_FINDINGS_PER_CHECK
    );
}

// ---------------------------------------------------- the user's acts

#[test]
fn accept_resets_the_cycle_and_archives_but_keeps_an_open_check() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    check_with_finding(&mut f, &p, T0 + MIN);
    check_with_finding(&mut f, &p, T0 + 2 * MIN);
    assert_eq!(f.gate(), Gate::HandedOver);
    f.on_accept(T0 + 3 * MIN);
    assert_eq!(f.gate(), Gate::Free);
    assert_eq!(f.cycle.checks_finished, 0);
    assert!(f.findings.iter().all(|x| x.archived));
    let o = started(&mut f, T0 + 4 * MIN);
    f.report(
        T0 + 4 * MIN,
        &o.check_id,
        finding(ChecklistItem::Outline, wall(0, 0)),
        &p,
    )
    .unwrap();
    f.on_accept(T0 + 5 * MIN);
    assert!(f.open.is_some());
    assert!(
        !f.findings.last().unwrap().archived,
        "the open check's own finding"
    );
}

#[test]
fn revert_all_cancels_the_open_check_and_archives_every_finding() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    started(&mut f, T0 + MIN);
    f.on_revert_all(T0 + 2 * MIN);
    assert!(f.open.is_none());
    let last = f.checks.last().unwrap();
    assert_eq!(
        (last.end, last.ended_by.as_deref()),
        (CheckEnd::Cancelled, Some("user"))
    );
    assert!(f.findings.iter().all(|x| x.archived));
    assert_eq!(f.cycle.checks_finished, 0);
    assert_eq!(f.events.last().unwrap().kind, EventKind::RevertedAll);
}

// ------------------------------------------------------------ expiry

#[test]
fn an_open_check_expires_idle_old_or_ahead_of_the_clock() {
    let mk = |started_ms: u64, last_call_ms: u64| {
        let mut f = CheckFile::default();
        let mut o = started(&mut f, started_ms);
        o.last_call_ms = last_call_ms;
        f.open = Some(o);
        f
    };
    assert!(!mk(T0, T0).clone().expire(T0 + CHECK_IDLE_MS - 1));
    assert!(mk(T0, T0).clone().expire(T0 + CHECK_IDLE_MS));
    assert!(
        mk(T0, T0 + CHECK_MAX_MS - MIN)
            .clone()
            .expire(T0 + CHECK_MAX_MS)
    );
    let day = 24 * 60 * MIN;
    assert!(mk(T0 + day, T0 + day).clone().expire(T0));
    assert!(
        !mk(T0 + MIN, T0 + MIN).clone().expire(T0),
        "a minute ahead is a clock skew"
    );
    let o = mk(T0, T0 + 10 * MIN).open.unwrap();
    assert_eq!(CheckFile::expires_ms(&o), T0 + 40 * MIN);
}

// ----------------------------------------------------------- targets

#[test]
fn a_reading_that_got_its_id_again_is_changed_and_a_deleted_wall_gone() {
    let p = job();
    let mut t = FindingTarget {
        reading: Some(7),
        ..FindingTarget::default()
    };
    t.take_snapshot(&p).unwrap();
    assert_eq!(t.state(Some(&p)), TargetState::Same);
    let mut q = p.clone();
    q.evidence.as_mut().unwrap().readings[0] = reading(7, ReadingKind::EaveHeight, 3.4, false);
    assert_eq!(t.state(Some(&q)), TargetState::Changed);
    q.evidence = None;
    assert_eq!(t.state(Some(&q)), TargetState::Gone);
    let mut w = wall(0, 3);
    w.take_snapshot(&p).unwrap();
    let was = w.was.wall.unwrap();
    let mut q = p.clone();
    q.parts[0].edges.truncate(3);
    assert_eq!(w.state(Some(&q)), TargetState::Gone);
    assert_eq!(w.was.wall, Some(was), "the snapshot stays");
    let mut q = p.clone();
    q.parts[0].edges[3].overhang += 0.3;
    assert_eq!(w.state(Some(&q)), TargetState::Changed);
    assert_eq!(FindingTarget::default().state(Some(&p)), TargetState::None);
    assert_eq!(w.state(None), TargetState::Gone);
}

#[test]
fn a_sheet_and_an_object_resolve_by_what_they_were() {
    let mut p = job();
    p.windows.push(crate::model::RoofWindow {
        x: 1.0,
        y: 1.0,
        width: 0.8,
        height: 1.2,
    });
    let mut s = FindingTarget {
        sheet: Some(0),
        ..FindingTarget::default()
    };
    s.take_snapshot(&p).unwrap();
    let mut o = FindingTarget {
        object: Some(ObjectTarget {
            kind: ObjectKind::Window,
            index: 0,
        }),
        ..FindingTarget::default()
    };
    o.take_snapshot(&p).unwrap();
    assert_eq!(o.was.object_at, Some([1.0, 1.0]));
    let mut q = p.clone();
    q.evidence.as_mut().unwrap().sheets[0].page = 2;
    q.windows[0].x = 2.0;
    assert_eq!(s.state(Some(&q)), TargetState::Changed);
    assert_eq!(o.state(Some(&q)), TargetState::Changed);
    q.windows.clear();
    assert_eq!(o.state(Some(&q)), TargetState::Gone);
}

#[test]
fn a_confirmed_unsure_value_never_moves_to_a_reading_with_its_id_again() {
    let p = job();
    let mut f = CheckFile::default();
    f.unsure_confirmed.push(UnsureConfirmed::of(
        &p.evidence.as_ref().unwrap().readings[1],
        T0,
    ));
    let bytes = f.to_json().unwrap();
    let s = status("job", CheckFile::from_bytes(bytes.as_bytes()), Some(&p), T0);
    assert_eq!(s.unsure.len(), 1);
    assert!(s.unsure[0].confirmed);
    let mut q = p.clone();
    q.evidence.as_mut().unwrap().readings[1] = reading(8, ReadingKind::Overhang, 0.9, true);
    let s = status("job", CheckFile::from_bytes(bytes.as_bytes()), Some(&q), T0);
    assert!(!s.unsure[0].confirmed);
}

// --------------------------------------------------------- the file

#[test]
fn a_file_round_trips_and_reads_back_equal() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    started(&mut f, T0 + MIN);
    let text = f.to_json().unwrap();
    assert_eq!(
        CheckFile::from_bytes(text.as_bytes()),
        CheckRead::File(Box::new(f))
    );
}

#[test]
fn a_file_out_of_its_rules_reads_as_no_check() {
    let p = job();
    let mut good = CheckFile::default();
    check_with_finding(&mut good, &p, T0);
    started(&mut good, T0 + MIN);
    let bad = |change: &dyn Fn(&mut CheckFile)| {
        let mut f = good.clone();
        change(&mut f);
        let text = f.to_json().unwrap();
        assert!(matches!(
            CheckFile::from_bytes(text.as_bytes()),
            CheckRead::Bad(_)
        ));
    };
    bad(&|f| f.format = 0);
    bad(&|f| f.next_check = 0);
    bad(&|f| f.next_finding = 1);
    bad(&|f| f.open.as_mut().unwrap().seq = 99);
    bad(&|f| f.cycle.checks_finished = 50);
    bad(&|f| f.cycle.extra_rounds = MAX_EXTRA_ROUNDS + 1);
    bad(&|f| f.findings[0].summary = "x".repeat(600));
    bad(&|f| f.findings[0].expected = Some(1e300));
    bad(&|f| f.open.as_mut().unwrap().actor = "a".repeat(200));
    bad(&|f| f.events = vec![f.events[0].clone(); MAX_EVENTS_READ + 1]);
    assert!(matches!(
        CheckFile::from_bytes(b"{\"format\":7}"),
        CheckRead::Newer(7)
    ));
    assert!(matches!(CheckFile::from_bytes(b"[]"), CheckRead::Bad(_)));
    assert!(matches!(CheckFile::from_bytes(b""), CheckRead::Bad(_)));
}

#[test]
fn the_texts_of_a_file_are_cleaned_of_control_and_invisible_characters() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    f.findings[0].summary = "Over\u{202e}hang\u{0} wrong".into();
    f.findings[0].detail = "line one\nline\u{7} two".into();
    f.events[0].actor = "Claude\u{200b} (check)".into();
    let read = CheckFile::from_bytes(f.to_json().unwrap().as_bytes())
        .file()
        .unwrap();
    assert_eq!(read.findings[0].summary, "Overhang wrong");
    assert_eq!(read.findings[0].detail, "line one\nline two");
    assert_eq!(read.events[0].actor, "Claude (check)");
}

#[test]
fn a_reported_finding_has_its_texts_cleaned_and_cut() {
    let p = job();
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut nf = finding(ChecklistItem::Overhang, wall(0, 0));
    nf.summary = "Bad\u{202e} overhang".into();
    nf.detail = format!("a\u{1}b\n{}", "d".repeat(5000));
    let r = f.report(T0, &o.check_id, nf, &p).unwrap();
    assert_eq!(r.summary, "Bad overhang");
    assert!(r.detail.starts_with("ab\n"));
    assert_eq!(r.detail.chars().count(), MAX_DETAIL_CHARS);
}

#[test]
fn the_status_names_the_state_and_never_the_handle() {
    let p = job();
    let mut f = CheckFile::default();
    let none = status("job", CheckRead::Missing, Some(&p), T0);
    assert_eq!((none.state, none.next, none.file), ("none", "none", "none"));
    check_with_finding(&mut f, &p, T0);
    let s = status("job", CheckRead::File(Box::new(f.clone())), Some(&p), T0);
    assert_eq!(
        (s.state, s.next, s.findings_open),
        ("fix", "fix_and_recheck", 1)
    );
    let o = started(&mut f, T0 + MIN);
    let s = status(
        "job",
        CheckRead::File(Box::new(f.clone())),
        Some(&p),
        T0 + MIN,
    );
    assert_eq!((s.state, s.next), ("open", "wait"));
    let text = serde_json::to_string(&s).unwrap();
    assert!(!text.contains(&o.check_id));
    // Seen after the idle window, it shows as expired without a write.
    let s = status(
        "job",
        CheckRead::File(Box::new(f)),
        Some(&p),
        T0 + MIN + CHECK_IDLE_MS,
    );
    assert_eq!(s.last_check.unwrap().end, CheckEnd::Expired);
    let bad = status("job", CheckRead::Bad("x".into()), Some(&p), T0);
    assert_eq!((bad.state, bad.file), ("none", "damaged"));
}

// ------------------------------------------------ fix round 1 (fix-r1.md)

/// A text of `limit`'s bytes in the file: 4-byte characters, or `"` (two
/// bytes each in the file) when `quotes`.
fn at_limit(limit: TextLimit, quotes: bool) -> String {
    let (c, bytes) = if quotes { ('"', 2) } else { ('\u{1F3E0}', 4) };
    std::iter::repeat_n(c, (limit.bytes / bytes).min(limit.chars)).collect()
}

/// F1 (ARCH-001, TEST-001): a file with every list at its count limit and
/// every text at its byte limit (4-byte characters and escaped quotes),
/// every number with 17 digits, is below `MAX_CHECK_FILE` with a margin
/// and reads back as itself: whatever the rules let in fits.
#[test]
fn a_file_at_every_limit_fits_and_reads_back() {
    let num = -99_999.123_456_789_02;
    let digest = "f".repeat(MAX_HANDLE_CHARS);
    for quotes in [false, true] {
        let text = |l: TextLimit| at_limit(l, quotes);
        let open_check = |seq: u32, roof: bool| OpenCheck {
            seq,
            check_id: format!("c{seq}-{}", "a".repeat(MAX_HANDLE_CHARS - 12)),
            actor: text(ACTOR),
            started_ms: u64::MAX,
            last_call_ms: u64::MAX,
            design_digest: digest.clone(),
            evidence_digest: digest.clone(),
            files_digest: digest.clone(),
            findings_full: true,
            findings_capped: true,
            // fix-m2 NEW-2: set on the open check below (closed checks
            // carry none).
            session: String::new(),
            mode: None,
            summary: text(SUMMARY),
            roof_check: roof.then(|| StoredRoofCheck {
                status: text(CODE),
                counts: StoredCounts {
                    ok: u64::MAX,
                    warning: u64::MAX,
                    cannot_check: u64::MAX,
                    unsure: u64::MAX,
                },
                items: vec![
                    StoredItem {
                        code: text(CODE),
                        status: text(CODE),
                        detail: Some(text(ITEM_DETAIL)),
                        reason: Some(text(CODE)),
                    };
                    MAX_STORED_ITEMS
                ],
            }),
        };
        let reading_was = ReadingWas {
            kind: ReadingKind::AreaByPitch,
            value: num,
            text: text(READING_TEXT),
            part: Some(999_999),
            wall: Some(999_999),
        };
        let mut f = CheckFile {
            next_check: MAX_COUNTER,
            next_finding: MAX_COUNTER,
            cycle: Cycle {
                checks_finished: FIX_ROUNDS + 1,
                extra_rounds: 0,
                handed_over: true,
                since_ms: u64::MAX,
            },
            open: Some(open_check(MAX_COUNTER - 1, true)),
            ..CheckFile::default()
        };
        for i in 0..MAX_CHECKS_KEPT as u32 {
            f.checks.push(ClosedCheck {
                check: open_check(MAX_COUNTER - 100 + i, i + 1 == MAX_CHECKS_KEPT as u32),
                ended_ms: u64::MAX,
                end: CheckEnd::Finished,
                ended_by: Some(text(ACTOR)),
                design_changed: true,
                result: Some(FinishRecord {
                    passed: false,
                    incomplete: false,
                    summary: text(SUMMARY),
                    checklist: CHECKLIST
                        .iter()
                        .map(|&item| ChecklistAnswer {
                            item,
                            result: AnswerResult::CannotCheck,
                            note: text(NOTE),
                            sheet: Some(crate::model::MAX_EVIDENCE_SHEETS),
                            dimensions: if item == ChecklistItem::Scale {
                                vec![
                                    Dimension {
                                        written_m: num,
                                        sheet_mm: num,
                                    };
                                    MAX_DIMENSIONS
                                ]
                            } else {
                                Vec::new()
                            },
                            counted: Some(Counted {
                                dormers: MAX_COUNTED,
                                windows: MAX_COUNTED,
                                chimneys: MAX_COUNTED,
                            }),
                        })
                        .collect(),
                    readings_reread: u32::MAX,
                    readings_cannot_read: u32::MAX,
                    findings: u32::MAX,
                    missing_evidence: MISSING_EVIDENCE.iter().map(|m| m.to_string()).collect(),
                }),
            });
        }
        for i in 0..MAX_FINDINGS_KEPT as u32 {
            f.findings.push(Finding {
                id: MAX_COUNTER - 1000 + i,
                check: MAX_COUNTER - 1,
                ts_ms: u64::MAX,
                actor: text(ACTOR),
                source: FindingSource::Checker,
                checklist: ChecklistItem::EaveHeights,
                about: Some(text(CODE)),
                code: Some(text(CODE)),
                severity: Severity::Warning,
                summary: text(SUMMARY),
                detail: text(DETAIL),
                target: FindingTarget {
                    part: Some(999_999),
                    wall: Some(999_999),
                    object: Some(ObjectTarget {
                        kind: ObjectKind::Opening,
                        index: 999_999,
                    }),
                    reading: Some(u32::MAX),
                    sheet: Some(999_999),
                    was: TargetWas {
                        wall: Some([[num; 2]; 2]),
                        wall_def: Some(WallDef {
                            pitch_deg: num,
                            eave_height: num,
                            overhang: num,
                            gable: false,
                        }),
                        object_at: Some([num; 2]),
                        reading: Some(reading_was.clone()),
                        sheet: Some(SheetWas {
                            file: text(FILE_NAME),
                            page: crate::model::MAX_SHEET_PAGE,
                        }),
                    },
                },
                drawing: Some(DrawingRef {
                    file: text(FILE_NAME),
                    page: crate::model::MAX_SHEET_PAGE,
                    at_sheet_mm: Some([num; 2]),
                }),
                expected: Some(num),
                actual: Some(num),
                unit: Some(Unit::Count),
                decision: Some(Decision {
                    decision: DecisionKind::Confirmed,
                    ts_ms: u64::MAX,
                }),
                recheck: Some(Recheck {
                    check: u32::MAX,
                    resolved: false,
                    note: text(NOTE),
                }),
                archived: false,
                unfinished_check: false,
            });
        }
        f.findings.truncate(MAX_FINDINGS_PER_CHECK);
        // The rest of the 200 of closed checks (the open one has at most 50).
        for i in MAX_FINDINGS_PER_CHECK as u32..MAX_FINDINGS_KEPT as u32 {
            let mut x = f.findings[0].clone();
            x.id = MAX_COUNTER - 1000 + i;
            x.check = MAX_COUNTER - 100;
            f.findings.push(x);
        }
        f.unsure_confirmed = vec![
            UnsureConfirmed {
                reading: u32::MAX,
                was: reading_was.clone(),
                place: "f".repeat(16),
                ts_ms: u64::MAX,
            };
            crate::model::MAX_READINGS
        ];
        f.events = vec![
            CheckEvent {
                ts_ms: u64::MAX,
                actor: text(ACTOR),
                kind: EventKind::CheckCancelled,
                check: Some(u32::MAX),
                summary: text(SUMMARY),
            };
            MAX_EVENTS
        ];
        // fix-m1 BUG-5, fix-m2 NEW-4: the undos of Revert alls at their
        // largest (the writer keeps a list; the single record of fix-m1 is
        // only read).
        f.revert_undos = (0..MAX_REVERT_UNDOS as u32)
            .map(|k| RevertUndo {
                revert_ts_ms: u64::MAX - u64::from(k),
                at_ms: u64::MAX,
                findings: (0..MAX_UNDO_RANGES as u32)
                    .map(|i| [MAX_COUNTER - 2 - 2 * i; 2])
                    .collect(),
                cycle: Cycle {
                    checks_finished: FIX_ROUNDS + MAX_EXTRA_ROUNDS + 1,
                    extra_rounds: MAX_EXTRA_ROUNDS,
                    handed_over: true,
                    since_ms: u64::MAX,
                },
                lost: false,
            })
            .collect();
        f.undo_dropped_ts = Some(u64::MAX);
        f.undo_unrestored = true;
        // fix-m2 NEW-1: the job's creation.
        f.job_created_ms = Some(u64::MAX);
        // fix-m2 NEW-3: a cleared pass.
        f.cleared_pass = Some(MAX_COUNTER - 1);
        // fix-m2 NEW-2: the open check's session token.
        f.open.as_mut().unwrap().session = "f".repeat(SESSION_CHARS);
        assert_eq!(f.problem(), None, "quotes: {quotes}");
        let json = f.to_json().unwrap();
        eprintln!(
            "a check file at every limit (quotes: {quotes}): {} bytes of {MAX_CHECK_FILE}",
            json.len()
        );
        assert!(
            (json.len() as u64) < MAX_CHECK_FILE * 92 / 100,
            "{} bytes, more than 92 % of {MAX_CHECK_FILE}",
            json.len()
        );
        assert_eq!(
            CheckFile::from_bytes(json.as_bytes()),
            CheckRead::File(Box::new(f.clone()))
        );
        // auto-check AC 3: a mode on every check (the longest word) still
        // fits the same 92 % and reads back with its modes.
        let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
        v["open"]["mode"] = serde_json::json!("other_chat");
        for c in v["checks"].as_array_mut().unwrap() {
            c["mode"] = serde_json::json!("other_chat");
        }
        let moded_json = serde_json::to_string_pretty(&v).unwrap();
        eprintln!(
            "with a mode on every check (quotes: {quotes}): {} bytes of {MAX_CHECK_FILE}",
            moded_json.len()
        );
        assert!(
            (moded_json.len() as u64) < MAX_CHECK_FILE * 92 / 100,
            "{} bytes with modes, more than 92 % of {MAX_CHECK_FILE}",
            moded_json.len()
        );
        let back: serde_json::Value = serde_json::from_str(
            &CheckFile::from_bytes(moded_json.as_bytes())
                .file()
                .expect("a file with modes reads as a file")
                .to_json()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(back["open"]["mode"], "other_chat", "quotes: {quotes}");
        for c in back["checks"].as_array().unwrap() {
            assert_eq!(c["mode"], "other_chat", "quotes: {quotes}");
        }
        // fix-b1 K2: the reader also accepts the previous writer's 100
        // events; such a file still fits and reads back.
        let e = f.events[0].clone();
        f.events.resize(MAX_EVENTS_READ, e);
        assert_eq!(f.problem(), None, "quotes: {quotes}");
        let json = f.to_json().unwrap();
        assert!(
            (json.len() as u64) < MAX_CHECK_FILE,
            "{} bytes, more than {MAX_CHECK_FILE}",
            json.len()
        );
        assert_eq!(
            CheckFile::from_bytes(json.as_bytes()),
            CheckRead::File(Box::new(f))
        );
    }
}

/// F1: a reported finding's texts are cut to their bytes in the file
/// (4-byte characters), so the file still reads back.
#[test]
fn a_finding_of_4_byte_characters_is_cut_to_its_bytes_and_reads_back() {
    let p = job();
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut nf = finding(ChecklistItem::Overhang, wall(0, 0));
    let house = "\u{1F3E0}";
    nf.summary = house.repeat(2000);
    nf.detail = house.repeat(5000);
    nf.about = Some(house.repeat(64));
    nf.drawing = Some(DrawingRef {
        file: house.repeat(255),
        page: 1,
        at_sheet_mm: None,
    });
    let r = f.report(T0, &o.check_id, nf, &p).unwrap();
    assert!(json_len(&r.summary) <= SUMMARY.bytes && !r.summary.is_empty());
    assert!(json_len(&r.detail) <= DETAIL.bytes && !r.detail.is_empty());
    assert!(json_len(r.about.as_deref().unwrap()) <= CODE.bytes);
    assert!(json_len(&r.drawing.as_ref().unwrap().file) <= FILE_NAME.bytes);
    assert!(matches!(
        CheckFile::from_bytes(f.to_json().unwrap().as_bytes()),
        CheckRead::File(_)
    ));
}

/// F1 (BUG-001, ERR-001): a slip in `sheet_mm` gives a scale of
/// 1:200000; the finding keeps it in its summary, not as a number the
/// file refuses, and the file reads back with the round counted.
#[test]
fn a_scale_far_out_of_range_is_named_and_the_file_reads_back() {
    let p = job();
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut a = answers(&f, &p, &[], true);
    a.checklist[0].dimensions = vec![
        Dimension {
            written_m: 100.0,
            sheet_mm: 0.5,
        },
        Dimension {
            written_m: 10.0,
            sheet_mm: 100.0,
        },
    ];
    let out = f.finish(T0, &o.check_id, a, &p, false).unwrap();
    assert_eq!(out.result, "findings");
    let d = &out.derived[0];
    assert_eq!(d.code.as_deref(), Some("scale_mismatch"));
    assert!(d.summary.contains("1:200000"), "{}", d.summary);
    assert_eq!(d.expected, Some(100.0));
    assert_eq!(d.actual, None, "1:200000 is out of the stored range");
    let read = CheckFile::from_bytes(f.to_json().unwrap().as_bytes())
        .file()
        .expect("the file reads back");
    assert_eq!(read.cycle.checks_finished, 1);
    assert_eq!(read.open_findings().count(), 1);
}

/// F1 (ERR-001): a job reading kept and flagged out of its range (300 000)
/// makes a finding on it and a reading mismatch that the file still reads
/// back, and the snapshot compares the same way afterwards.
#[test]
fn a_reading_out_of_its_range_does_not_poison_the_file() {
    let mut p = job();
    p.evidence.as_mut().unwrap().readings[0].value = 300_000.0;
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let r = f
        .report(
            T0,
            &o.check_id,
            finding(
                ChecklistItem::Readings,
                FindingTarget {
                    reading: Some(7),
                    ..FindingTarget::default()
                },
            ),
            &p,
        )
        .unwrap();
    assert_eq!(r.target.state(Some(&p)), TargetState::Same);
    let mut a = answers(&f, &p, &[ChecklistItem::Readings], true);
    a.readings[0].value = Some(3.0);
    let out = f.finish(T0, &o.check_id, a, &p, false).unwrap();
    let m = out
        .derived
        .iter()
        .find(|d| d.code.as_deref() == Some("reading_mismatch"))
        .unwrap();
    assert_eq!(m.expected, Some(3.0));
    assert_eq!(m.actual, None);
    assert!(m.summary.contains("300000"), "{}", m.summary);
    let read = CheckFile::from_bytes(f.to_json().unwrap().as_bytes())
        .file()
        .expect("the file reads back");
    assert_eq!(read.open_findings().count(), 2);
}

/// The job of `trim_open.py` (BUG-004): 60 readings of the roof area.
fn job_with_60_readings() -> Project {
    let mut p = job();
    let e = p.evidence.as_mut().unwrap();
    e.readings = (1..=60)
        .map(|id| reading(id, ReadingKind::RoofArea, 100.0, false))
        .collect();
    e.next_reading_id = 61;
    p
}

/// One check of `trim_open.py`: as many findings as the file takes (up to
/// 50), every count and every reading off, every earlier finding still
/// open. Returns the finish's outcome and the ids reported.
fn full_check(f: &mut CheckFile, p: &Project, now: u64) -> FinishOutcome {
    let o = f
        .start(
            "job",
            now,
            "Claude (check)",
            "Checking",
            format!("d{now}"),
            "e".into(),
        )
        .unwrap();
    for _ in 0..MAX_FINDINGS_PER_CHECK {
        match f.report(
            now,
            &o.check_id,
            finding(ChecklistItem::Outline, wall(0, 0)),
            p,
        ) {
            Ok(_) => {}
            Err(e) => {
                assert_eq!(e.code, "finding_limit");
                break;
            }
        }
    }
    let mut a = answers(f, p, &[ChecklistItem::Outline], false);
    a.checklist[5].counted = Some(Counted {
        dormers: 9,
        windows: 9,
        chimneys: 9,
    });
    for r in &mut a.readings {
        r.value = Some(200.0);
    }
    f.finish(now, &o.check_id, a, p, false).unwrap()
}

/// F3 (BUG-004): open findings are never dropped: when the file holds as
/// many open findings as it keeps, a report is refused `finding_limit`,
/// a finish stores what fits and counts the rest, and `findings_open`
/// is what the file holds.
#[test]
fn open_findings_are_never_trimmed_and_a_full_file_refuses_more() {
    let p = job_with_60_readings();
    let mut f = CheckFile::default();
    let one = full_check(&mut f, &p, T0);
    assert_eq!(one.derived.len(), MAX_DERIVED - 1, "no scale finding");
    let first_ids: Vec<u32> = f.open_findings().map(|x| x.id).collect();
    assert_eq!(first_ids.len(), one.findings_open);
    let two = full_check(&mut f, &p, T0 + MIN);
    assert_eq!(two.findings_open, f.open_findings().count());
    assert!(f.findings.len() <= MAX_FINDINGS_KEPT);
    for id in &first_ids {
        assert!(
            f.findings
                .iter()
                .any(|x| x.id == *id && f.is_open_finding(x)),
            "finding {id} of the first check was dropped"
        );
    }
    // A third check takes no finding at all, and its finish stores what
    // fits, the rest counted.
    let o = started(&mut f, T0 + 2 * MIN);
    let e = f
        .report(
            T0 + 2 * MIN,
            &o.check_id,
            finding(ChecklistItem::Outline, wall(0, 0)),
            &p,
        )
        .unwrap_err();
    assert_eq!(e.code, "finding_limit");
    let mut a = answers(&f, &p, &[], false);
    for r in &mut a.readings {
        r.value = Some(200.0);
    }
    let three = f.finish(T0 + 2 * MIN, &o.check_id, a, &p, false).unwrap();
    assert_eq!(three.findings_open, f.open_findings().count());
    assert_eq!(
        three.derived.len() + three.derived_left_out,
        MAX_READING_MISMATCHES
    );
    assert!(f.problem().is_none(), "{:?}", f.problem());
    assert!(f.findings.len() <= MAX_FINDINGS_KEPT);
}

/// F4 (BUG-005): nothing open, but a measurable item not checked: the
/// result is `incomplete`, no round is used, the cycle is not reset, and
/// the status says so.
#[test]
fn a_check_that_could_not_measure_is_incomplete_not_passed() {
    let p = job();
    for item in [
        ChecklistItem::Scale,
        ChecklistItem::Counts,
        ChecklistItem::Readings,
    ] {
        let mut f = CheckFile::default();
        let o = started(&mut f, T0);
        let mut a = answers(&f, &p, &[], true);
        let x = a.checklist.iter_mut().find(|x| x.item == item).unwrap();
        x.result = AnswerResult::CannotCheck;
        let out = f.finish(T0, &o.check_id, a, &p, false).unwrap();
        assert_eq!(out.result, "incomplete", "{item:?}");
        assert_eq!(out.next.code, "tell_user_incomplete");
        assert!(out.next.text.contains(item.code()), "{}", out.next.text);
        assert_eq!(f.cycle.checks_finished, 0);
        let r = f.checks.last().unwrap().result.as_ref().unwrap();
        assert!(r.incomplete && !r.passed);
        let s = status("job", CheckRead::File(Box::new(f.clone())), Some(&p), T0);
        assert_eq!((s.state, s.next), ("incomplete", "check_again"));
    }
    // Without a roof plan the scale cannot be measured: it does not pass
    // either (fix-m1 BUG-4; it read `passed`).
    let mut q = p.clone();
    q.evidence.as_mut().unwrap().sheets[0].role = SheetRole::Section;
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut a = answers(&f, &q, &[], true);
    a.checklist[0].result = AnswerResult::CannotCheck;
    assert_eq!(
        f.finish(T0, &o.check_id, a, &q, false).unwrap().result,
        "incomplete"
    );
}

/// F4: an incomplete re-check resolves nothing: the earlier finding stays
/// open and the round it used stays used.
#[test]
fn an_incomplete_recheck_leaves_earlier_findings_open() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    let o = started(&mut f, T0 + MIN);
    let mut a = answers(&f, &p, &[], true);
    a.checklist[5].result = AnswerResult::CannotCheck;
    let out = f.finish(T0 + MIN, &o.check_id, a, &p, false).unwrap();
    assert_eq!(out.result, "incomplete");
    assert_eq!(out.findings_open, 1);
    assert_eq!(f.cycle.checks_finished, 1);
    assert!(f.findings[0].recheck.is_none());
    assert!(f.is_open_finding(&f.findings[0]));
}

/// F4 (BUG-005): `resolved: true` needs a note, and a finding whose
/// target and job did not change since it was found cannot be resolved.
#[test]
fn a_finding_is_resolved_only_with_a_note_and_a_changed_job() {
    let p = job();
    let mut f = CheckFile::default();
    let start = |f: &mut CheckFile, p: &Project, now: u64| {
        f.start(
            "job",
            now,
            "Claude (check)",
            "Checking",
            crate::snapshot::input_digest(p),
            evidence_digest(p),
        )
        .unwrap()
    };
    let o = start(&mut f, &p, T0);
    f.report(
        T0,
        &o.check_id,
        finding(ChecklistItem::Overhang, wall(0, 0)),
        &p,
    )
    .unwrap();
    let a = answers(&f, &p, &[ChecklistItem::Overhang], false);
    f.finish(T0, &o.check_id, a, &p, false).unwrap();
    let o = start(&mut f, &p, T0 + MIN);
    let mut a = answers(&f, &p, &[], true);
    a.rechecked[0].note = " ".into();
    let e = f
        .finish(T0 + MIN, &o.check_id, a.clone(), &p, false)
        .unwrap_err();
    assert_eq!(e.code, "findings_unanswered");
    a.rechecked[0].note = "looked again".into();
    let e = f
        .finish(T0 + MIN, &o.check_id, a.clone(), &p, false)
        .unwrap_err();
    assert_eq!(e.code, "finding_unchanged");
    assert!(e.detail.contains('1'), "{}", e.detail);
    // Another wall changed: the job changed, the target is the same.
    let mut q = p.clone();
    q.parts[0].edges[1].pitch_deg += 1.0;
    let out = f
        .finish(T0 + MIN, &o.check_id, a.clone(), &q, false)
        .unwrap();
    assert_eq!(out.result, "passed");
}

/// F4: a check whose only findings are notes passes; a note is never an
/// open finding.
#[test]
fn a_note_is_not_an_open_finding() {
    let p = job();
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut nf = finding(ChecklistItem::Overhang, wall(0, 0));
    nf.severity = Severity::Note;
    f.report(T0, &o.check_id, nf, &p).unwrap();
    let a = answers(&f, &p, &[ChecklistItem::Overhang], true);
    let out = f.finish(T0, &o.check_id, a, &p, false).unwrap();
    assert_eq!(out.result, "passed");
    assert_eq!(out.findings_open, 0);
    assert_eq!(f.cycle.checks_finished, 0);
}

/// F5 (ERR-002): the user's own edit ends a hand-over as Accept does, and
/// changes nothing otherwise.
#[test]
fn the_users_edit_takes_a_handed_over_job_over() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    assert!(!f.on_user_edit(T0 + MIN), "not handed over: nothing");
    assert_eq!(f.cycle.checks_finished, 1);
    check_with_finding(&mut f, &p, T0 + MIN);
    check_with_finding(&mut f, &p, T0 + 2 * MIN);
    assert_eq!(f.gate(), Gate::HandedOver);
    assert!(f.on_user_edit(T0 + 3 * MIN));
    assert_eq!(f.gate(), Gate::Free);
    assert_eq!(f.cycle.checks_finished, 0);
    assert_eq!(f.open_findings().count(), 0);
    assert_eq!(f.events.last().unwrap().kind, EventKind::UserEdited);
}

/// F7 (ARCH-002): the builder refused `check_open` is told to wait or ask
/// the user, and to cancel only when the user says so.
#[test]
fn the_check_open_refusal_does_not_invite_a_cancel() {
    let t = check_open_text("Codex (check)", 3);
    assert!(t.contains("ask the user") && t.contains("get_check"), "{t}");
    assert!(
        t.contains("cancel_check only when the user tells you"),
        "{t}"
    );
    assert!(!t.contains("if the check was abandoned"), "{t}");
}

/// fix-r1 F5 (BUG-4): the refusal agrees with guide step 6 (e) and
/// `cancel_check`: cancel when the user says the check was abandoned, or
/// once when the checker subagent the builder started has ended with the
/// check still open.
#[test]
fn the_check_open_refusal_allows_the_one_cancel_after_the_builders_subagent_ended() {
    let t = check_open_text("Codex (check)", 3);
    assert!(
        t.contains(
            "Call cancel_check only when the user tells you the check was abandoned, or once when the checker subagent you started has ended and the check is still open"
        ),
        "{t}"
    );
}

/// F8 (TEST-003): either stamp far ahead of the clock expires the check
/// alone, and a last call within the idle window ahead does not.
#[test]
fn each_stamp_ahead_of_the_clock_expires_the_check_alone() {
    let mk = |started_ms: u64, last_call_ms: u64| {
        let mut f = CheckFile::default();
        let mut o = started(&mut f, started_ms);
        o.last_call_ms = last_call_ms;
        f.open = Some(o);
        f
    };
    let day = 24 * 60 * MIN;
    assert!(mk(T0, T0 + day).expire(T0 + MIN), "last call a day ahead");
    assert!(mk(T0 + day, T0).expire(T0 + MIN), "start a day ahead");
    assert!(
        !mk(T0, T0 + CHECK_IDLE_MS).expire(T0),
        "a last call at the edge of the window is not ahead"
    );
}

/// F8 (BUG-006): the expiry refusal names the calls that keep a check
/// open, not "no call".
#[test]
fn the_expiry_refusal_says_which_calls_keep_a_check_open() {
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    assert!(f.expire(T0 + CHECK_IDLE_MS));
    let e = f.require_open(&o.check_id).unwrap_err();
    assert_eq!(e.code, "check_closed");
    assert!(e.detail.contains("report_finding or finish_check"), "{e}");
    assert!(!e.detail.contains("no check call"), "{e}");
}

/// F9 (BUG-008): a file without an open check whose counters reached
/// their limit is renumbered when it is read, so the next check starts.
#[test]
fn counters_at_their_limit_are_renumbered_when_no_check_is_open() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    let old = f.findings[0].id;
    let mut far = f.clone();
    far.next_check = MAX_COUNTER;
    far.next_finding = MAX_COUNTER;
    far.checks[0].check.seq = MAX_COUNTER - 1;
    far.findings[0].check = MAX_COUNTER - 1;
    far.findings[0].id = MAX_COUNTER - 1;
    for e in &mut far.events {
        e.check = Some(MAX_COUNTER - 1);
    }
    let mut read = CheckFile::from_bytes(far.to_json().unwrap().as_bytes())
        .file()
        .expect("the file reads");
    assert_eq!((read.next_check, read.next_finding), (2, 2));
    assert_eq!(read.checks[0].check.seq, 1);
    assert_eq!((read.findings[0].id, read.findings[0].check), (old, 1));
    assert!(read.problem().is_none());
    let o = started(&mut read, T0 + MIN);
    assert_eq!(o.seq, 2);
    assert_eq!(read.earlier_findings().len(), 1);
    // With a check open nothing is renumbered.
    let mut busy = far.clone();
    busy.open = Some(OpenCheck {
        seq: MAX_COUNTER - 1,
        ..o
    });
    busy.checks.clear();
    busy.findings.clear();
    busy.events.clear();
    let read = CheckFile::from_bytes(busy.to_json().unwrap().as_bytes())
        .file()
        .unwrap();
    assert_eq!(read.next_check, MAX_COUNTER);
}

/// F9 (TEST-002): the findings of a cancelled or an expired check are not
/// open, are not earlier findings of the next check, and use no round.
#[test]
fn the_findings_of_a_cancelled_or_expired_check_do_not_count() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    for (n, end) in [(1u64, CheckEnd::Cancelled), (2, CheckEnd::Expired)] {
        let now = T0 + n * MIN;
        let o = started(&mut f, now);
        f.report(
            now,
            &o.check_id,
            finding(ChecklistItem::Outline, wall(0, 1)),
            &p,
        )
        .unwrap();
        match end {
            CheckEnd::Cancelled => {
                f.cancel(now, "Codex", "chat closed").unwrap();
            }
            _ => assert!(f.expire(now + CHECK_IDLE_MS)),
        }
        let last = f.findings.last().unwrap();
        assert!(last.unfinished_check, "{end:?}");
        assert!(!f.is_open_finding(last), "{end:?}");
        assert_eq!(f.open_findings().count(), 1, "{end:?}");
        assert_eq!(f.cycle.checks_finished, 1, "{end:?}");
    }
    let o = started(&mut f, T0 + 10 * MIN);
    let earlier: Vec<u32> = f.earlier_findings().iter().map(|x| x.id).collect();
    assert_eq!(earlier, vec![f.findings[0].id]);
    let _ = o;
}

/// F9 (TEST-006): more than 50 reading mismatches: 50 listed, the last
/// says how many more; an area reading is in m2, a pitch in degrees.
#[test]
fn reading_mismatches_are_capped_and_carry_their_unit() {
    let p = job_with_60_readings();
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut a = answers(&f, &p, &[], true);
    for r in &mut a.readings {
        r.value = Some(102.0);
    }
    let d = f.finish(T0, &o.check_id, a, &p, false).unwrap().derived;
    assert_eq!(d.len(), MAX_READING_MISMATCHES);
    assert!(d[49].detail.contains("10 more"), "{}", d[49].detail);
    assert!(d.iter().all(|x| x.unit == Some(Unit::M2)));
    let mut q = job();
    q.evidence.as_mut().unwrap().readings[0] = reading(7, ReadingKind::Pitch, 40.0, false);
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut a = answers(&f, &q, &[], true);
    a.readings[0].value = Some(42.0);
    let d = f.finish(T0, &o.check_id, a, &q, false).unwrap().derived;
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].unit, Some(Unit::Deg));
}

// ------------------------------------------------ fix round 2 (fix-r2.md)

/// A check started on the job `p` as it is (its real digests).
fn started_on(f: &mut CheckFile, p: &Project, now: u64) -> OpenCheck {
    f.start(
        "job",
        now,
        "Claude (check)",
        "Checking",
        crate::snapshot::input_digest(p),
        evidence_digest(p),
    )
    .unwrap()
}

/// G4 (BUG-101): a measurable item answered `finding` with only notes of
/// it measured nothing: the check is `incomplete`, not passed; a warning
/// of the item is a real finding.
#[test]
fn a_measurable_item_backed_only_by_notes_is_not_checked() {
    let p = job();
    for item in [
        ChecklistItem::Scale,
        ChecklistItem::Counts,
        ChecklistItem::Readings,
    ] {
        for (severity, result) in [
            (Severity::Note, "incomplete"),
            (Severity::Warning, "findings"),
        ] {
            let mut f = CheckFile::default();
            let o = started(&mut f, T0);
            let mut nf = finding(item, FindingTarget::default());
            nf.severity = severity;
            f.report(T0, &o.check_id, nf, &p).unwrap();
            let a = answers(&f, &p, &[item], true);
            let out = f.finish(T0, &o.check_id, a, &p, false).unwrap();
            assert_eq!(out.result, result, "{item:?} {severity:?}");
            if result == "incomplete" {
                assert!(out.next.text.contains(item.code()), "{}", out.next.text);
            }
        }
    }
}

/// G5 (BUG-102): a finding without a target is not resolved by a check of
/// the unchanged job; a changed job resolves it.
#[test]
fn a_job_level_finding_is_not_resolved_on_an_unchanged_job() {
    let p = job();
    let mut f = CheckFile::default();
    let o = started_on(&mut f, &p, T0);
    f.report(
        T0,
        &o.check_id,
        finding(ChecklistItem::RoofForm, FindingTarget::default()),
        &p,
    )
    .unwrap();
    let a = answers(&f, &p, &[ChecklistItem::RoofForm], false);
    assert_eq!(
        f.finish(T0, &o.check_id, a, &p, false).unwrap().result,
        "findings"
    );
    let o = started_on(&mut f, &p, T0 + MIN);
    let a = answers(&f, &p, &[], true);
    let e = f
        .finish(T0 + MIN, &o.check_id, a.clone(), &p, false)
        .unwrap_err();
    assert_eq!(e.code, "finding_unchanged", "{e}");
    let mut q = p.clone();
    q.parts[0].edges[1].pitch_deg += 1.0;
    assert_eq!(
        f.finish(T0 + MIN, &o.check_id, a, &q, false)
            .unwrap()
            .result,
        "passed"
    );
}

/// G6 (BUG-103): a check whose report was refused `finding_limit` cannot
/// pass: it ends `incomplete`, tells the user to accept or revert, and
/// `get_check` says the same; the refusal does not promise that finishing
/// settles it.
#[test]
fn a_check_refused_a_finding_for_a_full_file_cannot_pass() {
    let p = job_with_60_readings();
    let mut f = CheckFile::default();
    full_check(&mut f, &p, T0);
    full_check(&mut f, &p, T0 + MIN);
    let mut q = p.clone();
    q.parts[0].edges[1].pitch_deg += 1.0;
    let now = T0 + 2 * MIN;
    let o = started(&mut f, now);
    let e = f
        .report(
            now,
            &o.check_id,
            finding(ChecklistItem::RoofForm, FindingTarget::default()),
            &q,
        )
        .unwrap_err();
    assert_eq!(e.code, "finding_limit");
    assert!(e.detail.contains("accept or revert"), "{e}");
    assert!(e.detail.contains("can no longer pass"), "{e}");
    assert!(!e.detail.contains("the user decides what is open"), "{e}");
    f.refused(now, &e);
    let a = answers(&f, &q, &[], true);
    let out = f.finish(now, &o.check_id, a, &q, false).unwrap();
    assert_eq!(out.result, "incomplete");
    assert_eq!(out.next.code, "tell_user_incomplete");
    assert!(
        out.next.text.contains("accept or revert"),
        "{}",
        out.next.text
    );
    let s = status("job", CheckRead::File(Box::new(f.clone())), Some(&q), now);
    assert_eq!((s.state, s.next), ("incomplete", "hand_to_user"));
    assert!(f.problem().is_none(), "{:?}", f.problem());
}

/// G6: the findings a finish resolves free their room for what it
/// derives.
#[test]
fn findings_a_finish_resolves_free_their_room() {
    let p = job_with_60_readings();
    let mut f = CheckFile::default();
    full_check(&mut f, &p, T0);
    full_check(&mut f, &p, T0 + MIN);
    let mut q = p.clone();
    q.parts[0].edges[1].pitch_deg += 1.0;
    let now = T0 + 2 * MIN;
    let o = started(&mut f, now);
    let mut a = answers(&f, &q, &[], true);
    for r in &mut a.readings {
        r.value = Some(200.0);
    }
    let out = f.finish(now, &o.check_id, a, &q, false).unwrap();
    assert_eq!(out.derived_left_out, 0);
    assert_eq!(out.derived.len(), MAX_READING_MISMATCHES);
    assert_eq!(out.findings_open, MAX_READING_MISMATCHES);
    assert!(f.problem().is_none(), "{:?}", f.problem());
    assert!(f.findings.len() <= MAX_FINDINGS_KEPT);
}

/// G8 (BUG-106): a reading whose building index is beyond the snapshot's
/// limits is snapshotted without it, matches itself, and its mismatch
/// never breaks the file.
#[test]
fn a_reading_index_beyond_the_snapshot_limits_does_not_break_the_file() {
    for part in [2_000_000usize, 4_000_000_000] {
        let mut p = job();
        p.evidence.as_mut().unwrap().readings[0].part = Some(part);
        let r = &p.evidence.as_ref().unwrap().readings[0];
        let was = ReadingWas::of(r);
        assert!(was.sane(), "{part}");
        assert!(was.matches(r), "{part}");
        let mut f = CheckFile::default();
        let o = started(&mut f, T0);
        let mut a = answers(&f, &p, &[], true);
        a.readings[0].value = Some(2.5);
        let out = f.finish(T0, &o.check_id, a, &p, false).unwrap();
        assert_eq!(out.derived.len(), 1);
        assert!(f.problem().is_none(), "{part}: {:?}", f.problem());
    }
}

/// fix-r2 "Also": an incomplete re-check after a fix round, and
/// `get_check`, tell the same next step.
#[test]
fn an_incomplete_recheck_and_get_check_agree_on_what_is_next() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    let o = started(&mut f, T0 + MIN);
    let mut a = answers(&f, &p, &[], true);
    a.checklist[5].result = AnswerResult::CannotCheck;
    let out = f.finish(T0 + MIN, &o.check_id, a, &p, false).unwrap();
    assert_eq!(out.next.code, "tell_user_incomplete");
    let s = status("job", CheckRead::File(Box::new(f)), Some(&p), T0 + MIN);
    assert_eq!((s.state, s.next), ("incomplete", "check_again"));
}

// ------------------------------------------------ fix round 3 (fix-r3.md)

/// H1 (ARCH-001): `readings` answered ok with every reading `cannot_read`
/// measured nothing: the check is `incomplete`; one re-read value is
/// enough.
#[test]
fn readings_answered_ok_with_no_value_reread_are_not_checked() {
    let p = job();
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut a = answers(&f, &p, &[], true);
    for r in &mut a.readings {
        r.value = None;
        r.cannot_read = true;
        r.note = "outlined text".into();
    }
    let out = f.finish(T0, &o.check_id, a, &p, false).unwrap();
    assert_eq!(out.result, "incomplete");
    assert!(out.next.text.contains("readings"), "{}", out.next.text);
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut a = answers(&f, &p, &[], true);
    a.readings[0].value = None;
    a.readings[0].cannot_read = true;
    a.readings[0].note = "outlined text".into();
    let out = f.finish(T0, &o.check_id, a, &p, false).unwrap();
    assert_eq!(out.result, "passed", "one value re-read");
}

/// H2 (ARCH-002): started-and-cancelled checks never trim the record of
/// the check an open finding was found by, so "resolved" on an unchanged
/// job stays refused; a missing record does not read as "changed".
#[test]
fn cancelled_checks_cannot_erase_what_a_finding_was_found_against() {
    let p = job();
    let mut f = CheckFile::default();
    let o = started_on(&mut f, &p, T0);
    f.report(
        T0,
        &o.check_id,
        finding(ChecklistItem::RoofForm, FindingTarget::default()),
        &p,
    )
    .unwrap();
    let a = answers(&f, &p, &[ChecklistItem::RoofForm], false);
    f.finish(T0, &o.check_id, a, &p, false).unwrap();
    for n in 1..=(MAX_CHECKS_KEPT as u64 + 2) {
        started_on(&mut f, &p, T0 + n * MIN);
        f.cancel(T0 + n * MIN, "Codex", "chat closed").unwrap();
    }
    assert!(f.checks.len() <= MAX_CHECKS_KEPT);
    assert!(f.problem().is_none(), "{:?}", f.problem());
    let now = T0 + 100 * MIN;
    let o = started_on(&mut f, &p, now);
    let a = answers(&f, &p, &[], true);
    let e = f
        .finish(now, &o.check_id, a.clone(), &p, false)
        .unwrap_err();
    assert_eq!(e.code, "finding_unchanged", "{e}");
    // Without its record (a file from elsewhere) the finding is not
    // resolved on an unchanged job either.
    let seq = f.findings[0].check;
    f.checks.retain(|c| c.check.seq != seq);
    let e = f.finish(now, &o.check_id, a, &p, false).unwrap_err();
    assert_eq!(e.code, "finding_unchanged", "{e}");
}

/// H3 (ARCH-003): the 50-per-check limit is not a full file: a check of
/// 50 notes whose 51st report was refused is `incomplete` with its own
/// text, `next: check_again`, and the file's flag stays unset.
#[test]
fn the_per_check_limit_is_not_a_full_findings_list() {
    let p = job();
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut note = finding(ChecklistItem::Overhang, wall(0, 0));
    note.severity = Severity::Note;
    for _ in 0..MAX_FINDINGS_PER_CHECK {
        f.report(T0, &o.check_id, note.clone(), &p).unwrap();
    }
    let e = f.report(T0, &o.check_id, note, &p).unwrap_err();
    assert_eq!(e.code, "finding_limit");
    assert!(!e.detail.contains("accept or revert"), "{e}");
    assert!(e.detail.contains("next check"), "{e}");
    f.refused(T0, &e);
    assert!(!f.open.as_ref().unwrap().findings_full);
    let a = answers(&f, &p, &[ChecklistItem::Overhang], true);
    let out = f.finish(T0, &o.check_id, a, &p, false).unwrap();
    assert_eq!(out.result, "incomplete");
    assert!(
        !out.next.text.contains("accept or revert"),
        "{}",
        out.next.text
    );
    assert!(!out.next.text.contains("list is full"), "{}", out.next.text);
    assert!(
        out.next.text.contains("check the job again"),
        "{}",
        out.next.text
    );
    let s = status("job", CheckRead::File(Box::new(f.clone())), Some(&p), T0);
    assert_eq!((s.state, s.next), ("incomplete", "check_again"));
    // With real findings open the check uses a round and says only that
    // the next check continues.
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    for _ in 0..MAX_FINDINGS_PER_CHECK {
        f.report(
            T0,
            &o.check_id,
            finding(ChecklistItem::Overhang, wall(0, 0)),
            &p,
        )
        .unwrap();
    }
    let e = f
        .report(
            T0,
            &o.check_id,
            finding(ChecklistItem::Overhang, wall(0, 0)),
            &p,
        )
        .unwrap_err();
    f.refused(T0, &e);
    let a = answers(&f, &p, &[ChecklistItem::Overhang], false);
    let out = f.finish(T0, &o.check_id, a, &p, false).unwrap();
    assert_eq!(out.next.code, "tell_user_fix");
    assert!(
        !out.next.text.contains("list was full"),
        "{}",
        out.next.text
    );
}

// ---------------------------------------------- the user's acts (PR B)

/// A notice marker is untrusted: only a small object with a known act
/// reads as a notice.
#[test]
fn a_notice_marker_reads_only_as_a_known_act_within_its_size() {
    let ok = br#"{"act":"reverted","at_ms":5}"#;
    assert_eq!(
        Notice::from_bytes(ok),
        Some(Notice {
            act: "reverted".into(),
            at_ms: 5
        })
    );
    for bad in [
        &br#"{"act":"deleted","at_ms":5}"#[..],
        br#"{"act":"accepted"}"#,
        br#"{"act":"saved","at_ms":-1}"#,
        br#"not json"#,
        b"",
    ] {
        assert_eq!(
            Notice::from_bytes(bad),
            None,
            "{}",
            String::from_utf8_lossy(bad)
        );
    }
    let mut big = br#"{"act":"saved","at_ms":5,"x":""#.to_vec();
    big.extend(std::iter::repeat_n(b'a', MAX_NOTICE_FILE as usize));
    big.extend(br#""}"#);
    assert_eq!(Notice::from_bytes(&big), None);
}

/// fix-b2 ARCH-001: the marker lists every lost act with its own time;
/// the single object of fix-b1 still reads as a list of one; a later act
/// drops only what it covers; anything out of shape reads as none.
#[test]
fn a_notice_marker_lists_every_lost_act_a_later_one_does_not_cover() {
    let n = |act: &str, at_ms| Notice {
        act: act.into(),
        at_ms,
    };
    assert_eq!(
        Notice::list_from_bytes(br#"{"act":"accepted","at_ms":5}"#),
        vec![n("accepted", 5)]
    );
    assert_eq!(
        Notice::list_from_bytes(br#"[{"act":"accepted","at_ms":9},{"act":"reverted","at_ms":5}]"#),
        vec![n("reverted", 5), n("accepted", 9)],
        "oldest first"
    );
    let nine = format!(
        "[{}]",
        [r#"{"act":"saved","at_ms":1}"#; MAX_NOTICES + 1].join(",")
    );
    for bad in [
        &br#"[]"#[..],
        br#"[{"act":"accepted","at_ms":1},{"act":"deleted","at_ms":2}]"#,
        br#"[{"act":"accepted"}]"#,
        nine.as_bytes(),
    ] {
        assert!(
            Notice::list_from_bytes(bad).is_empty(),
            "{}",
            String::from_utf8_lossy(bad)
        );
    }
    // A narrower act after a wider one is kept beside it ...
    let l = Notice::with_lost(&[n("reverted", 1)], n("accepted", 2));
    assert_eq!(l, vec![n("reverted", 1), n("accepted", 2)]);
    let l = Notice::with_lost(&l, n("saved", 3));
    assert_eq!(l, vec![n("reverted", 1), n("accepted", 2), n("saved", 3)]);
    assert_eq!(
        Notice::shown(&l),
        Some(n("reverted", 1)),
        "the widest shows"
    );
    // ... and a wider or equal one replaces what it covers.
    assert_eq!(
        Notice::with_lost(&l, n("accepted", 4)),
        vec![n("reverted", 1), n("accepted", 4)]
    );
    assert_eq!(
        Notice::with_lost(&l, n("reverted", 4)),
        vec![n("reverted", 4)]
    );
    // An act with an older time never drops a newer one.
    assert_eq!(
        Notice::with_lost(&[n("saved", 9)], n("reverted", 4)),
        vec![n("reverted", 4), n("saved", 9)]
    );
    let text = serde_json::to_string(&l).unwrap();
    assert!(text.len() as u64 <= MAX_NOTICE_FILE);
    assert_eq!(Notice::list_from_bytes(text.as_bytes()), l);
}

/// Allow another round only for a handed-over cycle, never past the
/// reader's limit, and every allowed file reads back.
#[test]
fn allowing_rounds_stops_at_the_limit_and_every_file_reads_back() {
    let mut f = CheckFile {
        next_check: 4,
        cycle: Cycle {
            checks_finished: FIX_ROUNDS + 1,
            handed_over: true,
            ..Cycle::default()
        },
        ..CheckFile::default()
    };
    for n in 1..=MAX_EXTRA_ROUNDS {
        f.allow_round(T0).unwrap();
        assert_eq!(f.cycle.extra_rounds, n);
        assert_eq!(f.allow_round(T0).unwrap_err().code, "not_handed_over");
        assert!(f.problem().is_none(), "{:?}", f.problem());
        // The next check with findings hands it over again.
        f.cycle.checks_finished += 1;
        f.cycle.handed_over = true;
    }
    let before = f.clone();
    assert_eq!(f.allow_round(T0).unwrap_err().code, "fix_round_limit");
    assert_eq!(f, before);
}

/// The user's End check repairs a lost Revert all even without an open
/// check: every finding archived, the cycle reset.
#[test]
fn end_check_after_a_lost_revert_all_applies_its_reset() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    assert!(f.open.is_none());
    assert_eq!(
        f.end_by_user(T0 + MIN, false).unwrap_err().code,
        "check_none"
    );
    f.end_by_user(T0 + MIN, true).unwrap();
    assert!(f.findings.iter().all(|x| x.archived));
    assert_eq!(f.cycle.checks_finished, 0);
    assert_eq!(f.events.last().unwrap().kind, EventKind::RevertedAll);
}

/// A decision on a finding of an ended cycle is refused and changes
/// nothing; Undo takes the answer back.
#[test]
fn a_decision_needs_a_finding_of_the_cycle() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    let id = f.findings[0].id;
    f.decide(T0, id, Some(DecisionKind::Dismissed)).unwrap();
    assert!(!f.is_open_finding(&f.findings[0]));
    f.decide(T0, id, None).unwrap();
    assert!(f.findings[0].decision.is_none());
    f.on_accept(T0 + MIN);
    let before = f.clone();
    assert_eq!(
        f.decide(T0, id, Some(DecisionKind::Confirmed))
            .unwrap_err()
            .code,
        "no_such_finding"
    );
    assert_eq!(f, before);
}

/// fix-b1 K2 (ARCH-002, TEST-007): the reader accepts what an earlier
/// writer of the same `FORMAT` wrote. PR A kept 100 events; a reader limit
/// of one format is never lowered below that. The next write trims the
/// list to what this writer keeps.
#[test]
fn a_file_at_the_previous_writers_limits_reads_as_a_file() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    started(&mut f, T0 + MIN);
    let e = f.events[0].clone();
    f.events = vec![e; 100];
    let json = f.to_json().unwrap();
    let CheckRead::File(mut read) = CheckFile::from_bytes(json.as_bytes()) else {
        panic!(
            "100 events of the previous writer read as {:?}",
            CheckFile::from_bytes(json.as_bytes())
        );
    };
    assert!(read.open.is_some(), "the open check stays");
    read.trim();
    assert_eq!(
        read.events.len(),
        MAX_EVENTS,
        "the writer keeps its own limit"
    );
    assert_eq!(read.problem(), None);
}

/// fix-b1 K3 (BUG-204): two findings with one id, or two checks with one
/// number, read as a damaged file (no check), never as a list the panel
/// and the plan cannot key.
#[test]
fn duplicate_finding_ids_or_check_numbers_read_as_no_check() {
    let p = job();
    let mut good = CheckFile::default();
    check_with_finding(&mut good, &p, T0);
    check_with_finding(&mut good, &p, T0 + MIN);
    started(&mut good, T0 + 2 * MIN);
    assert!(matches!(
        CheckFile::from_bytes(good.to_json().unwrap().as_bytes()),
        CheckRead::File(_)
    ));
    let bad = |what: &str, change: &dyn Fn(&mut CheckFile)| {
        let mut f = good.clone();
        change(&mut f);
        let r = CheckFile::from_bytes(f.to_json().unwrap().as_bytes());
        assert!(matches!(r, CheckRead::Bad(_)), "{what}: {r:?}");
    };
    bad("duplicate finding id", &|f| {
        let x = f.findings[0].clone();
        f.findings.push(x);
    });
    bad("duplicate closed check", &|f| {
        let x = f.checks[0].clone();
        f.checks.push(x);
    });
    bad("open check with a closed one's number", &|f| {
        f.open.as_mut().unwrap().seq = f.checks[0].check.seq;
    });
}

/// fix-b1 K4 (BUG-203): a confirmed value is the value the user saw: a
/// reading that keeps its id but changes its pitch group, sheet or sheet
/// position is no longer confirmed; one out of range is left out of the
/// snapshot and compared the same way.
#[test]
fn a_confirmation_is_not_carried_to_another_pitch_group_sheet_or_position() {
    let mut r = reading(1, ReadingKind::AreaByPitch, 40.0, true);
    r.pitch_deg = Some(35.0);
    let was = UnsureConfirmed::of(&r, T0);
    assert!(was.matches(&r));
    let changed = |f: &dyn Fn(&mut Reading)| {
        let mut x = r.clone();
        f(&mut x);
        x
    };
    assert!(
        !was.matches(&changed(&|x| x.pitch_deg = Some(45.0))),
        "pitch group"
    );
    assert!(
        !was.matches(&changed(&|x| x.pitch_deg = None)),
        "pitch group gone"
    );
    assert!(!was.matches(&changed(&|x| x.sheet = Some(1))), "sheet");
    assert!(
        !was.matches(&changed(&|x| x.at_sheet_mm = Some([100.0, 260.0]))),
        "position on the sheet"
    );
    let far = changed(&|x| {
        x.pitch_deg = Some(1e300);
        x.at_sheet_mm = Some([f64::MAX, 0.0]);
    });
    let far_was = UnsureConfirmed::of(&far, T0);
    assert!(far_was.sane(), "out of range is left out");
    assert!(far_was.matches(&far));
    // The unsure row shows the pitch group.
    let mut p = job();
    p.evidence = Some(Evidence {
        sheets: Vec::new(),
        readings: vec![r.clone()],
        next_reading_id: 2,
    });
    let st = status("j", CheckRead::Missing, Some(&p), T0);
    assert_eq!(st.unsure[0].pitch_deg, Some(35.0));
}

/// fix-b1 K9 (BUG-205): the `fix_rounds_used` refusal gives the cycle's
/// real number of rounds and names "allow another fix round" among the
/// user's ways out while the user may still allow one.
#[test]
fn the_fix_rounds_used_refusal_counts_the_cycles_rounds_and_names_allow() {
    let refusal = |extra: u32| {
        let mut f = CheckFile {
            cycle: Cycle {
                checks_finished: FIX_ROUNDS + extra + 1,
                extra_rounds: extra,
                handed_over: true,
                since_ms: 0,
            },
            ..CheckFile::default()
        };
        let e = f
            .start(
                "job",
                T0,
                "Claude (check)",
                "Checking",
                "d".into(),
                "e".into(),
            )
            .unwrap_err();
        assert_eq!(e.code, "fix_rounds_used");
        e.detail
    };
    let one_more = refusal(1);
    assert!(one_more.contains("the 3 fix rounds"), "{one_more}");
    assert!(one_more.contains("allow another fix round"), "{one_more}");
    let at_cap = refusal(MAX_EXTRA_ROUNDS);
    assert!(
        at_cap.contains(&format!("the {} fix rounds", FIX_ROUNDS + MAX_EXTRA_ROUNDS)),
        "{at_cap}"
    );
    assert!(!at_cap.contains("allow another fix round"), "{at_cap}");
}

/// fix-b1 K9 (UI-003): an expired check ends at its expiry time, the same
/// on every read, never "now".
#[test]
fn an_expired_check_ends_at_its_expiry_time_on_every_read() {
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let expiry = CheckFile::expires_ms(&o);
    let bytes = f.to_json().unwrap();
    let read = |now: u64| status("job", CheckFile::from_bytes(bytes.as_bytes()), None, now);
    let a = read(expiry + 3 * MIN);
    let b = read(expiry + 60 * MIN);
    let ended = |s: &CheckStatus| s.last_check.as_ref().unwrap().ended_ms;
    assert_eq!(ended(&a), expiry);
    assert_eq!(ended(&b), expiry);
    assert_eq!(a.events.last().unwrap().ts_ms, expiry);
}

/// fix-m2 NEW-2: only the chat that opened a check (the same client and
/// the same session token) cancels it at once; the same client name with
/// another token, or a check whose file recorded no token (an earlier
/// Tectora's), waits for the idle window. A token that is not one, or a
/// closed check that still carries one, makes the file damaged; the
/// token goes when the check closes.
#[test]
fn only_the_chat_that_opened_a_check_cancels_it_at_once() {
    let mine = "0123456789abcdef";
    let other = "fedcba9876543210";
    let mut f = CheckFile::default();
    started(&mut f, T0);
    f.open.as_mut().unwrap().session = mine.into();
    let e = f.cancel_by_ai(T0 + 1, "Claude", other, "x").unwrap_err();
    assert_eq!(e.code, "check_open", "{e}");
    let mut no_token = f.clone();
    no_token.open.as_mut().unwrap().session.clear();
    let e = no_token
        .cancel_by_ai(T0 + 1, "Claude", mine, "x")
        .unwrap_err();
    assert_eq!(e.code, "check_open", "{e}");
    assert!(
        no_token
            .cancel_by_ai(T0 + CANCEL_BY_OTHER_IDLE_MS, "Claude", mine, "x")
            .is_ok()
    );
    let mut bad = f.clone();
    bad.open.as_mut().unwrap().session = "not a token".into();
    assert!(matches!(
        CheckFile::from_bytes(bad.to_json().unwrap().as_bytes()),
        CheckRead::Bad(_)
    ));
    f.cancel_by_ai(T0 + 1, "Claude", mine, "x").unwrap();
    assert!(f.checks.last().unwrap().check.session.is_empty());
    assert!(f.to_json().unwrap().find(mine).is_none());
    let mut closed = f.clone();
    closed.checks[0].check.session = mine.into();
    assert!(matches!(
        CheckFile::from_bytes(closed.to_json().unwrap().as_bytes()),
        CheckRead::Bad(_)
    ));
}

/// fix-m2 NEW-4: the single Revert all record a file of fix-m1 holds
/// (`revert_undo`) still reads, moves into the list and is undone; the
/// writer writes only the list. A record that could not keep its
/// findings (`lost`) restores nothing and asks for a new check.
#[test]
fn a_revert_all_record_of_the_previous_writer_still_undoes() {
    let mut f = CheckFile::default();
    started(&mut f, T0);
    let p = job();
    f.report(
        T0 + 1,
        &f.open.clone().unwrap().check_id,
        finding(ChecklistItem::Overhang, wall(0, 0)),
        &p,
    )
    .unwrap();
    f.close(T0 + 2, CheckEnd::Finished, None, false, None);
    f.on_revert_all_undoable(T0 + 3, Some(42));
    let mut old = f.clone();
    old.revert_undo = old.revert_undos.pop();
    let json = old.to_json().unwrap();
    assert!(json.contains("\"revert_undo\""));
    let mut read = CheckFile::from_bytes(json.as_bytes()).file().unwrap();
    assert!(read.revert_undo.is_none());
    assert_eq!(read.revert_undos.len(), 1);
    assert!(!read.to_json().unwrap().contains("\"revert_undo\""));
    assert!(read.findings[0].archived);
    assert!(read.on_take_back(42));
    assert!(!read.findings[0].archived);
    // Lost: nothing comes back, the state asks for a new check.
    let mut lost = f.clone();
    lost.revert_undos[0].findings.clear();
    lost.revert_undos[0].lost = true;
    assert!(lost.on_take_back(42));
    assert!(lost.findings[0].archived);
    assert!(lost.undo_unrestored);
    let st = status("job", CheckRead::File(Box::new(lost)), Some(&p), T0 + 4);
    assert_eq!((st.state, st.next), ("none", "check_again"));
}

/// fix-m2 S4: the evidence digest is of the values (new reading ids are
/// the same evidence); a digest an earlier Tectora stored (with the ids)
/// still matches the same evidence, so no stored pass turns stale on
/// update.
#[test]
fn the_evidence_digest_ignores_reading_ids_and_still_reads_the_old_one() {
    let p = job();
    let mut q = p.clone();
    let e = q.evidence.as_mut().unwrap();
    for r in &mut e.readings {
        r.id += 100;
    }
    e.next_reading_id += 100;
    assert_eq!(evidence_digest(&p), evidence_digest(&q));
    assert!(evidence_matches(&legacy_evidence_digest(&p), &p));
    let mut o = started(&mut CheckFile::default(), T0);
    o.design_digest = crate::snapshot::input_digest(&p);
    o.evidence_digest = legacy_evidence_digest(&p);
    assert!(!design_changed(&o, &p));
    let mut r = p.clone();
    r.evidence.as_mut().unwrap().readings[0].value += 1.0;
    assert!(design_changed(&o, &r));
    assert!(!evidence_matches(&evidence_digest(&p), &r));
}

// ------------------------------------- auto-check: how a check was run
//
// Plan `target/work/auto-check/plan.md`, decision 3 and acceptance criteria
// 2 to 6. `start_check` takes an optional `mode` (`subagent`, `same_chat`,
// `other_chat`), kept as `OpenCheck.mode` in the check file (its own JSON
// key `mode`, left out when not stated, kept when the check closes). These
// tests set the mode in the file's JSON, so they compile before the field
// exists and fail because the mode is dropped on read.

/// The three modes `start_check` takes.
const MODES: [&str; 3] = ["subagent", "same_chat", "other_chat"];

/// `f` read back with `mode` set on its open check (as the store writes it
/// for `start_check` with that `mode`; none when `None`).
fn moded(f: &CheckFile, mode: Option<&str>) -> CheckFile {
    let mut v = serde_json::to_value(f).unwrap();
    assert!(v["open"].is_object(), "a check is open");
    if let Some(m) = mode {
        v["open"]["mode"] = serde_json::json!(m);
    }
    match CheckFile::from_bytes(&serde_json::to_vec(&v).unwrap()) {
        CheckRead::File(f) => *f,
        other => panic!("mode {mode:?}: {other:?}"),
    }
}

/// The file as written, as JSON.
fn written(f: &CheckFile) -> serde_json::Value {
    serde_json::from_str(&f.to_json().unwrap()).unwrap()
}

/// The status of `f` at `now` as `get_check` gives it, as JSON.
fn status_json(f: &CheckFile, p: &Project, now: u64) -> serde_json::Value {
    serde_json::to_value(status(
        "job",
        CheckRead::File(Box::new(f.clone())),
        Some(p),
        now,
    ))
    .unwrap()
}

/// Whether `v` has no `key`, or a `null` one.
fn absent(v: &serde_json::Value, key: &str) -> bool {
    v.get(key).is_none_or(serde_json::Value::is_null)
}

/// AC 2: a check started with a mode keeps it in the file while open and
/// after it closed: finished, cancelled or expired.
#[test]
fn a_checks_mode_is_kept_while_open_and_after_finish_cancel_and_expiry() {
    let p = job();
    for mode in MODES {
        // Open, and read back as written.
        let mut f = CheckFile::default();
        started_on(&mut f, &p, T0);
        let f = moded(&f, Some(mode));
        assert_eq!(written(&f)["open"]["mode"], mode, "open: {mode}");
        let again = CheckFile::from_bytes(f.to_json().unwrap().as_bytes())
            .file()
            .unwrap();
        assert_eq!(written(&again)["open"]["mode"], mode, "read back: {mode}");
        // Finished.
        let mut g = f.clone();
        let id = g.open.as_ref().unwrap().check_id.clone();
        let a = answers(&g, &p, &[], true);
        g.finish(T0 + MIN, &id, a, &p, false).unwrap();
        let w = written(&g);
        assert_eq!(w["checks"][0]["end"], "finished", "{w:#}");
        assert_eq!(w["checks"][0]["mode"], mode, "finished: {mode}");
        // Cancelled.
        let mut g = f.clone();
        g.cancel(T0 + MIN, "Claude", "The subagent ended").unwrap();
        let w = written(&g);
        assert_eq!(w["checks"][0]["end"], "cancelled", "{w:#}");
        assert_eq!(w["checks"][0]["mode"], mode, "cancelled: {mode}");
        // Expired.
        let mut g = f.clone();
        assert!(g.expire(T0 + CHECK_IDLE_MS + MIN));
        let w = written(&g);
        assert_eq!(w["checks"][0]["end"], "expired", "{w:#}");
        assert_eq!(w["checks"][0]["mode"], mode, "expired: {mode}");
    }
}

/// AC 2: a file written before this change (no `mode`) and one with a mode
/// word of a later Tectora read as valid files with no mode; nothing of the
/// unknown word is written back. Format stays 1.
#[test]
fn a_file_without_a_mode_or_with_an_unknown_mode_word_reads_as_a_file_with_none() {
    let p = job();
    let mut f = CheckFile::default();
    check_with_finding(&mut f, &p, T0);
    started_on(&mut f, &p, T0 + MIN);
    let old = f.to_json().unwrap();
    assert!(!old.contains("\"mode\""), "{old}");
    let read = CheckFile::from_bytes(old.as_bytes())
        .file()
        .expect("a file");
    assert_eq!(read.format, 1);
    assert!(absent(&written(&read)["open"], "mode"));
    for word in ["telepathy", "", "SUBAGENT"] {
        let mut v = written(&f);
        v["open"]["mode"] = serde_json::json!(word);
        v["checks"][0]["mode"] = serde_json::json!(word);
        let bytes = serde_json::to_vec(&v).unwrap();
        let read = match CheckFile::from_bytes(&bytes) {
            CheckRead::File(f) => *f,
            other => panic!("`{word}` must read as a file: {other:?}"),
        };
        let w = written(&read);
        assert!(absent(&w["open"], "mode"), "`{word}`: {w:#}");
        assert!(absent(&w["checks"][0], "mode"), "`{word}`: {w:#}");
        // And it shows as not stated.
        let s = status_json(&read, &p, T0 + MIN);
        assert!(absent(&s, "independent"), "`{word}`: {s:#}");
    }
}

/// AC 4: `get_check` shows the open check's mode, the last check's mode,
/// the mode on the events of each kept check, and `independent`: true for
/// `subagent` and `other_chat`, false for `same_chat`, left out when not
/// stated.
#[test]
fn the_status_shows_the_mode_and_whether_the_check_was_independent() {
    let p = job();
    for mode in [
        Some("subagent"),
        Some("other_chat"),
        Some("same_chat"),
        None,
    ] {
        let want = mode.map(|m| m != "same_chat");
        let mut f = CheckFile::default();
        started_on(&mut f, &p, T0);
        let mut f = moded(&f, mode);
        let s = status_json(&f, &p, T0);
        assert_eq!(s["state"], "open", "{s:#}");
        match mode {
            Some(m) => assert_eq!(s["open"]["mode"], m, "{s:#}"),
            None => assert!(absent(&s["open"], "mode"), "{s:#}"),
        }
        match want {
            Some(b) => assert_eq!(s["independent"], b, "open {mode:?}: {s:#}"),
            None => assert!(absent(&s, "independent"), "open {mode:?}: {s:#}"),
        }
        // Finished.
        let id = f.open.as_ref().unwrap().check_id.clone();
        let a = answers(&f, &p, &[], true);
        f.finish(T0 + MIN, &id, a, &p, false).unwrap();
        let s = status_json(&f, &p, T0 + MIN);
        assert!(absent(&s, "open"), "{s:#}");
        match mode {
            Some(m) => assert_eq!(s["last_check"]["mode"], m, "{s:#}"),
            None => assert!(absent(&s["last_check"], "mode"), "{s:#}"),
        }
        match want {
            Some(b) => assert_eq!(s["independent"], b, "finished {mode:?}: {s:#}"),
            None => assert!(absent(&s, "independent"), "finished {mode:?}: {s:#}"),
        }
        // The started and finished events of the check carry its mode.
        let events = s["events"].as_array().unwrap();
        let of_check: Vec<&serde_json::Value> = events.iter().filter(|e| e["check"] == 1).collect();
        assert_eq!(of_check.len(), 2, "{s:#}");
        for e in of_check {
            match mode {
                Some(m) => assert_eq!(e["mode"], m, "{e:#}"),
                None => assert!(absent(e, "mode"), "{e:#}"),
            }
        }
        // `get_review`'s short form says it the same way.
        let short = serde_json::to_value(
            status(
                "job",
                CheckRead::File(Box::new(f.clone())),
                Some(&p),
                T0 + MIN,
            )
            .summary(),
        )
        .unwrap();
        match want {
            Some(b) => assert_eq!(short["independent"], b, "{mode:?}: {short:#}"),
            None => assert!(absent(&short, "independent"), "{mode:?}: {short:#}"),
        }
    }
}

/// AC 4: with no check open, `independent` is that of the newest finished
/// check, not of a later cancelled one; an open check's own mode wins.
#[test]
fn independent_is_the_open_checks_else_the_newest_finished_checks() {
    let p = job();
    let mut f = CheckFile::default();
    started_on(&mut f, &p, T0);
    let mut f = moded(&f, Some("same_chat"));
    let id = f.open.as_ref().unwrap().check_id.clone();
    let a = answers(&f, &p, &[], true);
    f.finish(T0 + 1, &id, a, &p, false).unwrap();
    started_on(&mut f, &p, T0 + 2);
    let mut f = moded(&f, Some("subagent"));
    assert_eq!(status_json(&f, &p, T0 + 2)["independent"], true);
    f.cancel(T0 + 3, "Claude", "The subagent ended").unwrap();
    let s = status_json(&f, &p, T0 + 3);
    assert_eq!(s["last_check"]["mode"], "subagent", "{s:#}");
    assert_eq!(s["independent"], false, "of the finished check: {s:#}");
}

/// The outcome of one whole finish of a check started in `mode` on a fresh
/// file, the answers changed by `change`; a refusal is the error.
fn finish_in(
    mode: Option<&str>,
    report: bool,
    change: impl FnOnce(&mut FinishInput),
) -> (CheckFile, Result<FinishOutcome, CheckError>) {
    let p = job();
    let mut f = CheckFile::default();
    started_on(&mut f, &p, T0);
    let mut f = moded(&f, mode);
    let id = f.open.as_ref().unwrap().check_id.clone();
    let findings: &[ChecklistItem] = if report {
        f.report(T0, &id, finding(ChecklistItem::Overhang, wall(0, 0)), &p)
            .unwrap();
        &[ChecklistItem::Overhang]
    } else {
        &[]
    };
    let mut a = answers(&f, &p, findings, true);
    change(&mut a);
    let out = f.finish(T0 + MIN, &id, a, &p, false);
    (f, out)
}

/// AC 5: every `finish_check` refusal and every derived finding is the
/// same for the three modes and for none: no mode skips the blind re-read.
#[test]
fn refusals_and_derived_findings_are_the_same_for_every_mode() {
    let at = |i: ChecklistItem| CHECKLIST.iter().position(|x| *x == i).unwrap();
    type Change = fn(&mut FinishInput);
    let refusals: [(&str, Change); 5] = [
        ("checklist_incomplete", |a| {
            a.checklist.retain(|x| x.item != ChecklistItem::RoofForm)
        }),
        ("scale_evidence", |a| {
            let i = CHECKLIST
                .iter()
                .position(|x| *x == ChecklistItem::Scale)
                .unwrap();
            a.checklist[i].dimensions.truncate(1)
        }),
        ("counts_missing", |a| {
            let i = CHECKLIST
                .iter()
                .position(|x| *x == ChecklistItem::Counts)
                .unwrap();
            a.checklist[i].counted = None
        }),
        ("readings_unanswered", |a| a.readings.retain(|r| r.id != 8)),
        ("checklist_mismatch", |a| {
            let i = CHECKLIST
                .iter()
                .position(|x| *x == ChecklistItem::Outline)
                .unwrap();
            a.checklist[i].result = AnswerResult::Finding
        }),
    ];
    let modes = [
        None,
        Some("subagent"),
        Some("same_chat"),
        Some("other_chat"),
    ];
    for (code, change) in refusals {
        let base = finish_in(None, false, change).1.unwrap_err();
        assert_eq!(base.code, code, "{base}");
        for mode in modes {
            let e = finish_in(mode, false, change).1.unwrap_err();
            assert_eq!(e, base, "{code} in mode {mode:?}");
        }
    }
    let counts = at(ChecklistItem::Counts);
    let derive = move |a: &mut FinishInput| {
        a.readings[0].value = Some(3.5);
        a.checklist[0].dimensions = vec![
            Dimension {
                written_m: 5.0,
                sheet_mm: 100.0,
            },
            Dimension {
                written_m: 4.0,
                sheet_mm: 80.0,
            },
        ];
        a.checklist[counts].counted = Some(Counted {
            dormers: 1,
            windows: 0,
            chimneys: 0,
        });
    };
    let base = finish_in(None, false, derive).1.unwrap();
    let codes: Vec<_> = base.derived.iter().map(|d| d.code.clone()).collect();
    assert_eq!(codes.len(), 3, "{codes:?}");
    for mode in modes {
        let out = finish_in(mode, false, derive).1.unwrap();
        assert_eq!(out.derived, base.derived, "mode {mode:?}");
        assert_eq!(
            (out.result, out.findings_open),
            (base.result, base.findings_open)
        );
    }
}

/// AC 5: a same-chat check that leaves nothing open passes, and the status
/// says it was not independent.
#[test]
fn a_same_chat_check_with_nothing_open_passes_marked_not_independent() {
    let p = job();
    let (f, out) = finish_in(Some("same_chat"), false, |_| {});
    let out = out.unwrap();
    assert_eq!(out.result, "passed");
    assert_eq!(out.next.code, "tell_user_passed");
    let s = status_json(&f, &p, T0 + MIN);
    assert_eq!(s["state"], "passed", "{s:#}");
    assert_eq!(s["independent"], false, "{s:#}");
}

/// The `next` of a finish in `mode`: passed, findings (fix), incomplete,
/// and handed over (third check with findings).
fn nexts(mode: Option<&str>) -> [Next; 4] {
    let p = job();
    let passed = finish_in(mode, false, |_| {}).1.unwrap().next;
    let fix = finish_in(mode, true, |_| {}).1.unwrap().next;
    let incomplete = finish_in(mode, false, |a| {
        a.checklist[0].result = AnswerResult::CannotCheck;
    })
    .1
    .unwrap()
    .next;
    let mut f = CheckFile::default();
    let mut last = None;
    for n in 0..3u64 {
        let now = T0 + n * MIN;
        started_on(&mut f, &p, now);
        f = moded(&f, mode);
        let id = f.open.as_ref().unwrap().check_id.clone();
        f.report(now, &id, finding(ChecklistItem::Overhang, wall(0, 0)), &p)
            .unwrap();
        let a = answers(&f, &p, &[ChecklistItem::Overhang], false);
        last = Some(f.finish(now, &id, a, &p, false).unwrap().next);
    }
    [passed, fix, incomplete, last.unwrap()]
}

/// AC 6: `next.text` of a check with no mode and of `other_chat` is today's
/// text, word for word; the codes never change with the mode.
#[test]
fn the_next_text_without_a_mode_and_for_another_chat_is_todays() {
    let none = nexts(None);
    assert_eq!(
        none.iter().map(|n| n.code).collect::<Vec<_>>(),
        [
            "tell_user_passed",
            "tell_user_fix",
            "tell_user_incomplete",
            "tell_user_handed_over"
        ]
    );
    // Pinned: the texts of 0.13.0.
    assert_eq!(
        none[0].text,
        "Tell the user the check found nothing open; the user reviews and accepts the job in Tectora."
    );
    assert_eq!(
        none[1].text,
        "Tell the user to go back to the chat that built the roof and ask it to fix the 1 open findings of the job (get_check lists them), then to check it again in a new chat. Fix rounds left: 1."
    );
    assert!(
        none[2]
            .text
            .ends_with("then check the job again in a new chat."),
        "{}",
        none[2].text
    );
    assert!(
        none[3].text.starts_with(
            "Tell the user that 3 findings are still open after the 2 fix rounds: the job is the user's now."
        ),
        "{}",
        none[3].text
    );
    assert_eq!(nexts(Some("other_chat")), none);
}

/// AC 6: a subagent is told to answer the agent that started it in one
/// line (the builder reads `get_check`), never to send the user to a new
/// chat; a same-chat check says it was not independent. Same codes.
#[test]
fn the_next_text_of_a_subagent_and_of_a_same_chat_check() {
    let none = nexts(None);
    for (mode, want) in [
        ("subagent", "one line"),
        ("same_chat", "not an independent check"),
    ] {
        let these = nexts(Some(mode));
        for (n, base) in these.iter().zip(&none) {
            assert_eq!(n.code, base.code, "{mode}");
        }
        // Every text of a subagent; the passed and the findings text of a
        // same-chat check (the plan words only those two for it).
        let changed = if mode == "subagent" { 4 } else { 2 };
        for (n, base) in these.iter().zip(&none).take(changed) {
            assert_ne!(n.text, base.text, "{mode} {}: today's text", n.code);
            assert!(
                !n.text.contains("go back to the chat that built the roof"),
                "{mode}: {}",
                n.text
            );
        }
        if mode == "subagent" {
            for n in &these {
                assert!(
                    !n.text.contains("new chat"),
                    "{mode} {}: {}",
                    n.code,
                    n.text
                );
            }
        }
        match mode {
            "subagent" => {
                for n in &these {
                    assert!(n.text.contains(want), "{mode} {}: {}", n.code, n.text);
                    assert!(
                        n.text.contains("get_check"),
                        "{mode} {}: {}",
                        n.code,
                        n.text
                    );
                }
            }
            _ => {
                // Passed: said not independent; findings: fix them yourself
                // and check again the same way.
                assert!(these[0].text.contains(want), "{}", these[0].text);
                assert!(these[1].text.contains("yourself"), "{}", these[1].text);
            }
        }
    }
}

/// The `next` of an incomplete check for `mode`: the job's findings list
/// full, the per-check limit reached, and an item not checked.
fn incomplete_nexts(mode: Option<&str>) -> [Next; 3] {
    let p = job();
    let flagged = |full: bool, capped: bool| {
        let mut f = CheckFile::default();
        started_on(&mut f, &p, T0);
        let mut f = moded(&f, mode);
        let o = f.open.as_mut().unwrap();
        o.findings_full = full;
        o.findings_capped = capped;
        let id = o.check_id.clone();
        let a = answers(&f, &p, &[], true);
        let out = f.finish(T0 + MIN, &id, a, &p, false).unwrap();
        assert_eq!(out.result, "incomplete", "{mode:?} {full} {capped}");
        out.next
    };
    let generic = finish_in(mode, false, |a| {
        a.checklist[0].result = AnswerResult::CannotCheck;
    })
    .1
    .unwrap()
    .next;
    [flagged(true, false), flagged(false, true), generic]
}

/// fix-r1 T8 (TEST-005 "to check" 60): a subagent's `next` for the two
/// incomplete branches the other test does not reach (findings list
/// full, per-check limit) tells it to answer its builder in one line,
/// with the reason, and never sends anyone to a new chat; codes unchanged.
#[test]
fn a_subagents_next_for_a_full_list_or_the_per_check_limit_answers_the_builder() {
    let none = incomplete_nexts(None);
    let sub = incomplete_nexts(Some("subagent"));
    for (n, base) in sub.iter().zip(&none) {
        assert_eq!(n.code, "tell_user_incomplete");
        assert_eq!(n.code, base.code);
        assert!(n.text.contains("one line"), "{}", n.text);
        assert!(n.text.contains("get_check"), "{}", n.text);
        assert!(!n.text.contains("new chat"), "{}", n.text);
        assert!(
            n.text.contains("`check incomplete: 0 open findings`"),
            "{}",
            n.text
        );
    }
    assert!(
        sub[0].text.contains("the job's findings list is full"),
        "{}",
        sub[0].text
    );
    assert!(
        sub[1].text.contains(&format!(
            "it reported the {MAX_FINDINGS_PER_CHECK} findings"
        )),
        "{}",
        sub[1].text
    );
}

/// fix-r1 F8: a same-chat check's `next` for an incomplete check (every
/// branch) and for a handed-over job speaks to the chat that built the
/// roof: never "another chat" or "a new chat"; codes unchanged.
#[test]
fn a_same_chat_checks_incomplete_and_handed_over_next_speak_to_this_chat() {
    let none = nexts(None);
    let same = nexts(Some("same_chat"));
    let incomplete = incomplete_nexts(Some("same_chat"));
    let none_incomplete = incomplete_nexts(None);
    let texts = [&same[2], &same[3]]
        .into_iter()
        .chain(incomplete.iter())
        .collect::<Vec<_>>();
    for n in &texts {
        for word in ["new chat", "another chat", "building chat", "other chat"] {
            assert!(
                !n.text.contains(word),
                "{} says {word:?}: {}",
                n.code,
                n.text
            );
        }
    }
    assert_eq!(same[2].code, none[2].code);
    assert_eq!(same[3].code, none[3].code);
    for (n, base) in incomplete.iter().zip(&none_incomplete) {
        assert_eq!(n.code, base.code);
        assert!(
            n.text.contains("the same way, here in this chat"),
            "{}",
            n.text
        );
    }
    assert!(
        same[2].text.contains("the same way, here in this chat"),
        "{}",
        same[2].text
    );
    assert!(
        same[3]
            .text
            .starts_with("Tell the user that 3 findings are still open after the 2 fix rounds: the job is the user's now."),
        "{}",
        same[3].text
    );
    assert!(same[3].text.contains("not independent"), "{}", same[3].text);
}

// ------------------------------------------------ guide-fixes (2026-12-08)

/// The record of the newest finished check.
fn last_record(f: &CheckFile) -> FinishRecord {
    f.checks.last().unwrap().result.clone().unwrap()
}

/// guide-fixes G2: the measured case. `counts` answered `finding` with
/// only notes of it leaves the check `incomplete`; its record names the
/// item and why, so the builder knows what to act on, and `get_check`
/// shows it in `last_check.result.not_checked`.
#[test]
fn an_incomplete_checks_record_names_each_item_not_checked_and_why() {
    let p = job();
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut nf = finding(ChecklistItem::Counts, FindingTarget::default());
    nf.severity = Severity::Note;
    f.report(T0, &o.check_id, nf, &p).unwrap();
    let a = answers(&f, &p, &[ChecklistItem::Counts], true);
    let out = f.finish(T0, &o.check_id, a, &p, false).unwrap();
    assert_eq!(out.result, "incomplete");
    let r = last_record(&f);
    assert_eq!(
        r.not_checked(),
        vec![NotChecked {
            item: ChecklistItem::Counts,
            reason: NotCheckedReason::FindingOnlyNotes,
        }]
    );
    let s = status("job", CheckRead::File(Box::new(f.clone())), Some(&p), T0);
    let v = serde_json::to_value(&s).unwrap();
    assert_eq!(
        v["last_check"]["result"]["not_checked"],
        serde_json::json!([{ "item": "counts", "reason": "finding_only_notes" }]),
        "{v:#}"
    );
    // The other causes, each with its own reason.
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut a = answers(&f, &p, &[], true);
    a.checklist[0].result = AnswerResult::CannotCheck;
    for r in &mut a.readings {
        r.value = None;
        r.cannot_read = true;
        r.note = "covered by a stamp".into();
    }
    assert_eq!(
        f.finish(T0, &o.check_id, a, &p, false).unwrap().result,
        "incomplete"
    );
    assert_eq!(
        last_record(&f).not_checked(),
        vec![
            NotChecked {
                item: ChecklistItem::Scale,
                reason: NotCheckedReason::CannotCheck,
            },
            NotChecked {
                item: ChecklistItem::Readings,
                reason: NotCheckedReason::NothingReread,
            },
        ]
    );
    // Evidence without a roof plan and without readings.
    let mut q = p.clone();
    q.evidence = Some(Evidence::default());
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let a = answers(&f, &q, &[], true);
    assert_eq!(
        f.finish(T0, &o.check_id, a, &q, false).unwrap().result,
        "incomplete"
    );
    let r = last_record(&f);
    assert_eq!(
        r.not_checked(),
        vec![
            NotChecked {
                item: ChecklistItem::Scale,
                reason: NotCheckedReason::NoRoofPlan,
            },
            NotChecked {
                item: ChecklistItem::Readings,
                reason: NotCheckedReason::NoReadings,
            },
        ]
    );
    // A check that passed names nothing and the field is left out.
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let a = answers(&f, &p, &[], true);
    assert_eq!(
        f.finish(T0, &o.check_id, a, &p, false).unwrap().result,
        "passed"
    );
    assert!(last_record(&f).not_checked().is_empty());
    let s = status("job", CheckRead::File(Box::new(f.clone())), Some(&p), T0);
    let v = serde_json::to_value(&s).unwrap();
    assert!(
        v["last_check"]["result"].get("not_checked").is_none(),
        "{v:#}"
    );
    // The check file keeps no copy of it: it is read from the answers.
    assert!(!f.to_json().unwrap().contains("not_checked"));
}

/// guide-fixes G2: an item whose only findings of this check are notes
/// may be answered `ok` (the brief tells the checker to): it is checked,
/// and `counts` is then compared with the job.
#[test]
fn an_item_with_only_notes_may_be_answered_ok_and_is_checked() {
    let p = job();
    for item in [ChecklistItem::Counts, ChecklistItem::RoofCheck] {
        let mut f = CheckFile::default();
        let o = started(&mut f, T0);
        let mut nf = finding(item, FindingTarget::default());
        nf.severity = Severity::Note;
        f.report(T0, &o.check_id, nf, &p).unwrap();
        let mut a = answers(&f, &p, &[], true);
        if item == ChecklistItem::Counts {
            let i = CHECKLIST.iter().position(|x| *x == item).unwrap();
            a.checklist[i].counted.as_mut().unwrap().chimneys += 1;
        }
        let out = f
            .finish(T0, &o.check_id, a, &p, false)
            .unwrap_or_else(|e| panic!("{item:?}: {e}"));
        if item == ChecklistItem::Counts {
            assert_eq!(out.result, "findings", "{item:?}");
            assert_eq!(out.derived[0].code.as_deref(), Some("count_mismatch"));
        } else {
            assert_eq!(out.result, "passed", "{item:?}");
        }
        assert!(last_record(&f).not_checked().is_empty(), "{item:?}");
    }
    // A warning still needs `finding`.
    let mut f = CheckFile::default();
    let o = started(&mut f, T0);
    let mut nf = finding(ChecklistItem::Counts, FindingTarget::default());
    nf.severity = Severity::Warning;
    f.report(T0, &o.check_id, nf, &p).unwrap();
    let a = answers(&f, &p, &[], true);
    let e = f.finish(T0, &o.check_id, a, &p, false).unwrap_err();
    assert_eq!(e.code, "checklist_mismatch", "{e}");
}
