//! Ids, names, reserved actors and error codes.

use super::*;

/// Audit 2026-11-23 ARCH-901: every name only Tectora writes is
/// reserved, in any spelling, and nothing else is.
#[test]
fn every_reserved_actor_is_known_in_any_spelling() {
    for name in [
        "user",
        " User ",
        "tectora",
        "TECTORA",
        "tectora (received)",
        " Tectora (Received) ",
        "tectora (received)\u{200b}",
        "user (received)",
        " User (Received) ",
    ] {
        assert!(is_reserved_actor(name), "{name:?}");
    }
    assert_eq!(
        reserved_actor(" Tectora (Received) "),
        Some(RECEIVED_ENGINE_ACTOR)
    );
    assert_eq!(
        reserved_actor(" USER (received) "),
        Some(RECEIVED_USER_ACTOR)
    );
    for name in ["claude", "AI (tectora)", "tectora received", "users", ""] {
        assert!(!is_reserved_actor(name), "{name:?}");
    }
}

/// Audit 2026-11-22 ARCH-601: a plain file (or a link to itself) named
/// `.files` made every new job spin for ever looking for a free id,
/// holding the creation lock. A new job, a logged new job, a second
/// store on the same library and a restore are now refused with
/// `foreign_entry` at once.
#[test]
fn a_file_named_files_refuses_new_jobs_instead_of_spinning() {
    let project = examples::find("hip").unwrap().project();
    let store = temp_store("files-file");
    let deleted = store.save_as(None, &project, USER_ACTOR, "Made.").unwrap();
    let entry = store.delete(&deleted, USER_ACTOR, "Gone.").unwrap().entry;
    let _ = fs::remove_dir_all(store.dir.join(FILES_DIR));
    fs::write(store.dir.join(FILES_DIR), "x").unwrap();
    type Make = Box<dyn Fn(&Path)>;
    let mut kinds: Vec<(&str, Make)> = vec![("a file", Box::new(|_: &Path| {}))];
    #[cfg(unix)]
    kinds.push((
        "a link to itself",
        Box::new(|dir: &Path| {
            fs::remove_file(dir.join(FILES_DIR)).unwrap();
            std::os::unix::fs::symlink(FILES_DIR, dir.join(FILES_DIR)).unwrap();
        }),
    ));
    for (what, make) in kinds {
        make(&store.dir);
        let dir = store.dir.clone();
        let p = project.clone();
        let entry = entry.clone();
        let codes = within(10, what, move || {
            let one = Store::new(dir.clone()).unwrap();
            let other = Store::new(dir).unwrap();
            [
                one.save(None, &p).unwrap_err().code(),
                one.save_as(None, &p, "claude", "Made.").unwrap_err().code(),
                other.save(None, &p).unwrap_err().code(),
                one.restore(&entry).unwrap_err().code(),
            ]
        });
        assert_eq!(codes, ["foreign_entry"; 4], "{what}");
    }
    let left = fs::read_dir(&store.dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == EXTENSION))
        .count();
    assert_eq!(left, 0, "no job was made");
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-22 ARCH-601: a library whose ids are all taken gives
/// an error, not an endless search.
#[test]
fn picking_a_new_id_gives_up_with_an_error() {
    let store = temp_store("ids-bound");
    let project = examples::find("hip").unwrap().project();
    // Every candidate is taken: a stand-in that says so.
    let picked = store.free_id_with(&project.name, |_| Ok(true));
    assert!(picked.is_err(), "{picked:?}");
    // A path that cannot be checked is an error, not "taken".
    let picked = store.free_id_with(&project.name, |_| {
        Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
    });
    assert_eq!(picked.unwrap_err().code(), "permission_denied");
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn errors_have_stable_codes() {
    let store = temp_store("errors");
    assert_eq!(store.load("nope").unwrap_err().code(), "not_found");
    assert_eq!(store.load("../x").unwrap_err().code(), "invalid_id");
    assert_eq!(
        store.delete("nope", USER_ACTOR, "test").unwrap_err().code(),
        "not_found"
    );
    fs::write(store.dir.join("bad.tectora"), "{ not json").unwrap();
    let e = store.load("bad").unwrap_err();
    assert_eq!(e.code(), "unreadable");
    assert_eq!(e.id(), Some("bad"));
    assert_eq!(StoreError::Busy("x".into()).code(), "busy");
    assert_eq!(StoreError::Busy("x".into()).id(), Some("x"));
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn slug_handles_czech_names() {
    assert_eq!(slug("Rodinný dům Říčany"), "rodinny-dum-ricany");
    // HUNT-204 item 3: ligatures, `ß` and the three spellings of Å.
    assert_eq!(slug("ﬁle ﬂat"), "file-flat");
    assert_eq!(slug("Straße"), "strasse");
    for a in ["\u{c5}", "A\u{30a}", "\u{212b}"] {
        assert_eq!(slug(a), "a", "{a:?}");
    }
    assert_eq!(slug("  "), "navrh");
    let store = Store::at(PathBuf::from("/nonexistent-tectora-dir"));
    assert_eq!(store.new_id("Con"), "con-navrh");
    assert!(
        store
            .path(&store.new_id(&"dlouhy nazev ".repeat(40)))
            .is_ok()
    );
}

#[test]
fn rejects_path_traversal() {
    let store = Store::at(PathBuf::from("/tmp/x"));
    assert!(store.path("../etc/passwd").is_err());
    assert!(store.path("ok-id").is_ok());
    assert!(store.path("rodinny-dum-2").is_ok());
    assert!(store.path("Dům Říčany").is_ok());
    for bad in [
        "",
        ".hidden",
        "a/b",
        "a\\b",
        "C:evil",
        "x:stream",
        "CON",
        "nul",
        "com1",
        "trailing.",
        "trailing ",
        "a\nb",
        "q?",
        "a*b",
    ] {
        assert!(store.path(bad).is_err(), "{bad:?} must be rejected");
    }
    assert!(store.path(&"x".repeat(MAX_ID_LEN + 1)).is_err());
}

#[test]
fn two_new_jobs_with_one_name_saved_at_once_are_both_kept() {
    // TEST-001: the id was picked before the lock, so both saves got
    // `novak` and the second replaced the first.
    use std::sync::{Arc, Barrier};
    let store = Arc::new(temp_store("same-name"));
    for round in 0..40 {
        let barrier = Arc::new(Barrier::new(2));
        let ids: Vec<String> = (0..2)
            .map(|k| {
                let (s, b) = (store.clone(), barrier.clone());
                std::thread::spawn(move || {
                    let mut p = Project::new(format!("Novák {round}"));
                    p.job.customer = format!("customer {k}");
                    b.wait();
                    if k == 0 {
                        s.save(None, &p).unwrap()
                    } else {
                        s.save_as(None, &p, "claude", "create").unwrap()
                    }
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect();
        assert_ne!(ids[0], ids[1], "round {round}");
        let customers: Vec<String> = ids
            .iter()
            .map(|id| store.load(id).unwrap().job.customer)
            .collect();
        assert_ne!(customers[0], customers[1], "round {round}: one job lost");
    }
    assert_eq!(store.list().len(), 80);
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_new_job_never_adopts_files_or_history_left_by_an_old_one() {
    // ERR-005: leftovers of a job named "Novák" must not appear on the
    // next job of that name.
    let store = temp_store("leftovers");
    let files = store.dir.join(FILES_DIR).join("novak");
    fs::create_dir_all(&files).unwrap();
    fs::write(files.join("plan.pdf"), b"%PDF old customer").unwrap();
    fs::create_dir_all(store.activity_dir()).unwrap();
    let old = Project::new("Novák");
    let entry = ActivityEntry {
        ts_ms: 1,
        actor: "claude".into(),
        summary: "old".into(),
        before: None,
        changes: Vec::new(),
        after: Some(old.clone()),
        undid_from: None,
        restores: None,
        reason: None,
    };
    fs::write(
        store.activity_dir().join("novak-2.jsonl"),
        serde_json::to_string(&entry).unwrap() + "\n",
    )
    .unwrap();
    fs::write(
        store.activity_dir().join("novak-3.review.json"),
        r#"{"accepted_ms":5}"#,
    )
    .unwrap();
    for saved in [
        store.save(None, &old).unwrap(),
        store.save_as(None, &old, USER_ACTOR, "create").unwrap(),
    ] {
        assert!(
            !["novak", "novak-2", "novak-3"].contains(&saved.as_str()),
            "{saved}"
        );
        assert!(store.attachments(&saved).is_empty());
        assert!(store.activity(&saved).len() <= 1);
        assert_eq!(store.reviewed_at(&saved), 0);
    }
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-21 ARCH-004: Microsoft's device names, also with the
/// superscript digits, 0, the console names and before a dot in ids.
#[test]
fn every_windows_device_name_is_refused_in_ids_and_file_names() {
    let devices = [
        "COM¹", "com²", "LPT³", "lpt¹", "COM0", "lpt0", "CONIN$", "conout$", "Con", "aux", "COM9",
        "LPT5",
    ];
    for d in devices {
        for name in [d.to_string(), format!("{d}.pdf"), format!("{d}.x.pdf")] {
            assert!(!valid_file_name(&name), "{name}");
        }
        assert!(!valid_id(d), "{d}");
    }
    let store = Store::at(PathBuf::from("/tmp/x"));
    for id in ["con.x", "com1.x", "nul.tectora", "CONIN$", "lpt²"] {
        assert!(store.path(id).is_err(), "{id}");
    }
    assert!(!valid_file_name("CON .txt"));
    assert_eq!(store.new_id("Com0"), "com0-navrh");
    for ok in [
        "com10.pdf",
        "comp.pdf",
        "lpt.pdf",
        "console.txt",
        "com-1.pdf",
        "conin.pdf",
    ] {
        assert!(valid_file_name(ok), "{ok}");
    }
}

/// Audit 2026-11-21 HUNTIO-007: a name decomposed on macOS gives the
/// same id and the same attachment as its precomposed spelling, and an
/// attachment name cannot hide what it is behind invisible characters.
#[test]
fn decomposed_names_and_invisible_characters_in_names() {
    assert_eq!(slug("Nov\u{79}\u{301} D\u{75}\u{30a}m"), "novy-dum");
    let store = temp_store("names-nfc");
    let id = store
        .save(None, &examples::find("gable").unwrap().project())
        .unwrap();
    let nfc = "Půdorys přízemí.pdf";
    let nfd = "P\u{75}\u{30a}dorys pr\u{30c}i\u{301}zemi\u{301}.pdf";
    assert_eq!(store.add_attachment(&id, nfc, b"a").unwrap(), nfc);
    assert_eq!(
        store.add_attachment(&id, nfd, b"b").unwrap(),
        "Půdorys přízemí (2).pdf"
    );
    for bad in [
        "file\u{202e}gnp.pdf",
        "plan\u{200b}.pdf",
        "\u{feff}plan.pdf",
    ] {
        assert!(!valid_file_name(bad), "{bad:?}");
        assert_eq!(
            store.add_attachment(&id, bad, b"x").unwrap_err().code,
            "invalid_name"
        );
    }
    let _ = fs::remove_dir_all(&store.dir);
}
