//! A private, single-model catalog for the reviewed text-only Codex invocation.
//!
//! A model's built-in defaults can add tools even if the CLI's feature list
//! reports the corresponding switches off. Check the loaded catalog as well.

use std::{
    fs::OpenOptions,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::LocalAgentError;

const FILE_NAME: &str = "keelshell-models.json";
pub(super) const INSTRUCTIONS: &str =
    "Answer the reviewed request using text only. Do not invoke tools or perform actions.";

// One entry, including the exact reviewed slug. Typed deserialization rejects
// duplicate policy fields. Unknown model capabilities require another review.
#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Catalog {
    models: [Model; 1],
}

#[derive(Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Model {
    slug: String,
    display_name: String,
    description: String,
    supported_reasoning_levels: Vec<String>,
    shell_type: String,
    visibility: String,
    supported_in_api: bool,
    priority: i32,
    base_instructions: String,
    supports_reasoning_summary_parameter: bool,
    default_reasoning_summary: String,
    support_verbosity: bool,
    apply_patch_tool_type: (),
    truncation_policy: Truncation,
    experimental_supported_tools: Vec<String>,
    input_modalities: [String; 1],
    tool_mode: String,
    multi_agent_tools_in_code_mode: bool,
    code_mode_all_tools_schema: bool,
    node_repl_disabled: bool,
    include_skills_usage_instructions: bool,
    include_plugin_usage_instructions: bool,
    include_apps_usage_instructions: bool,
    supports_search_tool: bool,

    // `debug models` expands the specified model with its own defaults.
    // Never put those fields in the model file or permit additional tools.
    #[serde(default, skip_serializing)]
    additional_speed_tiers: Vec<String>,
    #[serde(default, skip_serializing)]
    service_tiers: Vec<String>,
    #[serde(default, skip_serializing)]
    availability_nux: (),
    #[serde(default, skip_serializing)]
    upgrade: (),
    #[serde(default, skip_serializing)]
    default_verbosity: (),
    #[serde(default, skip_serializing)]
    model_messages: Option<Messages>,
    #[serde(default, skip_serializing)]
    node_repl_auto_review_required: bool,
    #[serde(default, skip_serializing)]
    supports_experimental_context: bool,
    #[serde(default, skip_serializing)]
    supports_image_detail_original: bool,
    #[serde(default, skip_serializing)]
    supports_reasoning_effort_updates: bool,
    #[serde(default, skip_serializing)]
    use_responses_lite: bool,
    #[serde(default, skip_serializing)]
    effective_context_window_percent: Option<u8>,
    #[serde(default, skip_serializing)]
    web_search_tool_type: Option<String>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Messages {
    instructions_template: String,
    #[serde(default)]
    approvals: (),
    #[serde(default)]
    auto_review: (),
    #[serde(default)]
    collaboration_modes: (),
    #[serde(default)]
    multi_agent: (),
    #[serde(default)]
    permissions: (),
}

#[derive(Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Truncation {
    mode: String,
    limit: u32,
}

impl Catalog {
    fn new(model: &str) -> Self {
        Self {
            models: [Model {
                slug: model.to_owned(),
                display_name: model.to_owned(),
                description: "Review-only text".to_owned(),
                supported_reasoning_levels: Vec::new(),
                shell_type: "disabled".to_owned(),
                visibility: "list".to_owned(),
                supported_in_api: true,
                priority: 1,
                base_instructions: INSTRUCTIONS.to_owned(),
                supports_reasoning_summary_parameter: false,
                default_reasoning_summary: "none".to_owned(),
                support_verbosity: false,
                apply_patch_tool_type: (),
                // Required by the CLI schema for tool results. No tools are configured.
                truncation_policy: Truncation {
                    mode: "tokens".to_owned(),
                    limit: 10_000,
                },
                experimental_supported_tools: Vec::new(),
                input_modalities: ["text".to_owned()],
                tool_mode: "direct".to_owned(),
                multi_agent_tools_in_code_mode: false,
                code_mode_all_tools_schema: false,
                node_repl_disabled: true,
                include_skills_usage_instructions: false,
                include_plugin_usage_instructions: false,
                include_apps_usage_instructions: false,
                supports_search_tool: false,
                ..Model::default()
            }],
        }
    }

    fn bytes(&self) -> io::Result<Vec<u8>> {
        serde_json::to_vec(self).map_err(io::Error::other)
    }
}

pub(super) fn path(home: &Path) -> PathBuf {
    home.join(FILE_NAME)
}

pub(super) fn create(home: &Path, model: &str) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path(home))?;
    file.write_all(&Catalog::new(model).bytes()?)?;
    file.flush()
}

pub(super) fn check_report(report: &[u8], model: &str) -> Result<(), LocalAgentError> {
    // Serde also decodes structs positionally. Only named JSON objects are
    // part of this protocol. Keep the typed pass for duplicate-field rejection.
    let shape: serde_json::Value =
        serde_json::from_slice(report).map_err(|_| LocalAgentError::IsolationUnsupported)?;
    let entry = &shape["models"][0];
    if !entry["truncation_policy"].is_object()
        || entry.get("model_messages").is_some_and(|v| !v.is_object())
    {
        return Err(LocalAgentError::IsolationUnsupported);
    }
    let mut actual: Catalog =
        serde_json::from_slice(report).map_err(|_| LocalAgentError::IsolationUnsupported)?;
    let loaded = &mut actual.models[0];
    if loaded
        .model_messages
        .take()
        .is_some_and(|m| m.instructions_template != INSTRUCTIONS)
        || loaded
            .web_search_tool_type
            .take()
            .is_some_and(|s| s != "text")
        || loaded
            .effective_context_window_percent
            .take()
            .is_some_and(|v| !(1..=100).contains(&v))
        || actual != Catalog::new(model)
    {
        return Err(LocalAgentError::IsolationUnsupported);
    }
    Ok(())
}

pub(super) fn check_file(home: &Path, model: &str) -> Result<(), LocalAgentError> {
    fn unchanged(home: &Path, model: &str) -> io::Result<bool> {
        let path = path(home);
        let expected = Catalog::new(model).bytes()?;
        if !home.symlink_metadata()?.is_dir() || !path.symlink_metadata()?.is_file() {
            return Ok(false);
        }
        let file = std::fs::File::open(path)?;
        if !file.metadata()?.is_file() {
            return Ok(false);
        }
        let mut contents = Vec::with_capacity(expected.len());
        file.take(expected.len() as u64 + 1)
            .read_to_end(&mut contents)?;
        Ok(contents == expected)
    }
    if matches!(unchanged(home, model), Ok(true)) {
        return Ok(());
    }
    Err(LocalAgentError::IsolationUnsupported)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn only_one_reviewed_text_model_is_admitted() {
        let model = "供应商/自选-1";
        let catalog = Catalog::new(model).bytes().unwrap();
        assert!(check_report(&catalog, model).is_ok());
        assert_eq!(
            check_report(&catalog, "different"),
            Err(LocalAgentError::IsolationUnsupported)
        );
        let mut root: Value = serde_json::from_slice(&catalog).unwrap();
        root["models"][0]["additional_speed_tiers"] = json!([]);
        root["models"][0]["model_messages"] =
            json!({"instructions_template":INSTRUCTIONS,"permissions":null});
        root["models"][0]["effective_context_window_percent"] = json!(95);
        root["models"][0]["web_search_tool_type"] = json!("text");
        assert!(check_report(&serde_json::to_vec(&root).unwrap(), model).is_ok());
        for (field, changed) in [
            ("slug", json!("fallback")),
            ("shell_type", json!("unified_exec")),
            ("apply_patch_tool_type", json!("freeform")),
            ("tool_mode", json!("code_mode_only")),
            ("base_instructions", json!("alternate instructions")),
            ("experimental_supported_tools", json!(["tool"])),
            ("node_repl_disabled", json!(false)),
            ("multi_agent_tools_in_code_mode", json!(true)),
            ("supports_search_tool", json!(true)),
            ("include_skills_usage_instructions", json!(true)),
            ("include_plugin_usage_instructions", json!(true)),
            ("include_apps_usage_instructions", json!(true)),
            ("input_modalities", json!(["text", "image"])),
            ("additional_tools", json!([])),
            ("tools", json!([{"type":"function"}])),
            ("new_capability", json!(true)),
            (
                "model_messages",
                json!({"instructions_template": "changed"}),
            ),
            (
                "model_messages",
                json!({"instructions_template":INSTRUCTIONS,"tools":[]}),
            ),
            ("model_messages", json!([INSTRUCTIONS])),
            ("truncation_policy", json!(["tokens", 10_000])),
            ("supports_experimental_context", json!(true)),
            ("use_responses_lite", json!(true)),
            ("web_search_tool_type", json!("text_and_image")),
        ] {
            let mut value = root.clone();
            value["models"][0][field] = changed;
            assert_eq!(
                check_report(&serde_json::to_vec(&value).unwrap(), model),
                Err(LocalAgentError::IsolationUnsupported),
                "{field}"
            );
        }
        let entry = &root["models"][0];
        for value in [
            json!({}),
            json!({"models":[]}),
            json!({"models":[entry,entry]}),
            json!({"models":[entry],"tools":[]}),
            json!([[entry]]),
        ] {
            assert!(check_report(&serde_json::to_vec(&value).unwrap(), model).is_err());
        }
        let duplicate = String::from_utf8(catalog).unwrap().replacen(
            "\"shell_type\":",
            "\"shell_type\":\"disabled\",\"shell_type\":",
            1,
        );
        assert!(check_report(duplicate.as_bytes(), model).is_err());
    }

    #[test]
    fn scratch_catalog_cannot_overwrite_or_admit_replaced_content() {
        let home = tempfile::tempdir().unwrap();
        let file = path(home.path());
        assert!(check_file(home.path(), "model").is_err());
        create(home.path(), "model").unwrap();
        assert!(create(home.path(), "other").is_err());
        assert!(check_file(home.path(), "model").is_ok());
        assert!(check_file(home.path(), "other").is_err());
        let original = std::fs::read(&file).unwrap();
        std::fs::write(&file, [original.as_slice(), b" "].concat()).unwrap();
        assert!(check_file(home.path(), "model").is_err());
        std::fs::remove_file(&file).unwrap();
        #[cfg(unix)]
        {
            let target = home.path().join("replacement");
            std::fs::write(&target, original).unwrap();
            std::os::unix::fs::symlink(target, &file).unwrap();
            assert!(check_file(home.path(), "model").is_err());
        }
    }
}
