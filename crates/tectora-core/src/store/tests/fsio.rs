//! Pipes, links, lock files, bounded reads and synced writes.

use super::*;

/// Audit 2026-11-21 ARCH-204: a named pipe or a link to a device named
/// like a job is listed as broken without waiting or reading for ever.
#[cfg(unix)]
#[test]
fn a_pipe_or_device_named_like_a_job_is_broken_not_a_hang() {
    let store = temp_store("fifo");
    let id = store
        .save(None, &examples::find("hip").unwrap().project())
        .unwrap();
    let fifo = store.dir.join("f.tectora");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .is_ok_and(|s| s.success());
    std::os::unix::fs::symlink("/dev/zero", store.dir.join("z.tectora")).unwrap();
    let started = std::time::Instant::now();
    let (ok, broken) = store.scan().unwrap();
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
    assert!(ok.iter().any(|s| s.id == id));
    let codes: Vec<(&str, &str)> = broken.iter().map(|b| (b.id.as_str(), b.code)).collect();
    assert!(codes.contains(&("z", "unreadable")), "{codes:?}");
    if made {
        assert!(codes.contains(&("f", "unreadable")), "{codes:?}");
    }
    assert_eq!(store.load("z").unwrap_err().code(), "unreadable");
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 ARCH-301: a named pipe in place of a job's change
/// log, review mark, the live file, a trash note or the job file itself
/// never hangs a save, the library list, the trash or a bundle export.
#[cfg(unix)]
#[test]
fn a_pipe_in_place_of_the_log_or_a_mark_never_hangs_a_save() {
    let store = temp_store("fifo-log");
    let project = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &project, "user", "Made.").unwrap();
    let mkfifo = |p: &Path| {
        let _ = fs::remove_file(p);
        std::process::Command::new("mkfifo")
            .arg(p)
            .status()
            .is_ok_and(|s| s.success())
    };
    let act = store.activity_dir();
    let trash = store.trash_dir().join("x-1");
    fs::create_dir_all(&trash).unwrap();
    if ![
        act.join(format!("{id}.jsonl")),
        act.join(format!("{id}.review.json")),
        act.join(LIVE_FILE),
        trash.join(TRASH_INFO),
        store.dir.join("f.tectora"),
    ]
    .iter()
    .all(|p| mkfifo(p))
    {
        eprintln!("mkfifo not available, skipped");
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = store.dir.clone();
    std::thread::spawn(move || {
        let store = Store::new(dir).unwrap();
        let mut p = examples::find("hip").unwrap().project();
        let _ = store.activity(&id);
        let _ = store.reviewed_at(&id);
        let _ = store.live();
        let _ = store.trash();
        let _ = store.scan();
        p.notes = "changed".into();
        let saved = store.save_as(Some(id.clone()), &p, "user", "Changed.");
        let _ = store.save_checked("f", &p, &p);
        let out = store.dir.join("out.tectorajob");
        let exported = crate::bundle::export(&store, &id, &out);
        let _ = tx.send((saved.is_ok(), exported.is_ok()));
    });
    let done = rx.recv_timeout(std::time::Duration::from_secs(20));
    assert!(done.is_ok(), "a read of a pipe hung");
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 HUNT-402, HUNT-403: a named pipe or a link in place
/// of a job's lock, the creation lock or the change log never hangs a
/// save and never writes outside the library.
#[cfg(unix)]
#[test]
fn a_pipe_or_link_in_place_of_a_lock_or_the_log_never_hangs_or_writes_outside() {
    let store = temp_store("lock-odd");
    let project = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &project, USER_ACTOR, "Made.").unwrap();
    let act = store.activity_dir();
    let outside = std::env::temp_dir().join(format!("tectora-outside-{}", std::process::id()));
    let _ = fs::remove_dir_all(&outside);
    fs::create_dir_all(&outside).unwrap();
    let victim = outside.join("victim.txt");
    fs::write(&victim, "# victim\n").unwrap();
    let mkfifo = |p: &Path| {
        let _ = fs::remove_file(p);
        std::process::Command::new("mkfifo")
            .arg(p)
            .status()
            .is_ok_and(|s| s.success())
    };
    let fifos = mkfifo(&act.join(format!("{id}.lock"))) && mkfifo(&act.join(".new.lock"));
    let (tx, rx) = std::sync::mpsc::channel();
    let dir = store.dir.clone();
    let id2 = id.clone();
    std::thread::spawn(move || {
        let store = Store::new(dir).unwrap();
        let mut p = examples::find("hip").unwrap().project();
        p.notes = "through a pipe".into();
        let saved = store.save_as(Some(id2.clone()), &p, "claude", "Changed.");
        let created = store.save_as(None, &p, "claude", "New.");
        let _ = tx.send((saved.is_ok(), created.is_ok()));
    });
    let done = rx.recv_timeout(std::time::Duration::from_secs(10));
    assert!(done.is_ok(), "a pipe as a lock file hung the save");
    if fifos {
        assert_eq!(done.unwrap(), (true, true));
        assert!(
            fs::symlink_metadata(act.join(format!("{id}.lock")))
                .unwrap()
                .is_file()
        );
    }
    // A link as the lock: its target is never created.
    let lock = act.join(format!("{id}.lock"));
    fs::remove_file(&lock).unwrap();
    std::os::unix::fs::symlink(outside.join("created-by-lock"), &lock).unwrap();
    let mut p = project.clone();
    p.notes = "lock link".into();
    store
        .save_as(Some(id.clone()), &p, "claude", "Lock.")
        .unwrap();
    assert!(!outside.join("created-by-lock").exists());
    // A link as the change log: nothing is appended to its target.
    let log = store.activity_path(&id).unwrap();
    fs::remove_file(&log).unwrap();
    std::os::unix::fs::symlink(&victim, &log).unwrap();
    p.notes = "log link".into();
    let saved = store.save_as(Some(id.clone()), &p, "claude", "Log.");
    assert!(saved.is_err(), "{saved:?}");
    assert_eq!(fs::read_to_string(&victim).unwrap(), "# victim\n");
    let _ = fs::remove_dir_all(&store.dir);
    let _ = fs::remove_dir_all(&outside);
}

/// Audit 2026-11-22 HUNT-503: a link in place of one of the library's
/// own folders (`.activity`, `.files`, `.files/<id>`, `.trash`) is
/// refused with `foreign_entry`; nothing is written outside the
/// library through it.
#[cfg(unix)]
#[test]
fn a_link_in_place_of_a_library_folder_is_refused_and_nothing_lands_outside() {
    let project = examples::find("hip").unwrap().project();
    let outside = std::env::temp_dir().join(format!("tectora-dirlink-{}", now_ms()));
    let empty = |what: &str| {
        let left: Vec<_> = fs::read_dir(&outside).unwrap().flatten().collect();
        assert!(left.is_empty(), "{what}: written outside: {left:?}");
    };
    let link = |store: &Store, rel: &str| {
        let at = store.dir.join(rel);
        let _ = fs::remove_dir_all(&at);
        std::os::unix::fs::symlink(&outside, &at).unwrap();
    };
    fs::create_dir_all(&outside).unwrap();
    // `.activity`: logged saves, plain saves and new jobs.
    let store = temp_store("dirlink-activity");
    let id = store.save(None, &project).unwrap();
    link(&store, ACTIVITY_DIR);
    let mut p = project.clone();
    p.notes = "changed".into();
    let e = store
        .save_as(Some(id.clone()), &p, "claude", "Changed.")
        .unwrap_err();
    assert_eq!(e.code(), "foreign_entry", "{e}");
    assert!(e.to_string().contains(ACTIVITY_DIR), "{e}");
    assert_eq!(
        store.save(Some(id.clone()), &p).unwrap_err().code(),
        "foreign_entry"
    );
    assert_eq!(store.save(None, &p).unwrap_err().code(), "foreign_entry");
    assert_eq!(
        store.mark_reviewed(&id, 1).unwrap_err().code(),
        "foreign_entry"
    );
    let live: LiveStatus = serde_json::from_value(serde_json::json!({
        "ts_ms": 1, "actor": "claude", "message": "m", "project_id": null
    }))
    .unwrap();
    store.set_live(&live);
    assert_eq!(store.load(&id).unwrap(), project, "the job is unchanged");
    empty(".activity");
    let _ = fs::remove_dir_all(&store.dir);
    // `.files` and `.files/<id>`: attachments.
    for rel in [FILES_DIR.to_string(), format!("{FILES_DIR}/a")] {
        let store = temp_store("dirlink-files");
        let id = store.save(Some("a".into()), &project).unwrap();
        fs::create_dir_all(store.dir.join(FILES_DIR)).unwrap();
        link(&store, &rel);
        let e = store.add_attachment(&id, "plan.pdf", b"%PDF").unwrap_err();
        assert_eq!(e.code, "foreign_entry", "{rel}: {e}");
        empty(&rel);
        let _ = fs::remove_dir_all(&store.dir);
    }
    // `.trash`: a delete leaves the job where it is.
    let store = temp_store("dirlink-trash");
    let id = store.save_as(None, &project, USER_ACTOR, "Made.").unwrap();
    link(&store, TRASH_DIR);
    let e = store.delete(&id, USER_ACTOR, "Gone.").unwrap_err();
    assert_eq!(e.code(), "foreign_entry", "{e}");
    assert!(store.exists(&id));
    empty(".trash");
    // A trash folder outside is neither listed, restored nor pruned.
    let old = outside.join("1-old");
    fs::create_dir_all(&old).unwrap();
    fs::write(
        old.join(TRASH_INFO),
        r#"{"entry":"1-old","id":"old","name":"","ts_ms":1,"actor":"user","summary":""}"#,
    )
    .unwrap();
    fs::write(old.join("old.tectora"), project.to_json().unwrap()).unwrap();
    assert!(store.trash().is_empty());
    assert!(store.restore("1-old").is_err());
    store.add_attachment(&id, "x.pdf", b"%PDF").unwrap();
    assert!(
        store
            .remove_attachment(&id, "x.pdf", USER_ACTOR, "x")
            .is_err()
    );
    assert!(
        old.join("old.tectora").exists(),
        "pruned outside the library"
    );
    let _ = fs::remove_dir_all(&store.dir);
    let _ = fs::remove_dir_all(&outside);
}

/// Audit 2026-11-22 UX-601: the library names a link or a file in
/// place of one of its own folders before anything is edited.
#[test]
fn the_library_names_a_link_or_file_in_place_of_its_folders() {
    let store = temp_store("foreign-list");
    let project = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &project, USER_ACTOR, "Made.").unwrap();
    store.add_attachment(&id, "plan.pdf", b"%PDF").unwrap();
    assert!(store.foreign_entries().is_empty());
    fs::create_dir_all(store.dir.join(crate::bundle::EXPORTS_DIR)).unwrap();
    fs::remove_dir_all(store.dir.join(crate::bundle::EXPORTS_DIR)).unwrap();
    fs::write(store.dir.join(crate::bundle::EXPORTS_DIR), "x").unwrap();
    fs::remove_dir_all(store.files_dir(&id).unwrap()).unwrap();
    fs::write(store.files_dir(&id).unwrap(), "x").unwrap();
    #[cfg(unix)]
    {
        let out = std::env::temp_dir().join(format!("tectora-foreign-out-{}", now_ms()));
        let activity = store.activity_dir();
        fs::rename(&activity, &out).unwrap();
        std::os::unix::fs::symlink(&out, &activity).unwrap();
    }
    let found = store.foreign_entries();
    let ids: Vec<&str> = found.iter().map(|f| f.id.as_str()).collect();
    let mut want = vec![
        crate::bundle::EXPORTS_DIR.to_string(),
        format!("{FILES_DIR}/{id}"),
    ];
    if cfg!(unix) {
        want.insert(0, ACTIVITY_DIR.to_string());
    }
    assert_eq!(ids, want);
    assert!(found.iter().all(|f| f.code == "foreign_entry"));
    // The detail says the data is kept and how to get it back.
    assert!(
        found[0].detail.contains("kept") && found[0].detail.contains("moved into the library"),
        "{}",
        found[0].detail
    );
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 ARCH-701 / TEST-709: only what blocks work is
/// named, each with what it blocks; a stray file in `.files` is not,
/// a lock folder with files is.
#[test]
fn the_library_names_what_blocks_work_and_no_stray_file() {
    let store = temp_store("foreign-kinds");
    let project = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &project, USER_ACTOR, "Made.").unwrap();
    let other = store.save_as(None, &project, USER_ACTOR, "Made.").unwrap();
    store.add_attachment(&id, "plan.pdf", b"%PDF").unwrap();
    let files = store.dir.join(FILES_DIR);
    for stray in ["Thumbs.db", "desktop.ini", "stray-plan.pdf", "no-such-job"] {
        fs::write(files.join(stray), "x").unwrap();
    }
    assert!(
        store.foreign_entries().is_empty(),
        "{:?}",
        store.foreign_entries()
    );
    // A file in place of an existing job's folder blocks its files.
    fs::write(files.join(&other), "x").unwrap();
    // An empty lock folder is replaced by the next save: not named.
    let activity = store.activity_dir();
    for name in [
        format!("{other}.lock"),
        format!("{id}.lock"),
        ".new.lock".into(),
    ] {
        let _ = fs::remove_file(activity.join(name));
    }
    fs::create_dir_all(activity.join(format!("{other}.lock"))).unwrap();
    fs::create_dir_all(activity.join(format!("{id}.lock"))).unwrap();
    fs::write(activity.join(format!("{id}.lock")).join("x"), "x").unwrap();
    fs::create_dir_all(activity.join(".new.lock").join("y")).unwrap();
    fs::create_dir_all(activity.join(format!("{other}.lock.fix"))).unwrap();
    fs::write(store.dir.join(TRASH_DIR), "x").unwrap();
    let found = store.foreign_entries();
    let got: Vec<(&str, &str, Option<&str>)> = found
        .iter()
        .map(|f| (f.id.as_str(), f.kind, f.job.as_deref()))
        .collect();
    let (lock, fix) = (
        format!("{ACTIVITY_DIR}/{id}.lock"),
        format!("{ACTIVITY_DIR}/{other}.lock.fix"),
    );
    let in_files = format!("{FILES_DIR}/{other}");
    let mut want = vec![
        (TRASH_DIR, "trash", None),
        (in_files.as_str(), "job_files", Some(other.as_str())),
        (".activity/.new.lock", "new_lock", None),
        (lock.as_str(), "lock", Some(id.as_str())),
        // Its own kind: it does not stop every save (ARCH-803).
        (fix.as_str(), "lock_fix", Some(other.as_str())),
    ];
    want[2..].sort();
    assert_eq!(got, want);
    assert!(found.iter().all(|f| f.code == "foreign_entry"));
    let lock_detail = &found.iter().find(|f| f.id == lock).unwrap().detail;
    assert!(
        lock_detail.contains("every save of this job is refused")
            && lock_detail.contains("move it out"),
        "{lock_detail}"
    );
    // It is what the save refuses, with the same advice.
    let e = store.save_as(Some(id.clone()), &project, USER_ACTOR, "Again.");
    let detail = e.unwrap_err().detail().unwrap_or_default().to_string();
    assert!(detail.contains("move it out"), "{detail}");
    let _ = fs::remove_dir_all(&store.dir);

    // A file in place of `.files` itself.
    let store = temp_store("foreign-files");
    store.save_as(None, &project, USER_ACTOR, "Made.").unwrap();
    let _ = fs::remove_dir_all(store.dir.join(FILES_DIR));
    fs::write(store.dir.join(FILES_DIR), "x").unwrap();
    let found = store.foreign_entries();
    let got: Vec<(&str, &str)> = found.iter().map(|f| (f.id.as_str(), f.kind)).collect();
    assert_eq!(got, vec![(FILES_DIR, "files")]);
    let _ = fs::remove_dir_all(&store.dir);
}

/// TEST-709: a link at `.trash` and at most 20 links in `.files`, sorted.
#[cfg(unix)]
#[test]
fn the_library_names_links_at_the_trash_and_twenty_in_files() {
    let store = temp_store("foreign-links");
    let project = examples::find("hip").unwrap().project();
    store.save_as(None, &project, USER_ACTOR, "Made.").unwrap();
    let out = std::env::temp_dir().join(format!("tectora-foreign-links-{}", now_ms()));
    fs::create_dir_all(&out).unwrap();
    let _ = fs::remove_dir_all(store.trash_dir());
    std::os::unix::fs::symlink(&out, store.trash_dir()).unwrap();
    let files = store.dir.join(FILES_DIR);
    fs::create_dir_all(&files).unwrap();
    for n in 0..25 {
        std::os::unix::fs::symlink(&out, files.join(format!("link-{n:02}"))).unwrap();
    }
    // Hidden names are left to the system.
    std::os::unix::fs::symlink(&out, files.join(".hidden")).unwrap();
    let found = store.foreign_entries();
    assert_eq!(found[0].id, TRASH_DIR);
    assert_eq!(found[0].kind, "trash");
    let linked: Vec<String> = found[1..].iter().map(|f| f.id.clone()).collect();
    let want: Vec<String> = (0..20)
        .map(|n| format!("{FILES_DIR}/link-{n:02}"))
        .collect();
    assert_eq!(linked, want);
    assert!(found[1..].iter().all(|f| f.kind == "job_files"));
    let _ = fs::remove_dir_all(&store.dir);
    let _ = fs::remove_dir_all(&out);
}

/// Audit 2026-11-22 HUNT-501: a folder in place of a job's lock file
/// turned locking off for good (two writers then overwrote each other).
/// An empty folder is replaced by a lock file; a folder with files in
/// it refuses the save, `foreign_entry`, and the job stays as it was.
#[test]
fn a_folder_in_place_of_a_lock_file_is_replaced_or_refuses_the_save() {
    let store = temp_store("lock-dir");
    let project = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &project, USER_ACTOR, "Made.").unwrap();
    let lock = store.activity_dir().join(format!("{id}.lock"));
    let _ = fs::remove_file(&lock);
    fs::create_dir(&lock).unwrap();
    let mut p = project.clone();
    p.notes = "one".into();
    store
        .save_as(Some(id.clone()), &p, "claude", "One.")
        .unwrap();
    assert!(
        fs::symlink_metadata(&lock).unwrap().is_file(),
        "a lock file again"
    );
    // A folder with something in it is not Tectora's to remove.
    fs::remove_file(&lock).unwrap();
    fs::create_dir(&lock).unwrap();
    fs::write(lock.join("keep.txt"), "x").unwrap();
    p.notes = "two".into();
    let e = store
        .save_as(Some(id.clone()), &p, "claude", "Two.")
        .unwrap_err();
    assert_eq!(e.code(), "foreign_entry", "{e}");
    assert!(e.to_string().contains("lock"), "{e}");
    assert_eq!(
        store.save(Some(id.clone()), &p).unwrap_err().code(),
        "foreign_entry"
    );
    assert_eq!(store.load(&id).unwrap().notes, "one");
    assert_eq!(fs::read_to_string(lock.join("keep.txt")).unwrap(), "x");
    // The same for the creation lock of new jobs.
    let new = store.activity_dir().join(".new.lock");
    let _ = fs::remove_file(&new);
    fs::create_dir(&new).unwrap();
    fs::write(new.join("keep.txt"), "x").unwrap();
    assert_eq!(store.save(None, &p).unwrap_err().code(), "foreign_entry");
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 HUNT-502: a writer that saw a pipe at the lock path
/// before another one replaced it never removes the other's live lock
/// file; a second writer then waits for that lock.
#[cfg(unix)]
#[test]
fn a_stale_look_at_an_odd_lock_never_removes_a_live_lock_file() {
    use std::os::unix::fs::MetadataExt;
    let store = temp_store("lock-stale");
    fs::create_dir_all(store.activity_dir()).unwrap();
    let path = store.activity_dir().join("x.lock");
    let held = take_lock_file(&path).unwrap().unwrap();
    let ino = fs::metadata(&path).unwrap().ino();
    // What the other writer does after it saw the pipe that was there.
    replace_odd_lock(&path).unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().ino(),
        ino,
        "the live lock was removed"
    );
    let (tx, rx) = std::sync::mpsc::channel();
    let p = path.clone();
    std::thread::spawn(move || {
        let second = take_lock_file(&p).unwrap().unwrap();
        let _ = tx.send(());
        drop(second);
    });
    assert!(
        rx.recv_timeout(std::time::Duration::from_millis(300))
            .is_err(),
        "a second writer took the lock while it was held"
    );
    drop(held);
    assert!(rx.recv_timeout(std::time::Duration::from_secs(10)).is_ok());
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 HUNT-501, HUNT-502: two writers that find an odd
/// entry (a folder, a pipe, a link) at a job's lock path at the same
/// moment both end up holding one lock: no change is lost.
#[cfg(unix)]
#[test]
fn two_writers_finding_an_odd_lock_at_once_lose_no_change() {
    let store = temp_store("lock-race");
    let project = examples::find("hip").unwrap().project();
    let id = store.save_as(None, &project, USER_ACTOR, "Made.").unwrap();
    let lock = store.activity_dir().join(format!("{id}.lock"));
    let outside = std::env::temp_dir().join(format!("tectora-race-link-{}", now_ms()));
    let mut lost = Vec::new();
    for trial in 0..60 {
        let _ = fs::remove_file(&lock);
        let _ = fs::remove_dir(&lock);
        match trial % 3 {
            0 => fs::create_dir(&lock).unwrap(),
            1 => {
                let made = std::process::Command::new("mkfifo")
                    .arg(&lock)
                    .status()
                    .is_ok_and(|s| s.success());
                if !made {
                    fs::create_dir(&lock).unwrap();
                }
            }
            _ => std::os::unix::fs::symlink(&outside, &lock).unwrap(),
        }
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let writers: Vec<_> = ["a", "b"]
            .into_iter()
            .map(|who| {
                let (dir, id, barrier) = (store.dir.clone(), id.clone(), Arc::clone(&barrier));
                std::thread::spawn(move || {
                    let store = Store::at(dir);
                    barrier.wait();
                    loop {
                        let base = store.load(&id).unwrap();
                        let mut p = base.clone();
                        p.notes.push_str(&format!("{who}{trial};"));
                        match store.save_as_checked(&id, &p, "claude", "Note.", Some(&base)) {
                            Ok(CheckedSave::Saved { .. }) => return,
                            Ok(CheckedSave::Conflict { .. }) => continue,
                            Err(e) => panic!("{who}{trial}: {e}"),
                        }
                    }
                })
            })
            .collect();
        for w in writers {
            w.join().unwrap();
        }
        let notes = store.load(&id).unwrap().notes;
        for who in ["a", "b"] {
            if !notes.contains(&format!("{who}{trial};")) {
                lost.push(format!("{who}{trial}"));
            }
        }
        assert!(!outside.exists(), "a lock was made outside");
    }
    assert!(lost.is_empty(), "changes lost: {lost:?}");
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 ERR-306: a job saved with a UTF-8 byte order mark
/// (PowerShell 5, Notepad) opens; one in another encoding (cp1250) is
/// unreadable as "not UTF-8 text", not an operating system error.
#[test]
fn a_job_with_a_byte_order_mark_opens_and_one_not_in_utf8_says_so() {
    let store = temp_store("bom");
    let p = examples::find("hip").unwrap().project();
    let mut bytes = b"\xef\xbb\xbf".to_vec();
    bytes.extend(p.to_json().unwrap().as_bytes());
    fs::write(store.dir.join("bom.tectora"), &bytes).unwrap();
    assert_eq!(store.load("bom").unwrap(), p);
    let mut q = p.clone();
    q.notes = "Pozn\u{e1}mka".into();
    // Each letter outside ASCII as one byte, as a Windows code page.
    let cp1250: Vec<u8> = q
        .to_json()
        .unwrap()
        .chars()
        .map(|c| if c.is_ascii() { c as u8 } else { 0xe1 })
        .collect();
    fs::write(store.dir.join("cp.tectora"), cp1250).unwrap();
    let e = store.load("cp").unwrap_err();
    assert_eq!(e.code(), "unreadable", "{e}");
    assert!(e.to_string().contains("not UTF-8 text"), "{e}");
    let (_, broken) = store.scan().unwrap();
    assert!(
        broken
            .iter()
            .any(|b| b.id == "cp" && b.code == "unreadable"),
        "{broken:?}"
    );
    assert!(!broken.iter().any(|b| b.id == "bom"), "{broken:?}");
    // The same for a file opened from elsewhere.
    let outside = std::env::temp_dir().join(format!("tectora-bom-{}.tectora", now_ms()));
    fs::write(&outside, &bytes).unwrap();
    let id = crate::bundle::open_path(&store, &outside).unwrap();
    assert_eq!(store.load(&id).unwrap().parts, p.parts);
    let _ = fs::remove_file(&outside);
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-301: of a log over the bound only its newest whole lines are read.
#[test]
fn of_a_long_log_only_the_newest_whole_lines_are_read() {
    let store = temp_store("tail");
    let p = store.dir.join("log.jsonl");
    fs::write(&p, b"aaaa\nbbbb\ncccc\n").unwrap();
    assert_eq!(read_newest_lines(&p, 100).unwrap(), b"aaaa\nbbbb\ncccc\n");
    assert_eq!(read_newest_lines(&p, 10).unwrap(), b"bbbb\ncccc\n");
    assert_eq!(read_newest_lines(&p, 9).unwrap(), b"cccc\n");
    assert_eq!(read_newest_lines(&p, 3).unwrap(), b"");
    let _ = fs::remove_dir_all(&store.dir);
}

/// ARCH-204: a job file over [`MAX_JOB_FILE`] is not read.
#[test]
fn a_job_file_over_the_size_bound_is_not_read() {
    let store = temp_store("huge");
    let f = fs::File::create(store.dir.join("big.tectora")).unwrap();
    f.set_len(MAX_JOB_FILE + 1).unwrap();
    let e = store.load("big").unwrap_err();
    assert_eq!(e.code(), "unreadable");
    assert!(e.to_string().contains("larger than"), "{e}");
    assert_eq!(store.load("none").unwrap_err().code(), "not_found");
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn saves_of_one_job_wait_for_each_other() {
    // The check and the write happen under the job's lock file, which
    // the app and the MCP server (separate processes) both take.
    let store = temp_store("checked-lock");
    let base = examples::find("gable").unwrap().project();
    let id = store.save(None, &base).unwrap();
    let held = store.lock(&id).expect("lock file");
    let (tx, rx) = std::sync::mpsc::channel();
    let (dir, id2, b2) = (store.dir.clone(), id.clone(), base.clone());
    let t = std::thread::spawn(move || {
        let other = Store::new(dir).unwrap();
        let mut mine = b2.clone();
        mine.parts[0].edges[0].overhang = 0.9;
        let r = other.save_checked(&id2, &mine, &b2).unwrap();
        tx.send(()).unwrap();
        r
    });
    assert!(
        rx.recv_timeout(std::time::Duration::from_millis(300))
            .is_err(),
        "the save waits while the lock is held"
    );
    // Meanwhile the holder writes: the waiting save must see it.
    let mut ai = base.clone();
    ai.parts[0].edges[2].pitch_deg = 41.0;
    store.write(&id, &ai, false).unwrap();
    drop(held);
    assert!(matches!(t.join().unwrap(), CheckedSave::Conflict { .. }));
    assert_eq!(store.load(&id).unwrap(), ai);
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_vanished_jobs_folder_is_reported_not_created_again() {
    let store = temp_store("vanished");
    let p = examples::find("hip").unwrap().project();
    store.save_as(None, &p, USER_ACTOR, "create").unwrap();
    fs::remove_dir_all(&store.dir).unwrap();
    assert!(store.scan().is_err());
    store.set_live(&LiveStatus {
        ts_ms: 1,
        actor: "claude".into(),
        message: "x".into(),
        project_id: None,
        follow: false,
        kind: None,
        name: None,
    });
    assert!(store.save_as(None, &p, "claude", "again").is_err());
    assert!(store.save(None, &p).is_err());
    assert!(!store.dir.exists());
}

#[test]
fn saves_are_synced_to_disk_before_they_replace_the_file() {
    // ERR-006: without a sync a power cut after the rename can leave an
    // empty job file.
    let store = temp_store("sync");
    let synced = || SYNCED.with(|s| s.get());
    let start = synced();
    let id = store.save(None, &Project::new("Sync")).unwrap();
    assert!(synced() > start, "the job file is synced");
    let start = synced();
    store
        .save_as(
            Some(id.clone()),
            &Project::new("Sync 2"),
            "claude",
            "rename",
        )
        .unwrap();
    assert!(
        synced() >= start + 2,
        "the change log and the job file are synced"
    );
    let start = synced();
    store.add_attachment(&id, "plan.pdf", b"%PDF").unwrap();
    assert!(synced() > start, "an attached file is synced");
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-21 ARCH-002: a named pipe is refused before it is
/// opened, so nothing waits for a writer that never comes.
#[cfg(unix)]
#[test]
fn a_named_pipe_is_refused_without_waiting() {
    let store = temp_store("fifo");
    let id = store
        .save(None, &examples::find("gable").unwrap().project())
        .unwrap();
    let pipe = store.dir.join("pipe.pdf");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .is_ok_and(|s| s.success());
    if !made {
        eprintln!("mkfifo not available, skipped");
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let (dir, p) = (store.dir.clone(), pipe.clone());
    std::thread::spawn(move || {
        let store = Store::at(dir);
        let attach = store.attach_file(&id, &p).map_err(|e| e.code);
        let open = open_regular(&p, 1 << 20).map(|_| ()).map_err(|e| e.code);
        let _ = tx.send((attach, open));
    });
    let (attach, open) = rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("refused without waiting for a writer");
    assert_eq!(attach, Err("not_a_file"));
    assert_eq!(open, Err("not_a_file"));
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-23 ERR-1002 / ARCH-1001 (design A1): Revert, Revert
/// all, putting the offer's figures back and Accept wait for a held
/// lock only briefly, then answer `busy` with nothing written; once the
/// lock is free each works.
#[test]
fn short_actions_answer_busy_while_another_program_holds_the_lock() {
    let wait = std::time::Duration::from_millis(150);
    let store = temp_store("busy").with_action_wait(wait);
    let (id, _) = old_offer(&store);
    let done = store.refresh_entry(&id).unwrap().expect("recalculated");
    let mut q = store.load(&id).unwrap();
    q.notes = "AI".into();
    store
        .save_as(Some(id.clone()), &q, "claude", "Notes")
        .unwrap();
    let last = store.activity(&id).last().unwrap().ts_ms;
    let file = fs::read(store.path(&id).unwrap()).unwrap();
    let log = store.activity(&id).len();
    let reviewed = store.reviewed_at(&id);
    let held = store.lock(&id).unwrap().expect("a lock");
    let busy = |r: Result<(), StoreError>| {
        let e = r.unwrap_err();
        assert_eq!(e.code(), "busy", "{e}");
        assert_eq!(e.id(), Some(id.as_str()));
    };
    let started = std::time::Instant::now();
    busy(
        store
            .revert_last_expecting(&id, USER_ACTOR, None, Some(last))
            .map(|_| ()),
    );
    busy(store.revert_last(&id, "claude", Some("Undo")).map(|_| ()));
    busy(
        store
            .revert_to_counted(&id, last, USER_ACTOR, None)
            .map(|_| ()),
    );
    busy(
        store
            .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
            .map(|_| ()),
    );
    busy(store.mark_reviewed(&id, last).map(|_| ()));
    let took = started.elapsed();
    assert!(took >= wait * 5, "{took:?}");
    assert!(took < std::time::Duration::from_secs(5), "{took:?}");
    assert_eq!(fs::read(store.path(&id).unwrap()).unwrap(), file);
    assert_eq!(store.activity(&id).len(), log);
    assert_eq!(store.reviewed_at(&id), reviewed);
    drop(held);
    assert_eq!(store.mark_reviewed(&id, last).unwrap(), last);
    store
        .restore_offer_result(&id, done.entry_ts_ms, USER_ACTOR, None)
        .unwrap();
    store
        .revert_last_expecting(&id, USER_ACTOR, None, Some(last))
        .unwrap();
    // The wait is the one opening a job has, a few seconds.
    assert_eq!(Store::at(store.dir.clone()).action_wait, REFRESH_LOCK_WAIT);
    let _ = fs::remove_dir_all(&store.dir);
}
