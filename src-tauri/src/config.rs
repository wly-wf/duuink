//! User preferences, proxy URL normalization, and provider credential storage.
use keyring::{Entry, Error as KeyringError};
use serde::{Deserialize, Serialize};
use crate::{
    custom_providers::{self, custom_provider_ids, is_custom_provider},
    desktop::{shortcuts, system_fonts},
    ocr::{enhanced as enhanced_ocr, wechat as wechat_ocr},
    translation::{
        api::{normalize_provider_base_url, validate_base_url},
        direction::TranslationDirection,
    },
};

pub(crate) const KEYRING_SERVICE: &str = "duuink";
pub(crate) const LEGACY_KEYRING_SERVICE: &str = "ai-translate";
pub(crate) const KEYRING_ACCOUNT: &str = "deepseek-api-key";
pub(crate) const PREFERENCES_ACCOUNT: &str = "user-preferences";
pub(crate) const ACTIVE_PROVIDER_ACCOUNT: &str = "active-provider";
pub(crate) const ENABLED_PROVIDERS_ACCOUNT: &str = "enabled-providers";
pub(crate) const PROVIDER_KEYRING_PREFIX: &str = "provider-config:";
pub(crate) const BUILT_IN_PROVIDERS: [&str; 5] = ["deepseek", "xiaomi", "qwen", "zhipu", "moonshot"];
pub(crate) const CLEANUP_CREDENTIALS_ARG: &str = "--cleanup-credentials";
pub(crate) const DEEPSEEK_BASE_URL: &str = "https://api.deepseek.com";
pub(crate) const DEEPSEEK_MODEL: &str = "deepseek-flash";
pub(crate) const USER_PREFERENCES_VERSION: u8 = 3;
pub(crate) const DEFAULT_PROXY_BYPASS: &str =
    "localhost,127.0.0.1,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,::1";

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ProxyMode {
    #[default]
    System,
    Disabled,
    Custom,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ProxyType {
    #[default]
    Http,
    Https,
    Socks4,
    Socks5,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum ThemeMode {
    Light,
    Dark,
    #[default]
    System,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AccentColor {
    #[default]
    Blue,
    Purple,
    Green,
    Orange,
    Rose,
}

pub(crate) fn default_source_font_size() -> u8 { 14 }
pub(crate) fn default_translation_font_size() -> u8 { 16 }
pub(crate) fn default_proxy_host() -> String { "127.0.0.1".to_string() }
pub(crate) fn default_proxy_port() -> String { "7890".to_string() }
pub(crate) fn default_proxy_bypass() -> String { DEFAULT_PROXY_BYPASS.to_string() }
pub(crate) fn default_proxy_test_url() -> String { "https://www.google.com".to_string() }

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UserPreferences {
    pub(crate) auto_selection: bool,
    pub(crate) keep_on_top: bool,
    #[serde(default)]
    pub(crate) translation_direction: TranslationDirection,
    #[serde(default)]
    pub(crate) default_ocr_engine: enhanced_ocr::OcrEngine,
    #[serde(default)]
    pub(crate) quick_translate_provider: Option<String>,
    #[serde(default)]
    pub(crate) quick_translate_model: Option<String>,
    #[serde(default)]
    pub(crate) theme_mode: ThemeMode,
    #[serde(default)]
    pub(crate) accent_color: AccentColor,
    #[serde(default = "default_source_font_size")]
    pub(crate) source_font_size: u8,
    #[serde(default = "default_translation_font_size")]
    pub(crate) translation_font_size: u8,
    #[serde(default, deserialize_with = "system_fonts::deserialize_selection")]
    pub(crate) source_font: Option<String>,
    #[serde(default, deserialize_with = "system_fonts::deserialize_selection")]
    pub(crate) translation_font: Option<String>,
    #[serde(default = "shortcuts::default_shortcut", deserialize_with = "shortcuts::deserialize_shortcut")]
    pub(crate) selection_shortcut: String,
    #[serde(default = "shortcuts::default_screenshot_shortcut", deserialize_with = "shortcuts::deserialize_screenshot_shortcut")]
    pub(crate) screenshot_shortcut: String,
    #[serde(default = "shortcuts::default_quick_translate_shortcut", deserialize_with = "shortcuts::deserialize_quick_translate_shortcut")]
    pub(crate) quick_translate_shortcut: String,
    #[serde(default)]
    pub(crate) proxy_mode: ProxyMode,
    #[serde(default)]
    pub(crate) proxy_url: String,
    #[serde(default)]
    pub(crate) proxy_type: ProxyType,
    #[serde(default = "default_proxy_host")]
    pub(crate) proxy_host: String,
    #[serde(default = "default_proxy_port")]
    pub(crate) proxy_port: String,
    #[serde(default)]
    pub(crate) proxy_username: String,
    #[serde(default)]
    pub(crate) proxy_password: String,
    #[serde(default = "default_proxy_bypass")]
    pub(crate) proxy_bypass: String,
    #[serde(default = "default_proxy_test_url")]
    pub(crate) proxy_test_url: String,
    #[serde(default)]
    pub(crate) provider_order: Vec<String>,
    #[serde(default)]
    pub(crate) preference_version: u8,
}

impl Default for UserPreferences {
    fn default() -> Self {
        Self {
            auto_selection: true,
            keep_on_top: false,
            translation_direction: TranslationDirection::Auto,
            default_ocr_engine: enhanced_ocr::OcrEngine::Wechat,
            quick_translate_provider: None,
            quick_translate_model: None,
            theme_mode: ThemeMode::System,
            accent_color: AccentColor::Blue,
            source_font_size: default_source_font_size(),
            translation_font_size: default_translation_font_size(),
            source_font: None,
            translation_font: None,
            selection_shortcut: shortcuts::default_shortcut(),
            screenshot_shortcut: shortcuts::default_screenshot_shortcut(),
            quick_translate_shortcut: shortcuts::default_quick_translate_shortcut(),
            proxy_mode: ProxyMode::Disabled,
            proxy_url: String::new(),
            proxy_type: ProxyType::Http,
            proxy_host: default_proxy_host(),
            proxy_port: default_proxy_port(),
            proxy_username: String::new(),
            proxy_password: String::new(),
            proxy_bypass: default_proxy_bypass(),
            proxy_test_url: default_proxy_test_url(),
            provider_order: Vec::new(),
            preference_version: USER_PREFERENCES_VERSION,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct StoredProviderConfig {
    #[serde(default)]
    pub(crate) vendor_name: String,
    pub(crate) api_key: String,
    pub(crate) base_url: String,
    #[serde(default)]
    pub(crate) model: String,
    #[serde(default)]
    pub(crate) models: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProviderConfigResponse {
    pub(crate) vendor_name: String,
    pub(crate) api_key: String,
    pub(crate) base_url: String,
    pub(crate) model: String,
    pub(crate) models: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProviderSummaryResponse {
    // The main window needs model choices, never the provider credential.
    pub(crate) provider_id: String,
    pub(crate) vendor_name: String,
    pub(crate) models: Vec<String>,
    pub(crate) error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConnectionTestResult {
    pub(crate) latency_ms: u128,
    pub(crate) message: String,
}

pub(crate) struct AccountEntry {
    primary: Entry,
    legacy: Entry,
}

impl AccountEntry {
    pub(crate) fn get_password(&self) -> Result<String, KeyringError> {
        read_with_legacy_migration(
            || self.primary.get_password(),
            || self.legacy.get_password(),
            |value| self.primary.set_password(value),
            || self.legacy.delete_credential(),
        )
    }

    pub(crate) fn set_password(&self, password: &str) -> Result<(), KeyringError> {
        self.primary.set_password(password)?;
        let _ = self.legacy.delete_credential();
        Ok(())
    }

    pub(crate) fn delete_credential(&self) -> Result<(), KeyringError> {
        delete_primary_and_legacy(
            || self.primary.delete_credential(),
            || self.legacy.delete_credential(),
        )
    }
}

fn read_with_legacy_migration(
    read_primary: impl FnOnce() -> Result<String, KeyringError>,
    read_legacy: impl FnOnce() -> Result<String, KeyringError>,
    write_primary: impl FnOnce(&str) -> Result<(), KeyringError>,
    delete_legacy: impl FnOnce() -> Result<(), KeyringError>,
) -> Result<String, KeyringError> {
    match read_primary() {
        Ok(value) => Ok(value),
        Err(KeyringError::NoEntry) => {
            let value = read_legacy()?;
            if write_primary(&value).is_ok() {
                let _ = delete_legacy();
            }
            Ok(value)
        }
        Err(error) => Err(error),
    }
}

fn delete_primary_and_legacy(
    delete_primary: impl FnOnce() -> Result<(), KeyringError>,
    delete_legacy: impl FnOnce() -> Result<(), KeyringError>,
) -> Result<(), KeyringError> {
    let primary_result = delete_primary();
    let legacy_result = delete_legacy();
    match (primary_result, legacy_result) {
        (Ok(()), Ok(()) | Err(KeyringError::NoEntry)) => Ok(()),
        (Err(KeyringError::NoEntry), Ok(())) => Ok(()),
        (Err(KeyringError::NoEntry), Err(KeyringError::NoEntry)) => Err(KeyringError::NoEntry),
        (Err(KeyringError::NoEntry), Err(error)) => Err(error),
        (Err(error), _) => Err(error),
        (Ok(()), Err(error)) => Err(error),
    }
}

pub(crate) fn account_entry(account: &str) -> Result<AccountEntry, String> {
    let primary = Entry::new(KEYRING_SERVICE, account).map_err(|error| error.to_string())?;
    let legacy = Entry::new(LEGACY_KEYRING_SERVICE, account).map_err(|error| error.to_string())?;
    Ok(AccountEntry { primary, legacy })
}

pub(crate) fn load_preferences_sync() -> Result<UserPreferences, String> {
    let entry = account_entry(PREFERENCES_ACCOUNT)?;
    match entry.get_password() {
        Ok(password) => {
            let mut preferences: UserPreferences = serde_json::from_str(&password)
                .map_err(|error| format!("无法读取界面偏好：{error}"))?;
            if preferences.preference_version < 1 {
                // The previous version defaulted to always-on-top. Start the
                // new click-away behavior unpinned, while preserving future
                // pin choices across restarts.
                preferences.keep_on_top = false;
            }
            if preferences.preference_version < 2 {
                if preferences.proxy_mode == ProxyMode::Custom {
                    if let Some((proxy_type, host, port, username, password)) =
                        proxy_details_from_url(&preferences.proxy_url)
                    {
                        preferences.proxy_type = proxy_type;
                        preferences.proxy_host = host;
                        preferences.proxy_port = port;
                        preferences.proxy_username = username;
                        preferences.proxy_password = password;
                    }
                } else if preferences.proxy_mode == ProxyMode::System {
                    preferences.proxy_mode = ProxyMode::Disabled;
                }
                preferences.proxy_bypass = default_proxy_bypass();
                preferences.proxy_test_url = default_proxy_test_url();
            }
            if preferences.preference_version < 3
                && preferences.proxy_type == ProxyType::Https
                && preferences.proxy_host == default_proxy_host()
                && preferences.proxy_port == default_proxy_port()
                && preferences.proxy_username.is_empty()
                && preferences.proxy_password.is_empty()
            {
                // Version 2 accidentally used HTTPS for the common Clash/Mihomo
                // local mixed port. The proxy protocol is HTTP even when the
                // destination API uses HTTPS.
                preferences.proxy_type = ProxyType::Http;
            }
            preferences.source_font_size = preferences.source_font_size.clamp(12, 20);
            preferences.translation_font_size = preferences.translation_font_size.clamp(12, 20);
            preferences.preference_version = USER_PREFERENCES_VERSION;
            Ok(preferences)
        }
        Err(KeyringError::NoEntry) => Ok(UserPreferences::default()),
        Err(error) => Err(format!("无法读取已保存的界面偏好：{error}")),
    }
}

pub(crate) fn save_preferences_sync(preferences: &UserPreferences) -> Result<(), String> {
    let serialized = serde_json::to_string(preferences)
        .map_err(|error| format!("无法序列化界面偏好：{error}"))?;
    account_entry(PREFERENCES_ACCOUNT)?
        .set_password(&serialized)
        .map_err(|error| format!("无法保存界面偏好：{error}"))
}

pub(crate) fn normalized_proxy_url(proxy_url: &str) -> Result<String, String> {
    let proxy_url = proxy_url.trim();
    if proxy_url.is_empty() {
        return Err("自定义代理地址不能为空。".to_string());
    }
    let proxy_url = if proxy_url.contains("://") {
        proxy_url.to_string()
    } else {
        format!("http://{proxy_url}")
    };
    let parsed = reqwest::Url::parse(&proxy_url)
        .map_err(|_| "代理地址格式无效，请填写主机和端口。".to_string())?;
    if !matches!(
        parsed.scheme(),
        "http" | "https" | "socks4" | "socks4a" | "socks5" | "socks5h"
    ) {
        return Err("代理地址仅支持 HTTP、HTTPS、SOCKS4 或 SOCKS5。".to_string());
    }
    if parsed.host_str().is_none() {
        return Err("代理地址缺少主机名。".to_string());
    }
    Ok(proxy_url)
}

pub(crate) fn proxy_details_from_url(
    proxy_url: &str,
) -> Option<(ProxyType, String, String, String, String)> {
    let normalized = normalized_proxy_url(proxy_url).ok()?;
    let parsed = reqwest::Url::parse(&normalized).ok()?;
    let proxy_type = match parsed.scheme() {
        "http" => ProxyType::Http,
        "https" => ProxyType::Https,
        "socks4" | "socks4a" => ProxyType::Socks4,
        "socks5" | "socks5h" => ProxyType::Socks5,
        _ => return None,
    };
    Some((
        proxy_type,
        parsed.host_str()?.to_string(),
        parsed.port_or_known_default()?.to_string(),
        parsed.username().to_string(),
        parsed.password().unwrap_or_default().to_string(),
    ))
}

pub(crate) fn custom_proxy_url(preferences: &UserPreferences) -> Result<String, String> {
    let host = preferences.proxy_host.trim();
    if host.is_empty() {
        return normalized_proxy_url(&preferences.proxy_url);
    }
    let port = preferences
        .proxy_port
        .trim()
        .parse::<u16>()
        .map_err(|_| "代理端口必须是 1 到 65535 之间的数字。".to_string())?;
    if port == 0 {
        return Err("代理端口必须是 1 到 65535 之间的数字。".to_string());
    }
    let scheme = match preferences.proxy_type {
        ProxyType::Http => "http",
        ProxyType::Https => "https",
        ProxyType::Socks4 => "socks4",
        ProxyType::Socks5 => "socks5h",
    };
    let formatted_host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    let mut url = reqwest::Url::parse(&format!("{scheme}://{formatted_host}:{port}"))
        .map_err(|_| "代理服务器地址格式无效。".to_string())?;
    if !preferences.proxy_username.is_empty() {
        url.set_username(&preferences.proxy_username)
            .map_err(|_| "代理用户名格式无效。".to_string())?;
        url.set_password(Some(&preferences.proxy_password))
            .map_err(|_| "代理密码格式无效。".to_string())?;
    }
    Ok(url.to_string())
}

pub(crate) fn supported_provider(provider: &str) -> bool {
    BUILT_IN_PROVIDERS.contains(&provider) || is_custom_provider(provider)
}

pub(crate) fn all_credential_accounts(custom_ids: &[String]) -> Vec<String> {
    let mut accounts = Vec::with_capacity(BUILT_IN_PROVIDERS.len() + custom_ids.len() + 7);
    for provider in BUILT_IN_PROVIDERS {
        accounts.push(format!("{PROVIDER_KEYRING_PREFIX}{provider}"));
    }
    accounts.push(format!("{PROVIDER_KEYRING_PREFIX}openai"));
    for id in custom_ids {
        if is_custom_provider(id) && id != "openai" {
            let account = format!("{PROVIDER_KEYRING_PREFIX}{id}");
            if !accounts.contains(&account) {
                accounts.push(account);
            }
        }
    }
    accounts.extend(
        [
            KEYRING_ACCOUNT,
            PREFERENCES_ACCOUNT,
            ACTIVE_PROVIDER_ACCOUNT,
            ENABLED_PROVIDERS_ACCOUNT,
            custom_providers::ACCOUNT,
            wechat_ocr::PATH_ACCOUNT,
        ]
        .into_iter()
        .map(str::to_owned),
    );
    accounts
}

fn legacy_custom_provider_ids() -> Vec<String> {
    Entry::new(LEGACY_KEYRING_SERVICE, custom_providers::ACCOUNT)
        .ok()
        .and_then(|entry| entry.get_password().ok())
        .and_then(|value| serde_json::from_str::<Vec<String>>(&value).ok())
        .unwrap_or_default()
}

pub fn cleanup_credentials_if_requested() -> bool {
    let mut args = std::env::args();
    let _ = args.next();
    if args.next().as_deref() != Some(CLEANUP_CREDENTIALS_ARG) || args.next().is_some() {
        return false;
    }
    let mut custom_ids = custom_provider_ids().unwrap_or_default();
    for id in legacy_custom_provider_ids() {
        if !custom_ids.contains(&id) {
            custom_ids.push(id);
        }
    }
    for account in all_credential_accounts(&custom_ids) {
        if let Ok(entry) = account_entry(&account) {
            if let Err(error) = entry.delete_credential() {
                if !matches!(error, KeyringError::NoEntry) {
                    crate::logging::error(format!("Could not remove credential {account}: {error}"));
                }
            }
        }
    }
    true
}

pub(crate) fn provider_keyring_entry(provider: &str) -> Result<AccountEntry, String> {
    if !supported_provider(provider) {
        return Err(format!("不支持的 AI 提供商：{provider}"));
    }
    account_entry(&format!("{PROVIDER_KEYRING_PREFIX}{provider}"))
}

pub(crate) fn stored_provider_config(provider: &str) -> Result<StoredProviderConfig, String> {
    let password = provider_keyring_entry(provider)?
        .get_password()
        .map_err(|_| format!("请先保存 {provider} 的 API Key。"))?;
    serde_json::from_str(&password).map_err(|error| format!("无法读取 {provider} 配置：{error}"))
}

pub(crate) fn provider_api_key(provider: &str, api_key: &str) -> String {
    let value = api_key.trim();
    if !value.is_empty() {
        return value.to_string();
    }
    stored_provider_config(provider)
        .map(|config| config.api_key)
        .or_else(|error| {
            if provider == "deepseek" {
                legacy_api_key()
            } else {
                Err(error)
            }
        })
        .unwrap_or_default()
}

pub(crate) fn legacy_api_key() -> Result<String, String> {
    account_entry(KEYRING_ACCOUNT)?
        .get_password()
        .map_err(|_| "请先在设置中保存 DeepSeek API Key。".to_string())
}

pub(crate) fn active_provider_sync() -> String {
    account_entry(ACTIVE_PROVIDER_ACCOUNT)
        .and_then(|entry| entry.get_password().map_err(|error| error.to_string()))
        .ok()
        .filter(|provider| supported_provider(provider))
        .unwrap_or_else(|| "deepseek".to_string())
}

pub(crate) fn enabled_providers_sync() -> Vec<String> {
    account_entry(ENABLED_PROVIDERS_ACCOUNT)
        .and_then(|entry| entry.get_password().map_err(|error| error.to_string()))
        .ok()
        .and_then(|value| serde_json::from_str::<Vec<String>>(&value).ok())
        .map(|providers| {
            providers
                .into_iter()
                .filter(|provider| supported_provider(provider))
                .fold(Vec::new(), |mut unique, provider| {
                    if !unique.contains(&provider) {
                        unique.push(provider);
                    }
                    unique
                })
        })
        .unwrap_or_else(|| {
            let provider = active_provider_sync();
            configured_provider(&provider)
                .is_ok()
                .then_some(vec![provider])
                .unwrap_or_default()
        })
}

pub(crate) fn save_enabled_providers_sync(providers: &[String]) -> Result<(), String> {
    let serialized = serde_json::to_string(providers)
        .map_err(|error| format!("无法序列化启用模型列表：{error}"))?;
    account_entry(ENABLED_PROVIDERS_ACCOUNT)?
        .set_password(&serialized)
        .map_err(|error| format!("无法保存启用模型列表：{error}"))
}

pub(crate) fn normalize_provider_order(value: &serde_json::Value) -> Result<Vec<String>, String> {
    value
        .as_array()
        .ok_or_else(|| "providerOrder must be an array of provider ids".to_string())?
        .iter()
        .try_fold(Vec::new(), |mut unique, provider| {
            let provider = provider
                .as_str()
                .ok_or_else(|| "providerOrder must contain only strings".to_string())?;
            if !unique.iter().any(|item| item == provider) {
                unique.push(provider.to_string());
            }
            Ok(unique)
        })
}

pub(crate) fn apply_provider_order(providers: Vec<String>, provider_order: &[String]) -> Vec<String> {
    let mut ordered = Vec::with_capacity(providers.len());
    for preferred in provider_order {
        if providers.iter().any(|provider| provider == preferred)
            && !ordered.iter().any(|provider| provider == preferred)
        {
            ordered.push(preferred.clone());
        }
    }
    for provider in providers {
        if !ordered.contains(&provider) {
            ordered.push(provider);
        }
    }
    ordered
}

pub(crate) fn normalize_models(primary_model: &str, models: &[String]) -> Vec<String> {
    std::iter::once(primary_model)
        .chain(models.iter().map(String::as_str))
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .fold(Vec::new(), |mut unique, model| {
            if !unique.iter().any(|item| item == model) {
                unique.push(model.to_string());
            }
            unique
        })
}

pub(crate) fn configured_provider(provider: &str) -> Result<StoredProviderConfig, String> {
    let mut config = match stored_provider_config(provider) {
        Ok(config) => config,
        Err(_) if provider == "deepseek" => {
            return Ok(StoredProviderConfig {
                vendor_name: String::new(),
                api_key: legacy_api_key()?,
                base_url: DEEPSEEK_BASE_URL.to_string(),
                model: DEEPSEEK_MODEL.to_string(),
                models: vec![DEEPSEEK_MODEL.to_string()],
            });
        }
        Err(error) => return Err(error),
    };
    if config.base_url.trim().is_empty() {
        return Err(format!("{provider} Base URL 不能为空。"));
    }
    validate_base_url(&config.base_url)?;
    config.models = normalize_models(&config.model, &config.models);
    config.model = config
        .models
        .first()
        .cloned()
        .ok_or_else(|| format!("{provider} 模型名称不能为空。"))?;
    Ok(config)
}

pub(crate) fn save_provider_config_sync(
    provider: String,
    vendor_name: Option<String>,
    api_key: String,
    base_url: String,
    model: String,
    models: Option<Vec<String>>,
) -> Result<(), String> {
    if !supported_provider(&provider) {
        return Err(format!("不支持的 AI 提供商：{provider}"));
    }
    let models = normalize_models(&model, models.as_deref().unwrap_or_default());
    if base_url.trim().is_empty() || models.is_empty() {
        return Err("Base URL 不能为空，并且至少需要配置一个模型。".to_string());
    }
    validate_base_url(&base_url)?;
    let key = provider_api_key(&provider, &api_key);
    let config = StoredProviderConfig {
        vendor_name: vendor_name.unwrap_or_default().trim().to_string(),
        api_key: key.clone(),
        base_url: normalize_provider_base_url(&provider, &base_url),
        model: models[0].clone(),
        models,
    };
    let serialized = serde_json::to_string(&config)
        .map_err(|error| format!("无法序列化配置：{error}"))?;
    provider_keyring_entry(&provider)?
        .set_password(&serialized)
        .map_err(|error| format!("无法保存 {provider} 配置：{error}"))?;
    if provider == "deepseek" {
        account_entry(KEYRING_ACCOUNT)?
            .set_password(&key)
            .map_err(|error| format!("无法同步保存 DeepSeek API Key：{error}"))?;
    }
    Ok(())
}

pub(crate) fn provider_config_for_editor(
    provider: &str,
) -> Result<Option<ProviderConfigResponse>, String> {
    let entry = provider_keyring_entry(provider)?;
    let Ok(password) = entry.get_password() else {
        if provider == "deepseek" {
            if let Ok(api_key) = legacy_api_key() {
                return Ok(Some(ProviderConfigResponse {
                    vendor_name: String::new(),
                    api_key,
                    base_url: DEEPSEEK_BASE_URL.to_string(),
                    model: DEEPSEEK_MODEL.to_string(),
                    models: vec![DEEPSEEK_MODEL.to_string()],
                }));
            }
        }
        return Ok(None);
    };
    let config: StoredProviderConfig = serde_json::from_str(&password)
        .map_err(|error| format!("无法读取 {provider} 配置：{error}"))?;
    let models = normalize_models(&config.model, &config.models);
    let model = models.first().cloned().unwrap_or_default();
    Ok(Some(ProviderConfigResponse {
        vendor_name: config.vendor_name,
        api_key: config.api_key,
        base_url: normalize_provider_base_url(provider, &config.base_url),
        model,
        models,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_legacy_credential_to_primary_and_removes_legacy_copy() {
        let primary = std::cell::RefCell::new(None::<String>);
        let legacy = std::cell::RefCell::new(Some("saved-secret".to_string()));

        let value = read_with_legacy_migration(
            || primary.borrow().clone().ok_or(KeyringError::NoEntry),
            || legacy.borrow().clone().ok_or(KeyringError::NoEntry),
            |v| {
                *primary.borrow_mut() = Some(v.to_string());
                Ok(())
            },
            || {
                *legacy.borrow_mut() = None;
                Ok(())
            },
        )
        .unwrap();

        assert_eq!(value, "saved-secret");
        assert_eq!(primary.borrow().as_deref(), Some("saved-secret"));
        assert!(legacy.borrow().is_none());
    }

    #[test]
    fn preserves_legacy_credential_when_primary_migration_write_fails() {
        let mut legacy_deleted = false;

        let value = read_with_legacy_migration(
            || Err(KeyringError::NoEntry),
            || Ok("legacy-secret".into()),
            |_| Err(KeyringError::TooLong("test".into(), 1)),
            || {
                legacy_deleted = true;
                Ok(())
            },
        )
        .unwrap();

        assert_eq!(value, "legacy-secret");
        assert!(!legacy_deleted);
    }

    #[test]
    fn deletes_both_primary_and_legacy_credentials() {
        assert!(delete_primary_and_legacy(|| Ok(()), || Err(KeyringError::NoEntry)).is_ok());
        assert!(delete_primary_and_legacy(|| Err(KeyringError::NoEntry), || Ok(())).is_ok());
        assert!(matches!(
            delete_primary_and_legacy(|| Err(KeyringError::NoEntry), || Err(KeyringError::NoEntry)),
            Err(KeyringError::NoEntry)
        ));
    }
}
