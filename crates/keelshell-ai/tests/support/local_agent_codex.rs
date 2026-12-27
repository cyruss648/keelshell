//! Shared checks for the two owned native fixtures. Never launch a supplier CLI.

use std::path::Path;

use serde_json::{Value, json};

pub(super) fn assert_probe_without_credentials() {
    for name in [
        "KEELSHELL_LOCAL_AGENT_TOKEN",
        "KEELSHELL_IMPORT_ONLY_KEY",
        "OPENAI_API_KEY",
        "CODEX_API_KEY",
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
    ] {
        assert!(std::env::var_os(name).is_none());
    }
}

// Verify the command's effective switches and the file independently of the
// production serializer. The fixture returns its bytes only for debug models.
pub(super) fn checked_catalog(
    arguments: &[String],
    home: &Path,
    expected_models: &[&str],
    probe: bool,
) -> Vec<u8> {
    assert!(home.is_absolute() && home.ends_with("home"));
    assert!(
        home.parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("keelshell-agent-")
    );
    assert!(home.symlink_metadata().unwrap().is_dir());
    let path = home.join("keelshell-models.json");
    for (feature, switch) in [
        ("sleep_tool", "--disable"),
        ("api_key_model_discovery", "--disable"),
        ("skip_host_skill_discovery", "--enable"),
    ] {
        let mut found = arguments.windows(2).filter(|pair| {
            matches!(pair[0].as_str(), "--enable" | "--disable") && pair[1] == feature
        });
        assert!(found.next().is_some_and(|pair| pair[0] == switch) && found.next().is_none());
    }
    let config = |key: &str| {
        let mut found = arguments.windows(2).filter_map(|pair| {
            let (name, value) = pair[1].split_once('=')?;
            (pair[0] == "-c" && name == key).then_some(value)
        });
        let value = found.next().unwrap();
        assert!(found.next().is_none());
        value
    };
    assert!(config("model_catalog_json") == serde_json::to_string(&path).unwrap());
    assert!(config("tools.experimental_request_user_input.enabled") == "false");
    assert!(config("skills.include_instructions") == "false");
    if probe {
        assert!(
            config("model_providers.keelshell_ask").contains("base_url=\"http://127.0.0.1:0/v1\"")
        );
    }
    let meta = path.symlink_metadata().unwrap();
    assert!(meta.is_file() && meta.len() <= 64 * 1024);
    let bytes = std::fs::read(path).unwrap();
    let catalog: Value = serde_json::from_slice(&bytes).unwrap();
    let models = catalog["models"].as_array().unwrap();
    assert_eq!(models.len(), 1);
    let model = &models[0];
    let slug = model["slug"].as_str().unwrap();
    assert!(expected_models.contains(&slug) && model["display_name"] == slug);
    if !probe {
        assert!(arguments.windows(2).any(|pair| pair == ["--model", slug]));
    }
    assert!(model["shell_type"] == "disabled" && model["tool_mode"] == "direct");
    assert!(model["node_repl_disabled"] == true && model["supports_search_tool"] == false);
    assert!(model.get("apply_patch_tool_type") == Some(&Value::Null));
    assert!(model["experimental_supported_tools"] == json!([]));
    assert!(model["input_modalities"] == json!(["text"]));
    bytes
}
