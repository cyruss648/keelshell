//! Test the real Apply subscription and StateStore, including a direct event bypass.

use super::{
    Checked, CheckedOption, Fixture, mount, mount_sized, mount_state_sized, windows::open_empty,
};
use crate::{
    ai_request_options::EphemeralCredentials,
    ai_settings::{
        AiSettingsEvent, AiSettingsPanel,
        tests::{
            local_profile, operation_feedback, parked_ai_runtime, queue_local_probe,
            replay_discovery, request_has_finished, request_tasks,
        },
    },
    assistant::AssistantPanel,
};
use gpui_kit::{
    AppContext, Entity, TestAppContext,
    test::{TestAppContextExt, TestWindowExt},
};
use keelshell_core::{
    AiAuthentication, AiCustomHeader, AiPreset, AiProfileCatalog, AiProxy, AiReasoningSelection,
    AiSecretRef, NamedAiProfile,
};
use std::time::Duration;
use uuid::Uuid;
use zeroize::Zeroizing;

fn fixture_profile() -> NamedAiProfile {
    let mut profile = NamedAiProfile::draft(AiPreset::OpenAiCompatible);
    profile.name = "Owned persistence profile".into();
    profile.endpoint = "https://provider.example/v1/chat/completions".into();
    profile.model = "ordinary-model".into();
    profile.authentication = AiAuthentication::None;
    profile
}

#[gpui_kit::test]
async fn metadata_apply_event_cannot_write_known_secrets_and_safe_snapshot_persists(
    cx: &mut TestAppContext,
) {
    const SECRET: &str = "owned-persistence-secret";
    let fixture = mount(cx, Vec::new());
    cx.update_window(fixture.window, |_, window, cx| {
        fixture
            .workspace
            .update(cx, |view, cx| view.open_ai_settings(window, cx));
    })
    .checked("open real AI settings subscription");
    let panel = fixture
        .workspace
        .read_with(cx, |view, _| view.ai_settings.clone())
        .unwrap_or_else(|| panic!("settings panel"));
    let before = std::fs::read(fixture.store.path()).checked("read original owned state");
    let mut credentials = EphemeralCredentials::new();
    credentials.retain_request_drafts(Uuid::new_v4(), vec![Zeroizing::new(SECRET.into())]);
    for field in 0..4 {
        let mut profile = fixture_profile();
        match field {
            0 => profile.custom_headers.push(AiCustomHeader {
                name: SECRET.to_ascii_uppercase(),
                value_ref: AiSecretRef::Ephemeral { id: Uuid::new_v4() },
            }),
            1 => profile.model = SECRET.into(),
            2 => profile.endpoint = format!("https://provider.example/{SECRET}/chat/completions"),
            _ => {
                profile.proxy = AiProxy::Explicit {
                    url: format!("http://{SECRET}.example"),
                    credentials: None,
                }
            }
        }
        let catalog = AiProfileCatalog {
            active_id: Some(profile.id),
            profiles: vec![profile],
        };
        assert!(catalog.validate().is_ok());
        // A consumer must guard the immutable event too, even if a future
        // producer accidentally omits the panel's validation.
        panel.update(cx, |_, cx| {
            cx.emit(AiSettingsEvent::Apply {
                catalog,
                credentials: credentials.clone(),
                revision: field,
            })
        });
        cx.run_until_parked();
        fixture.workspace.read_with(cx, |view, cx| {
            assert!(!view.saving);
            assert!(view.state.settings.ai_profiles.profiles.is_empty());
            assert!(!view.status.render(cx).contains(SECRET));
        });
        assert_eq!(
            std::fs::read(fixture.store.path()).checked("guarded state bytes"),
            before
        );
    }
    let mut profile = fixture_profile();
    profile.custom_headers.push(AiCustomHeader {
        name: "X-Approved-Safe".into(),
        value_ref: AiSecretRef::Ephemeral { id: Uuid::new_v4() },
    });
    let catalog = AiProfileCatalog {
        active_id: Some(profile.id),
        profiles: vec![profile],
    };
    let saved_catalog = catalog.clone();
    panel.update(cx, |_, cx| {
        cx.emit(AiSettingsEvent::Apply {
            catalog,
            credentials,
            revision: 0,
        })
    });
    cx.run_until_parked();
    cx.wait_for(fixture.window, Duration::from_secs(5), |_, cx| {
        !fixture.workspace.read(cx).saving
    })
    .await;
    let saved = fixture
        .store
        .load()
        .checked("load actual saved safe metadata");
    assert_eq!(saved.settings.ai_profiles, saved_catalog);
    let bytes = std::fs::read(fixture.store.path()).checked("safe state bytes");
    assert!(
        !String::from_utf8(bytes)
            .checked("safe state JSON")
            .contains(SECRET)
    );
    fixture.workspace.read_with(cx, |view, _| {
        assert!(view.ai_credentials.all_secrets().contains(&SECRET))
    });
}

// The production Workspace constrains its modal even in a tall fixture. Scroll
// the actual form until the full target is inside its viewport before clicking.
fn reveal_inference_control(
    window: &mut gpui_kit::Window,
    id: &'static str,
    cx: &mut gpui_kit::App,
) {
    for _ in 0..100 {
        window.render_frame(cx);
        let control = window.find(id);
        let viewport = window.find("ai-profile-form-scroll").bounds();
        if control.visible()
            && control.bounds().top() >= viewport.top()
            && control.bounds().bottom() <= viewport.bottom()
        {
            return;
        }
        window.scroll(
            "ai-profile-form-scroll",
            gpui_kit::ScrollDelta::Lines(gpui_kit::point(0., -3.)),
            cx,
        );
    }
    panic!("inference control {id} did not enter the real form viewport");
}

#[gpui_kit::test]
async fn inference_numeric_actual_apply_and_persist_reject_inactive_known_secrets(
    cx: &mut TestAppContext,
) {
    use keelshell_ai::{AiError, ContextDraft, ProviderConfig, ProviderProtocol, RequestOptions};
    use keelshell_core::{
        AiApiStyle, AiMessagesInference, AiMessagesThinking, AiModelReasoning, AiModelSampling,
        AiReasoningCapability, AiReasoningSelection, AiSamplingValue,
    };
    // Cover both representations of each sampling control, explicit zero's
    // JSON spelling, and a legal Messages budget. Each owner is inactive.
    for (field, text, secret) in [
        ("ai-inference-temperature", "0.125", "125"),
        ("ai-inference-temperature", "0.125", "0.125"),
        ("ai-inference-temperature", "0", "0.0"),
        ("ai-inference-top-p", "0.125", "125"),
        ("ai-inference-top-p", "0.125", "0.125"),
        ("ai-inference-budget", "2048", "2048"),
    ] {
        let fixture = mount_sized(cx, Vec::new(), 1280., 2800.);
        let before = std::fs::read(fixture.store.path()).checked("original numeric state bytes");
        let mut active = fixture_profile();
        if field == "ai-inference-budget" {
            active.api_style = AiApiStyle::AnthropicMessages;
            active.max_output_tokens = Some(8192);
            active.reasoning_by_model.insert(
                active.model.clone(),
                AiModelReasoning {
                    capability: AiReasoningCapability::Messages {
                        efforts: vec![],
                        adaptive: false,
                        disabled: false,
                        manual_budget: true,
                    },
                    selection: AiReasoningSelection::Messages(AiMessagesInference {
                        effort: None,
                        thinking: AiMessagesThinking::LegacyBudget(1024),
                    }),
                },
            );
        } else {
            active.sampling_by_model.insert(
                active.model.clone(),
                AiModelSampling {
                    declared_supported: true,
                    temperature: None,
                    top_p: None,
                },
            );
        }
        let mut inactive = fixture_profile();
        inactive.name = "Inactive numeric credential owner".into();
        let mut credentials = EphemeralCredentials::new();
        credentials.insert(inactive.id, Zeroizing::new(secret.into()));
        let mut catalog = AiProfileCatalog {
            active_id: Some(active.id),
            profiles: vec![active, inactive],
        };
        assert!(catalog.validate().is_ok());
        cx.update_window(fixture.window, |_, window, cx| {
            fixture.workspace.update(cx, |view, cx| {
                view.state.settings.ai_profiles = catalog.clone();
                view.ai_credentials = credentials.clone();
                view.open_ai_settings(window, cx);
            });
        })
        .checked("open production numeric settings subscription");
        cx.run_until_parked();
        let panel = fixture
            .workspace
            .read_with(cx, |view, _| view.ai_settings.clone())
            .unwrap_or_else(|| panic!("numeric settings panel"));
        let emitted = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = emitted.clone();
        let _subscription = cx.update(|cx| {
            cx.subscribe(&panel, move |_, event, _| {
                if matches!(event, AiSettingsEvent::Apply { .. }) {
                    count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
            })
        });
        cx.update_window(fixture.window, |_, window, cx| {
            reveal_inference_control(window, field, cx);
            window.click(field, cx);
            if field == "ai-inference-budget" {
                window.press(
                    if cfg!(target_os = "macos") {
                        "cmd-a"
                    } else {
                        "ctrl-a"
                    },
                    cx,
                );
                window.press("backspace", cx);
            }
            window.input(text, cx);
            assert_eq!(
                window.find(field).value(),
                Some(text),
                "actual edited input"
            );
            window.click("ai-settings-apply", cx);
        })
        .checked("edit native input through UI and click real Apply");
        cx.run_until_parked();
        assert_eq!(
            emitted.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "producer refuses {field}/{secret}"
        );
        fixture
            .workspace
            .read_with(cx, |view, _| assert!(!view.saving));
        assert_eq!(
            std::fs::read(fixture.store.path()).checked("producer guarded bytes"),
            before
        );

        // Also deliver a valid typed snapshot directly: production persistence
        // must reject it even if a future producer misses its own admission.
        let active = &mut catalog.profiles[0];
        if field == "ai-inference-budget" {
            active
                .reasoning_by_model
                .get_mut(&active.model)
                .unwrap_or_else(|| panic!("selected manual budget"))
                .selection = AiReasoningSelection::Messages(AiMessagesInference {
                effort: None,
                thinking: AiMessagesThinking::LegacyBudget(2048),
            });
        } else {
            let sampling = active
                .sampling_by_model
                .get_mut(&active.model)
                .unwrap_or_else(|| panic!("selected sampling"));
            let value = Some(AiSamplingValue::parse(text).checked("exact selected sampling"));
            if field == "ai-inference-temperature" {
                sampling.temperature = value;
            } else {
                sampling.top_p = value;
            }
        }
        assert!(
            catalog.validate().is_ok(),
            "legal candidate for consumer admission"
        );
        let protocol = if field == "ai-inference-budget" {
            ProviderProtocol::AnthropicMessages
        } else {
            ProviderProtocol::ChatCompletions
        };
        let active = &catalog.profiles[0];
        let provider = ProviderConfig::new_with_protocol(&active.endpoint, &active.model, protocol)
            .checked("numeric provider")
            .with_request_options(
                RequestOptions::default()
                    .with_context_secrets(&credentials.all_secrets())
                    .checked("inactive known secrets"),
            )
            .with_inference_options(
                crate::ai_request_options::inference_options(active)
                    .checked("production inference mapper"),
            )
            .checked("typed inference provider");
        assert!(matches!(
            ContextDraft::new("ordinary question").prepare(&provider, &[], 8192),
            Err(AiError::CredentialInContext)
        ));
        panel.update(cx, |_, cx| {
            cx.emit(AiSettingsEvent::Apply {
                catalog,
                credentials,
                revision: 0,
            })
        });
        cx.run_until_parked();
        fixture
            .workspace
            .read_with(cx, |view, _| assert!(!view.saving));
        assert_eq!(
            std::fs::read(fixture.store.path()).checked("consumer guarded bytes"),
            before
        );
        assert!(
            fixture
                .store
                .load()
                .checked("actual refused StateStore")
                .settings
                .ai_profiles
                .profiles
                .is_empty()
        );
    }
}

#[gpui_kit::test]
async fn inference_numeric_actual_apply_persists_zero_omission_and_combined_messages(
    cx: &mut TestAppContext,
) {
    use keelshell_core::{
        AiApiStyle, AiMessagesEffort, AiMessagesInference, AiMessagesThinking, AiModelReasoning,
        AiReasoningCapability,
    };
    for kind in 0..3 {
        let fixture = mount_sized(cx, Vec::new(), 1280., 2800.);
        let mut active = fixture_profile();
        if kind == 2 {
            active.api_style = AiApiStyle::AnthropicMessages;
            active.max_output_tokens = Some(8192);
            active.reasoning_by_model.insert(
                active.model.clone(),
                AiModelReasoning {
                    capability: AiReasoningCapability::Messages {
                        efforts: vec![AiMessagesEffort::Medium],
                        adaptive: true,
                        disabled: true,
                        manual_budget: true,
                    },
                    selection: AiReasoningSelection::Messages(AiMessagesInference {
                        effort: Some(AiMessagesEffort::Medium),
                        thinking: AiMessagesThinking::LegacyBudget(2048),
                    }),
                },
            );
        }
        let mut inactive = fixture_profile();
        inactive.name = "Inactive safe credential owner".into();
        let mut credentials = EphemeralCredentials::new();
        credentials.insert(inactive.id, Zeroizing::new("unrelated-owned-secret".into()));
        let catalog = AiProfileCatalog {
            active_id: Some(active.id),
            profiles: vec![active, inactive],
        };
        cx.update_window(fixture.window, |_, window, cx| {
            fixture.workspace.update(cx, |view, cx| {
                view.state.settings.ai_profiles = catalog.clone();
                view.ai_credentials = credentials;
                view.open_ai_settings(window, cx);
            })
        })
        .checked("open safe production settings");
        cx.run_until_parked();
        cx.update_window(fixture.window, |_, window, cx| {
            if kind == 0 {
                reveal_inference_control(window, "ai-sampling-support", cx);
                window.click("ai-sampling-support", cx);
                reveal_inference_control(window, "ai-inference-temperature", cx);
                window.click("ai-inference-temperature", cx);
                window.input("0", cx);
            }
            window.click("ai-settings-apply", cx);
        })
        .checked("real safe Apply");
        cx.run_until_parked();
        cx.wait_for(fixture.window, Duration::from_secs(5), |_, cx| {
            !fixture.workspace.read(cx).saving
        })
        .await;
        let saved = fixture
            .store
            .load()
            .checked("load actual safe inference state");
        let active = saved
            .settings
            .ai_profiles
            .active()
            .unwrap_or_else(|| panic!("actual saved profile"));
        if kind == 0 {
            assert_eq!(
                active.sampling_by_model[&active.model]
                    .temperature
                    .map(keelshell_core::AiSamplingValue::millis),
                Some(0)
            );
        } else {
            assert_eq!(saved.settings.ai_profiles, catalog);
        }
        let options =
            crate::ai_request_options::inference_options(active).checked("safe persisted mapper");
        let protocol = if kind == 2 {
            keelshell_ai::ProviderProtocol::AnthropicMessages
        } else {
            keelshell_ai::ProviderProtocol::ChatCompletions
        };
        let provider = keelshell_ai::ProviderConfig::new_with_protocol(
            &active.endpoint,
            &active.model,
            protocol,
        )
        .checked("safe provider")
        .with_request_options(
            keelshell_ai::RequestOptions::default()
                .with_context_secrets(&["unrelated-owned-secret"])
                .checked("safe known secret"),
        )
        .with_inference_options(options)
        .checked("safe selected options");
        let draft = keelshell_ai::ContextDraft::new("ordinary question")
            .prepare(&provider, &[], 8192)
            .checked("safe complete reviewed payload");
        let body: serde_json::Value =
            serde_json::from_str(draft.preview_json()).checked("safe exact body");
        if kind == 0 {
            assert_eq!(body["temperature"], 0.0);
        }
        if kind == 1 {
            assert!(body.get("temperature").is_none());
        }
        if kind == 2 {
            assert_eq!(body["output_config"]["effort"], "medium");
            assert_eq!(body["thinking"]["budget_tokens"], 2048);
        }
    }
}

fn single_profile(profile: NamedAiProfile) -> AiProfileCatalog {
    AiProfileCatalog {
        active_id: Some(profile.id),
        profiles: vec![profile],
    }
}

fn ai_windows(profile: NamedAiProfile, cx: &mut TestAppContext) -> (Fixture, Fixture) {
    let mut state = keelshell_core::AppState::default();
    state.settings.ai_profiles = single_profile(profile);
    let first = mount_state_sized(cx, state, 1440., 900.);
    let second = open_empty(&first, cx);
    (first, second)
}

fn open_parked_settings(fixture: &Fixture, cx: &mut TestAppContext) -> Entity<AiSettingsPanel> {
    cx.update_window(fixture.window, |_, window, cx| {
        let panel = fixture.workspace.update(cx, |view, cx| {
            // Only the settings panel keeps the parked runtime. The workspace is live.
            let runtime = std::mem::replace(&mut view.runtime, parked_ai_runtime());
            view.open_ai_settings(window, cx);
            view.runtime = runtime;
            view.ai_settings
                .clone()
                .checked_option("opened AI settings")
        });
        window.render_frame(cx);
        window.simulate_next_frame(cx);
        window.render_frame(cx);
        panel
    })
    .checked("open settings with unpolled request runtime")
}

async fn replace_profile(
    owner: &Fixture,
    sibling: &Fixture,
    cx: &mut TestAppContext,
) -> NamedAiProfile {
    let panel = open_parked_settings(owner, cx);
    let mut latest = fixture_profile();
    latest.model = "replacement-model".into();
    panel.update(cx, |_, cx| {
        cx.emit(AiSettingsEvent::Apply {
            catalog: single_profile(latest.clone()),
            credentials: EphemeralCredentials::new(),
            revision: 0,
        })
    });
    cx.wait_for(sibling.window, Duration::from_secs(5), |_, cx| {
        let writer = owner.workspace.read(cx);
        !writer.saving
            && writer.ai_settings.is_none()
            && sibling.workspace.read(cx).configuration_invalidated
    })
    .await;
    let saved = owner.store.load().checked("saved profile");
    assert_eq!(saved.settings.ai_profiles.active(), Some(&latest));
    latest
}

fn ask_draft(fixture: &Fixture, cx: &mut TestAppContext) -> Entity<AssistantPanel> {
    let panel = fixture
        .workspace
        .read_with(cx, |view, _| view.assistant.clone());
    cx.update_window(fixture.window, |_, window, cx| {
        panel.update(cx, |panel, cx| {
            panel.set_agent_question_for_test("Retain this question", window, cx)
        });
    })
    .checked("edit Ask draft");
    cx.run_until_parked();
    panel
}

fn publish_profile_removal(owner: &Fixture, cx: &mut TestAppContext) {
    let (lease, mut next) = owner.workspace.update(cx, |view, cx| {
        (
            view.acquire_configuration_write(cx)
                .checked_option("writer lease"),
            view.state.clone(),
        )
    });
    next.settings.ai_profiles = AiProfileCatalog::default();
    // Stop exactly between the persistence worker's lease.finish and GPUI's
    // shared_commit_completed. No stale flag or notification has been injected.
    let result = owner.store.save(&next);
    lease.finish(&result);
    result.checked("remove the reviewed profile");
}

#[derive(Clone, Copy)]
enum LateAskEvent {
    LocalProgress,
    LocalText,
    ProviderText,
    LocalReply,
    ProviderReply,
    PreviousLocal,
    PreviousProvider,
}

fn exercise_retired_ask(event: LateAskEvent, cx: &mut TestAppContext) {
    use LateAskEvent::*;
    let local = !matches!(event, ProviderText | ProviderReply | PreviousProvider);
    let profile = if local {
        local_profile()
    } else {
        fixture_profile()
    };
    let (owner, sibling) = ai_windows(profile.clone(), cx);
    if local {
        sibling.workspace.update(cx, |view, cx| {
            view.ai_credentials
                .insert(profile.id, Zeroizing::new("owned-window-fixture".into()));
            view.assistant.update(cx, |p, cx| {
                p.set_profiles(&view.state.settings.ai_profiles, &view.ai_credentials, cx)
            });
        });
    }
    let panel = ask_draft(&sibling, cx);
    let (old, current, tasks) = panel.update(cx, |p, cx| {
        p.set_context(
            "owned selection".into(),
            "owned host".into(),
            "owned session".into(),
            cx,
        );
        let old = matches!(event, PreviousLocal | PreviousProvider).then(|| {
            let old = p.park_shared_ask_for_test(cx);
            if local {
                // The cancelled local observer may still have a queued result.
                old.cancel_local(p, cx);
            } else {
                // Positive control. This same answer can create a suggestion
                // for its original request, never for an unchanged retry.
                old.finish_current(p, cx);
            }
            old
        });
        let current = p.park_shared_ask_for_test(cx);
        if matches!(event, LocalProgress | LocalReply | ProviderReply) {
            assert!(current.delta(p, cx));
        }
        (old, current, p.ai_tasks.clone())
    });
    let count = 1 + usize::from(old.is_some());
    assert_eq!(tasks.pending(), count);
    publish_profile_removal(&owner, cx);
    cx.update(|cx| {
        let view = sibling.workspace.read(cx);
        assert!(!view.configuration_invalidated && !view.configuration_token_current());
        panel.update(cx, |p, cx| {
            if let Some(old) = &old {
                // Check operation identity before invalidating due to the
                // shared epoch. A stale callback never owns the newer Ask.
                let status = p.agent_status_for_test(cx);
                if local {
                    old.stage(p, cx);
                    current.assert_live(p);
                }
                assert!(!old.delta(p, cx));
                current.assert_live(p);
                old.finish(p, cx);
                current.assert_live(p);
                assert_eq!(p.agent_status_for_test(cx), status);
            }
            let before = p.agent_status_for_test(cx);
            match event {
                LocalProgress => current.stage(p, cx),
                LocalText | ProviderText => assert!(!current.delta(p, cx)),
                LocalReply | ProviderReply | PreviousLocal | PreviousProvider => {
                    current.finish(p, cx)
                }
            }
            current.assert_retired(p);
            assert_eq!(p.window_close_draft(cx).as_str(), "Retain this question");
            assert!(!p.config_recovery_idle(), "unpolled work is still tracked");
            let notice = p.agent_status_for_test(cx);
            assert_ne!(notice, before);
            let response = p.response_revision();
            if local {
                current.stage(p, cx);
            }
            assert!(!current.delta(p, cx));
            current.finish(p, cx);
            current.assert_retired(p);
            assert_eq!(p.response_revision(), response);
            assert_eq!(p.agent_status_for_test(cx), notice);
        });
        assert!(!sibling.workspace.read(cx).configuration_invalidated);
    });
    assert_eq!(tasks.pending(), count);
    drop((old, current));
    cx.dispatcher.advance_clock(Duration::from_millis(32));
    cx.run_until_parked();
    assert_eq!(tasks.pending(), 0);
    assert!(panel.read_with(cx, |p, _| p.config_recovery_idle()));
}

#[gpui_kit::test]
fn shared_ai_commit_retires_inflight_local_progress(cx: &mut TestAppContext) {
    exercise_retired_ask(LateAskEvent::LocalProgress, cx);
}

#[gpui_kit::test]
fn shared_ai_commit_retires_inflight_first_local_text(cx: &mut TestAppContext) {
    exercise_retired_ask(LateAskEvent::LocalText, cx);
}

#[gpui_kit::test]
fn shared_ai_commit_retires_inflight_provider_delta(cx: &mut TestAppContext) {
    exercise_retired_ask(LateAskEvent::ProviderText, cx);
}

#[gpui_kit::test]
fn shared_ai_commit_retires_inflight_local_suggestion(cx: &mut TestAppContext) {
    exercise_retired_ask(LateAskEvent::LocalReply, cx);
}

#[gpui_kit::test]
fn shared_ai_commit_retires_inflight_provider_suggestion(cx: &mut TestAppContext) {
    exercise_retired_ask(LateAskEvent::ProviderReply, cx);
}

#[gpui_kit::test]
fn shared_ai_commit_retires_inflight_local_retry_only_on_its_own_callback(cx: &mut TestAppContext) {
    exercise_retired_ask(LateAskEvent::PreviousLocal, cx);
}

#[gpui_kit::test]
fn shared_ai_commit_retires_inflight_provider_retry_only_on_its_own_callback(
    cx: &mut TestAppContext,
) {
    exercise_retired_ask(LateAskEvent::PreviousProvider, cx);
}

#[gpui_kit::test]
fn shared_ai_knowledge_conflict_keeps_the_review_but_revokes_ask(cx: &mut TestAppContext) {
    use crate::assistant::knowledge_library::LibraryEvent;
    use keelshell_core::{
        KnowledgeCaptureType, KnowledgeSelection, KnowledgeService, KnowledgeSourceKind,
        SavedKnowledgeEntry, SelectedFact, SourceBinding,
    };
    let mut state = keelshell_core::AppState::default();
    state.settings.ai_profiles = single_profile(fixture_profile());
    let source = SourceBinding::new(
        KnowledgeSourceKind::Session,
        Uuid::new_v4(),
        1,
        "Owned source",
    )
    .checked("source");
    let fact = SelectedFact::completed(source, 100, "Saved title", "Saved text").checked("fact");
    let selection = KnowledgeSelection::new(vec![fact]).checked("explicit selection");
    let document = KnowledgeService::build(&selection).checked("document");
    let entry = SavedKnowledgeEntry::from_document(
        Uuid::new_v4(),
        &document,
        "owned-session",
        KnowledgeCaptureType::Selection,
    )
    .checked("saved entry");
    let entry_id = entry.id();
    state
        .record_knowledge_entry(entry)
        .checked("initial knowledge");
    let owner = mount_state_sized(cx, state, 1440., 900.);
    let sibling = open_empty(&owner, cx);
    let panel = ask_draft(&sibling, cx);
    let (ask, review) = panel.update(cx, |p, cx| {
        p.set_context(
            "owned selection".into(),
            "owned host".into(),
            "owned session".into(),
            cx,
        );
        p.open_knowledge_review_for_test(cx);
        let review = p
            .knowledge_review_id_for_test()
            .checked_option("capture review");
        let ask = p.park_shared_ask_for_test(cx);
        (ask, review)
    });

    // A refused write cannot change the selection or retire an unrelated Ask.
    // Exercise the same library Apply path before the actual epoch change.
    let lease = owner
        .workspace
        .update(cx, |view, cx| view.acquire_configuration_write(cx))
        .checked_option("reserve another window's write");
    let library = panel.read_with(cx, |p, _| p.knowledge_library.clone());
    let attempted = std::rc::Rc::new(std::cell::Cell::new(None));
    let captured = attempted.clone();
    let _subscription = cx.update(|cx| {
        cx.subscribe(&library, move |_, event, _| {
            if let LibraryEvent::Apply(id) = event {
                captured.set(Some(*id));
            }
        })
    });
    cx.update_window(sibling.window, |_, window, cx| {
        sibling.workspace.update(cx, |view, cx| {
            view.refresh_knowledge_library(cx);
            view.show_assistant = true;
            cx.notify();
        });
        window.render_frame(cx);
        window.click("open-knowledge-library", cx);
        window.render_frame(cx);
        window.click(format!("knowledge-management-toggle-{entry_id}"), cx);
        window.click("knowledge-management-review", cx);
        window.click("knowledge-library-confirm", cx);
    })
    .checked("reviewed removal cannot acquire the held lease");
    cx.run_until_parked();
    let id = attempted.get().checked_option("real Apply event");
    cx.update(|cx| {
        assert!(library.read(cx).candidate(id, cx).is_some());
        let view = sibling.workspace.read(cx);
        assert!(!view.saving && view.configuration_token_current());
        ask.assert_live(panel.read(cx));
    });
    assert_eq!(
        owner
            .store
            .load()
            .checked("unchanged knowledge")
            .knowledge_entries
            .len(),
        1
    );
    lease.cancel_before_dispatch();
    let notice = panel.update(cx, |p, cx| {
        p.mark_knowledge_save_conflict(review, cx);
        p.agent_status_for_test(cx)
    });
    publish_profile_removal(&owner, cx);
    cx.update_window(sibling.window, |_, window, cx| {
        sibling.workspace.update(cx, |view, cx| {
            view.observe_shared_configuration_preserving_knowledge_review(window, cx)
        });
        panel.update(cx, |p, cx| {
            ask.assert_retired(p);
            ask.finish(p, cx);
            assert_eq!(p.knowledge_review_id_for_test(), Some(review));
            assert_eq!(p.agent_status_for_test(cx), notice);
            assert!(!p.knowledge_save_ready_for_test());
        });
    })
    .checked("retain local conflict evidence independently of the AI request");
}

#[gpui_kit::test]
fn shared_ai_commit_blocks_a_reviewed_ask_before_the_sibling_notification(cx: &mut TestAppContext) {
    let (owner, sibling) = ai_windows(fixture_profile(), cx);
    let panel = ask_draft(&sibling, cx);
    let review = panel
        .update(cx, |panel, cx| panel.prepare_ask_for_test(cx))
        .checked_option("current API review");
    publish_profile_removal(&owner, cx);
    cx.update(|cx| {
        let view = sibling.workspace.read(cx);
        assert!(!view.configuration_invalidated && !view.configuration_token_current());
        panel.update(cx, |panel, cx| {
            assert!(panel.agent_preview_for_test().is_some());
            let _queued = panel.confirm_ask_parked_for_test(review, cx);
            assert_eq!(
                (panel.ai_tasks.pending(), panel.ai_tasks.revision()),
                (0, 0)
            );
            assert!(panel.agent_preview_for_test().is_none());
        });
    });
}

#[gpui_kit::test]
async fn shared_ai_commit_preserves_the_question_but_only_current_profiles_can_send(
    cx: &mut TestAppContext,
) {
    let old = local_profile();
    let (owner, sibling) = ai_windows(old.clone(), cx);
    sibling.workspace.update(cx, |view, cx| {
        view.ai_credentials
            .insert(old.id, Zeroizing::new("owned-window-fixture".into()));
        view.assistant.update(cx, |assistant, cx| {
            assistant.set_profiles(&view.state.settings.ai_profiles, &view.ai_credentials, cx)
        });
    });
    let panel = ask_draft(&sibling, cx);
    let old_review = panel
        .update(cx, |p, cx| p.prepare_ask_for_test(cx))
        .checked_option("current local review");
    let latest = replace_profile(&owner, &sibling, cx).await;
    panel.update(cx, |panel, cx| {
        assert!(panel.agent_preview_for_test().is_none());
        assert_eq!(
            panel.window_close_draft(cx).as_str(),
            "Retain this question"
        );
        if let Some(review) = panel.prepare_ask_for_test(cx) {
            let _queued = panel.confirm_ask_parked_for_test(review, cx);
            assert_eq!(panel.ai_tasks.pending(), 0);
        }
        assert_eq!(panel.ai_tasks.revision(), 0);
        assert!(panel.agent_preview_for_test().is_none());
    });

    let assert_current_send =
        |panel: &mut AssistantPanel, cx: &mut gpui_kit::Context<AssistantPanel>| {
            assert_eq!(
                panel.window_close_draft(cx).as_str(),
                "Retain this question"
            );
            assert_eq!(panel.agent_profile_for_test().as_ref(), Some(&latest));
            let review = panel
                .prepare_ask_for_test(cx)
                .checked_option("new profile preview");
            let _stale = panel.confirm_ask_parked_for_test(old_review, cx);
            assert_eq!(panel.ai_tasks.revision(), 0);
            let _current = panel.confirm_ask_parked_for_test(review, cx);
            assert_eq!(
                (panel.ai_tasks.pending(), panel.ai_tasks.revision()),
                (1, 1)
            );
        };
    // Reload advances the shared epoch too, so check the writer while its
    // own just-saved configuration is still current.
    ask_draft(&owner, cx).update(cx, assert_current_send);

    cx.update_window(sibling.window, |_, window, cx| {
        sibling
            .workspace
            .update(cx, |view, cx| view.reload_window_configuration(window, cx));
    })
    .checked("explicitly reload stale sibling");
    cx.wait_for(sibling.window, Duration::from_secs(5), |_, cx| {
        let view = sibling.workspace.read(cx);
        !view.state_reloading && view.configuration_token_current()
    })
    .await;
    assert!(
        sibling
            .workspace
            .read_with(cx, |view, _| view.ai_credentials.is_empty())
    );
    panel.update(cx, assert_current_send);
}

#[gpui_kit::test]
async fn shared_ai_commit_retires_an_inflight_cli_probe_without_releasing_its_task_early(
    cx: &mut TestAppContext,
) {
    let (owner, sibling) = ai_windows(local_profile(), cx);
    let panel = open_parked_settings(&sibling, cx);
    let (queued, token) = cx
        .update_window(sibling.window, |_, window, cx| {
            queue_local_probe(&panel, window, cx)
        })
        .checked("queue the local probe on its own unpolled runtime");
    let tasks = cx.update(|cx| request_tasks(&panel, cx));
    let checking = cx.update(|cx| operation_feedback(&panel, cx));
    assert_eq!((tasks.pending(), tasks.revision()), (1, 1));
    assert!(!token.is_cancelled());
    replace_profile(&owner, &sibling, cx).await;
    let cancelled = cx.update(|cx| {
        assert!(
            sibling
                .workspace
                .read(cx)
                .ai_settings
                .as_ref()
                .is_some_and(|current| current.entity_id() == panel.entity_id())
        );
        assert!(token.is_cancelled() && request_has_finished(&panel, cx));
        operation_feedback(&panel, cx)
    });
    assert!(!cancelled.is_empty() && cancelled != checking);
    assert_eq!((tasks.pending(), tasks.revision()), (1, 1));
    drop(queued);
    cx.dispatcher.advance_clock(Duration::from_millis(32));
    cx.run_until_parked();
    assert_eq!((tasks.pending(), tasks.revision()), (0, 1));
    assert_eq!(cx.update(|cx| operation_feedback(&panel, cx)), cancelled);

    cx.update_window(sibling.window, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("ai-local-probe").visible());
        window.click("ai-local-probe", cx);
        assert!(request_has_finished(&panel, cx));
        assert_eq!((tasks.pending(), tasks.revision()), (0, 1));
    })
    .checked("stale CLI check cannot start another task");
}

#[gpui_kit::test]
fn shared_ai_commit_blocks_discovery_and_test_from_an_open_settings_draft(cx: &mut TestAppContext) {
    let old = fixture_profile();
    let (owner, sibling) = ai_windows(old.clone(), cx);
    let panel = open_parked_settings(&sibling, cx);
    let tasks = cx.update(|cx| request_tasks(&panel, cx));
    for current in [true, false] {
        if !current {
            publish_profile_removal(&owner, cx);
            cx.update_window(sibling.window, |_, window, cx| {
                let view = sibling.workspace.read(cx);
                assert!(!view.configuration_invalidated && !view.configuration_token_current());
                replay_discovery(&panel, cx);
                assert_eq!(tasks.revision(), 2);
                sibling.workspace.update(cx, |view, cx| {
                    view.observe_shared_configuration_if_needed(window, cx)
                });
                assert!(sibling.workspace.read(cx).configuration_invalidated);
            })
            .checked("replay discovery before the stale window observes the change");
        }
        cx.update_window(sibling.window, |_, window, cx| {
            for (id, expected) in [("ai-models-discover", 1), ("ai-profile-test", 2)] {
                reveal_inference_control(window, id, cx);
                window.click(id, cx);
                if current {
                    assert!(!request_has_finished(&panel, cx));
                    assert_eq!(tasks.revision(), expected);
                    window.render_frame(cx);
                    window.click("ai-operation-cancel", cx);
                }
                assert!(request_has_finished(&panel, cx));
            }
            assert_eq!((tasks.pending(), tasks.revision()), (2, 2));
        })
        .checked("only the current API draft can queue discovery and connectivity checks");
    }
    // Even a delayed Apply bypassing any disabled control must unwind saving.
    panel.update(cx, |panel, cx| {
        panel.set_saving(true, cx);
        cx.emit(AiSettingsEvent::Apply {
            catalog: single_profile(old),
            credentials: EphemeralCredentials::new(),
            revision: 0,
        });
    });
    cx.run_until_parked();
    cx.update_window(sibling.window, |_, window, cx| {
        let view = sibling.workspace.read(cx);
        assert!(
            view.ai_settings
                .as_ref()
                .is_some_and(|current| current.entity_id() == panel.entity_id())
        );
        assert!(!view.saving && !panel.read(cx).is_saving_for_test());
        assert!(!operation_feedback(&panel, cx).is_empty());
        window.render_frame(cx);
        window.click("ai-settings-cancel", cx);
    })
    .checked("stale Apply retains a dismissible draft");
    cx.run_until_parked();
    assert!(
        sibling
            .workspace
            .read_with(cx, |view, _| view.ai_settings.is_none())
    );
    let saved = owner.store.load().checked("read after stale Apply");
    assert!(saved.settings.ai_profiles.profiles.is_empty());
}

#[gpui_kit::test]
async fn shared_ai_update_history_waits_for_active_windows_and_retiring_tasks(
    cx: &mut TestAppContext,
) {
    for same_window in [true, false] {
        let (owner, sibling) = ai_windows(fixture_profile(), cx);
        let writer = &owner;
        let panel = ask_draft(if same_window { &owner } else { &sibling }, cx);
        let (ask, tasks) = panel.update(cx, |p, cx| {
            (p.park_shared_ask_for_test(cx), p.ai_tasks.clone())
        });
        let stamp = 1_700_000_123;
        let before = writer.store.load().checked("before history").snapshot;
        let service = writer.workspace.update(cx, |view, _| {
            view._reconnect_poll = gpui_kit::Task::ready(());
            view.update_service.clone()
        });
        service.update(cx, |_, cx| {
            cx.emit(crate::workspace::UpdatePanelEvent::Checked(stamp));
        });
        cx.run_until_parked();
        cx.update(|cx| {
            let view = writer.workspace.read(cx);
            assert!(!view.saving && view.pending_update_check == Some(stamp));
            assert!(sibling.workspace.read(cx).pending_update_check.is_none());
        });
        let flush = |cx: &mut TestAppContext, idle: bool| {
            cx.update_window(writer.window, |_, window, cx| {
                writer.workspace.update(cx, |view, cx| {
                    view.flush_update_check(window, cx);
                    assert_eq!(view.saving, idle);
                    assert_eq!(view.pending_update_check, Some(stamp));
                });
            })
            .checked("try the automatic history-only write");
        };
        flush(cx, false);
        panel.update(cx, |p, cx| {
            ask.assert_live(p);
            ask.finish_current(p, cx);
        });
        // The reply no longer owns the UI, but its operation is still parked.
        assert_eq!(tasks.pending(), 1);
        flush(cx, false);
        assert_eq!(
            writer.store.load().checked("no silent commit").snapshot,
            before
        );
        drop(ask);
        assert_eq!(tasks.pending(), 0);
        flush(cx, true);
        {
            // The inverse order matters too. Start an Ask after the idle
            // check but before the background history write reaches disk.
            let current = panel.update(cx, |p, cx| p.park_shared_ask_for_test(cx));
            for _ in 0..64 {
                if !cx.dispatcher.tick(true) {
                    break;
                }
            }
            let committed = writer.store.load().checked("history committed in worker");
            assert_ne!(committed.snapshot, before);
            assert_eq!(
                committed.settings.updates.last_successful_check,
                Some(stamp)
            );
            cx.update(|cx| {
                let view = writer.workspace.read(cx);
                assert!(view.saving && !view.configuration_token_current());
                assert_eq!(view.state.snapshot, before);
                assert_eq!(
                    view.update_history_receipt
                        .as_ref()
                        .and_then(|receipt| receipt.get())
                        .copied(),
                    Some(committed.snapshot)
                );
                let gate = view.configuration_gate.clone();
                let other_id = sibling.workspace.read(cx).window_id;
                let receipt_owner =
                    crate::workspace::AiPanelOwner::Window(writer.workspace.downgrade());
                for fixture in [&owner, &sibling] {
                    assert!(!fixture.workspace.read(cx).configuration_token_current());
                }
                panel.update(cx, |p, cx| {
                    current.assert_live(p);
                    if same_window {
                        assert!(receipt_owner.own_check_receipt(cx));
                        assert!(current.delta(p, cx));
                        current.finish_current(p, cx);
                        // A second publication invalidates this receipt even
                        // when the sibling reloads the same snapshot.
                        crate::app_windows::ConfigurationGate::begin_reload_lease(&gate, other_id)
                            .checked("reload the committed snapshot")
                            .finish(Some(&committed));
                        assert!(!receipt_owner.own_check_receipt(cx));
                    } else {
                        assert!(!receipt_owner.own_check_receipt(cx));
                        assert!(!current.delta(p, cx));
                        current.assert_retired(p);
                    }
                });
            });
        }
        cx.wait_for(writer.window, Duration::from_secs(5), |_, cx| {
            let view = writer.workspace.read(cx);
            !view.saving
                && view.pending_update_check.is_none()
                && view.update_history_receipt.is_none()
        })
        .await;
        let saved = writer.store.load().checked("deferred history");
        assert_ne!(saved.snapshot, before);
        assert_eq!(saved.settings.updates.last_successful_check, Some(stamp));
    }
}

#[gpui_kit::test]
async fn shared_ai_busy_write_releases_apply_and_preserves_the_draft_for_retry(
    cx: &mut TestAppContext,
) {
    let (owner, sibling) = ai_windows(fixture_profile(), cx);
    let panel = open_parked_settings(&sibling, cx);
    let lease = owner
        .workspace
        .update(cx, |view, cx| view.acquire_configuration_write(cx))
        .checked_option("hold a sibling write");
    cx.update_window(sibling.window, |_, window, cx| {
        reveal_inference_control(window, "ai-profile-name", cx);
        window.click("ai-profile-name", cx);
        window.press(
            if cfg!(target_os = "macos") {
                "cmd-a"
            } else {
                "ctrl-a"
            },
            cx,
        );
        window.press("backspace", cx);
        window.input("Retained profile", cx);
        assert_eq!(
            window.find("ai-profile-name").value(),
            Some("Retained profile")
        );
        window.click("ai-settings-apply", cx);
    })
    .checked("apply while sibling holds a write lease");
    cx.run_until_parked();
    cx.update(|cx| {
        let view = sibling.workspace.read(cx);
        assert!(view.configuration_token_current() && !view.saving);
        assert!(!panel.read(cx).is_saving_for_test());
        assert!(!operation_feedback(&panel, cx).is_empty());
    });
    lease.cancel_before_dispatch();
    cx.update_window(sibling.window, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("ai-profile-name").value(),
            Some("Retained profile")
        );
        window.click("ai-settings-apply", cx);
    })
    .checked("retry the unchanged draft when the lease is released");
    cx.wait_for(sibling.window, Duration::from_secs(5), |_, cx| {
        let writer = sibling.workspace.read(cx);
        !writer.saving
            && writer.ai_settings.is_none()
            && owner.workspace.read(cx).configuration_invalidated
    })
    .await;
    let saved = owner.store.load().checked("read the retried profile");
    let active = saved
        .settings
        .ai_profiles
        .active()
        .checked_option("active profile");
    assert_eq!(active.name, "Retained profile");
}

#[gpui_kit::test]
fn shared_ai_commit_blocks_explicit_environment_reads(cx: &mut TestAppContext) {
    let mut profile = local_profile();
    profile.authentication = AiAuthentication::Bearer {
        credential: Some(AiSecretRef::Environment {
            name: "KEELSHELL_OWNED_WINDOW".into(),
        }),
    };
    let (owner, sibling) = ai_windows(profile, cx);
    let panel = open_parked_settings(&sibling, cx);
    for current in [true, false] {
        if !current {
            publish_profile_removal(&owner, cx);
        }
        cx.update_window(sibling.window, |_, window, cx| {
            panel.update(cx, |p, cx| {
                assert_eq!(
                    p.count_environment_reads_for_test(window, cx),
                    usize::from(current)
                );
            });
        })
        .checked("invoke an injected lookup, never the process environment");
    }
}

#[gpui_kit::test]
fn shared_ai_commit_rejects_a_stale_native_directory_chooser(cx: &mut TestAppContext) {
    let (owner, sibling) = ai_windows(local_profile(), cx);
    let panel = open_parked_settings(&sibling, cx);
    let choose = |cx: &mut TestAppContext| {
        cx.update_window(sibling.window, |_, window, cx| {
            panel.update(cx, |p, cx| p.choose_directory_for_test(window, cx));
        })
        .checked("open the directory prompt");
    };
    choose(cx);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    cx.run_until_parked();
    publish_profile_removal(&owner, cx);
    choose(cx);
    assert!(!cx.did_prompt_for_paths());
    assert!(cx.update(|cx| request_has_finished(&panel, cx)));
}

fn linked_profile() -> NamedAiProfile {
    let mut profile = fixture_profile();
    profile.authentication = AiAuthentication::Bearer {
        credential: Some(AiSecretRef::SecretStore { id: Uuid::new_v4() }),
    };
    profile.custom_headers.push(AiCustomHeader {
        name: "x-project".into(),
        value_ref: AiSecretRef::SecretStore { id: Uuid::new_v4() },
    });
    profile
}

#[gpui_kit::test]
fn shared_ai_commit_rejects_new_key_and_request_vault_prompts(cx: &mut TestAppContext) {
    use crate::ai_credentials::VaultAction;
    let (owner, sibling) = ai_windows(linked_profile(), cx);
    let panel = open_parked_settings(&sibling, cx);
    publish_profile_removal(&owner, cx);
    cx.update_window(sibling.window, |_, window, cx| {
        panel.update(cx, |p, cx| {
            for header in [true, false] {
                assert!(
                    p.open_vault_for_test(VaultAction::Unlock, header, window, cx)
                        .is_none()
                );
            }
        });
    })
    .checked("old prompts cannot open");
}

#[gpui_kit::test]
fn shared_ai_commit_retires_open_prompt_before_vault_submission(cx: &mut TestAppContext) {
    use crate::ai_credentials::VaultAction;
    let (owner, sibling) = ai_windows(linked_profile(), cx);
    let panel = open_parked_settings(&sibling, cx);
    let token = cx
        .update_window(sibling.window, |_, window, cx| {
            panel.update(cx, |p, cx| {
                p.open_vault_for_test(VaultAction::Unlock, false, window, cx)
            })
        })
        .checked("current window")
        .checked_option("key prompt");
    publish_profile_removal(&owner, cx);
    cx.update_window(sibling.window, |_, window, cx| {
        let _parked = panel.update(cx, |p, cx| p.submit_parked_vault_for_test(window, cx));
        assert!(token.load(std::sync::atomic::Ordering::Acquire));
        let tasks = request_tasks(&panel, cx);
        assert_eq!((tasks.pending(), tasks.revision()), (0, 0));
    })
    .checked("a committed change prevents a queued unlock");
}

#[gpui_kit::test]
fn shared_ai_commit_discards_late_key_header_and_encrypted_reference(cx: &mut TestAppContext) {
    use crate::ai_credentials::VaultAction::{Save, Unlock};
    for (action, header) in [(Unlock, true), (Unlock, false), (Save, false)] {
        let (owner, sibling) = ai_windows(linked_profile(), cx);
        let panel = open_parked_settings(&sibling, cx);
        let (token, parked) = cx
            .update_window(sibling.window, |_, window, cx| {
                panel.update(cx, |p, cx| {
                    let token = p
                        .open_vault_for_test(action, header, window, cx)
                        .checked_option("vault prompt");
                    (token, p.submit_parked_vault_for_test(window, cx))
                })
            })
            .checked("hold a synthetic vault operation");
        publish_profile_removal(&owner, cx);
        cx.update_window(sibling.window, |_, window, cx| {
            panel.update(cx, |p, cx| p.deliver_vault_for_test(window, cx));
            assert!(token.load(std::sync::atomic::Ordering::Acquire));
            assert_eq!(request_tasks(&panel, cx).pending(), 1);
        })
        .checked("late completion cannot add an unlocked key or saved reference");
        drop(parked);
        assert_eq!(cx.update(|cx| request_tasks(&panel, cx).pending()), 0);
    }
}

#[gpui_kit::test]
async fn shared_ai_notification_cancels_vault_write_and_retains_uncertainty(
    cx: &mut TestAppContext,
) {
    use crate::ai_credentials::VaultAction;
    let (owner, sibling) = ai_windows(linked_profile(), cx);
    let panel = open_parked_settings(&sibling, cx);
    let (token, parked) = cx
        .update_window(sibling.window, |_, window, cx| {
            panel.update(cx, |p, cx| {
                let token = p
                    .open_vault_for_test(VaultAction::Save, false, window, cx)
                    .checked_option("save prompt");
                (token, p.submit_parked_vault_for_test(window, cx))
            })
        })
        .checked("hold a simulated encrypted save");
    replace_profile(&owner, &sibling, cx).await;
    let tasks = cx.update(|cx| {
        assert!(token.load(std::sync::atomic::Ordering::Acquire));
        replay_discovery(&panel, cx);
        let notice = operation_feedback(&panel, cx);
        assert!(notice.contains("密文") || notice.contains("encrypted"));
        request_tasks(&panel, cx)
    });
    assert_eq!((tasks.pending(), tasks.revision()), (1, 1));
    drop(parked);
    cx.dispatcher.advance_clock(Duration::from_millis(32));
    cx.run_until_parked();
    assert_eq!((tasks.pending(), tasks.revision()), (0, 1));
}
