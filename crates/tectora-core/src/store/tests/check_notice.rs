//! Decisions "PR B" (1) of check-session: when the check state could not be
//! updated after the user's act (Accept, Revert all, the user's save of a
//! handed-over job), the act goes through (fix-r2 G1/G2) and the app gets a
//! **lasting** notice, shown in the findings panel, not only the live line
//! that the next AI status overwrites. It is cleared when the reset is
//! applied (the next save applies a lost Accept, fix-r3 H5; End check
//! repairs a lost Revert all, `tests/check_user.rs`).
//!
//! Assumed shape (read as JSON so this file compiles against PR A):
//! `CheckStatus.notice`, `null` when there is none, else an object with
//! `act`: `accepted` | `reverted` | `saved` (the words of
//! `check_reset_or_notice`). Where it is kept is the implementer's choice;
//! it must survive the live status being replaced and a new `Store` (the
//! app started again).

use super::*;
use crate::checksession::{self, CheckFile, Cycle};

const CHECKER: &str = "Claude (check)";

fn job(store: &Store) -> String {
    store
        .save(None, &examples::find("gable").unwrap().project())
        .unwrap()
}

struct Faults;
impl Drop for Faults {
    fn drop(&mut self) {
        FAIL_CHECK_WRITE.with(|f| f.set(false));
        FAIL_CHECK_READ.with(|f| f.set(false));
    }
}

fn handed_over(store: &Store, id: &str) {
    let file = CheckFile {
        cycle: Cycle {
            checks_finished: 3,
            handed_over: true,
            ..Cycle::default()
        },
        ..CheckFile::default()
    };
    store.write_check(id, &file).unwrap();
}

fn notice(store: &Store, id: &str) -> serde_json::Value {
    let st = serde_json::to_value(store.check_status(id).unwrap()).unwrap();
    assert!(
        st.as_object().unwrap().contains_key("notice"),
        "CheckStatus has a `notice` field (null when there is none): {st:#}"
    );
    st["notice"].clone()
}

/// Another AI's live status replaces the `check_not_reset` line.
fn another_live_status(store: &Store, id: &str) {
    store.set_live(&LiveStatus {
        ts_ms: now_ms(),
        actor: "Codex".into(),
        message: "Reading the job".into(),
        project_id: Some(id.to_string()),
        follow: false,
        kind: Some("reading".into()),
        name: Some("x".into()),
    });
}

#[test]
fn a_successful_accept_leaves_no_notice() {
    let store = temp_store("notice-none");
    let id = job(&store);
    handed_over(&store, &id);
    store.mark_reviewed(&id, now_ms()).unwrap();
    assert!(notice(&store, &id).is_null());
}

#[test]
fn a_lost_accept_reset_leaves_a_lasting_notice_until_the_next_save_applies_it() {
    let store = temp_store("notice-accept");
    let id = job(&store);
    handed_over(&store, &id);
    {
        let _faults = Faults;
        FAIL_CHECK_WRITE.with(|f| f.set(true));
        store.mark_reviewed(&id, now_ms()).expect("Accept");
    }
    another_live_status(&store, &id);
    assert_eq!(notice(&store, &id)["act"], "accepted");
    let again = Store::new(store.dir.clone()).unwrap();
    assert_eq!(
        notice(&again, &id)["act"],
        "accepted",
        "the app started again still shows it"
    );
    // The user's next save applies the lost Accept: the notice goes.
    let base = store.load(&id).unwrap();
    let mut next = base.clone();
    next.parts[0].edges[0].overhang += 0.1;
    store.save_checked(&id, &next, &base).unwrap();
    assert!(!store.read_check(&id).file().unwrap().cycle.handed_over);
    assert!(notice(&store, &id).is_null());
}

#[test]
fn a_lost_reset_after_the_users_save_leaves_a_lasting_notice() {
    let store = temp_store("notice-save");
    let id = job(&store);
    handed_over(&store, &id);
    let base = store.load(&id).unwrap();
    let mut next = base.clone();
    next.parts[0].edges[0].overhang += 0.1;
    {
        let _faults = Faults;
        FAIL_CHECK_WRITE.with(|f| f.set(true));
        store.save_checked(&id, &next, &base).unwrap();
    }
    another_live_status(&store, &id);
    assert_eq!(notice(&store, &id)["act"], "saved");
    // The next save ends the hand-over: the notice goes.
    let base = next.clone();
    next.parts[0].edges[0].overhang += 0.1;
    store.save_checked(&id, &next, &base).unwrap();
    assert!(notice(&store, &id).is_null());
}

#[test]
fn a_lost_revert_all_reset_leaves_a_lasting_notice() {
    let store = temp_store("notice-revert");
    let id = job(&store);
    let mut p = store.load(&id).unwrap();
    p.parts[0].edges[0].pitch_deg += 5.0;
    store
        .save_as(Some(id.clone()), &p, "Claude", "AI change")
        .unwrap();
    let since = store.pending_review(&id).unwrap().since_ts_ms;
    store.start_check(&id, CHECKER, "Checking").unwrap();
    {
        let _faults = Faults;
        FAIL_CHECK_WRITE.with(|f| f.set(true));
        store
            .revert_review(&id, since, USER_ACTOR, None)
            .expect("Revert all");
    }
    another_live_status(&store, &id);
    assert!(store.read_check(&id).file().unwrap().open.is_some());
    assert_eq!(notice(&store, &id)["act"], "reverted");
    assert_eq!(
        checksession::status(&id, store.read_check(&id), None, now_ms()).state,
        "open",
        "the check stays open until the user ends it"
    );
}
