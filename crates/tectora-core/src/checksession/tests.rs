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
    assert_eq!(
        f.finish(T0, &o.check_id, a, &p, false).unwrap().result,
        "passed"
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
    f.unsure_confirmed.push(UnsureConfirmed {
        reading: 8,
        was: ReadingWas::of(&p.evidence.as_ref().unwrap().readings[1]),
        ts_ms: T0,
    });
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
    bad(&|f| f.events = vec![f.events[0].clone(); MAX_EVENTS + 1]);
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
