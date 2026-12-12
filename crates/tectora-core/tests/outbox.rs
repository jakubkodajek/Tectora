//! The report outbox (`tectora_core::outbox`), plan-delivery D1-D7 and the
//! core part of D16 (ADR 0008). Written before the module exists: this file
//! does not compile until `outbox` is a public module with the API sketched in
//! the plan, plus the test-side additions listed under "Test-side API" in
//! `target/work/bug-report/plan-delivery.md` (`Limits`, `enqueue_with`).
//!
//! No network and no sleeps: the sender is a closure, time is a parameter.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, Once};
use std::time::Duration;

use proptest::prelude::*;
use serde_json::{Value, json};
use tectora_core::applog;
use tectora_core::bugreport::{self, Dest, Include, Manifest, Request, Source};
use tectora_core::outbox::{self, Limits, Outbox, Receipt, SendFailure};
use tectora_core::store::{Store, now_ms};

const CUSTOMER: &str = "Jan Novák";
const ADDRESS: &str = "Adresa-ZQX-47";

fn tmp(name: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let d = std::env::temp_dir().join(format!(
        "tectora-outbox-{name}-{}-{}-{n}",
        std::process::id(),
        now_ms()
    ));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// One log folder and one config folder for every test of this binary, set
/// before anything reads them.
fn env() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let base = std::env::temp_dir().join(format!("tectora-outbox-env-{}", std::process::id()));
        fs::create_dir_all(base.join("logs")).unwrap();
        fs::create_dir_all(base.join("cfg")).unwrap();
        unsafe {
            std::env::set_var("TECTORA_LOG_DIR", base.join("logs"));
            std::env::set_var("TECTORA_CONFIG_DIR", base.join("cfg"));
        }
        applog::init("app");
    });
}

fn all() -> Include {
    Include {
        job: true,
        customer: true,
        files: true,
        history: true,
        snapshot: true,
        log: true,
    }
}

fn bare() -> Include {
    Include {
        job: false,
        customer: true,
        files: false,
        history: false,
        snapshot: false,
        log: false,
    }
}

fn request(job_id: Option<&str>, stamp: &str, include: Include) -> Request {
    Request {
        description: format!("The roof is flat after I moved the wall {stamp}"),
        job_id: job_id.map(str::to_string),
        include,
        source: Source::App,
        reporter: "user".into(),
        local_stamp: Some(stamp.into()),
        client: json!({
            "ui": { "locale": "cs", "theme": "dark", "screen": "editor", "layout": "split",
                    "window": [1440, 900], "webgl": true },
            "actions": [{ "ts_ms": 1, "kind": "command", "name": "ACTION-NAME-ZQX", "ok": true, "code": null, "ms": 12 }],
            "notices": [{ "ts_ms": 2, "kind": "error", "code": "io", "title": "t", "detail": "NOTICE-DETAIL-ZQX" }],
        }),
        editor_project: None,
        plan_svg: None,
        model_png: None,
    }
}

/// A distinct, valid `YYYYMMDD-HHMMSS` per `n` (up to 1440).
fn stamp(n: usize) -> String {
    format!("20261128-{:02}{:02}00", n / 60, n % 60)
}

/// Deterministic bytes that do not compress.
fn noise(len: usize, seed: u64) -> Vec<u8> {
    let mut x = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

fn png(len: usize) -> Vec<u8> {
    let mut b = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    b.extend(noise(len, 9));
    b
}

fn job_with(store: &Store, name: &str, attachment_len: usize, saves: usize) -> String {
    let mut p = tectora_core::examples::find("hip").unwrap().project();
    p.name = name.into();
    p.job.customer = CUSTOMER.into();
    p.job.address = ADDRESS.into();
    let id = store.save(None, &p).unwrap();
    for i in 0..saves {
        p.parts[0].edges[0].pitch_deg = 20.0 + i as f64 * 0.25;
        let why: String = noise(150, i as u64)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        store.save_as(Some(id.clone()), &p, "AI", &why).unwrap();
    }
    store
        .add_attachment(
            &id,
            "pudorys.pdf",
            &[b"%PDF-1.4 ".to_vec(), noise(attachment_len, 1)].concat(),
        )
        .unwrap();
    store
        .add_attachment(
            &id,
            "rez.pdf",
            &[b"%PDF-1.4 ".to_vec(), noise(attachment_len, 2)].concat(),
        )
        .unwrap();
    id
}

fn setup(name: &str) -> (PathBuf, Store, Outbox) {
    env();
    let d = tmp(name);
    let store = Store::new(d.join("lib")).unwrap();
    let ob = Outbox::at(&d.join("reports"));
    (d, store, ob)
}

fn files_in(dir: &Path) -> BTreeSet<String> {
    match fs::read_dir(dir) {
        Ok(rd) => rd
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect(),
        Err(_) => BTreeSet::new(),
    }
}

fn zip_path(root: &Path, file_name: &str) -> PathBuf {
    root.join("outbox").join(file_name)
}
fn sidecar_path(root: &Path, file_name: &str) -> PathBuf {
    zip_path(root, file_name).with_extension("json")
}
fn lock_path(root: &Path, file_name: &str) -> PathBuf {
    zip_path(root, file_name).with_extension("lock")
}
fn sidecar(root: &Path, file_name: &str) -> Value {
    serde_json::from_slice(&fs::read(sidecar_path(root, file_name)).unwrap()).unwrap()
}
fn write_sidecar(root: &Path, file_name: &str, v: &Value) {
    fs::write(
        sidecar_path(root, file_name),
        serde_json::to_vec(v).unwrap(),
    )
    .unwrap();
}

fn root_of(d: &Path) -> PathBuf {
    d.join("reports")
}

fn ok_receipt() -> Result<Receipt, SendFailure> {
    Ok(Receipt {
        file_id: "FILE1".into(),
        issue_url: Some("https://github.com/o/r/issues/7".into()),
    })
}

fn is_hex32(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn state_of(ob: &Outbox, file_name: &str) -> (String, Option<String>) {
    let l = serde_json::to_value(ob.list(100).unwrap()).unwrap();
    let r = l["reports"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["file_name"] == file_name)
        .unwrap_or_else(|| panic!("{file_name} not listed: {l}"))
        .clone();
    (
        r["state"].as_str().unwrap().to_string(),
        r["last_error"].as_str().map(str::to_string),
    )
}

const T0: u64 = 2_000_000_000_000;

// =================================================================== D1

#[test]
fn enqueue_writes_a_valid_report_and_a_sidecar_and_nothing_else() {
    let (d, store, ob) = setup("d1");
    let id = job_with(&store, "Novák dům", 2000, 1);
    let q = ob
        .enqueue(&store, &request(Some(&id), "20261128-143012", all()), false)
        .unwrap();
    let root = root_of(&d);
    let dir = root.join("outbox");

    let names = files_in(&dir);
    let zip_name = q.file_name.clone();
    let side = sidecar_path(&root, &zip_name);
    let expect: BTreeSet<String> = [
        zip_name.clone(),
        side.file_name().unwrap().to_string_lossy().to_string(),
    ]
    .into();
    assert_eq!(names, expect, "no .part, temp or lock file is left");
    assert!(bugreport::is_report_name(&zip_name));

    let r = bugreport::read(&dir, &zip_name).expect("bugreport::read accepts the queued ZIP");
    let entries: Vec<String> = r["manifest"]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap().to_string())
        .collect();
    assert!(
        entries.contains(&"job/files/pudorys.pdf".to_string()),
        "{entries:?}"
    );
    assert!(
        entries.contains(&"job/files/rez.pdf".to_string()),
        "{entries:?}"
    );

    let s = sidecar(&root, &zip_name);
    assert_eq!(s["v"], 1);
    assert!(is_hex32(s["id"].as_str().unwrap()), "{s}");
    assert_eq!(s["id"], q.id);
    assert_eq!(s["state"], "waiting");
    assert_eq!(s["attempts"], 0);
    assert_eq!(s["file_name"], zip_name);
    assert_eq!(
        s["size"],
        fs::metadata(zip_path(&root, &zip_name)).unwrap().len()
    );
    assert!(s["queued_ms"].as_u64().unwrap() > 0);
    assert!(s["last_error"].is_null());
    assert!(s["meta"].is_object());
    assert_eq!(ob.counts().waiting, 1);
}

#[test]
fn a_refused_report_leaves_the_outbox_empty() {
    let (d, store, ob) = setup("d1-fail");
    let mut req = request(None, "20261128-143012", bare());
    req.description = "x".repeat(bugreport::MAX_DESCRIPTION + 1);
    let e = ob.enqueue(&store, &req, false).unwrap_err();
    assert!(!e.code.is_empty());
    assert!(
        files_in(&root_of(&d).join("outbox")).is_empty(),
        "no leftovers"
    );
    assert_eq!(ob.counts().waiting, 0);
}

#[test]
fn every_queued_report_gets_its_own_random_id() {
    let (_d, store, ob) = setup("d1-ids");
    let mut ids = BTreeSet::new();
    for n in 0..5 {
        let q = ob
            .enqueue(&store, &request(None, &stamp(n), bare()), false)
            .unwrap();
        assert!(is_hex32(&q.id), "{}", q.id);
        ids.insert(q.id);
    }
    assert_eq!(ids.len(), 5);
}

#[test]
fn a_build_without_a_relay_keeps_reports_as_local_and_counts_none_as_waiting() {
    let (d, store, ob) = setup("d1-local");
    let q = ob
        .enqueue(&store, &request(None, "20261128-143012", bare()), true)
        .unwrap();
    assert_eq!(sidecar(&root_of(&d), &q.file_name)["state"], "local");
    let c = ob.counts();
    assert_eq!((c.waiting, c.failed, c.local), (0, 0, 1));
    assert_eq!(state_of(&ob, &q.file_name).0, "local");
}

#[test]
fn the_install_id_is_eight_hex_chars_and_the_same_for_every_report() {
    let (d, store, ob) = setup("d1-install");
    let a = ob
        .enqueue(&store, &request(None, &stamp(1), bare()), false)
        .unwrap();
    let b = ob
        .enqueue(&store, &request(None, &stamp(2), bare()), false)
        .unwrap();
    let root = root_of(&d);
    let ia = sidecar(&root, &a.file_name)["meta"]["install"].clone();
    let ib = sidecar(&root, &b.file_name)["meta"]["install"].clone();
    let s = ia.as_str().expect("meta.install");
    assert!(
        s.len() == 8 && s.bytes().all(|c| c.is_ascii_hexdigit()),
        "{s}"
    );
    assert_eq!(ia, ib);
}

// =================================================================== D2

#[test]
fn fitting_drops_drawings_then_history_then_the_3d_picture() {
    let (d, store, ob) = setup("d2");
    let id = job_with(&store, "Fit-Dum", 300_000, 60);
    let mk = |inc: Include| {
        let mut r = request(Some(&id), "20261128-143012", inc);
        r.model_png = Some(png(400_000));
        r
    };
    let full = Include {
        job: true,
        customer: true,
        files: true,
        history: true,
        snapshot: true,
        log: false,
    };
    let measure = |inc: Include| -> u64 {
        let o = Outbox::at(&tmp("d2-measure").join("reports"));
        o.enqueue(&store, &mk(inc), false).unwrap().size
    };
    let s_full = measure(full);
    let s_nf = measure(Include {
        files: false,
        ..full
    });
    let s_nfnh = measure(Include {
        files: false,
        history: false,
        ..full
    });
    let s_none = measure(Include {
        files: false,
        history: false,
        snapshot: false,
        ..full
    });
    assert!(
        s_full > s_nf + 500_000,
        "setup: drawings must dominate {s_full} {s_nf}"
    );
    assert!(
        s_nf > s_nfnh + 3000,
        "setup: history must be sizeable {s_nf} {s_nfnh}"
    );
    assert!(
        s_nfnh > s_none + 300_000,
        "setup: the picture must be sizeable {s_nfnh} {s_none}"
    );
    let margin = 1500;

    let run = |cap: u64, stamp: &str| {
        let mut r = mk(full);
        r.local_stamp = Some(stamp.into());
        ob.enqueue_with(
            &store,
            &r,
            false,
            &Limits {
                max_upload: cap,
                ..Limits::default()
            },
        )
    };
    let left = |q: &outbox::Queued| -> Vec<(String, String)> {
        q.left_out
            .iter()
            .map(|l| (l.part.clone(), l.reason.clone()))
            .collect()
    };

    // Drawings only.
    let q = run(s_nf + margin, "20261128-100000").unwrap();
    assert_eq!(
        left(&q),
        vec![("files".to_string(), "too_large".to_string())]
    );
    assert!(q.size <= s_nf + margin);
    let read = bugreport::read(&root_of(&d).join("outbox"), &q.file_name).unwrap();
    assert_eq!(read["report"]["included"]["files"], false);
    assert_eq!(read["report"]["included"]["history"], true);
    assert!(
        fs::metadata(zip_path(&root_of(&d), &q.file_name))
            .unwrap()
            .len()
            <= s_nf + margin
    );

    // Drawings and history.
    let q = run(s_nfnh + margin, "20261128-100100").unwrap();
    assert_eq!(
        left(&q),
        vec![
            ("files".to_string(), "too_large".to_string()),
            ("history".to_string(), "too_large".to_string())
        ]
    );
    let read = bugreport::read(&root_of(&d).join("outbox"), &q.file_name).unwrap();
    assert_eq!(read["report"]["included"]["files"], false);
    assert_eq!(read["report"]["included"]["history"], false);

    // Drawings, history and the 3D picture.
    let q = run(s_none + margin, "20261128-100200").unwrap();
    assert_eq!(
        left(&q).iter().map(|l| l.0.as_str()).collect::<Vec<_>>(),
        vec!["files", "history", "model"]
    );
    assert!(left(&q).iter().all(|l| l.1 == "too_large"));
    let read = bugreport::read(&root_of(&d).join("outbox"), &q.file_name).unwrap();
    let manifest_left = read["manifest"]["left_out"].to_string();
    assert!(manifest_left.contains("model"), "{manifest_left}");
}

#[test]
fn a_report_that_cannot_fit_is_too_large_and_leaves_the_outbox_empty() {
    let (d, store, ob) = setup("d2-no");
    let id = job_with(&store, "Fit-Dum", 5000, 1);
    let e = ob
        .enqueue_with(
            &store,
            &request(Some(&id), "20261128-143012", all()),
            false,
            &Limits {
                max_upload: 1,
                ..Limits::default()
            },
        )
        .unwrap_err();
    assert_eq!(e.code, "too_large");
    assert!(files_in(&root_of(&d).join("outbox")).is_empty());
}

#[test]
fn attachments_over_the_cap_alone_skip_the_first_build_and_a_small_report_is_untouched() {
    let (_d, store, ob) = setup("d2-att");
    let id = job_with(&store, "Fit-Dum", 200_000, 1);
    let inc = Include {
        log: false,
        snapshot: false,
        ..all()
    };
    let q = ob
        .enqueue_with(
            &store,
            &request(Some(&id), "20261128-143012", inc),
            false,
            &Limits {
                max_upload: 150_000,
                ..Limits::default()
            },
        )
        .unwrap();
    assert!(
        q.left_out
            .iter()
            .any(|l| l.part == "files" && l.reason == "too_large")
    );
    assert!(q.size <= 150_000);
    let q = ob
        .enqueue(&store, &request(Some(&id), "20261128-143013", inc), false)
        .unwrap();
    assert!(
        q.left_out.is_empty(),
        "under the real cap nothing is dropped: {:?}",
        q.left_out
    );
}

// =================================================================== D3

#[test]
fn a_sent_report_is_removed_and_logged_once() {
    let (d, store, ob) = setup("d3");
    let q = ob
        .enqueue(&store, &request(None, "20261128-143012", bare()), false)
        .unwrap();
    let root = root_of(&d);
    let calls = AtomicUsize::new(0);
    let mut seen_id = String::new();
    let r = ob.drain(T0, false, &mut |v: &Value, zip: &Path| {
        calls.fetch_add(1, Ordering::SeqCst);
        assert!(zip.is_file(), "the sender gets the ZIP to read");
        assert!(v["meta"].is_object());
        seen_id = v["id"].as_str().unwrap().to_string();
        ok_receipt()
    });
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(r.sent, 1);
    assert_eq!(seen_id, q.id);
    assert!(
        files_in(&root.join("outbox")).is_empty(),
        "ZIP, sidecar and lock are gone"
    );
    let c = ob.counts();
    assert_eq!((c.waiting, c.failed, c.local), (0, 0, 0));

    let log = fs::read_to_string(root.join("sent.jsonl")).unwrap();
    let lines: Vec<Value> = log
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["id"], q.id);
    assert_eq!(lines[0]["file_id"], "FILE1");
    assert_eq!(lines[0]["issue_url"], "https://github.com/o/r/issues/7");
    assert_eq!(lines[0]["file_name"], q.file_name);
    assert_eq!(lines[0]["source"], "app");
    assert!(lines[0]["sent_ms"].is_u64());
    assert!(
        lines[0]["description"]
            .as_str()
            .unwrap()
            .starts_with("The roof is flat"),
        "{}",
        lines[0]
    );

    let r = ob.drain(T0, true, &mut |_, _| panic!("nothing is left to send"));
    assert_eq!(r.sent, 0);
    assert_eq!(
        fs::read_to_string(root.join("sent.jsonl"))
            .unwrap()
            .lines()
            .count(),
        1
    );

    let l = serde_json::to_value(ob.list(10).unwrap()).unwrap();
    assert_eq!(l["reports"][0]["state"], "sent", "{l}");
}

#[test]
fn the_sent_log_keeps_the_newest_two_hundred() {
    let (d, store, ob) = setup("d3-trim");
    let mut first = String::new();
    let mut last = String::new();
    let mut n = 0;
    while n < 201 {
        for _ in 0..40.min(201 - n) {
            let q = ob
                .enqueue(&store, &request(None, &stamp(n), bare()), false)
                .unwrap();
            if n == 0 {
                first = q.id.clone();
            }
            last = q.id;
            n += 1;
        }
        let r = ob.drain(T0, false, &mut |_, _| ok_receipt());
        assert!(r.sent > 0);
    }
    let log = fs::read_to_string(root_of(&d).join("sent.jsonl")).unwrap();
    assert_eq!(log.lines().count(), outbox::SENT_KEPT);
    assert_eq!(outbox::SENT_KEPT, 200);
    assert!(!log.contains(&first), "the oldest line went");
    assert!(log.contains(&last));
    assert_eq!(ob.counts().waiting, 0);
}

// =================================================================== D4

#[test]
fn a_retry_failure_keeps_the_report_waiting_with_a_backoff() {
    let (d, store, ob) = setup("d4");
    let root = root_of(&d);
    let q = ob
        .enqueue(&store, &request(None, "20261128-143012", bare()), false)
        .unwrap();
    let calls = AtomicUsize::new(0);
    let mut fail = |_: &Value, _: &Path| -> Result<Receipt, SendFailure> {
        calls.fetch_add(1, Ordering::SeqCst);
        Err(SendFailure::Retry {
            code: "offline".into(),
            after_s: None,
        })
    };
    let r = ob.drain(T0, false, &mut fail);
    assert_eq!((r.sent, r.waiting), (0, 1));
    let s = sidecar(&root, &q.file_name);
    assert_eq!(s["state"], "waiting");
    assert_eq!(s["attempts"], 1);
    assert_eq!(s["last_error"], "offline");
    assert_eq!(s["next_try_ms"], T0 + 2 * 60_000, "2^attempts minutes");
    assert!(
        !lock_path(&root, &q.file_name).exists(),
        "the claim is released"
    );
    assert_eq!(ob.counts().waiting, 1);

    // Not due: the sender is not called.
    ob.drain(T0 + 60_000, false, &mut fail);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    // Force ignores the wait.
    ob.drain(T0 + 60_000, true, &mut fail);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(sidecar(&root, &q.file_name)["attempts"], 2);
    // Due: sent without force.
    let due = sidecar(&root, &q.file_name)["next_try_ms"]
        .as_u64()
        .unwrap();
    let r = ob.drain(due, false, &mut |_, _| ok_receipt());
    assert_eq!(r.sent, 1);
}

#[test]
fn the_backoff_never_exceeds_six_hours_and_does_not_overflow() {
    let (d, store, ob) = setup("d4-cap");
    let root = root_of(&d);
    let q = ob
        .enqueue(&store, &request(None, "20261128-143012", bare()), false)
        .unwrap();
    for attempts in [20u64, 59, 60, 63, 64, 1000, u64::MAX - 1] {
        let mut s = sidecar(&root, &q.file_name);
        s["attempts"] = json!(attempts);
        s["next_try_ms"] = json!(0);
        write_sidecar(&root, &q.file_name, &s);
        ob.drain(T0, true, &mut |_, _| {
            Err(SendFailure::Retry {
                code: "offline".into(),
                after_s: None,
            })
        });
        let next = sidecar(&root, &q.file_name)["next_try_ms"]
            .as_u64()
            .unwrap();
        assert!(
            next > T0 && next <= T0 + 6 * 3600 * 1000,
            "attempts {attempts}: {next}"
        );
    }
}

#[test]
fn the_relays_longer_wait_wins_over_the_backoff() {
    let (d, store, ob) = setup("d4-after");
    let root = root_of(&d);
    let q = ob
        .enqueue(&store, &request(None, "20261128-143012", bare()), false)
        .unwrap();
    ob.drain(T0, false, &mut |_, _| {
        Err(SendFailure::Retry {
            code: "rate_limited".into(),
            after_s: Some(10 * 3600),
        })
    });
    let s = sidecar(&root, &q.file_name);
    assert_eq!(s["next_try_ms"], T0 + 10 * 3600 * 1000);
    assert_eq!(s["last_error"], "rate_limited");
}

#[test]
fn a_permanent_failure_marks_the_report_failed_and_is_not_retried_without_force() {
    let (d, store, ob) = setup("d4-perm");
    let root = root_of(&d);
    let q = ob
        .enqueue(&store, &request(None, "20261128-143012", bare()), false)
        .unwrap();
    let calls = AtomicUsize::new(0);
    let mut perm = |_: &Value, _: &Path| -> Result<Receipt, SendFailure> {
        calls.fetch_add(1, Ordering::SeqCst);
        Err(SendFailure::Permanent {
            code: "bad_key".into(),
        })
    };
    let r = ob.drain(T0, false, &mut perm);
    assert_eq!((r.sent, r.failed), (0, 1));
    let s = sidecar(&root, &q.file_name);
    assert_eq!(s["state"], "failed");
    assert_eq!(s["last_error"], "bad_key");
    assert_eq!(
        state_of(&ob, &q.file_name),
        ("failed".into(), Some("bad_key".into()))
    );
    let c = ob.counts();
    assert_eq!((c.waiting, c.failed), (0, 1));

    ob.drain(T0 + 10 * 24 * 3600 * 1000, false, &mut perm);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "not retried by itself, even much later"
    );
    ob.drain(T0, true, &mut |_, _| ok_receipt());
    assert_eq!(ob.counts().failed, 0, "force retries it, and it went");
    assert!(files_in(&root.join("outbox")).is_empty());
}

/// ARCH-002 (fix round 2): a report made by a build without a relay is never
/// uploaded by a background drain, whoever runs it later; only an explicit
/// Send now (`force`) promotes it. (Replaces the round 1 test that also
/// forbade `force`; the owner's decision, fix-r2.md.)
#[test]
fn a_local_report_is_never_sent_by_a_drain_that_is_not_forced() {
    let (d, store, ob) = setup("d4-local");
    let q = ob
        .enqueue(&store, &request(None, "20261128-143012", bare()), true)
        .unwrap();
    for _ in 0..3 {
        let r = ob.drain(T0, false, &mut |_, _| {
            panic!("a local report must not be sent by itself")
        });
        assert_eq!(r.sent, 0);
    }
    assert_eq!(ob.counts().local, 1);
    assert_eq!(ob.counts().waiting, 0, "a drain does not promote it");
    assert_eq!(sidecar(&root_of(&d), &q.file_name)["state"], "local");
    // A later build with a relay opens the same outbox: still nothing by itself.
    let later = Outbox::at(&root_of(&d));
    later.drain(T0 + 86_400_000, false, &mut |_, _| {
        panic!("a local report must not be sent by itself")
    });
    assert_eq!(later.counts().local, 1);
}

#[test]
fn an_explicit_send_now_sends_a_local_report() {
    let (_d, store, ob) = setup("d4-local-force");
    ob.enqueue(&store, &request(None, "20261128-143012", bare()), true)
        .unwrap();
    let calls = AtomicUsize::new(0);
    let r = ob.drain(T0, true, &mut |_, _| {
        calls.fetch_add(1, Ordering::SeqCst);
        ok_receipt()
    });
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(r.sent, 1);
    assert_eq!(ob.counts().local, 0);
}

/// ARCH-001 (fix round 2): the first offline failure ends the drain; the
/// other reports are not tried and count no attempt.
#[test]
fn a_drain_stops_at_the_first_offline_failure() {
    let (d, store, ob) = setup("r2-offline");
    let mut names = Vec::new();
    for n in 0..4 {
        names.push(
            ob.enqueue(&store, &request(None, &stamp(n), bare()), false)
                .unwrap()
                .file_name,
        );
    }
    let calls = AtomicUsize::new(0);
    let r = ob.drain(T0, false, &mut |_, _| {
        calls.fetch_add(1, Ordering::SeqCst);
        Err(SendFailure::Retry {
            code: "offline".into(),
            after_s: None,
        })
    });
    assert_eq!(calls.load(Ordering::SeqCst), 1, "one try, then stop");
    assert_eq!(r.waiting, 4);
    let attempts: u64 = names
        .iter()
        .map(|n| sidecar(&root_of(&d), n)["attempts"].as_u64().unwrap())
        .sum();
    assert_eq!(attempts, 1, "the reports not tried count no attempt");
    assert!(
        names.iter().all(|n| !lock_path(&root_of(&d), n).exists()),
        "no claim is left"
    );
}

/// BUG-3 (fix round 2, narrowed in round 3, ARCH-001): a `next_try_ms` beyond
/// the longest wait the relay may ask for (24 h) is a clock that jumped or a
/// hostile sidecar; it does not park the report.
#[test]
fn a_next_try_far_in_the_future_counts_as_due() {
    let (d, store, ob) = setup("r2-clock");
    let q = ob
        .enqueue(&store, &request(None, "20261128-143012", bare()), false)
        .unwrap();
    let root = root_of(&d);
    for far in [
        T0 + 5 * 365 * 24 * 3600 * 1000,
        T0 + 26 * 3600 * 1000,
        u64::MAX,
    ] {
        let mut s = sidecar(&root, &q.file_name);
        s["next_try_ms"] = json!(far);
        write_sidecar(&root, &q.file_name, &s);
        let calls = AtomicUsize::new(0);
        ob.drain(T0, false, &mut |_, _| {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(SendFailure::Retry {
                code: "server".into(),
                after_s: None,
            })
        });
        assert_eq!(calls.load(Ordering::SeqCst), 1, "next_try_ms {far}");
        let next = sidecar(&root, &q.file_name)["next_try_ms"]
            .as_u64()
            .unwrap();
        assert!(next <= T0 + 24 * 3600 * 1000 + 3_600_000, "{next}");
    }
}

/// BUG-2 (fix round 2): two processes finishing sends at the same time keep
/// every line of the sent log.
#[test]
fn two_drains_finishing_together_lose_no_sent_line() {
    let (d, store, ob) = setup("r2-sentlog");
    for n in 0..40 {
        ob.enqueue(&store, &request(None, &stamp(n), bare()), false)
            .unwrap();
    }
    let root = root_of(&d);
    let start = Arc::new(std::sync::Barrier::new(2));
    let handles: Vec<_> = (0..2)
        .map(|_| {
            let (root, start) = (root.clone(), start.clone());
            std::thread::spawn(move || {
                let o = Outbox::at(&root);
                start.wait();
                o.drain(T0, false, &mut |_, _| ok_receipt()).sent
            })
        })
        .collect();
    let sent: usize = handles.into_iter().map(|h| h.join().unwrap()).sum();
    assert_eq!(sent, 40, "each report was sent once");
    let log = fs::read_to_string(root.join("sent.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 40, "one line per sent report");
    let ids: BTreeSet<&str> = log
        .lines()
        .map(|l| l.split("\"id\":\"").nth(1).unwrap().get(..32).unwrap())
        .collect();
    assert_eq!(ids.len(), 40);
    assert!(
        log.lines()
            .all(|l| serde_json::from_str::<Value>(l).is_ok()),
        "no torn line"
    );
}

/// BUG-4 (fix round 2): two reports with the same file name, the first
/// already sent and deleted, are both listed and read back as themselves.
#[test]
fn two_sent_reports_with_one_file_name_are_both_listed() {
    let (_d, store, ob) = setup("r2-samename");
    let mut ids = Vec::new();
    for text in ["FIRST-ZQX", "SECOND-ZQX"] {
        let mut r = request(None, "20261128-143012", bare());
        r.description = text.into();
        ids.push(ob.enqueue(&store, &r, false).unwrap().id);
        assert_eq!(ob.drain(T0, false, &mut |_, _| ok_receipt()).sent, 1);
    }
    let l = serde_json::to_value(ob.list(10).unwrap()).unwrap();
    let rows = l["reports"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{l}");
    let names: BTreeSet<&str> = rows
        .iter()
        .map(|r| r["file_name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 2, "two sent reports never share a name: {l}");
    let mut seen = BTreeSet::new();
    for n in names {
        let r = ob.read(n).unwrap();
        assert_eq!(r["state"], "sent");
        seen.insert(r["sent"]["id"].as_str().unwrap().to_string());
    }
    assert_eq!(seen, ids.into_iter().collect());
}

#[test]
fn the_drain_result_counts_what_is_left() {
    let (_d, store, ob) = setup("d4-counts");
    for n in 0..3 {
        ob.enqueue(&store, &request(None, &stamp(n), bare()), false)
            .unwrap();
    }
    let calls = AtomicUsize::new(0);
    let r = ob.drain(
        T0,
        false,
        &mut |_, _| match calls.fetch_add(1, Ordering::SeqCst) {
            0 => ok_receipt(),
            1 => Err(SendFailure::Retry {
                code: "server".into(),
                after_s: None,
            }),
            _ => Err(SendFailure::Permanent {
                code: "bad_request".into(),
            }),
        },
    );
    assert_eq!((r.sent, r.waiting, r.failed), (1, 1, 1));
}

// =================================================================== D5

#[test]
fn two_threads_draining_one_outbox_send_each_report_once() {
    let (_d, store, ob) = setup("d5");
    for n in 0..3 {
        ob.enqueue(&store, &request(None, &stamp(n), bare()), false)
            .unwrap();
    }
    let ob = Arc::new(ob);
    let calls = Arc::new(AtomicUsize::new(0));
    // The first sender waits until the other drain has returned, so the two
    // drains really overlap. The timeout only guards a broken claim.
    let finished = Arc::new((Mutex::new(0usize), Condvar::new()));
    let mut handles = Vec::new();
    for _ in 0..2 {
        let (ob, calls, finished) = (ob.clone(), calls.clone(), finished.clone());
        handles.push(std::thread::spawn(move || {
            ob.drain(T0, false, &mut |_, _| {
                calls.fetch_add(1, Ordering::SeqCst);
                let (m, cv) = &*finished;
                let g = m.lock().unwrap();
                let _ = cv
                    .wait_timeout_while(g, Duration::from_secs(3), |n| *n == 0)
                    .unwrap();
                ok_receipt()
            });
            let (m, cv) = &*finished;
            *m.lock().unwrap() += 1;
            cv.notify_all();
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(
        calls.load(Ordering::SeqCst),
        3,
        "once per report, not twice"
    );
    assert_eq!(ob.counts().waiting, 0);
}

#[test]
fn a_fresh_lock_is_respected_and_an_old_one_is_taken_over() {
    let (d, store, ob) = setup("d5-lock");
    let root = root_of(&d);
    let q = ob
        .enqueue(&store, &request(None, "20261128-143012", bare()), false)
        .unwrap();
    let lock = lock_path(&root, &q.file_name);
    fs::write(&lock, "pid").unwrap();
    let now = now_ms();
    let r = ob.drain(now, true, &mut |_, _| {
        panic!("a claimed report is not sent")
    });
    assert_eq!(r.sent, 0);
    assert!(lock.exists(), "somebody else's lock stays");
    assert_eq!(ob.counts().waiting, 1);

    let old = std::time::SystemTime::now() - Duration::from_secs(20 * 60);
    fs::OpenOptions::new()
        .write(true)
        .open(&lock)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let calls = AtomicUsize::new(0);
    let r = ob.drain(now, false, &mut |_, _| {
        calls.fetch_add(1, Ordering::SeqCst);
        ok_receipt()
    });
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "a lock older than 15 minutes is stale"
    );
    assert_eq!(r.sent, 1);
    assert!(!lock.exists());
}

// =================================================================== D6

/// Queue one report and return its name; the caller then damages it.
fn queued(name: &str) -> (PathBuf, Store, Outbox, String) {
    let (d, store, ob) = setup(name);
    let q = ob
        .enqueue(&store, &request(None, "20261128-143012", bare()), false)
        .unwrap();
    (d, store, ob, q.file_name)
}

fn assert_unreadable_and_never_sent(ob: &Outbox, file_name: &str, what: &str) {
    let r = ob.drain(T0, true, &mut |_, _| {
        panic!("{what}: a damaged report must not be sent")
    });
    assert_eq!(r.sent, 0, "{what}");
    let (state, err) = state_of(ob, file_name);
    assert_eq!(state, "failed", "{what}");
    assert!(err.is_some(), "{what}");
    assert!(ob.counts().failed >= 1, "{what}");
}

#[test]
fn a_zip_without_a_sidecar_is_listed_as_unreadable() {
    let (d, _s, ob, name) = queued("d6-nosidecar");
    fs::remove_file(sidecar_path(&root_of(&d), &name)).unwrap();
    assert_unreadable_and_never_sent(&ob, &name, "missing sidecar");
    assert_eq!(state_of(&ob, &name).1.as_deref(), Some("unreadable"));
}

#[test]
fn damaged_sidecars_are_unreadable_and_never_sent() {
    let (d, _s, ob, name) = queued("d6-damaged");
    let root = root_of(&d);
    let good = fs::read(sidecar_path(&root, &name)).unwrap();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("truncated", good[..good.len() / 2].to_vec()),
        ("not json", b"\xff\xfe not json at all".to_vec()),
        ("empty", Vec::new()),
        ("an array", b"[1,2,3]".to_vec()),
        ("oversized", vec![b' '; 6 * 1024 * 1024]),
        ("bad id", br#"{"v":1,"id":"../../etc","file_name":"x","size":1,"queued_ms":1,"attempts":0,"next_try_ms":0,"state":"waiting","last_error":null,"meta":{}}"#.to_vec()),
        ("unknown version", br#"{"v":99}"#.to_vec()),
    ];
    for (what, bytes) in cases {
        fs::write(sidecar_path(&root, &name), &bytes).unwrap();
        assert_unreadable_and_never_sent(&ob, &name, what);
        assert_eq!(
            state_of(&ob, &name).1.as_deref(),
            Some("unreadable"),
            "{what}"
        );
    }
}

#[test]
fn a_sidecar_that_names_another_file_is_not_trusted() {
    let (d, _s, ob, name) = queued("d6-name");
    let root = root_of(&d);
    let outside = d.join("secret.txt");
    fs::write(&outside, "secret").unwrap();
    for other in [
        "../x",
        "../../secret.txt",
        outside.to_str().unwrap(),
        "other.zip",
        "a/b.zip",
    ] {
        let mut s = sidecar(&root, &name);
        s["file_name"] = json!(other);
        write_sidecar(&root, &name, &s);
        let paths = Mutex::new(Vec::new());
        ob.drain(T0, true, &mut |_, zip| {
            paths.lock().unwrap().push(zip.to_path_buf());
            ok_receipt()
        });
        for p in paths.lock().unwrap().iter() {
            assert_eq!(
                p,
                &zip_path(&root, &name),
                "{other}: only the queued ZIP is ever given out"
            );
        }
        assert!(
            outside.exists(),
            "{other}: nothing outside the outbox is touched"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_the_zip_is_never_followed() {
    let (d, _s, ob, name) = queued("d6-link");
    let root = root_of(&d);
    let target = d.join("secret.zip");
    fs::write(&target, b"PK\x03\x04 secret").unwrap();
    let zip = zip_path(&root, &name);
    fs::remove_file(&zip).unwrap();
    std::os::unix::fs::symlink(&target, &zip).unwrap();
    assert_unreadable_and_never_sent(&ob, &name, "symlink");
    assert!(target.exists());
}

#[test]
fn a_huge_sparse_zip_is_refused_without_reading_it() {
    let (d, _s, ob, name) = queued("d6-sparse");
    let zip = zip_path(&root_of(&d), &name);
    fs::File::create(&zip)
        .unwrap()
        .set_len(300 * 1024 * 1024)
        .unwrap();
    assert_unreadable_and_never_sent(&ob, &name, "300 MB sparse file");
}

#[test]
fn a_stray_non_report_file_in_the_outbox_is_ignored() {
    let (d, _s, ob, name) = queued("d6-stray");
    let dir = root_of(&d).join("outbox");
    fs::write(dir.join("notes.txt"), "x").unwrap();
    fs::write(dir.join("tectora-report-bad.zip"), b"junk").unwrap();
    let r = ob.drain(T0, true, &mut |_, _| ok_receipt());
    assert_eq!(r.sent, 1, "only the real report");
    assert!(dir.join("notes.txt").exists());
    let _ = name;
}

#[test]
fn the_outbox_refuses_a_fifty_first_report_and_removes_nothing() {
    let (d, store, ob) = setup("d6-full");
    assert_eq!(outbox::MAX_QUEUED, 50);
    for n in 0..50 {
        ob.enqueue(&store, &request(None, &stamp(n), bare()), false)
            .unwrap();
    }
    let e = ob
        .enqueue(&store, &request(None, &stamp(50), bare()), false)
        .unwrap_err();
    assert_eq!(e.code, "outbox_full");
    let zips = files_in(&root_of(&d).join("outbox"))
        .into_iter()
        .filter(|f| f.ends_with(".zip"))
        .count();
    assert_eq!(zips, 50);
    assert_eq!(ob.counts().waiting, 50);
}

#[test]
fn the_outbox_refuses_a_report_over_the_byte_cap() {
    let (d, store, ob) = setup("d6-bytes");
    let one = ob
        .enqueue(&store, &request(None, &stamp(0), bare()), false)
        .unwrap()
        .size;
    assert_eq!(outbox::MAX_QUEUED_BYTES, 256 * 1024 * 1024);
    let limits = Limits {
        max_queued_bytes: one * 2 + one / 2,
        ..Limits::default()
    };
    ob.enqueue_with(&store, &request(None, &stamp(1), bare()), false, &limits)
        .unwrap();
    let e = ob
        .enqueue_with(&store, &request(None, &stamp(2), bare()), false, &limits)
        .unwrap_err();
    assert_eq!(e.code, "outbox_full");
    assert_eq!(
        files_in(&root_of(&d).join("outbox"))
            .into_iter()
            .filter(|f| f.ends_with(".zip"))
            .count(),
        2
    );
}

#[test]
fn read_and_discard_take_only_plain_report_names() {
    let (d, _s, ob, name) = queued("d6-names");
    for bad in [
        "../x.zip",
        "/etc/passwd",
        "a/b.zip",
        "tectora-report-x.txt",
        "",
        "..",
        "C:\\x.zip",
    ] {
        assert!(ob.read(bad).is_err(), "{bad}");
        assert!(ob.discard(bad).is_err(), "{bad}");
        assert!(ob.export(bad, &d.join("o.zip")).is_err(), "{bad}");
    }
    let r = ob.read(&name).unwrap();
    assert_eq!(r["state"], "waiting");
    assert!(r["manifest"].is_object() && r["report"].is_object());
    ob.discard(&name).unwrap();
    assert!(
        files_in(&root_of(&d).join("outbox")).is_empty(),
        "ZIP and sidecar are gone"
    );
    assert!(ob.discard(&name).is_err(), "an unknown name is refused");
}

#[test]
fn a_sent_report_is_read_from_the_log_and_cannot_be_discarded() {
    let (_d, store, ob) = setup("d6-sent");
    let q = ob
        .enqueue(&store, &request(None, "20261128-143012", bare()), false)
        .unwrap();
    ob.drain(T0, false, &mut |_, _| ok_receipt());
    let r = ob.read(&q.file_name).unwrap();
    assert_eq!(r["state"], "sent");
    assert_eq!(r["sent"]["id"], q.id);
    assert!(ob.discard(&q.file_name).is_err());
}

#[test]
fn a_queued_report_is_exported_with_save_as_rules() {
    let (d, _s, ob, name) = queued("d6-export");
    let dest = d.join("out.zip");
    ob.export(&name, &dest).unwrap();
    assert!(dest.is_file());
    let bytes = fs::read(&dest).unwrap();
    assert_eq!(bytes, fs::read(zip_path(&root_of(&d), &name)).unwrap());
    assert!(
        ob.export(&name, &d.join("not-a-zip.txt")).is_err(),
        "a plain *.zip name only"
    );
    assert!(ob.export(&name, Path::new("relative.zip")).is_err());
    assert!(
        zip_path(&root_of(&d), &name).exists(),
        "export keeps the queued report"
    );
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 48,
        rng_seed: proptest::test_runner::RngSeed::Fixed(20261129),
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// A sidecar is untrusted input: whatever it holds, listing and draining
    /// never panic, and the sender only ever gets a 32-hex id.
    #[test]
    fn any_sidecar_content_never_panics_and_never_leaks_a_bad_id(
        raw in proptest::collection::vec(any::<u8>(), 0..400),
        id in ".{0,40}",
        file_name in ".{0,60}",
        size in any::<i64>(),
        attempts in any::<i64>(),
        next in any::<f64>(),
        state in prop_oneof![Just("waiting"), Just("failed"), Just("local"), Just("sent"), Just("")],
        last in proptest::option::of(".{0,30}"),
        meta in prop_oneof![Just(json!(null)), Just(json!({})), Just(json!([1])), Just(json!("s"))],
        use_raw in any::<bool>(),
    ) {
        let (d, store, ob) = setup("d6-prop");
        let q = ob.enqueue(&store, &request(None, "20261128-143012", bare()), false).unwrap();
        let root = root_of(&d);
        let bytes = if use_raw {
            raw
        } else {
            serde_json::to_vec(&json!({
                "v": 1, "id": id, "file_name": file_name, "size": size, "queued_ms": 1,
                "attempts": attempts, "next_try_ms": next, "state": state,
                "last_error": last, "meta": meta,
            })).unwrap()
        };
        fs::write(sidecar_path(&root, &q.file_name), bytes).unwrap();
        let _ = ob.list(10);
        let _ = ob.counts();
        let _ = ob.read(&q.file_name);
        ob.drain(T0, true, &mut |v, _| {
            assert!(is_hex32(v["id"].as_str().unwrap_or("")), "the sender got a bad id: {v}");
            ok_receipt()
        });
        let _ = ob.list(10);
        let _ = fs::remove_dir_all(&d);
    }
}

// =================================================================== D7

const ALLOWED_META: [&str; 20] = [
    "description",
    "app_version",
    "engine_version",
    "os",
    "os_version",
    "arch",
    "locale",
    "source",
    "reporter",
    "screen",
    "job_name",
    "job_status",
    "calculation_ok",
    "calculation_error_code",
    "included",
    "left_out",
    "created_ms",
    "install",
    "user_name",
    "test",
];
const REQUIRED_META: [&str; 11] = [
    "description",
    "app_version",
    "engine_version",
    "os",
    "arch",
    "source",
    "reporter",
    "calculation_ok",
    "included",
    "left_out",
    "created_ms",
];

fn report_for(include: Include) -> (Value, Manifest, PathBuf) {
    env();
    let d = tmp("d7");
    let store = Store::new(d.join("lib")).unwrap();
    let id = job_with(&store, "Novák dům", 2000, 2);
    let out = d.join("out");
    fs::create_dir_all(&out).unwrap();
    let mut req = request(Some(&id), "20261128-143012", include);
    req.plan_svg = Some("<svg xmlns=\"http://www.w3.org/2000/svg\"><rect/></svg>".into());
    req.model_png = Some(png(64));
    let c = bugreport::create(&store, &req, &Dest::Folder(out.clone())).unwrap();
    let r = bugreport::read(&out, &c.file_name).unwrap();
    let manifest: Manifest = serde_json::from_value(r["manifest"].clone()).unwrap();
    (r["report"].clone(), manifest, d)
}

#[test]
fn the_issue_has_only_allow_listed_keys_and_no_customer_data() {
    let (report, manifest, d) = report_for(all());
    let meta = outbox::issue_meta(&report, &manifest);
    let text = serde_json::to_string(&meta).unwrap();
    for secret in [
        CUSTOMER,
        "Novák, Jan",
        ADDRESS,
        "NOTICE-DETAIL-ZQX",
        "ACTION-NAME-ZQX",
    ] {
        assert!(!text.contains(secret), "{secret} leaked: {text}");
    }
    assert!(
        !text.contains(d.to_str().unwrap()),
        "an absolute path leaked"
    );
    assert!(!text.contains("/tmp") && !text.contains("C:\\"), "{text}");
    let obj = meta.as_object().expect("meta is an object");
    for k in obj.keys() {
        assert!(
            ALLOWED_META.contains(&k.as_str()),
            "{k} is not allow-listed"
        );
    }
    for k in REQUIRED_META {
        assert!(obj.contains_key(k), "{k} missing: {text}");
    }
    for never in [
        "customer",
        "address",
        "actions",
        "notices",
        "settings",
        "paths",
        "log",
        "job",
        "calculation",
    ] {
        assert!(!obj.contains_key(never), "{never}");
    }
    // Round 22 (ARCH-2101, owner decision 2 of 2026-11-30, superseding the
    // decision of 2026-11-28 this line asserted before): the job name stays
    // in the ZIP even while customer data is ticked.
    assert!(
        meta.get("job_name").is_none(),
        "the job name reached the issue data: {text}"
    );
    assert!(!text.contains("Novák dům"), "{text}");
    assert_eq!(meta["source"], "app");
    assert_eq!(meta["reporter"], "user");
    assert!(
        meta["description"]
            .as_str()
            .unwrap()
            .starts_with("The roof is flat")
    );
    assert_eq!(meta["included"]["files"], true);
}

#[test]
fn without_customer_data_the_issue_has_no_job_name() {
    let (report, manifest, _d) = report_for(Include {
        customer: false,
        ..all()
    });
    let meta = outbox::issue_meta(&report, &manifest);
    let text = serde_json::to_string(&meta).unwrap();
    assert!(meta.get("job_name").is_none_or(Value::is_null), "{text}");
    assert!(!text.contains("Novák"), "{text}");
    assert!(!text.contains(CUSTOMER) && !text.contains(ADDRESS));
}

#[test]
fn the_issue_text_is_cleaned_and_capped_again() {
    let (mut report, manifest, _d) = report_for(all());
    let evil = format!(
        "line one\nA\u{202e}B\u{0007}C\u{2066}D\u{2069}E\u{200f}F\u{0000}G{}",
        "x".repeat(8000)
    );
    report["description"] = json!(evil);
    report["reporter"] = json!("Cl\u{202e}aude\n\u{0007}");
    report["ui"]["screen"] = json!(format!("ed\u{202a}itor{}", "y".repeat(500)));
    let meta = outbox::issue_meta(&report, &manifest);
    for key in ["description", "reporter", "screen"] {
        let s = meta[key]
            .as_str()
            .unwrap_or_else(|| panic!("{key}: {meta}"));
        for c in s.chars() {
            let bidi = matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
            assert!(
                !bidi && (!c.is_control() || (key == "description" && c == '\n')),
                "{key}: U+{:04X}",
                c as u32
            );
        }
    }
    assert!(meta["description"].as_str().unwrap().chars().count() <= 5000);
    assert!(
        meta["description"]
            .as_str()
            .unwrap()
            .starts_with("line one")
    );
    assert!(
        meta["screen"].as_str().unwrap().chars().count() <= 100,
        "short fields stay short"
    );
}

// =================================================================== D16

#[test]
fn the_log_says_what_happened_but_names_no_file_or_job() {
    let (_d, store, ob) = setup("d16-log");
    let id = job_with(&store, "Zqx-Tajny-Dum", 100, 1);
    let q = ob
        .enqueue(&store, &request(Some(&id), "20261128-143012", all()), false)
        .unwrap();
    ob.drain(T0, false, &mut |_, _| {
        Err(SendFailure::Retry {
            code: "offline".into(),
            after_s: None,
        })
    });
    ob.drain(T0, true, &mut |_, _| ok_receipt());
    let log = applog::tail("app", 512 * 1024, 5000);
    for needle in [
        "report queued",
        "report send failed: offline",
        "report sent",
    ] {
        assert!(log.contains(needle), "{needle} missing in\n{log}");
    }
    for secret in [
        "zqx-tajny-dum",
        "Zqx-Tajny-Dum",
        q.file_name.as_str(),
        "github.com",
        "script.google.com",
    ] {
        assert!(
            !log.to_lowercase().contains(&secret.to_lowercase()),
            "{secret} in the log"
        );
    }
}

#[test]
fn the_state_files_hold_no_url_or_key() {
    let (d, store, ob) = setup("d16-state");
    let q = ob
        .enqueue(&store, &request(None, "20261128-143012", bare()), false)
        .unwrap();
    ob.drain(T0, false, &mut |_, _| {
        Err(SendFailure::Retry {
            code: "server".into(),
            after_s: None,
        })
    });
    let side = fs::read_to_string(sidecar_path(&root_of(&d), &q.file_name)).unwrap();
    ob.drain(T0, true, &mut |_, _| ok_receipt());
    let sent = fs::read_to_string(root_of(&d).join("sent.jsonl")).unwrap();
    for text in [side, sent] {
        assert!(!text.contains("script.google.com"));
        assert!(!text.to_lowercase().contains("key"), "{text}");
    }
}

#[test]
fn both_workflows_pass_both_report_secrets_to_the_build() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    for f in ["build.yml", "release.yml"] {
        let text = fs::read_to_string(root.join(f)).unwrap();
        for name in ["TECTORA_REPORT_URL", "TECTORA_REPORT_KEY"] {
            assert!(
                text.contains(&format!("secrets.{name}")),
                "{f} does not pass secrets.{name}"
            );
        }
        assert!(
            !text.contains("echo \"$TECTORA_REPORT"),
            "{f} echoes a secret"
        );
    }
}

// ---- fix round 3 (target/work/bug-report/fix-r3.md) ----

/// ARCH-001: what the relay asked for (here 10 h, as a day limit does) is
/// respected by every later drain, also one that only looks at the clock.
#[test]
fn a_wait_the_relay_asked_for_is_kept_by_the_next_drains() {
    let (_d, store, ob) = setup("r3-wait");
    for n in 0..3 {
        ob.enqueue(&store, &request(None, &stamp(n), bare()), false)
            .unwrap();
    }
    let calls = AtomicUsize::new(0);
    ob.drain(T0, false, &mut |_, _| {
        calls.fetch_add(1, Ordering::SeqCst);
        Err(SendFailure::Retry {
            code: "rate_limited".into(),
            after_s: Some(26_691),
        })
    });
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "a rate limit ends the run like offline"
    );
    for minutes in [1u64, 2, 3, 60, 300] {
        let r = ob.drain(T0 + minutes * 60_000, false, &mut |_, _| {
            calls.fetch_add(1, Ordering::SeqCst);
            ok_receipt()
        });
        assert_eq!(r.sent, 0, "{minutes} min later");
    }
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "no report is re-sent before the relay's wait is over"
    );
    // After the wait, the report goes (the one that was tried; the other two were never tried).
    let r = ob.drain(T0 + 26_700_000, false, &mut |_, _| ok_receipt());
    assert!(r.sent >= 1);
}

/// ARCH-003: a `sent.lock` left by a killed process neither stalls the drain
/// nor costs a report its line in the sent log.
#[test]
fn a_stale_or_fresh_sent_lock_left_behind_loses_no_sent_line() {
    for (what, age_s) in [("fresh", 0u64), ("45 s old", 45)] {
        let (d, store, ob) = setup("r3-sentlock");
        for n in 0..5 {
            ob.enqueue(&store, &request(None, &stamp(n), bare()), false)
                .unwrap();
        }
        let root = root_of(&d);
        let lock = root.join("sent.lock");
        fs::write(&lock, "").unwrap();
        if age_s > 0 {
            let old = std::time::SystemTime::now() - Duration::from_secs(age_s);
            fs::OpenOptions::new()
                .write(true)
                .open(&lock)
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let root2 = root.clone();
        let started = std::time::Instant::now();
        std::thread::spawn(move || {
            let o = Outbox::at(&root2);
            let r = o.drain(T0, false, &mut |_, _| ok_receipt());
            let _ = tx.send(r.sent);
        });
        let sent = rx
            .recv_timeout(Duration::from_secs(40))
            .unwrap_or_else(|_| panic!("{what}: the drain is stuck behind sent.lock"));
        assert_eq!(sent, 5, "{what}");
        assert!(
            started.elapsed() < Duration::from_secs(8),
            "{what}: the drain waited {:?} for the lock",
            started.elapsed()
        );
        let log = fs::read_to_string(root.join("sent.jsonl")).unwrap_or_default();
        assert_eq!(
            log.lines().count(),
            5,
            "{what}: a sent report lost its line"
        );
    }
}

/// ARCH-004: one name means one report for its whole life: a second report
/// with the name of an already sent one is queued under a new name.
#[test]
fn a_report_gets_a_name_no_earlier_report_had() {
    let (_d, store, ob) = setup("r3-names");
    let a = ob
        .enqueue(&store, &request(None, "20261128-143012", bare()), false)
        .unwrap();
    ob.drain(T0, false, &mut |_, _| ok_receipt());
    let b = ob
        .enqueue(&store, &request(None, "20261128-143012", bare()), false)
        .unwrap();
    assert_ne!(
        a.file_name, b.file_name,
        "the name of a sent report is reused"
    );
    assert!(bugreport::is_report_name(&b.file_name));
    ob.drain(T0, false, &mut |_, _| ok_receipt());
    let r = ob.read(&b.file_name).unwrap();
    assert_eq!(
        r["sent"]["id"], b.id,
        "the returned name reads its own report"
    );
    let r = ob.read(&a.file_name).unwrap();
    assert_eq!(r["sent"]["id"], a.id);
}

// =================================================================== round 22

fn ai_request(job_id: Option<&str>, stamp: &str) -> Request {
    Request {
        source: Source::Mcp,
        reporter: "Claude".into(),
        local_stamp: None,
        client: Value::Null,
        ..request(job_id, stamp, bare())
    }
}

/// ARCH-2101, owner decision 4: a report an AI made is held; no drain sends
/// it - not the background one, not a forced one - until the colleague's
/// Send in the app (`user`).
#[test]
fn r22_a_report_an_ai_made_waits_for_the_colleague() {
    let (_d, store, ob) = setup("r22-held");
    let q = ob
        .enqueue(&store, &ai_request(None, "20261130-101500"), false)
        .unwrap();
    assert_eq!(q.state, "held");
    assert_eq!(ob.status(&q.file_name), "held");
    let (state, _) = state_of(&ob, &q.file_name);
    assert_eq!(state, "held");
    let listed = serde_json::to_value(ob.list(10).unwrap()).unwrap();
    assert_eq!(listed["reports"][0]["reporter"], "Claude", "{listed}");
    let calls = AtomicUsize::new(0);
    let mut count = |_: &Value, _: &Path| -> Result<Receipt, SendFailure> {
        calls.fetch_add(1, Ordering::SeqCst);
        ok_receipt()
    };
    for force in [false, true] {
        let r = ob.drain(T0, force, &mut count);
        assert_eq!((r.sent, r.held), (0, 1), "force {force}: {r:?}");
        ob.drain_only(Some(&q.file_name), T0, force, &mut count);
        ob.drain_as(None, T0 + 86_400_000, force, false, &mut count);
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0, "an AI's report was sent");
    // The colleague presses Send.
    let r = ob.drain_as(Some(&q.file_name), T0, true, true, &mut count);
    assert_eq!((r.sent, r.held), (1, 0), "{r:?}");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(ob.status(&q.file_name), "sent");
}

/// Once confirmed, a report that could not go (offline) is an ordinary
/// waiting report: the background drain sends it later.
#[test]
fn r22_a_confirmed_report_that_could_not_go_is_sent_later_by_itself() {
    let (d, store, ob) = setup("r22-held-retry");
    let q = ob
        .enqueue(&store, &ai_request(None, "20261130-101600"), true)
        .unwrap();
    assert_eq!(q.state, "held", "kept here only, and held");
    let r = ob.drain_as(None, T0, true, true, &mut |_, _| {
        Err(SendFailure::Retry {
            code: "offline".into(),
            after_s: None,
        })
    });
    assert_eq!(r.sent, 0);
    assert_eq!(ob.status(&q.file_name), "waiting");
    assert_eq!(sidecar(&root_of(&d), &q.file_name)["needs_user"], false);
    let r = ob.drain(T0 + 7 * 3600 * 1000, false, &mut |_, _| ok_receipt());
    assert_eq!(r.sent, 1, "{r:?}");
}

/// ARCH-2104: a report refused with `bad_key` by another version of the app
/// (the key was rotated, the app updated) is sent once by itself; one
/// refused by this version, or refused for another reason, is not.
#[test]
fn r22_a_bad_key_report_is_tried_again_after_an_update() {
    let (d, store, ob) = setup("r22-badkey");
    let root = root_of(&d);
    let q = ob
        .enqueue(&store, &request(None, "20261130-101700", bare()), false)
        .unwrap();
    let calls = AtomicUsize::new(0);
    let mut perm = |_: &Value, _: &Path| -> Result<Receipt, SendFailure> {
        calls.fetch_add(1, Ordering::SeqCst);
        Err(SendFailure::Permanent {
            code: "bad_key".into(),
        })
    };
    ob.drain(T0, false, &mut perm);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        sidecar(&root, &q.file_name)["failed_version"],
        env!("CARGO_PKG_VERSION")
    );
    ob.drain(T0 + 60_000, false, &mut perm);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "this version tried it already"
    );

    // The same report seen by the next version of the app.
    let mut s = sidecar(&root, &q.file_name);
    s["failed_version"] = json!("0.0.1");
    write_sidecar(&root, &q.file_name, &s);
    let sent = AtomicUsize::new(0);
    let r = ob.drain(T0 + 120_000, false, &mut |_, _| {
        sent.fetch_add(1, Ordering::SeqCst);
        ok_receipt()
    });
    assert_eq!((r.sent, sent.load(Ordering::SeqCst)), (1, 1), "{r:?}");

    // A sidecar of a version that did not record it counts as another one.
    let q = ob
        .enqueue(&store, &request(None, "20261130-101800", bare()), false)
        .unwrap();
    ob.drain(T0, false, &mut perm);
    let mut s = sidecar(&root, &q.file_name);
    s.as_object_mut().unwrap().remove("failed_version");
    write_sidecar(&root, &q.file_name, &s);
    assert_eq!(ob.drain(T0, false, &mut |_, _| ok_receipt()).sent, 1);

    // Another permanent refusal is not retried by itself.
    let q = ob
        .enqueue(&store, &request(None, "20261130-101900", bare()), false)
        .unwrap();
    ob.drain(T0, false, &mut |_, _| {
        Err(SendFailure::Permanent {
            code: "bad_request".into(),
        })
    });
    let mut s = sidecar(&root, &q.file_name);
    s["failed_version"] = json!("0.0.1");
    write_sidecar(&root, &q.file_name, &s);
    let r = ob.drain(T0, false, &mut |_, _| panic!("bad_request is not retried"));
    assert_eq!(r.sent, 0);
}

/// ERR-2102: Send now on a report whose sidecar is damaged says why nothing
/// went; a background drain stays silent.
#[test]
fn r22_send_now_on_a_damaged_sidecar_names_it_unreadable() {
    let (d, _s, ob, name) = queued("r22-unreadable");
    fs::write(sidecar_path(&root_of(&d), &name), b"{\"v\":1,").unwrap();
    let r = ob.drain(T0, true, &mut |_, _| {
        panic!("a damaged report must not be sent")
    });
    assert_eq!(r.last_error.as_deref(), Some("unreadable"), "{r:?}");
    let r = ob.drain(T0, false, &mut |_, _| {
        panic!("a damaged report must not be sent")
    });
    assert_eq!(r.last_error, None, "{r:?}");
}

/// TEST-2108 O10: a report whose id is already in `sent.jsonl` (the app
/// stopped after the log line) is not sent again and leaves the queue.
#[test]
fn r22_a_report_already_logged_as_sent_is_not_sent_again() {
    let (d, store, ob) = setup("r22-o10");
    let root = root_of(&d);
    let q = ob
        .enqueue(&store, &request(None, "20261130-102000", bare()), false)
        .unwrap();
    let line = json!({
        "id": q.id, "file_name": q.file_name, "sent_ms": T0, "size": q.size,
        "issue_url": null, "file_id": "F", "source": "app", "job_id": null,
        "description": "x",
    });
    fs::write(root.join("sent.jsonl"), format!("{line}\n")).unwrap();
    let r = ob.drain(T0, false, &mut |_, _| panic!("sent twice"));
    assert_eq!(r.sent, 0);
    assert!(!zip_path(&root, &q.file_name).exists(), "the entry stays");
    assert!(!sidecar_path(&root, &q.file_name).exists());
}

/// ARCH-2101, owner decision 2: neither the job name nor the colleague's
/// name is in the issue data; the list on this computer still names the
/// job, and the colleague's name is in the ZIP.
#[test]
fn r22_the_job_and_reporter_names_stay_off_the_issue_data() {
    let (d, store, ob) = setup("r22-names");
    let id = job_with(&store, "Novák dům R22", 10, 0);
    let mut req = request(Some(&id), "20261130-102100", all());
    req.client["user_name"] = json!("Petr Dvořák");
    let q = ob.enqueue(&store, &req, false).unwrap();
    let side = sidecar(&root_of(&d), &q.file_name);
    let meta = side["meta"].to_string();
    for secret in ["Novák dům R22", "Petr Dvořák", CUSTOMER, ADDRESS] {
        assert!(!meta.contains(secret), "{secret} in the issue data: {meta}");
    }
    let listed = serde_json::to_value(ob.list(10).unwrap()).unwrap();
    assert_eq!(
        listed["reports"][0]["job_name"], "Novák dům R22",
        "{listed}"
    );
    let read = ob.read(&q.file_name).unwrap();
    assert_eq!(read["report"]["reporter_name"], "Petr Dvořák");
    // Without the customer the list shows the name the report carries.
    let mut req = request(Some(&id), "20261130-102200", all());
    req.include.customer = false;
    let q = ob.enqueue(&store, &req, false).unwrap();
    assert!(
        !sidecar(&root_of(&d), &q.file_name)
            .to_string()
            .contains(CUSTOMER)
    );
}

// =================================================================== round 23

/// ARCH-2203, owner decision 4: at most five reports an AI made wait for
/// the colleague; the sixth is refused with a text that says so.
#[test]
fn r23_a_sixth_held_ai_report_is_refused() {
    let (d, store, ob) = setup("r23-held-cap");
    assert_eq!(outbox::MAX_HELD, 5);
    for n in 0..5 {
        let q = ob
            .enqueue(&store, &ai_request(None, &stamp(n)), false)
            .unwrap();
        assert_eq!(q.state, "held");
    }
    let e = ob
        .enqueue(&store, &ai_request(None, &stamp(5)), false)
        .unwrap_err();
    assert_eq!(e.code, "outbox_full");
    assert!(e.detail.contains("5 reports"), "{}", e.detail);
    assert!(e.detail.contains("discard"), "{}", e.detail);
    assert_eq!(ob.held(), 5);
    let zips = files_in(&root_of(&d).join("outbox"))
        .into_iter()
        .filter(|f| f.ends_with(".zip"))
        .count();
    assert_eq!(zips, 5, "the refused one leaves nothing behind");
    // The app's own report still goes in.
    ob.enqueue(&store, &request(None, &stamp(6), bare()), false)
        .unwrap();
}

/// ARCH-2203: held reports do not take the room of the colleague's own
/// reports; that room alone decides `outbox_full` for the app.
#[test]
fn r23_held_ai_reports_leave_the_apps_room_free() {
    let (_d, store, ob) = setup("r23-held-room");
    let limits = Limits {
        max_queued: 3,
        ..Limits::default()
    };
    for n in 0..5 {
        ob.enqueue_with(&store, &ai_request(None, &stamp(n)), false, &limits)
            .unwrap();
    }
    for n in 5..8 {
        ob.enqueue_with(&store, &request(None, &stamp(n), bare()), false, &limits)
            .unwrap_or_else(|e| panic!("report {n}: {e:?}"));
    }
    let e = ob
        .enqueue_with(&store, &request(None, &stamp(8), bare()), false, &limits)
        .unwrap_err();
    assert_eq!(e.code, "outbox_full");
}

/// ERR-2201: a damaged report beside one the relay refuses does not hide
/// the relay's code, whichever sorts first; the damaged one is counted.
#[test]
fn r23_a_damaged_report_does_not_hide_the_relays_error() {
    let (d, store, ob) = setup("r23-mixed");
    let root = root_of(&d);
    let a = ob
        .enqueue(&store, &request(None, "20261130-100000", bare()), false)
        .unwrap();
    let b = ob
        .enqueue(&store, &request(None, "20261130-200000", bare()), false)
        .unwrap();
    fs::write(sidecar_path(&root, &a.file_name), b"{\"v\":1,").unwrap();
    let r = ob.drain(T0, true, &mut |_, _| {
        Err(SendFailure::Retry {
            code: "server".into(),
            after_s: None,
        })
    });
    assert_eq!(r.last_error.as_deref(), Some("server"), "{r:?}");
    assert_eq!((r.sent, r.unreadable), (0, 1), "{r:?}");
    // The good one goes: the damaged one is named, nothing else.
    let r = ob.drain(T0, true, &mut |_, _| ok_receipt());
    assert_eq!((r.sent, r.unreadable), (1, 1), "{r:?}");
    assert_eq!(r.last_error.as_deref(), Some("unreadable"), "{r:?}");
    assert_eq!(ob.status(&b.file_name), "sent");
}

/// ERR-2203: a claim whose process is gone (the app quit while sending, or
/// an earlier run of this process) is taken over at once, not after 15
/// minutes.
#[test]
fn r23_a_claim_left_by_a_process_that_is_gone_is_taken_over() {
    let (d, store, ob) = setup("r23-dead-claim");
    let root = root_of(&d);
    for (n, pid) in [(0usize, 4_194_000u32), (1, std::process::id())] {
        let q = ob
            .enqueue(&store, &request(None, &stamp(n), bare()), false)
            .unwrap();
        let lock = lock_path(&root, &q.file_name);
        fs::write(&lock, pid.to_string()).unwrap();
        let calls = AtomicUsize::new(0);
        let r = ob.drain(T0, false, &mut |_, _| {
            calls.fetch_add(1, Ordering::SeqCst);
            ok_receipt()
        });
        assert_eq!(
            (r.sent, calls.load(Ordering::SeqCst)),
            (1, 1),
            "pid {pid}: {r:?}"
        );
        assert!(!lock.exists(), "pid {pid}");
    }
}

/// ERR-2203: a claim another process holds right now is `busy` on Send
/// now, never "nothing was sent"; the report stays as it was.
#[test]
fn r23_a_live_claim_answers_busy_on_send_now() {
    let (d, store, ob) = setup("r23-live-claim");
    let root = root_of(&d);
    let q = ob
        .enqueue(&store, &request(None, &stamp(0), bare()), false)
        .unwrap();
    let lock = lock_path(&root, &q.file_name);
    let mut held = fs::File::create(&lock).unwrap();
    if held.try_lock().is_err() {
        // A file system without locks: nothing to show here.
        return;
    }
    // Written through the locked handle, as a claim does: Windows locks
    // are mandatory, so a second handle could not write (or read) it.
    std::io::Write::write_all(&mut held, b"12345").unwrap();
    let r = ob.drain(T0, true, &mut |_, _| panic!("a claimed report is not sent"));
    assert_eq!(r.sent, 0);
    assert_eq!(r.last_error.as_deref(), Some("busy"), "{r:?}");
    let r = ob.drain(T0, false, &mut |_, _| {
        panic!("a claimed report is not sent")
    });
    assert_eq!(r.last_error, None, "a background drain stays silent: {r:?}");
    assert_eq!(ob.discard(&q.file_name).unwrap_err().code, "busy");
    drop(held);
    let r = ob.drain(T0, true, &mut |_, _| ok_receipt());
    assert_eq!(r.sent, 1, "{r:?}");
}

/// ARCH-2204: the list tells what a report holds, so the colleague sees
/// it before the Send of a held row: the job, the customer, how many
/// drawings.
#[test]
fn r23_the_list_says_what_a_report_includes() {
    let (_d, store, ob) = setup("r23-includes");
    let id = job_with(&store, "Novák R23", 10, 0);
    let mut req = ai_request(Some(&id), "20261130-110000");
    req.include = all();
    req.description = "Area looks off. Customer Jan Novák, Hlavní 12".into();
    ob.enqueue(&store, &req, false).unwrap();
    let mut req = ai_request(Some(&id), "20261130-110100");
    req.include = Include {
        customer: false,
        files: false,
        ..all()
    };
    ob.enqueue(&store, &req, false).unwrap();
    let l = serde_json::to_value(ob.list(10).unwrap()).unwrap();
    let rows = l["reports"].as_array().unwrap();
    let full = rows
        .iter()
        .find(|r| r["description"].as_str().unwrap().starts_with("Area"))
        .unwrap();
    let bare_row = rows
        .iter()
        .find(|r| !r["description"].as_str().unwrap().starts_with("Area"))
        .unwrap();
    assert_eq!(
        full["description"],
        "Area looks off. Customer Jan Novák, Hlavní 12"
    );
    assert_eq!(
        full["includes"],
        json!(["job", "customer", "files", "history", "snapshot", "log"]),
        "{l}"
    );
    assert_eq!(full["drawings"], 2, "{l}");
    assert_eq!(
        bare_row["includes"],
        json!(["job", "history", "snapshot", "log"]),
        "{l}"
    );
    assert_eq!(bare_row["drawings"], 0, "{l}");
}

// =================================================================== round 24

/// Audit r24 ARCH-2303: several MCP servers (each its own `Outbox` on one
/// folder) queue AI reports at once: the count and the placing share one
/// lock, so never more than MAX_HELD wait for the colleague.
#[test]
fn r24_ai_reports_from_several_servers_at_once_stay_within_the_held_cap() {
    let (d, store, _ob) = setup("r24-held-race");
    let root = root_of(&d);
    let store = Arc::new(store);
    let barrier = Arc::new(std::sync::Barrier::new(4));
    let accepted = Arc::new(AtomicUsize::new(0));
    let threads: Vec<_> = (0..4)
        .map(|t| {
            let (store, barrier, accepted, root) = (
                store.clone(),
                barrier.clone(),
                accepted.clone(),
                root.clone(),
            );
            std::thread::spawn(move || {
                let ob = Outbox::at(&root);
                barrier.wait();
                for n in 0..5 {
                    match ob.enqueue(&store, &ai_request(None, &stamp(t * 10 + n)), false) {
                        Ok(_) => {
                            accepted.fetch_add(1, Ordering::Relaxed);
                        }
                        Err(e) => assert!(["outbox_full", "busy"].contains(&e.code), "{e:?}"),
                    }
                }
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    let ob = Outbox::at(&root);
    assert!(ob.held() <= outbox::MAX_HELD, "{} held", ob.held());
    assert_eq!(ob.held(), accepted.load(Ordering::Relaxed));
    let zips = files_in(&root.join("outbox"))
        .into_iter()
        .filter(|f| f.ends_with(".zip"))
        .count();
    assert_eq!(zips, ob.held(), "a refused report leaves nothing behind");
}

/// Audit r24 UX-2308: the refusal of a sixth AI report names what the user
/// can do in this build: send or discard, or, without sending, save as
/// files or discard.
#[test]
fn r24_the_held_cap_refusal_says_what_this_build_can_do() {
    for local in [false, true] {
        let (_d, store, ob) = setup("r24-held-words");
        for n in 0..outbox::MAX_HELD {
            ob.enqueue(&store, &ai_request(None, &stamp(n)), local)
                .unwrap();
        }
        let e = ob
            .enqueue(&store, &ai_request(None, &stamp(9)), local)
            .unwrap_err();
        assert_eq!(e.code, "outbox_full");
        if local {
            assert!(
                e.detail.contains("save them as files or discard them"),
                "{}",
                e.detail
            );
            assert!(!e.detail.contains("send"), "{}", e.detail);
        } else {
            assert!(e.detail.contains("send or discard them"), "{}", e.detail);
        }
    }
}

/// Audit r24 ARCH-2302, owner decision 6: a held AI report's list row
/// carries its description cut with "…" and whole for the colleague to
/// read before Send; without the customer, the customer's name the AI wrote
/// into the description is taken out like everywhere else.
#[test]
fn r24_a_held_ai_report_lists_its_whole_description_without_the_customer() {
    let (_d, store, ob) = setup("r24-held-desc");
    let id = job_with(&store, "Desc job", 10, 0);
    let description = format!(
        "{} Customer {CUSTOMER}, {ADDRESS}, phone 777 123 456. END-ZQX",
        "The roof turns flat when the wall is moved; please check it.".repeat(3)
    );
    assert!(description.chars().count() > 120);
    let req = Request {
        description: description.clone(),
        include: Include {
            job: true,
            customer: false,
            files: false,
            history: false,
            snapshot: false,
            log: false,
        },
        ..ai_request(Some(&id), &stamp(1))
    };
    let q = ob.enqueue(&store, &req, false).unwrap();
    assert_eq!(q.state, "held");
    let listed = ob.list(10).unwrap();
    let row = listed
        .reports
        .iter()
        .find(|r| r.file_name == q.file_name)
        .unwrap();
    assert!(row.description.ends_with('…'), "{}", row.description);
    assert!(
        row.description.chars().count() <= 120,
        "{}",
        row.description
    );
    let full = row
        .full_description
        .as_deref()
        .expect("a held row's whole description");
    assert!(full.ends_with("END-ZQX"), "{full}");
    assert!(
        !full.contains(CUSTOMER) && !full.contains(ADDRESS),
        "{full}"
    );
    let side = sidecar(&root_of(&_d), &q.file_name);
    let meta = side["meta"]["description"].as_str().unwrap();
    assert!(!meta.contains(CUSTOMER), "{meta}");
    let report = ob.read(&q.file_name).unwrap();
    let text = report["report"]["description"].as_str().unwrap();
    assert!(
        !text.contains(CUSTOMER) && text.ends_with("END-ZQX"),
        "{text}"
    );
    // The colleague's own description stays as typed.
    let own = Request {
        description: format!("My own words about {CUSTOMER}."),
        source: Source::App,
        ..req.clone()
    };
    let q2 = ob.enqueue(&store, &own, false).unwrap();
    let report = ob.read(&q2.file_name).unwrap();
    assert!(
        report["report"]["description"]
            .as_str()
            .unwrap()
            .contains(CUSTOMER)
    );
    let row2 = (ob.list(10).unwrap().reports.into_iter())
        .find(|r| r.file_name == q2.file_name)
        .unwrap();
    assert_eq!(row2.full_description, None, "only a held row carries it");
}

// =================================================================== round 25
// ---- Round-25 TEST guards (appended to tests/outbox.rs) ----

/// r25 TEST: `held.lock` left by an MCP server that crashed while placing a
/// held report (power off, kill -9) must not block the AI's reports for
/// good: a lock older than the stale age is taken over, and a fresh one
/// answers `busy`, never `outbox_full`, and is never removed while fresh.
#[test]
fn r25_a_held_lock_left_by_a_crash_is_taken_over_once_stale() {
    let (d, store, ob) = setup("r25-held-lock");
    let root = root_of(&d);
    fs::create_dir_all(&root).unwrap();
    let lock = root.join("held.lock");
    // A fresh lock (another server is placing its report right now).
    fs::write(&lock, b"").unwrap();
    let e = ob
        .enqueue(&store, &ai_request(None, &stamp(1)), false)
        .unwrap_err();
    assert_eq!(e.code, "busy", "{e:?}");
    assert!(lock.exists(), "a fresh lock is not removed");
    assert_eq!(ob.held(), 0, "a refused report leaves nothing behind");
    // The same lock a minute old: the server that made it is gone.
    let old = std::time::SystemTime::now() - Duration::from_secs(60);
    fs::OpenOptions::new()
        .write(true)
        .open(&lock)
        .unwrap()
        .set_modified(old)
        .unwrap();
    ob.enqueue(&store, &ai_request(None, &stamp(2)), false)
        .expect("a stale held.lock is taken over");
    assert_eq!(ob.held(), 1);
    assert!(
        !lock.exists(),
        "the lock is released after the report is placed"
    );
}

/// Audit r25 HUNT-2407: a `held.lock` that is a folder, or a lock file
/// dated in the future (the clock set back after a crash), no longer
/// refuses every AI report for good: the folder is replaced, the future
/// lock counts as stale.
#[test]
fn r25_a_held_lock_folder_or_from_the_future_is_taken_over() {
    let (d, store, ob) = setup("r25-held-odd");
    let root = root_of(&d);
    fs::create_dir_all(&root).unwrap();
    let lock = root.join("held.lock");
    fs::create_dir(&lock).unwrap();
    ob.enqueue(&store, &ai_request(None, &stamp(1)), false)
        .expect("a folder where the lock belongs is replaced");
    assert!(!lock.exists());
    fs::write(&lock, b"12345").unwrap();
    let later = std::time::SystemTime::now() + Duration::from_secs(3600);
    fs::OpenOptions::new()
        .write(true)
        .open(&lock)
        .unwrap()
        .set_modified(later)
        .unwrap();
    ob.enqueue(&store, &ai_request(None, &stamp(2)), false)
        .expect("a lock dated in the future is stale");
    assert_eq!(ob.held(), 2);
}

/// Audit r25 ARCH-2402 (owner decision 3): an AI discards only the reports
/// an AI made; the colleague's own is refused `not_yours` and stays. The
/// app's own discard takes either.
#[test]
fn r25_an_ai_discards_only_the_reports_an_ai_made() {
    let (_d, store, ob) = setup("r25-discard");
    let mine = ob
        .enqueue(&store, &request(None, &stamp(1), bare()), false)
        .unwrap();
    let ais = ob
        .enqueue(&store, &ai_request(None, &stamp(2)), false)
        .unwrap();
    let e = ob.discard_by_ai(&mine.file_name).unwrap_err();
    assert_eq!(e.code, "not_yours", "{e:?}");
    assert!(
        ob.read(&mine.file_name).is_ok(),
        "the colleague's report stays"
    );
    ob.discard_by_ai(&ais.file_name).unwrap();
    assert!(ob.read(&ais.file_name).is_err());
    ob.discard(&mine.file_name).unwrap();
}

// ---- report-send-fixes (target/work/bug-report-verify/core.md) ----------

/// BUG-1: a report the run's time budget never started (the sender answers
/// `NotStarted`) is left as it was: no attempt, no `last_error`, no
/// backoff; the run ends without an error code and counts it, and every
/// due report after it, in `not_started`.
#[test]
fn a_report_the_run_did_not_start_is_left_untouched_and_counted() {
    let (d, store, ob) = setup("not-started");
    let root = root_of(&d);
    let names: Vec<String> = (1..=3)
        .map(|i| {
            ob.enqueue(&store, &request(None, &stamp(i), bare()), false)
                .unwrap()
                .file_name
        })
        .collect();
    let before: Vec<Value> = names.iter().map(|n| sidecar(&root, n)).collect();
    let mut calls = 0;
    let r = ob.drain(T0, false, &mut |_, _| {
        calls += 1;
        if calls == 1 {
            ok_receipt()
        } else {
            Err(SendFailure::NotStarted)
        }
    });
    assert_eq!(
        calls, 2,
        "nothing is offered to the sender after NotStarted"
    );
    assert_eq!(r.sent, 1, "{r:?}");
    assert_eq!(
        r.last_error, None,
        "a send that never started is no failure: {r:?}"
    );
    assert_eq!(r.not_started, 2, "{r:?}");
    assert_eq!(r.waiting, 2, "{r:?}");
    let left: Vec<&String> = names
        .iter()
        .filter(|n| sidecar_path(&root, n).exists())
        .collect();
    assert_eq!(left.len(), 2);
    for n in left {
        let i = names.iter().position(|m| m == n).unwrap();
        assert_eq!(sidecar(&root, n), before[i], "{n}: the sidecar was touched");
        assert_eq!(state_of(&ob, n), ("waiting".to_string(), None));
        assert!(!lock_path(&root, n).exists(), "{n}: a claim was left");
    }
    let s = serde_json::to_value(&r).unwrap();
    assert_eq!(s["not_started"], 2, "{s}");
    // They are due at once: the next run sends them.
    let r = ob.drain(T0, false, &mut |_, _| ok_receipt());
    assert_eq!(r.sent, 2, "{r:?}");
    assert_eq!(r.not_started, 0);
    assert!(
        serde_json::to_value(&r)
            .unwrap()
            .get("not_started")
            .is_none(),
        "older readers see no new field when nothing was left"
    );
}

/// BUG-1 with Send now (`force`): the same, also for a report that had
/// failed before (its old `last_error` stays, no new attempt is counted);
/// one in its backoff is counted `not_tried`.
#[test]
fn send_now_leaves_a_report_it_did_not_start_as_it_was() {
    let (d, store, ob) = setup("not-started-force");
    let root = root_of(&d);
    let q = ob
        .enqueue(&store, &request(None, &stamp(1), bare()), false)
        .unwrap();
    let r = ob.drain(T0, true, &mut |_, _| {
        Err(SendFailure::Retry {
            code: "offline".into(),
            after_s: None,
        })
    });
    assert_eq!(r.last_error.as_deref(), Some("offline"));
    let before = sidecar(&root, &q.file_name);
    let r = ob.drain(T0 + 1, true, &mut |_, _| Err(SendFailure::NotStarted));
    assert_eq!(r.last_error, None, "{r:?}");
    // In its backoff, so no background pass takes it now: not tried, not
    // "sent later automatically" (ARCH-001 of review 2026-12-12).
    assert_eq!((r.not_started, r.not_tried), (0, 1), "{r:?}");
    assert_eq!(sidecar(&root, &q.file_name), before);
}

/// BUG-3: while a live claim of a send exists for a report, its row in the
/// list says `sending: true`; otherwise the field is left out (older
/// readers see the list they knew).
#[test]
fn the_list_says_which_report_is_being_sent_right_now() {
    let (d, store, ob) = setup("sending-row");
    let root = root_of(&d);
    let a = ob
        .enqueue(&store, &request(None, &stamp(1), bare()), false)
        .unwrap();
    let b = ob
        .enqueue(&store, &request(None, &stamp(2), bare()), false)
        .unwrap();
    let row = |ob: &Outbox, n: &str| -> Value {
        let l = serde_json::to_value(ob.list(10).unwrap()).unwrap();
        l["reports"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["file_name"] == n)
            .unwrap()
            .clone()
    };
    assert!(row(&ob, &a.file_name).get("sending").is_none());
    let lock = lock_path(&root, &a.file_name);
    let mut held = fs::File::create(&lock).unwrap();
    if held.try_lock().is_err() {
        // A file system without locks: nothing to show here.
        return;
    }
    std::io::Write::write_all(&mut held, b"12345").unwrap();
    assert_eq!(row(&ob, &a.file_name)["sending"], true);
    assert!(row(&ob, &b.file_name).get("sending").is_none());
    assert!(ob.list(10).unwrap().reports.iter().any(|r| r.sending));
    drop(held);
    // The claim's holder is gone: a stale lock is no send.
    assert!(row(&ob, &a.file_name).get("sending").is_none());
}

/// BUG-3: the row says `sending` during the upload itself, as the drain
/// holds its claim (seen from inside the sender).
#[test]
fn a_row_is_sending_while_its_upload_runs() {
    let (_d, store, ob) = setup("sending-during");
    let q = ob
        .enqueue(&store, &request(None, &stamp(1), bare()), false)
        .unwrap();
    let mut seen = None;
    let r = ob.drain(T0, false, &mut |_, _| {
        seen = Some(
            ob.list(10)
                .unwrap()
                .reports
                .iter()
                .any(|r| r.file_name == q.file_name && r.sending),
        );
        ok_receipt()
    });
    assert_eq!(r.sent, 1);
    assert_eq!(seen, Some(true), "the row did not say it was being sent");
}

// ---- review 2026-12-12-e839d81 (PR #79) ------------------------------------

/// ERR-003: an outbox folder that cannot be read is an error, never an
/// empty list (an empty list let the UI take a queued report for sent). A
/// folder that does not exist yet (nothing was ever queued) is an empty
/// list.
#[test]
fn an_unreadable_outbox_folder_is_an_error_not_an_empty_list() {
    let (d, store, ob) = setup("unreadable-folder");
    let fresh = Outbox::at(&d.join("never-used"));
    assert!(fresh.list(10).unwrap().reports.is_empty());
    assert!(fresh.queue_view(true).unwrap().reports.is_empty());
    let name = ob
        .enqueue(&store, &request(None, &stamp(0), bare()), false)
        .unwrap()
        .file_name;
    // A plain file where the folder belongs: `read_dir` fails (as for a
    // folder without permission, or one on a drive that dropped).
    let dir = root_of(&d).join("outbox");
    let away = root_of(&d).join("outbox-away");
    fs::rename(&dir, &away).unwrap();
    fs::write(&dir, b"not a folder").unwrap();
    assert!(ob.list(10).is_err(), "an unreadable outbox listed as empty");
    assert!(
        ob.queue_view(true).is_err(),
        "an unreadable outbox answered the app as empty"
    );
    fs::remove_file(&dir).unwrap();
    fs::rename(&away, &dir).unwrap();
    assert_eq!(state_of(&ob, &name).0, "waiting");
}

/// ERR-003: the app's view of the queue names the reports the sent log
/// has, so the UI tells "sent" from proof; a report that left the queue
/// without a send (its ZIP removed from outside) is in neither list.
#[test]
fn the_queue_view_tells_a_sent_report_from_one_that_is_only_gone() {
    let (d, store, ob) = setup("queue-view");
    let a = ob
        .enqueue(&store, &request(None, &stamp(1), bare()), false)
        .unwrap()
        .file_name;
    let b = ob
        .enqueue(&store, &request(None, &stamp(2), bare()), false)
        .unwrap()
        .file_name;
    let r = ob.drain_only(Some(&a), T0, false, &mut |_, _| ok_receipt());
    assert_eq!(r.sent, 1);
    let v = serde_json::to_value(ob.queue_view(true).unwrap()).unwrap();
    assert_eq!(v["sendable"], true);
    assert_eq!(v["counts"]["waiting"], 1, "{v}");
    let rows: Vec<&str> = v["reports"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["file_name"].as_str().unwrap())
        .collect();
    assert_eq!(rows, vec![b.as_str()], "only the queued rows: {v}");
    assert_eq!(v["sent"], json!([a]), "{v}");
    // Gone from outside, never sent: in no list.
    fs::remove_file(zip_path(&root_of(&d), &b)).unwrap();
    let v = serde_json::to_value(ob.queue_view(false).unwrap()).unwrap();
    assert_eq!(v["sendable"], false);
    assert_eq!(v["reports"], json!([]), "{v}");
    assert_eq!(v["sent"], json!([a]), "{v}");
}

/// ERR-001: a report a run parks because an older one hit the relay's
/// limit carries that reason (no attempt counted), so the UI ends its
/// "Sending…" with the reason at once instead of for the whole wait.
#[test]
fn a_report_parked_behind_a_rate_limit_carries_the_reason() {
    let (d, store, ob) = setup("park-reason");
    let old = ob
        .enqueue(&store, &request(None, &stamp(0), bare()), false)
        .unwrap()
        .file_name;
    let new = ob
        .enqueue(&store, &request(None, &stamp(1), bare()), false)
        .unwrap()
        .file_name;
    let r = ob.drain(T0, false, &mut |_, _| {
        Err(SendFailure::Retry {
            code: "rate_limited".into(),
            after_s: Some(3600),
        })
    });
    assert_eq!(r.last_error.as_deref(), Some("rate_limited"));
    assert_eq!(state_of(&ob, &old).1.as_deref(), Some("rate_limited"));
    assert_eq!(
        state_of(&ob, &new),
        ("waiting".to_string(), Some("rate_limited".to_string()))
    );
    let s = sidecar(&root_of(&d), &new);
    assert_eq!(s["attempts"], 0, "parking is no attempt: {s}");
    assert_eq!(s["next_try_ms"], T0 + 3_600_000, "{s}");
}

/// ERR-001, offline: the reports a run leaves after the first `offline`
/// carry that reason (no attempt, no backoff of their own), so the UI says
/// "no connection" for a report it handed over instead of "Sending…" until
/// the next pass.
#[test]
fn a_report_left_behind_an_offline_failure_carries_the_reason() {
    let (d, store, ob) = setup("offline-reason");
    ob.enqueue(&store, &request(None, &stamp(0), bare()), false)
        .unwrap();
    let new = ob
        .enqueue(&store, &request(None, &stamp(1), bare()), false)
        .unwrap()
        .file_name;
    let before = sidecar(&root_of(&d), &new);
    let calls = AtomicUsize::new(0);
    let r = ob.drain(T0, false, &mut |_, _| {
        calls.fetch_add(1, Ordering::SeqCst);
        Err(SendFailure::Retry {
            code: "offline".into(),
            after_s: None,
        })
    });
    assert_eq!(calls.load(Ordering::SeqCst), 1, "one try, then stop");
    assert_eq!(r.not_started, 0);
    assert_eq!(
        state_of(&ob, &new),
        ("waiting".to_string(), Some("offline".to_string()))
    );
    let s = sidecar(&root_of(&d), &new);
    assert_eq!(s["attempts"], before["attempts"]);
    assert_eq!(s["next_try_ms"], before["next_try_ms"], "still due: {s}");
    assert!(!lock_path(&root_of(&d), &new).exists(), "no claim is left");
    // The next pass tries it (the older one waits for its backoff).
    let r = ob.drain(T0 + 1000, false, &mut |_, _| ok_receipt());
    assert_eq!(r.sent, 1, "{r:?}");
}

/// ARCH-001: what a Send now did not reach is counted in `not_started` only
/// when the background drain's next pass really takes it (waiting and
/// due); a `failed`, a `local` and a report in its backoff are counted in
/// `not_tried` (they wait for the next Send now).
#[test]
fn not_started_counts_only_what_the_next_background_pass_takes() {
    let (_d, store, ob) = setup("not-started-due");
    let first = ob
        .enqueue(&store, &request(None, &stamp(0), bare()), false)
        .unwrap()
        .file_name;
    ob.enqueue(&store, &request(None, &stamp(1), bare()), true)
        .unwrap();
    let failed = ob
        .enqueue(&store, &request(None, &stamp(2), bare()), false)
        .unwrap()
        .file_name;
    let cooling = ob
        .enqueue(&store, &request(None, &stamp(3), bare()), false)
        .unwrap()
        .file_name;
    let fresh = ob
        .enqueue(&store, &request(None, &stamp(4), bare()), false)
        .unwrap()
        .file_name;
    ob.drain_only(Some(&failed), T0, true, &mut |_, _| {
        Err(SendFailure::Permanent {
            code: "bad_request".into(),
        })
    });
    ob.drain_only(Some(&cooling), T0, true, &mut |_, _| {
        Err(SendFailure::Retry {
            code: "server".into(),
            after_s: None,
        })
    });
    let r = ob.drain(T0 + 1, true, &mut |job, _| {
        if job["file_name"] == first.as_str() {
            ok_receipt()
        } else {
            Err(SendFailure::NotStarted)
        }
    });
    assert_eq!(r.sent, 1, "{r:?}");
    assert_eq!(r.last_error, None, "{r:?}");
    assert_eq!((r.not_started, r.not_tried), (1, 3), "{r:?}");
    let s = serde_json::to_value(&r).unwrap();
    assert_eq!(
        (s["not_started"].clone(), s["not_tried"].clone()),
        (json!(1), json!(3))
    );
    // What the background pass then offers is exactly `not_started`.
    let mut offered = Vec::new();
    ob.drain(T0 + 2000, false, &mut |job, _| {
        offered.push(job["file_name"].as_str().unwrap().to_string());
        ok_receipt()
    });
    assert_eq!(offered, vec![fresh]);
}

/// TEST-002: the one answer of a Send (app, preview bridge, MCP tool)
/// carries `not_started` and `not_tried` when some were left, and leaves
/// them out when none were.
#[test]
fn the_send_answer_carries_not_started_only_when_some_were_left() {
    let r = outbox::DrainResult {
        sent: 1,
        waiting: 2,
        not_started: 2,
        not_tried: 1,
        last_error: Some("busy".into()),
        ..Default::default()
    };
    let a = outbox::send_answer(&r);
    assert_eq!(a["sent"], 1);
    assert_eq!(a["waiting"], 2);
    assert_eq!(a["not_started"], 2);
    assert_eq!(a["not_tried"], 1);
    assert_eq!(a["last_error"], "busy");
    let a = outbox::send_answer(&outbox::DrainResult::default());
    assert!(a.get("not_started").is_none(), "{a}");
    assert!(a.get("not_tried").is_none(), "{a}");
    assert!(a.get("last_error").is_none(), "{a}");
    for k in ["sent", "waiting", "failed", "held", "unreadable"] {
        assert_eq!(a[k], 0, "{k}: {a}");
    }
}

// ---- review 2026-12-12-fix79 ------------------------------------------------

/// ARCH-001 (fix79): the relay took a report but its sent line could not be
/// written (a folder stands where the log belongs here; on Windows a scanner
/// or another process holding the file does the same). The proof is kept in
/// the report's own sidecar: the app's list names it sent, it is counted as
/// waiting nowhere, never uploaded again, and a later pass writes the line
/// and removes it.
#[test]
fn a_report_the_relay_took_keeps_its_proof_when_the_sent_line_cannot_be_written() {
    let (d, store, ob) = setup("sent-proof");
    let a = ob
        .enqueue(&store, &request(None, &stamp(1), bare()), false)
        .unwrap()
        .file_name;
    let log = root_of(&d).join("sent.jsonl");
    fs::create_dir_all(log.join("x")).unwrap();
    let uploads = AtomicUsize::new(0);
    let r = ob.drain(T0, false, &mut |_, _| {
        uploads.fetch_add(1, Ordering::SeqCst);
        ok_receipt()
    });
    assert_eq!((r.sent, r.waiting), (1, 0), "{r:?}");
    assert_eq!(ob.counts().waiting, 0);
    // A sent log that exists but cannot be read is an error, never "no proof".
    assert!(
        ob.queue_view(true).is_err(),
        "an unreadable sent log read as empty"
    );
    // Another pass before the log can be written: no second upload.
    let r = ob.drain(T0 + 1, true, &mut |_, _| {
        uploads.fetch_add(1, Ordering::SeqCst);
        ok_receipt()
    });
    assert_eq!(uploads.load(Ordering::SeqCst), 1, "uploaded twice: {r:?}");
    // The log is readable again (the holder let go): the proof is there.
    fs::remove_dir_all(&log).unwrap();
    let v = ob.queue_view(true).unwrap();
    assert!(v.reports.is_empty(), "listed as queued: {:?}", v.reports);
    assert_eq!(v.sent, vec![a.clone()]);
    assert_eq!(ob.status(&a), "sent");
    // The next pass writes the line and removes the report, still without
    // an upload.
    ob.drain(T0 + 2, false, &mut |_, _| {
        uploads.fetch_add(1, Ordering::SeqCst);
        ok_receipt()
    });
    assert_eq!(uploads.load(Ordering::SeqCst), 1);
    assert!(
        !zip_path(&root_of(&d), &a).exists(),
        "kept after the line was written"
    );
    let v = ob.queue_view(true).unwrap();
    assert_eq!(v.sent, vec![a]);
    assert!(v.reports.is_empty());
}

/// fix79 note 3: the counts the app pushes come from a read that can fail;
/// an unreadable outbox folder is an error, not zero counts.
#[test]
fn the_counts_of_an_unreadable_outbox_are_an_error() {
    let (d, store, ob) = setup("counts-unreadable");
    ob.enqueue(&store, &request(None, &stamp(1), bare()), false)
        .unwrap();
    assert_eq!(ob.try_counts().unwrap().waiting, 1);
    let dir = root_of(&d).join("outbox");
    let away = root_of(&d).join("outbox-away");
    fs::rename(&dir, &away).unwrap();
    fs::write(&dir, b"not a folder").unwrap();
    assert!(ob.try_counts().is_err());
    fs::remove_file(&dir).unwrap();
    fs::rename(&away, &dir).unwrap();
}
