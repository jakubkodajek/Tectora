//! `tectora import-job` answers the new job's `name` and, for a bundle
//! whose job (same name and number) the library already has, `copy_of`
//! (owner decision 3 of audit r24; audit r25 TEST-2406: the CLI's answer
//! had no test).

use std::process::Command;

fn import(file: &std::path::Path, dir: &std::path::Path) -> serde_json::Value {
    let out = Command::new(env!("CARGO_BIN_EXE_tectora"))
        .arg("import-job")
        .arg(file)
        .arg("--dir")
        .arg(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn a_bundle_imported_again_is_answered_as_a_named_copy() {
    let dir = std::env::temp_dir().join(format!(
        "tectora-cli-import-{}-{}",
        std::process::id(),
        tectora_core::store::now_ms()
    ));
    let src = tectora_core::store::Store::new(dir.join("src")).unwrap();
    let mut p = tectora_core::examples::find("gable").unwrap().project();
    p.name = "Novák Brno".into();
    p.job.number = "Z-7".into();
    let id = src.save(None, &p).unwrap();
    let file = dir.join("job.tectorajob");
    tectora_core::bundle::export(&src, &id, &file).unwrap();
    let lib = dir.join("lib");
    let first = import(&file, &lib);
    assert_eq!(first["name"], "Novák Brno");
    assert!(first["copy_of"].is_null(), "{first}");
    let second = import(&file, &lib);
    assert_eq!(second["name"], "Novák Brno (2)");
    assert_eq!(second["copy_of"], first["id"]);
    assert_ne!(second["id"], first["id"]);
    let store = tectora_core::store::Store::new(lib).unwrap();
    let copy = store.load(second["id"].as_str().unwrap()).unwrap();
    assert_eq!(
        (copy.name.as_str(), copy.job.number.as_str()),
        ("Novák Brno (2)", "Z-7")
    );
    let _ = std::fs::remove_dir_all(dir);
}
