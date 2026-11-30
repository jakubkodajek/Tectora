//! The default material names.

use serde_json::json;
use tectora_core::store::{Store, now_ms};

use crate::Server;

fn server() -> Server {
    let dir = std::env::temp_dir().join(format!(
        "tectora-mcp-materials-{}-{}",
        now_ms(),
        std::process::id()
    ));
    Server::new(Store::new(dir).unwrap())
}

#[test]
fn default_material_names_are_english_never_the_reference_programs_german() {
    // ERR-004: `calc`, `get_project` and every write named the default
    // materials "Ziegel", "Blech", "Stein", "Schiefer".
    let mut s = server();
    let r = s
        .call_tool(
            "create_standard_roof",
            &json!({ "name": "A", "type": "gable", "length": 10, "width": 8, "pitch_deg": 40, "summary": "x" }),
        )
        .unwrap();
    let id = r["id"].as_str().unwrap().to_string();
    let calc = s.call_tool("calc", &json!({ "id": id })).unwrap();
    let project = s.call_tool("get_project", &json!({ "id": id })).unwrap();
    for text in [r.to_string(), calc.to_string(), project.to_string()] {
        for german in ["Ziegel", "Blech", "Stein", "Schiefer", "Solarpanel"] {
            assert!(!text.contains(german), "{german} in {text}");
        }
    }
    assert!(calc.to_string().contains("\"tiles\""), "{calc}");
    assert!(project.to_string().contains("\"sheet metal\""), "{project}");
    let _ = std::fs::remove_dir_all(&s.store.dir);
}
