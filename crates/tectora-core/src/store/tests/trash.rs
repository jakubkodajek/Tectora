//! Delete, trash and restore.

use super::*;

/// HUNTIO-011: a file removed from a job that was then deleted does not
/// go into a new job that took the old id; it comes back with its job.
#[test]
fn a_removed_file_returns_to_its_own_job() {
    let store = temp_store("trash-file");
    let p = examples::find("hip").unwrap().project();
    let mut named = p.clone();
    named.name = "D".into();
    let old = store.save_as(None, &named, USER_ACTOR, "create").unwrap();
    store.add_attachment(&old, "plan.pdf", b"%PDF old").unwrap();
    let file = store
        .remove_attachment(&old, "plan.pdf", USER_ACTOR, "not needed")
        .unwrap();
    let job = store.delete(&old, USER_ACTOR, "done").unwrap();
    let new = store.save_as(None, &named, USER_ACTOR, "create").unwrap();
    assert_eq!(new, old, "the new job takes the free id");
    assert!(store.restore(&file.entry).is_err());
    assert!(store.attachments(&new).is_empty());
    let back = store.restore(&job.entry).unwrap();
    assert_ne!(back, new);
    assert_eq!(store.restore(&file.entry).unwrap(), back);
    assert_eq!(
        fs::read(store.attachment_path(&back, "plan.pdf").unwrap()).unwrap(),
        b"%PDF old"
    );
    assert!(store.attachments(&new).is_empty());
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn deletes_go_to_the_trash_which_forgets_after_a_month() {
    // ARCH-004: a delete is reversible, and the trash does not grow forever.
    let store = temp_store("trash");
    let id = store
        .save_as(
            None,
            &examples::find("gable").unwrap().project(),
            "claude",
            "create",
        )
        .unwrap();
    store.add_attachment(&id, "plan.pdf", b"%PDF").unwrap();
    let old = store.trash_dir().join("1-old");
    fs::create_dir_all(&old).unwrap();
    let stale = TrashEntry {
        entry: "1-old".into(),
        id: "old".into(),
        name: "Old".into(),
        file: None,
        ts_ms: 1,
        actor: USER_ACTOR.into(),
        summary: "long ago".into(),
        job_in_trash: None,
    };
    fs::write(old.join(TRASH_INFO), serde_json::to_string(&stale).unwrap()).unwrap();
    let e = store.delete(&id, "claude", "Old draft").unwrap();
    assert!(!old.exists(), "older than {TRASH_KEEP_DAYS} days");
    assert!(!store.exists(&id) && store.attachments(&id).is_empty());
    assert_eq!(store.trash(), std::slice::from_ref(&e));
    assert_eq!(
        (e.actor.as_str(), e.summary.as_str()),
        ("claude", "Old draft")
    );
    // The id was taken again meanwhile: the job comes back beside it.
    store
        .save(Some(id.clone()), &Project::new("Other"))
        .unwrap();
    let back = store.restore(&e.entry).unwrap();
    assert_ne!(back, id);
    assert_eq!(store.attachments(&back).len(), 1);
    assert_eq!(store.activity(&back).len(), 1);
    assert!(store.trash().is_empty());
    assert_eq!(store.restore("nope").unwrap_err().code(), "not_found");
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_delete_that_cannot_move_every_file_leaves_the_job_whole() {
    // ERR-005: a drawing open in a viewer on Windows makes the files
    // folder unmovable; the delete must then fail with nothing moved.
    let store = temp_store("delete-fails");
    let id = store
        .save_as(None, &Project::new("Novák"), "claude", "create")
        .unwrap();
    store.add_attachment(&id, "plan.pdf", b"%PDF").unwrap();
    store.mark_reviewed(&id, 7).unwrap();
    let before = fs::read(store.path(&id).unwrap()).unwrap();
    for stuck in [
        store.files_dir(&id).unwrap(),
        store.activity_path(&id).unwrap(),
        store.review_path(&id).unwrap(),
        store.path(&id).unwrap(),
    ] {
        FAIL_MOVE.with(|f| *f.borrow_mut() = vec![stuck.clone()]);
        let e = store.delete(&id, USER_ACTOR, "test").unwrap_err();
        assert_eq!(e.code(), "permission_denied", "{}", stuck.display());
        assert_eq!(fs::read(store.path(&id).unwrap()).unwrap(), before);
        assert_eq!(store.attachments(&id).len(), 1, "{}", stuck.display());
        assert_eq!(store.activity(&id).len(), 1, "{}", stuck.display());
        assert_eq!(store.reviewed_at(&id), 7, "{}", stuck.display());
        assert!(store.trash().is_empty(), "{}", stuck.display());
    }
    FAIL_MOVE.with(|f| f.borrow_mut().clear());
    store.delete(&id, USER_ACTOR, "test").unwrap();
    assert!(!store.exists(&id) && store.attachments(&id).is_empty());
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_restore_that_cannot_move_every_file_keeps_the_trash_entry() {
    let store = temp_store("restore-fails");
    let id = store
        .save_as(None, &Project::new("Novák"), "claude", "create")
        .unwrap();
    store.add_attachment(&id, "plan.pdf", b"%PDF").unwrap();
    let e = store.delete(&id, USER_ACTOR, "test").unwrap();
    let folder = store.trash_dir().join(&e.entry);
    FAIL_MOVE.with(|f| *f.borrow_mut() = vec![folder.join("files")]);
    assert_eq!(
        store.restore(&e.entry).unwrap_err().code(),
        "permission_denied"
    );
    assert!(!store.exists(&id));
    assert!(store.activity(&id).is_empty());
    assert_eq!(store.trash().len(), 1);
    FAIL_MOVE.with(|f| f.borrow_mut().clear());
    assert_eq!(store.restore(&e.entry).unwrap(), id);
    assert_eq!(store.attachments(&id).len(), 1);
    assert_eq!(store.activity(&id).len(), 1);
    let _ = fs::remove_dir_all(&store.dir);
}
