//! Attachments and copies.

use super::*;

/// Audit 2026-11-22 ARCH-602: with `.files` or `.files/<id>` a link to
/// a folder outside the library, deleting the job, removing a file,
/// copying the job, listing its files for MCP and exporting it are all
/// refused with `foreign_entry`: nothing outside is moved, packed or
/// pruned, and a refused copy leaves no new job behind.
#[cfg(unix)]
#[test]
fn a_linked_files_folder_is_neither_moved_read_nor_copied() {
    let project = examples::find("hip").unwrap().project();
    for rel in [FILES_DIR.to_string(), format!("{FILES_DIR}/ref")] {
        let store = temp_store("files-link-read");
        let outside = std::env::temp_dir().join(format!("tectora-files-out-{}", now_ms()));
        let id = store
            .save_as(Some("ref".into()), &project, USER_ACTOR, "Made.")
            .unwrap();
        store
            .add_attachment(&id, "plan.pdf", b"%PDF precious")
            .unwrap();
        // The real folder moves outside and a link takes its place.
        let at = store.dir.join(&rel);
        fs::create_dir_all(&outside).unwrap();
        let target = outside.join("t");
        fs::rename(&at, &target).unwrap();
        std::os::unix::fs::symlink(&target, &at).unwrap();
        let precious = if rel == FILES_DIR {
            target.join("ref").join("plan.pdf")
        } else {
            target.join("plan.pdf")
        };
        let jobs = store.list().len();
        let foreign = |code: &str, what: &str| {
            assert_eq!(code, "foreign_entry", "{rel}: {what}");
            assert_eq!(
                fs::read(&precious).unwrap(),
                b"%PDF precious",
                "{rel}: {what} changed the file outside"
            );
        };
        foreign(
            store.delete(&id, USER_ACTOR, "Gone.").unwrap_err().code(),
            "delete",
        );
        assert!(store.exists(&id), "{rel}: the job stays");
        foreign(
            store
                .remove_attachment(&id, "plan.pdf", USER_ACTOR, "x")
                .unwrap_err()
                .code,
            "remove_attachment",
        );
        foreign(
            store.try_attachments(&id).unwrap_err().code,
            "try_attachments",
        );
        assert!(
            store.attachments(&id).is_empty(),
            "{rel}: listed from outside"
        );
        foreign(
            store.attachment_path(&id, "plan.pdf").unwrap_err().code,
            "attachment_path",
        );
        let mut copy = project.clone();
        copy.name = "Copy".into();
        for logged in [None, Some(("claude", "Copied."))] {
            foreign(
                store.copy_job(&id, &copy, true, logged).unwrap_err().code,
                "copy_job",
            );
        }
        assert_eq!(store.list().len(), jobs, "{rel}: a refused copy left a job");
        let dest = store.dir.join("x.tectorajob");
        foreign(
            crate::bundle::export(&store, &id, &dest).unwrap_err().code,
            "export",
        );
        assert!(!dest.exists());
        let _ = fs::remove_dir_all(&store.dir);
        let _ = fs::remove_dir_all(&outside);
    }
}

/// Audit 2026-11-22 ARCH-602: a copy whose files cannot all be copied
/// leaves no new job behind.
#[test]
fn a_copy_that_cannot_take_its_files_leaves_no_job() {
    let store = temp_store("copy-fails");
    let project = examples::find("hip").unwrap().project();
    let id = store.save(None, &project).unwrap();
    store.add_attachment(&id, "plan.pdf", b"%PDF").unwrap();
    // Over the size bound: read_regular refuses it.
    let big = store.files_dir(&id).unwrap().join("big.pdf");
    fs::File::create(&big)
        .unwrap()
        .set_len(MAX_ATTACHMENT + 1)
        .unwrap();
    let mut copy = project.clone();
    copy.name = "Copy".into();
    let jobs = store.list().len();
    assert!(store.copy_job(&id, &copy, true, None).is_err());
    assert_eq!(store.list().len(), jobs);
    let made = store.copy_job(&id, &copy, false, None).unwrap();
    assert!(store.exists(&made));
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn attachment_names_stay_plain_file_names_on_every_platform() {
    for bad in [
        "C:x.dll", "x:stream", "NUL.pdf", "nul", "Com1.txt", "lpt9", "a<b", "", ".hidden", "x.",
        "a/b", "a\\b",
    ] {
        assert!(!valid_file_name(bad), "{bad}");
    }
    for ok in [
        "plan.pdf",
        "Řez A-A (2).pdf",
        "nultá verze.pdf",
        "console.txt",
        "výkres.dwg",
    ] {
        assert!(valid_file_name(ok), "{ok}");
    }
}

#[test]
fn only_documents_and_images_open_with_one_click() {
    for ok in ["plan.pdf", "Foto.JPG", "nabidka.xlsx", "rez A-A.dwg"] {
        assert!(Store::opens_directly(ok), "{ok}");
    }
    // ARCH-005: these can carry scripts or macros and no download mark,
    // so their folder is shown; they can still be attached.
    for risky in ["plan.svg", "PLAN.SVG", "offer.xls", "letter.doc", "a.b.xls"] {
        assert!(!Store::opens_directly(risky), "{risky}");
        assert!(Store::can_attach(risky), "{risky}");
    }
    assert!(!Store::can_attach("x.exe") && !Store::can_attach("x.xlsm"));
    for bad in [
        "plan.pdf.exe",
        "Plan strechy.pdf.command",
        "vykres.pdf.lnk",
        "x.js",
        "x.app",
        "x.bat",
        "x.xlsm",
        "pdf",
        ".pdf",
        "x.scr",
        "x.ps1",
        "x.vbs",
        "x.html",
    ] {
        assert!(!Store::opens_directly(bad), "{bad}");
    }
}

#[test]
fn only_regular_files_of_a_sane_size_are_attached() {
    // ARCH-001: `/dev/stdin`, devices, FIFOs and folders were read as
    // files (the MCP server then swallowed its own input, `/dev/zero`
    // filled the memory).
    let store = temp_store("attach-checks");
    let id = store
        .save(None, &examples::find("gable").unwrap().project())
        .unwrap();
    let dir = store.dir.join("in");
    fs::create_dir_all(&dir).unwrap();
    let e = store.attach_file(&id, &dir).unwrap_err();
    assert_eq!(e.code, "not_a_file", "{e}");
    #[cfg(unix)]
    for device in ["/dev/null", "/dev/zero", "/dev/stdin"] {
        let e = store.attach_file(&id, Path::new(device)).unwrap_err();
        assert_eq!(e.code, "not_a_file", "{device}: {e}");
    }
    // Larger than any drawing or photo: refused before it is read
    // (a sparse file, so the test writes nothing).
    let big = dir.join("huge.pdf");
    fs::File::create(&big)
        .unwrap()
        .set_len(MAX_ATTACHMENT + 1)
        .unwrap();
    assert_eq!(store.attach_file(&id, &big).unwrap_err().code, "too_large");
    let missing = store.attach_file(&id, &dir.join("gone.pdf")).unwrap_err();
    assert_eq!(missing.code, "file_not_found");
    let ok = dir.join("plan.pdf");
    fs::write(&ok, b"%PDF").unwrap();
    assert_eq!(store.attach_file(&id, &ok).unwrap(), "plan.pdf");
    assert_eq!(store.attachments(&id).len(), 1);
    let _ = fs::remove_dir_all(&store.dir);
}

#[test]
fn a_second_file_of_one_name_is_kept_beside_the_first() {
    // TEST-010: one name twice, one after the other and at once.
    use std::sync::{Arc, Barrier};
    let store = Arc::new(temp_store("same-file"));
    let id = store.save(None, &Project::new("Plan")).unwrap();
    assert_eq!(
        store.add_attachment(&id, "plan.pdf", b"a").unwrap(),
        "plan.pdf"
    );
    assert_eq!(
        store.add_attachment(&id, "plan.pdf", b"b").unwrap(),
        "plan (2).pdf"
    );
    let read = |name: &str| fs::read(store.attachment_path(&id, name).unwrap()).unwrap();
    assert_eq!(
        (read("plan.pdf"), read("plan (2).pdf")),
        (b"a".to_vec(), b"b".to_vec())
    );
    for round in 0..40 {
        let name = format!("r{round}.pdf");
        let barrier = Arc::new(Barrier::new(2));
        let used: Vec<String> = (0..2u8)
            .map(|k| {
                let (s, b, id, name) = (store.clone(), barrier.clone(), id.clone(), name.clone());
                std::thread::spawn(move || {
                    b.wait();
                    s.add_attachment(&id, &name, &[k]).unwrap()
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect();
        assert_ne!(used[0], used[1], "round {round}");
        let mut bytes: Vec<Vec<u8>> = used.iter().map(|n| read(n)).collect();
        bytes.sort();
        assert_eq!(bytes, [vec![0], vec![1]], "round {round}: a file lost");
    }
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-21 HUNT-108 item 1: a file attached under its composed
/// name is found (removed, read) by its decomposed spelling too, as a
/// client on macOS copies it.
#[test]
fn an_attached_file_is_removed_by_its_decomposed_name() {
    let store = temp_store("names-nfd-remove");
    let id = store
        .save(None, &examples::find("gable").unwrap().project())
        .unwrap();
    let nfc = "Půdorys přízemí.pdf";
    let nfd = "P\u{75}\u{30a}dorys pr\u{30c}i\u{301}zemi\u{301}.pdf";
    assert_eq!(store.add_attachment(&id, nfd, b"a").unwrap(), nfc);
    assert!(store.attachment_path(&id, nfd).unwrap().is_file());
    store
        .remove_attachment(&id, nfd, "Claude", "Old plan")
        .unwrap();
    assert!(store.attachments(&id).is_empty());
    let _ = fs::remove_dir_all(&store.dir);
}

/// Audit 2026-11-21 HUNTIO-001: the app attached any file type, and the
/// bundle of the job then could not be imported anywhere.
#[test]
fn only_types_a_bundle_carries_are_attached() {
    let store = temp_store("attach-types");
    let id = store
        .save(None, &examples::find("gable").unwrap().project())
        .unwrap();
    let dir = store.dir.join("in");
    fs::create_dir_all(&dir).unwrap();
    for name in [
        "Zpráva od zákazníka.msg",
        "fotky.zip",
        "mail.eml",
        "run.command",
    ] {
        let src = dir.join(name);
        fs::write(&src, b"x").unwrap();
        let e = store.attach_file(&id, &src).unwrap_err();
        assert_eq!(e.code, "not_attachable", "{name}: {e}");
    }
    assert!(store.attachments(&id).is_empty());
    let _ = fs::remove_dir_all(&store.dir);
}
