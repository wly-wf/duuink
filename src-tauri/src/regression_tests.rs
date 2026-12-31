use super::*;
use crate::selection::{
    state::{SelectionController, StateChange},
    windows::CapturedSelection,
};

#[test]
#[ignore = "Native WebView lifecycle check; briefly shows test windows on a Windows desktop"]
fn resident_windows_survive_native_close_and_tray_activation_recovers_a_destroyed_main() {
    use tauri::Listener;
    use std::sync::atomic::AtomicUsize;
    let open_events = Arc::new(AtomicUsize::new(0));
    let events = open_events.clone();
    let error_order = Arc::new(Mutex::new(Vec::new()));
    let observed_error_order = error_order.clone();
    let app = tauri::Builder::default().any_thread()
        .manage(Mutex::new(UserPreferences::default()))
        .manage(Mutex::<TranslationWindowState>::default())
        .on_window_event(handle_resident_window_event)
        .setup(move |app| {
            let events = events.clone();
            app.listen("quick-translate:open", move |_| { events.fetch_add(1, Ordering::SeqCst); });
            let order = observed_error_order.clone();
            app.listen("translation-window:open", move |_| { order.lock().unwrap().push("open"); });
            let order = observed_error_order.clone();
            app.listen("translation-error", move |_| { order.lock().unwrap().push("error"); });
            let float = WebviewWindowBuilder::new(app, "selection-float", WebviewUrl::App("index.html".into()))
                .inner_size(FLOAT_SIZE as f64, FLOAT_SIZE as f64)
                .decorations(false).shadow(false).transparent(true)
                .focused(false).focusable(false).visible(false).build()?;
            shape_float_window_as_round_rect(float.hwnd()?, float.scale_factor()?)?;
            Ok(())
        })
        .build(tauri::generate_context!()).unwrap();
    let (finished, completion) = std::sync::mpsc::channel();
    let exit_code = app.run_return(move |app, event| {
        if !matches!(event, tauri::RunEvent::Ready) { return; }
        let app = app.clone();
        let finished = finished.clone();
        thread::spawn(move || {
            fn step(app: &AppHandle, action: impl FnOnce(&AppHandle) -> Result<(), String> + Send + 'static) -> Result<(), String> {
                thread::sleep(Duration::from_millis(150));
                let (send, receive) = std::sync::mpsc::channel();
                let callback_app = app.clone();
                app.run_on_main_thread(move || { let _ = send.send(action(&callback_app)); }).map_err(|e| e.to_string())?;
                receive.recv_timeout(Duration::from_secs(5)).map_err(|e| e.to_string())?
            }
            let result = (|| -> Result<(), String> {
                step(&app, |app| {
                    show_translation_window(app, true);
                    show_float(app, Anchor { x: 200, y: 200 }, 1)
                })?;
                step(&app, |app| {
                    let main = ensure_translation_window(app)?;
                    if !main.is_visible().map_err(|e| e.to_string())? { return Err("Tray activation did not show main".into()); }
                    if app.state::<Mutex<TranslationWindowState>>().lock().unwrap().pending_open != Some(true) {
                        return Err("Quick translation request was lost before frontend readiness".into());
                    }
                    translation_window_ready(app.clone(), main.clone())?;
                    main.close().map_err(|e| e.to_string())?;
                    app.get_webview_window("selection-float").ok_or("Missing float")?.close().map_err(|e| e.to_string())
                })?;
                step(&app, |app| {
                    for label in ["main", "selection-float"] {
                        let window = app.get_webview_window(label).ok_or_else(|| format!("Native close destroyed {label}"))?;
                        if window.is_visible().map_err(|e| e.to_string())? { return Err(format!("Native close did not hide {label}")); }
                    }
                    show_translation_window(app, true);
                    Ok(())
                })?;
                step(&app, |app| {
                    let main = app.get_webview_window("main").ok_or("Main was not reopened")?;
                    if !main.is_visible().map_err(|e| e.to_string())? { return Err("Reopened main is hidden".into()); }
                    main.destroy().map_err(|e| e.to_string())
                })?;
                step(&app, |app| {
                    if app.get_webview_window("main").is_some() { return Err("Test main was not destroyed".into()); }
                    show_translation_window(app, true);
                    Ok(())
                })?;
                step(&app, |app| {
                    let main = app.get_webview_window("main").ok_or("Tray activation did not recreate main")?;
                    if !main.is_visible().map_err(|e| e.to_string())? { return Err("Recreated main is hidden".into()); }
                    let state = app.state::<Mutex<TranslationWindowState>>();
                    let state = state.lock().unwrap();
                    if state.ready || state.pending_open != Some(true) { return Err("Recreated WebView did not queue its initial mode".into()); }
                    drop(state);
                    translation_window_ready(app.clone(), main.clone())?;
                    main.destroy().map_err(|e| e.to_string())
                })?;
                step(&app, |app| {
                    report_translation_error(app, 1, "test provider setup notice");
                    Ok(())
                })?;
                step(&app, |app| {
                    let state = app.state::<Mutex<TranslationWindowState>>();
                    let state = state.lock().unwrap();
                    if state.ready || state.pending_open != Some(false)
                        || state.pending_error.as_ref().map(|(event, error)| (*event, error.message.as_str()))
                            != Some(("translation-error", "test provider setup notice")) {
                        return Err("Error notice was lost before frontend readiness".into());
                    }
                    drop(state);
                    translation_window_ready(app.clone(), ensure_translation_window(app)?)
                })
            })();
            let code = if result.is_ok() { 0 } else { 1 };
            let _ = finished.send(result);
            app.exit(code);
        });
    });
    assert_eq!(completion.recv_timeout(Duration::from_secs(2)).unwrap(), Ok(()));
    assert_eq!(exit_code, 0);
    assert_eq!(open_events.load(Ordering::SeqCst), 3);
    assert_eq!(*error_order.lock().unwrap(), vec!["open", "error"]);
}

#[test]
fn translation_direction_migrates_and_persists_without_altering_other_preferences() {
    let mut value = serde_json::json!({ "autoSelection": false, "keepOnTop": true, "sourceFontSize": 18 });
    let legacy: UserPreferences = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(legacy.translation_direction, TranslationDirection::Auto);
    for direction in ["auto", "zh", "en"] {
        value["translationDirection"] = serde_json::json!(direction);
        let preferences: UserPreferences = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&preferences).unwrap()["translationDirection"], direction);
        assert!(!preferences.auto_selection);
        assert!(preferences.keep_on_top);
        assert_eq!(preferences.source_font_size, 18);
    }
}

#[test]
fn selection_shortcut_defaults_and_persists_without_changing_existing_preferences() {
    let mut value = serde_json::json!({ "autoSelection": false, "keepOnTop": true, "sourceFontSize": 18 });
    let legacy: UserPreferences = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(legacy.selection_shortcut, "Alt+T");
    value["selectionShortcut"] = serde_json::json!("Shift+Ctrl+Q");
    let preferences: UserPreferences = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(preferences.selection_shortcut, "Ctrl+Shift+Q");
    assert!(!preferences.auto_selection);
    assert!(preferences.keep_on_top);
    assert_eq!(preferences.source_font_size, 18);
    assert_eq!(serde_json::to_value(preferences).unwrap()["selectionShortcut"], "Ctrl+Shift+Q");
    value["selectionShortcut"] = serde_json::json!("invalid");
    assert_eq!(serde_json::from_value::<UserPreferences>(value).unwrap().selection_shortcut, "Alt+T");
}

#[test]
fn screenshot_shortcut_migrates_and_persists_independently() {
    let mut value = serde_json::json!({"autoSelection": false, "keepOnTop": true, "selectionShortcut": "Ctrl+Q"});
    let legacy: UserPreferences = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(legacy.screenshot_shortcut, "Alt+O");
    assert_eq!(UserPreferences::default().screenshot_shortcut, "Alt+O");
    value["screenshotShortcut"] = serde_json::json!("Shift+Ctrl+S");
    let preferences: UserPreferences = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(preferences.screenshot_shortcut, "Ctrl+Shift+S");
    assert_eq!(preferences.selection_shortcut, "Ctrl+Q");
    assert!(!preferences.auto_selection && preferences.keep_on_top);
    assert_eq!(serde_json::to_value(preferences).unwrap()["screenshotShortcut"], "Ctrl+Shift+S");
    value["screenshotShortcut"] = serde_json::json!("invalid");
    assert_eq!(serde_json::from_value::<UserPreferences>(value).unwrap().screenshot_shortcut, "Alt+O");
}

#[test]
fn quick_translate_shortcut_migrates_and_persists_independently() {
    let mut value = serde_json::json!({"autoSelection": false, "keepOnTop": true, "selectionShortcut": "Ctrl+T", "screenshotShortcut": "Ctrl+O"});
    let legacy: UserPreferences = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(legacy.quick_translate_shortcut, "Alt+Q");
    assert_eq!(UserPreferences::default().quick_translate_shortcut, "Alt+Q");
    value["quickTranslateShortcut"] = serde_json::json!("Shift+Ctrl+Q");
    let preferences: UserPreferences = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(preferences.quick_translate_shortcut, "Ctrl+Shift+Q");
    assert_eq!(preferences.selection_shortcut, "Ctrl+T");
    assert_eq!(preferences.screenshot_shortcut, "Ctrl+O");
    assert!(!preferences.auto_selection && preferences.keep_on_top);
    assert_eq!(serde_json::to_value(preferences).unwrap()["quickTranslateShortcut"], "Ctrl+Shift+Q");
    value["quickTranslateShortcut"] = serde_json::json!("invalid");
    assert_eq!(serde_json::from_value::<UserPreferences>(value).unwrap().quick_translate_shortcut, "Alt+Q");
}

fn visible_controller(text: &str) -> SelectionController {
    let mut controller = SelectionController::default();
    let generation = controller.begin_mouse_up();
    controller.replace_selection(generation, text.into(), Anchor { x: 0, y: 0 });
    controller
}

#[test]
fn connection_test_result_uses_frontend_field_names() {
    let result = serde_json::to_value(ConnectionTestResult {
        latency_ms: 42,
        message: "连接成功".into(),
    })
    .unwrap();

    assert_eq!(result["latencyMs"], 42);
    assert!(result.get("latency_ms").is_none());
}

#[test]
fn tray_opens_quick_translate_on_left_button_down() {
    assert!(is_tray_primary_activation(
        MouseButton::Left,
        MouseButtonState::Down,
    ));
    assert!(!is_tray_primary_activation(
        MouseButton::Left,
        MouseButtonState::Up,
    ));
    assert!(!is_tray_primary_activation(
        MouseButton::Right,
        MouseButtonState::Down,
    ));
}

#[test]
fn float_position_uses_the_upper_right_of_the_selection_anchor() {
    assert_eq!(
        clamp_float_position(Anchor { x: 100, y: 100 }, 0, 0, 500, 500),
        Anchor { x: 107, y: 49 },
    );
}

#[test]
fn float_position_stays_inside_the_monitor_work_area() {
    assert_eq!(
        clamp_float_position(Anchor { x: 188, y: 4 }, 0, 0, 200, 100),
        Anchor { x: 174, y: 0 },
    );
}

#[test]
fn float_native_size_respects_monitor_scale_factor() {
    assert_eq!(physical_float_metric(FLOAT_SIZE, 1.0), 26);
    assert_eq!(physical_float_metric(FLOAT_SIZE, 1.5), 39);
}

#[test]
fn translation_window_prefers_the_right_side_of_the_float() {
    let placement = FloatPlacement {
        x: 100,
        y: 200,
        width: 28,
        scale_factor: 1.0,
        work_x: 0,
        work_y: 0,
        work_width: 1200,
        work_height: 800,
    };

    assert_eq!(translation_window_position(placement, 420, 330), Anchor { x: 140, y: 200 });
}

#[test]
fn translation_window_moves_left_when_the_right_side_is_too_small() {
    let placement = FloatPlacement {
        x: 1100,
        y: 200,
        width: 28,
        scale_factor: 1.0,
        work_x: 0,
        work_y: 0,
        work_width: 1200,
        work_height: 800,
    };

    assert_eq!(translation_window_position(placement, 420, 330), Anchor { x: 668, y: 200 });
}

#[test]
fn plain_click_after_a_visible_selection_hides_the_float() {
    let mut controller = visible_controller("one");
    let generation = controller.begin_mouse_up();

    assert_eq!(
        handle_mouse_up(&mut controller, generation, CaptureOutcome::Empty, false),
        StateChange::Hide
    );
}

#[test]
fn replacement_selection_keeps_the_float_visible() {
    let mut controller = visible_controller("one");
    let generation = controller.begin_mouse_up();
    let captured = CapturedSelection {
        text: "two".into(),
        anchor: Anchor { x: 20, y: 30 },
    };

    assert!(matches!(
        handle_mouse_up(
            &mut controller,
            generation,
            CaptureOutcome::Detected(captured),
            false,
        ),
        StateChange::Show(_)
    ));
}

#[test]
fn newest_capture_request_replaces_an_older_pending_request() {
    let pending = PendingCapture::default();
    pending.submit(CaptureRequest {
        generation: 1,
        point: windows::Win32::Foundation::POINT { x: 1, y: 2 },
        start_point: windows::Win32::Foundation::POINT { x: 0, y: 2 },
    });
    pending.submit(CaptureRequest {
        generation: 2,
        point: windows::Win32::Foundation::POINT { x: 3, y: 4 },
        start_point: windows::Win32::Foundation::POINT { x: 2, y: 4 },
    });

    let request = pending.take().unwrap();
    assert_eq!(request.generation, 2);
    assert_eq!((request.point.x, request.point.y), (3, 4));
}

#[test]
fn over_limit_capture_hides_a_visible_float() {
    let mut controller = visible_controller("one");
    let generation = controller.begin_mouse_up();

    assert_eq!(
        handle_mouse_up(
            &mut controller,
            generation,
            CaptureOutcome::TooLong { characters: 12_001 },
            false,
        ),
        StateChange::Hide
    );
}

#[test]
fn capture_failure_hides_the_last_valid_selection() {
    let mut controller = visible_controller("one");
    let generation = controller.begin_mouse_up();

    assert_eq!(
        handle_mouse_up(
            &mut controller,
            generation,
            CaptureOutcome::Failed("UIA unavailable".into()),
            false,
        ),
        StateChange::Hide
    );
    assert_eq!(controller.take_for_translation(), None);
}

#[test]
fn translation_target_is_english_when_text_contains_chinese() {
    assert_eq!(translation_target("Xilinx针对7系列FPGA"), "English");
}

#[test]
fn translation_target_is_simplified_chinese_for_non_chinese_text() {
    assert_eq!(translation_target("Physical meaning of poles and zeros"), "Simplified Chinese");
}

#[test]
fn deepseek_thinking_is_explicitly_disabled() {
    let mut payload = serde_json::json!({});
    disable_thinking_for_openai_compatible("deepseek", &mut payload);

    assert_eq!(payload["thinking"], serde_json::json!({ "type": "disabled" }));
}

#[test]
fn vendor_supported_thinking_options_are_sent() {
    let mut xiaomi = serde_json::json!({});
    disable_thinking_for_openai_compatible("xiaomi", &mut xiaomi);
    assert_eq!(
        xiaomi["thinking"],
        serde_json::json!({ "type": "disabled" })
    );

    for provider in ["zhipu", "moonshot"] {
        let mut payload = serde_json::json!({});
        disable_thinking_for_openai_compatible(provider, &mut payload);
        assert_eq!(payload, serde_json::json!({}));
    }

    let mut qwen = serde_json::json!({});
    disable_thinking_for_openai_compatible("qwen", &mut qwen);
    assert_eq!(qwen["enable_thinking"], serde_json::json!(false));

    let mut openai = serde_json::json!({});
    disable_thinking_for_openai_compatible("openai", &mut openai);
    assert_eq!(openai, serde_json::json!({}));
}

#[test]
fn xiaomi_translation_requests_are_short_and_deterministic() {
    let mut payload = serde_json::json!({});
    configure_translation_request("xiaomi", "Chirp", &mut payload);

    assert_eq!(
        payload["thinking"],
        serde_json::json!({ "type": "disabled" })
    );
    assert_eq!(payload["temperature"], 0);
    assert_eq!(payload["max_completion_tokens"], 128);
}

#[test]
fn xiaomi_translation_output_limit_scales_with_source_length() {
    assert_eq!(translation_output_token_limit("Chirp"), 128);
    assert_eq!(translation_output_token_limit(&"a".repeat(1_000)), 4_064);
    assert_eq!(translation_output_token_limit(&"a".repeat(12_000)), 32_768);
}

#[test]
fn translation_prompt_uses_context_without_a_fixed_name_mapping() {
    let source = "大家好，我是飞出金陵的烤鸭，是25届的应届毕业生。";
    let prompt = translation_prompt(source, "English");
    assert!(prompt.contains("Use the surrounding context to decide how to render names and nicknames"));
    assert!(prompt.contains("<source_text>\n"));
    assert!(prompt.contains(source));
    assert!(!prompt.contains("do not leave Chinese characters"));
    assert!(prompt.contains("Preserve quotation marks that belong to the translated text"));
    assert!(!prompt.contains("never answer in the source language"));
    assert!(translation_prompt("Chirp", "Simplified Chinese")
        .contains("translate its ordinary dictionary meaning"));
}

#[test]
fn openai_compatible_model_ids_keep_only_text_generation_models() {
    let payload = serde_json::json!({
        "data": [
            { "id": "qwen-plus" },
            { "id": "qwen-vl-max" },
            { "id": "qwen-plus" },
            { "id": "text-embedding-v3" },
            { "id": "gte-multilingual-base" },
            { "id": "gte-rerank-v2" },
            { "id": "qwen-image" },
            { "id": "paraformer-asr" },
            { "id": "gpt-4o-realtime-preview" },
            { "id": "creative-v1", "output_modalities": ["image"] }
        ]
    });

    assert_eq!(
        parse_model_ids(&payload).unwrap(),
        vec!["qwen-plus", "qwen-vl-max"]
    );
}

#[test]
fn remote_http_provider_urls_are_rejected_but_loopback_is_allowed() {
    assert!(validate_base_url("https://api.example.com/v1").is_ok());
    assert!(validate_base_url("http://localhost:8080/v1").is_ok());
    assert!(validate_base_url("http://127.0.0.1:8080/v1").is_ok());
    assert!(validate_base_url("http://api.example.com/v1").is_err());
}

#[test]
fn complete_api_urls_are_rebased_without_duplicate_resources() {
    assert_eq!(
        api_endpoint("https://api.example.com", "chat/completions").unwrap(),
        "https://api.example.com/v1/chat/completions"
    );
    assert_eq!(
        api_endpoint("https://api.example.com/v1/chat/completions", "models").unwrap(),
        "https://api.example.com/v1/models"
    );
    assert_eq!(
        api_endpoint("https://api.example.com/v1/models", "chat/completions").unwrap(),
        "https://api.example.com/v1/chat/completions"
    );
    assert_eq!(
        api_endpoint("https://api.example.com/v1?tenant=one", "chat/completions").unwrap(),
        "https://api.example.com/v1/chat/completions?tenant=one"
    );
}

#[test]
fn empty_api_keys_create_anonymous_requests() {
    let endpoint = "https://api.example.com/v1/models";
    let request = authenticated_request(reqwest::Client::new().get(endpoint), "openai", "", endpoint)
        .build()
        .unwrap();
    assert!(request.headers().get(reqwest::header::AUTHORIZATION).is_none());
    assert!(request.headers().get("api-key").is_none());
}

#[test]
fn simple_v1_vendor_urls_are_normalized_but_custom_paths_are_preserved() {
    assert_eq!(
        normalize_provider_base_url("xiaomi", "https://api.xiaomimimo.com/v1"),
        "https://api.xiaomimimo.com"
    );
    assert_eq!(
        normalize_provider_base_url("moonshot", "https://api.moonshot.cn/v1/"),
        "https://api.moonshot.cn"
    );
    assert_eq!(
        normalize_provider_base_url("qwen", "https://dashscope.aliyuncs.com/compatible-mode/v1"),
        "https://dashscope.aliyuncs.com/compatible-mode/v1"
    );
    assert_eq!(
        normalize_provider_base_url("zhipu", "https://open.bigmodel.cn/api/paas/v4"),
        "https://open.bigmodel.cn/api/paas/v4"
    );
}

#[test]
fn azure_endpoints_use_api_key_auth_and_preserve_api_version() {
    let endpoint = api_endpoint(
        "https://demo.openai.azure.com/openai/deployments/translator/chat/completions?api-version=2024-10-21",
        "chat/completions",
    )
    .unwrap();
    assert!(uses_azure_api_key("openai", &endpoint));
    assert!(endpoint.contains("api-version=2024-10-21"));
}

#[test]
fn model_lists_accept_common_compatible_shapes() {
    let named = serde_json::json!({ "models": [{ "name": "llama3.2" }] });
    assert_eq!(
        parse_model_ids(&named).unwrap(),
        vec!["llama3.2"]
    );

    let strings = serde_json::json!(["model-b", "model-a"]);
    assert_eq!(
        parse_model_ids(&strings).unwrap(),
        vec!["model-a", "model-b"]
    );
}

#[test]
fn chat_completion_text_accepts_multi_part_content() {
    let chat = serde_json::json!({
        "choices": [{ "message": { "content": [{ "type": "text", "text": "你好" }] } }]
    });
    assert_eq!(
        extract_chat_completion_text(&chat).as_deref(),
        Some("你好")
    );
}

#[test]
fn translation_rejects_incomplete_results_even_when_text_is_present() {
    for (reason, expected) in [
        ("length", "截断"),
        ("content_filter", "内容过滤"),
        ("tool_calls", "工具调用"),
        ("function_call", "工具调用"),
    ] {
        let payload = serde_json::json!({ "choices": [{
            "finish_reason": reason,
            "message": { "content": "部分译文" }
        }] });
        assert!(validated_translation_text(&payload).unwrap_err().contains(expected));
    }
}

#[test]
fn translation_rejects_refusals_and_empty_results() {
    let refusal = serde_json::json!({ "choices": [{
        "finish_reason": "stop",
        "message": { "content": "无法帮助", "refusal": "Request refused" }
    }] });
    assert!(validated_translation_text(&refusal).unwrap_err().contains("拒绝"));
    for content in [serde_json::Value::Null, serde_json::json!("  "), serde_json::json!([])] {
        let payload = serde_json::json!({ "choices": [{ "message": { "content": content } }] });
        assert_eq!(validated_translation_text(&payload).unwrap_err(), "没有返回翻译结果。");
    }
}

#[test]
fn translation_accepts_complete_and_compatible_results() {
    for reason in [serde_json::json!("stop"), serde_json::Value::Null, serde_json::json!("eos")] {
        let payload = serde_json::json!({ "choices": [{
            "finish_reason": reason,
            "message": { "content": "你好", "refusal": null }
        }] });
        assert_eq!(validated_translation_text(&payload).unwrap(), "你好");
    }
    let payload = serde_json::json!({ "choices": [{ "message": {
        "content": [{ "type": "text", "text": "第一段" }, { "type": "text", "text": "第二段" }]
    } }] });
    assert_eq!(validated_translation_text(&payload).unwrap(), "第一段第二段");
}

#[test]
fn multiple_models_are_trimmed_deduplicated_and_keep_primary_first() {
    assert_eq!(
        normalize_models(
            " deepseek-v4-flash ",
            &["deepseek-v4-pro".into(), "deepseek-v4-flash".into(), " ".into()],
        ),
        vec!["deepseek-v4-flash", "deepseek-v4-pro"]
    );
}

#[test]
fn legacy_single_model_provider_config_still_deserializes() {
    let config: StoredProviderConfig = serde_json::from_value(serde_json::json!({
        "api_key": "secret",
        "base_url": "https://api.example.com",
        "model": "legacy-model"
    }))
    .unwrap();

    assert_eq!(
        normalize_models(&config.model, &config.models),
        vec!["legacy-model"]
    );
}

#[test]
fn legacy_preferences_default_to_the_system_proxy() {
    let preferences: UserPreferences = serde_json::from_value(serde_json::json!({
        "autoSelection": true,
        "keepOnTop": false
    }))
    .unwrap();

    assert_eq!(preferences.proxy_mode, ProxyMode::System);
    assert!(preferences.proxy_url.is_empty());
    assert_eq!(preferences.proxy_type, ProxyType::Http);
    assert_eq!(preferences.proxy_host, "127.0.0.1");
    assert_eq!(preferences.proxy_port, "7890");
    assert_eq!(preferences.proxy_bypass, DEFAULT_PROXY_BYPASS);
    assert_eq!(preferences.theme_mode, ThemeMode::System);
    assert_eq!(preferences.source_font_size, 14);
    assert_eq!(preferences.translation_font_size, 16);
    assert!(preferences.provider_order.is_empty());
}

#[test]
fn proxy_preferences_use_frontend_field_names() {
    let preferences = UserPreferences {
        proxy_mode: ProxyMode::Custom,
        proxy_url: "http://127.0.0.1:7890".into(),
        ..UserPreferences::default()
    };
    let value = serde_json::to_value(preferences).unwrap();

    assert_eq!(value["proxyMode"], "custom");
    assert_eq!(value["proxyUrl"], "http://127.0.0.1:7890");
    assert_eq!(value["proxyType"], "http");
    assert_eq!(value["proxyHost"], "127.0.0.1");
}

#[test]
fn proxy_urls_accept_common_http_and_socks_forms() {
    assert_eq!(
        normalized_proxy_url("127.0.0.1:7890").unwrap(),
        "http://127.0.0.1:7890"
    );
    assert_eq!(
        normalized_proxy_url("socks5h://127.0.0.1:1080").unwrap(),
        "socks5h://127.0.0.1:1080"
    );
    assert!(normalized_proxy_url("ftp://127.0.0.1:21").is_err());
    assert!(normalized_proxy_url("http://").is_err());
}

#[test]
fn http_client_builder_supports_all_proxy_modes() {
    let mut preferences = UserPreferences::default();
    assert!(build_http_client(&preferences, Duration::from_secs(1)).is_ok());

    preferences.proxy_mode = ProxyMode::Disabled;
    assert!(build_http_client(&preferences, Duration::from_secs(1)).is_ok());

    preferences.proxy_mode = ProxyMode::Custom;
    preferences.proxy_type = ProxyType::Http;
    preferences.proxy_host = "127.0.0.1".into();
    preferences.proxy_port = "7890".into();
    assert!(build_http_client(&preferences, Duration::from_secs(1)).is_ok());

    preferences.proxy_host.clear();
    preferences.proxy_url.clear();
    assert!(build_http_client(&preferences, Duration::from_secs(1)).is_err());
}

#[test]
fn detailed_proxy_preferences_build_an_authenticated_url() {
    let preferences = UserPreferences {
        proxy_mode: ProxyMode::Custom,
        proxy_type: ProxyType::Socks5,
        proxy_host: "proxy.example.com".into(),
        proxy_port: "1080".into(),
        proxy_username: "user".into(),
        proxy_password: "secret".into(),
        ..UserPreferences::default()
    };
    let url = custom_proxy_url(&preferences).unwrap();
    assert_eq!(url, "socks5h://user:secret@proxy.example.com:1080");
}

#[test]
fn provider_order_accepts_unknown_ids_and_removes_duplicates() {
    let order = normalize_provider_order(&serde_json::json!([
        "openai",
        "future-custom-provider",
        "openai",
        "deepseek"
    ]))
    .unwrap();

    assert_eq!(
        order,
        vec!["openai", "future-custom-provider", "deepseek"]
    );
    assert!(normalize_provider_order(&serde_json::json!(["deepseek", 42])).is_err());

    let preferences = UserPreferences {
        provider_order: order,
        ..UserPreferences::default()
    };
    let value = serde_json::to_value(preferences).unwrap();
    assert_eq!(
        value["providerOrder"],
        serde_json::json!(["openai", "future-custom-provider", "deepseek"])
    );
}

#[test]
fn provider_order_sorts_matches_and_stably_appends_unlisted_providers() {
    let providers = vec![
        "deepseek".into(),
        "xiaomi".into(),
        "openai".into(),
        "qwen".into(),
    ];
    let order = vec![
        "future-custom-provider".into(),
        "openai".into(),
        "deepseek".into(),
    ];

    assert_eq!(
        apply_provider_order(providers, &order),
        vec!["openai", "deepseek", "xiaomi", "qwen"]
    );
}

#[test]
fn model_refresh_preserves_in_flight_results_and_rejects_old_revisions() {
    let row = |provider: &str, text: Option<&str>| ProviderTranslation {
        provider_id: provider.into(), model: "same-model".into(), revision: 0,
        target_language: TargetLanguage::Chinese,
        translation: text.map(str::to_string), error: None, streaming: text.is_none(), stream_seq: 0,
    };
    let mut batch = TranslationBatch {
        source: "hello".into(), request_id: 42,
        target_language: TargetLanguage::Chinese,
        results: vec![row("fast", Some("old")), row("ready", Some("ready")), row("slow", None)],
    };
    assert_eq!(batch.begin_model_refresh("fast", "same-model", None).unwrap(), 1);
    assert_eq!(batch.request_id, 42);
    assert_eq!(batch.target_language, TargetLanguage::Chinese);
    assert!(batch.begin_model_refresh("fast", "same-model", None).is_err());
    assert!(batch.begin_model_refresh("slow", "same-model", None).is_err());
    assert_eq!(batch.begin_model_refresh("ready", "same-model", None).unwrap(), 1);
    assert!(!batch.apply_model_result(&row("fast", Some("late old result"))));
    assert!(batch.apply_model_result(&row("slow", Some("slow completed"))));
    let mut refreshed = row("fast", Some("new"));
    refreshed.revision = 1;
    assert!(batch.apply_model_result(&refreshed));
    assert_eq!(batch.results[0].translation.as_deref(), Some("new"));
    assert_eq!(batch.results[2].translation.as_deref(), Some("slow completed"));
    assert_eq!(batch.begin_model_refresh("fast", "same-model", None).unwrap(), 2);
    assert!(!batch.apply_model_result(&refreshed));
    refreshed.revision = 2;
    refreshed.translation = None;
    refreshed.error = Some("retry failed".into());
    assert!(batch.apply_model_result(&refreshed));
    assert_eq!(batch.begin_model_refresh("fast", "same-model", None).unwrap(), 3);
}

#[test]
fn direction_switch_is_per_model_and_refresh_retains_its_own_language() {
    let row = |provider: &str, model: &str, text: Option<&str>| ProviderTranslation {
        provider_id: provider.into(), model: model.into(), revision: 0,
        target_language: TargetLanguage::Chinese, translation: text.map(str::to_string), error: None, streaming: text.is_none(), stream_seq: 0,
    };
    let mut batch = TranslationBatch {
        source: "Please click 确定".into(), request_id: 42, target_language: TargetLanguage::Chinese,
        results: vec![row("a", "same", None), row("b", "same", Some("已有译文")), row("a", "other", None)],
    };
    let original = batch.clone();
    assert_eq!(batch.begin_model_refresh("a", "same", Some(TargetLanguage::English)).unwrap(), 1);
    assert_eq!(batch.request_id, original.request_id);
    assert_eq!(batch.source, original.source);
    assert_eq!(batch.results[0].target_language, TargetLanguage::English);
    for index in [1, 2] {
        assert_eq!(serde_json::to_value(&batch.results[index]).unwrap(), serde_json::to_value(&original.results[index]).unwrap());
    }
    assert!(!batch.apply_model_result(&row("a", "same", Some("过期中文"))));
    assert!(batch.apply_model_result(&row("a", "other", Some("其他模型完成"))));
    let mut translated = batch.results[0].clone();
    translated.translation = Some("Please click Confirm".into());
    assert!(batch.apply_model_result(&translated));
    assert_eq!(batch.begin_model_refresh("a", "same", None).unwrap(), 2);
    assert_eq!(batch.results[0].target_language, TargetLanguage::English);
    assert_eq!(batch.begin_model_refresh("a", "same", Some(TargetLanguage::Chinese)).unwrap(), 3);
    assert!(!batch.apply_model_result(&translated));
    assert_eq!(batch.results[0].target_language, TargetLanguage::Chinese);
    let before_missing = serde_json::to_value(&batch).unwrap();
    assert!(batch.begin_model_refresh("missing", "same", Some(TargetLanguage::English)).is_err());
    assert_eq!(serde_json::to_value(&batch).unwrap(), before_missing);
}

#[test]
fn batch_streaming_updates_advance_sequence_block_refresh_and_ignore_stale_revisions() {
    let mut batch = TranslationBatch {
        source: "Hello world".into(),
        request_id: 7,
        target_language: TargetLanguage::Chinese,
        results: vec![ProviderTranslation {
            provider_id: "deepseek".into(),
            model: "deepseek-chat".into(),
            target_language: TargetLanguage::Chinese,
            revision: 0,
            translation: None,
            error: None,
            streaming: true,
            stream_seq: 0,
        }],
    };
    assert_eq!(batch.apply_model_stream("deepseek", "deepseek-chat", 0, Some("你好".into())), Some(1));
    assert_eq!(batch.results[0].translation.as_deref(), Some("你好"));
    assert!(batch.results[0].streaming);
    // Refresh is blocked while streaming even though partial text is present.
    assert!(batch.begin_model_refresh("deepseek", "deepseek-chat", None).is_err());
    // Direction switch is allowed mid-stream and advances the revision.
    assert_eq!(batch.begin_model_refresh("deepseek", "deepseek-chat", Some(TargetLanguage::English)).unwrap(), 1);
    assert_eq!(batch.results[0].translation, None);
    assert_eq!(batch.results[0].stream_seq, 0);
    assert!(batch.results[0].streaming);
    // Stale revision 0 stream chunk is rejected.
    assert_eq!(batch.apply_model_stream("deepseek", "deepseek-chat", 0, Some("过期".into())), None);
    // Active revision 1 streams and completes cleanly.
    assert_eq!(batch.apply_model_stream("deepseek", "deepseek-chat", 1, Some("Hello".into())), Some(1));
    let mut done = batch.results[0].clone();
    done.translation = Some("Hello world".into());
    done.streaming = false;
    assert!(batch.apply_model_result(&done));
    assert!(!batch.results[0].streaming);
    assert_eq!(batch.results[0].translation.as_deref(), Some("Hello world"));
    // Late stream chunk after completion is ignored.
    assert_eq!(batch.apply_model_stream("deepseek", "deepseek-chat", 1, Some("late".into())), None);
}

#[test]
fn legacy_font_selection_fields_are_ignored_without_altering_other_preferences() {
    let restored: UserPreferences = serde_json::from_value(serde_json::json!({
        "autoSelection": false,
        "keepOnTop": true,
        "sourceFont": "system-0123456789abcdef",
        "translationFont": "0123456789abcdef",
        "sourceFontSize": 18,
        "translationFontSize": 20
    })).unwrap();
    assert!(!restored.auto_selection);
    assert!(restored.keep_on_top);
    assert_eq!(restored.source_font_size, 18);
    assert_eq!(restored.translation_font_size, 20);
}

#[test]
fn credential_cleanup_targets_all_known_and_custom_accounts() {
    let custom_id = "custom-0123456789abcdef0123456789abcdef".to_string();
    let accounts = all_credential_accounts(&[
        "openai".into(),
        custom_id.clone(),
        custom_id.clone(),
        "invalid-id".into(),
    ]);
    for expected in [
        "provider-config:deepseek",
        "provider-config:xiaomi",
        "provider-config:qwen",
        "provider-config:zhipu",
        "provider-config:moonshot",
        "provider-config:openai",
        "provider-config:custom-0123456789abcdef0123456789abcdef",
        KEYRING_ACCOUNT,
        PREFERENCES_ACCOUNT,
        ACTIVE_PROVIDER_ACCOUNT,
        ENABLED_PROVIDERS_ACCOUNT,
        custom_providers::ACCOUNT,
        wechat_ocr::PATH_ACCOUNT,
    ] {
        assert_eq!(
            accounts.iter().filter(|account| account.as_str() == expected).count(),
            1,
            "expected unique cleanup target {expected}"
        );
    }
    assert!(!accounts.iter().any(|account| account.contains("invalid-id")));
}

#[test]
fn tray_icon_assets_decode_for_both_light_and_dark_taskbars() {
    let light = tray_icon_image_for_taskbar(true).expect("light taskbar tray icon should decode");
    let dark = tray_icon_image_for_taskbar(false).expect("dark taskbar tray icon should decode");
    assert_eq!((light.width(), light.height()), (32, 32));
    assert_eq!((dark.width(), dark.height()), (32, 32));
    assert_ne!(light.rgba(), dark.rgba());
}

#[test]
fn default_window_icon_uses_high_resolution_frame_for_windows_taskbar() {
    let context: tauri::Context<tauri::Wry> = tauri::generate_context!();
    let icon = context
        .default_window_icon()
        .expect("default window icon should be embedded");
    assert_eq!((icon.width(), icon.height()), (256, 256));
}
