//! Persistent custom-provider identities, including the legacy `openai` slot.
use crate::{account_entry, provider_keyring_entry};
use keyring::Error as KeyringError;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) const ACCOUNT: &str = "custom-provider-ids";
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

pub(crate) fn is_custom_provider(id: &str) -> bool {
    id == "openai" || id.strip_prefix("custom-").is_some_and(|suffix|
        suffix.len() == 32 && suffix.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

pub(crate) fn custom_provider_ids() -> Result<Vec<String>, String> {
    let mut ids: Vec<String> = match account_entry(ACCOUNT)?.get_password() {
        Ok(value) => serde_json::from_str(&value).map_err(|e| format!("无法读取自定义供应商列表：{e}"))?,
        Err(KeyringError::NoEntry) => Vec::new(),
        Err(error) => return Err(format!("无法读取自定义供应商列表：{error}")),
    };
    // Existing users keep their original credential and identity, including
    // when that provider was disabled and absent from the enabled list.
    match provider_keyring_entry("openai")?.get_password() {
        Ok(_) => { if !ids.iter().any(|id| id == "openai") { ids.push("openai".into()); } }
        Err(KeyringError::NoEntry) => {}
        Err(error) => return Err(format!("无法读取旧版自定义供应商：{error}")),
    }
    let mut unique = Vec::new();
    for id in ids {
        if is_custom_provider(&id) && !unique.contains(&id) { unique.push(id); }
    }
    Ok(unique)
}

pub(crate) fn save_custom_provider_ids(ids: &[String]) -> Result<(), String> {
    let value = serde_json::to_string(ids).map_err(|e| e.to_string())?;
    account_entry(ACCOUNT)?.set_password(&value).map_err(|e| format!("无法保存自定义供应商列表：{e}"))
}

pub(crate) fn persist_deletion(provider: &str, providers: &[String], custom: &[String], reset_active: bool) -> Result<(), String> {
    let mut changes = vec![
        (account_entry(crate::ENABLED_PROVIDERS_ACCOUNT)?, Some(serde_json::to_string(providers).map_err(|e| e.to_string())?)),
        (account_entry(ACCOUNT)?, Some(serde_json::to_string(custom).map_err(|e| e.to_string())?)),
    ];
    if reset_active { changes.push((account_entry(crate::ACTIVE_PROVIDER_ACCOUNT)?, Some("deepseek".into()))); }
    // Delete the credential last, so a failed metadata write cannot discard the API key.
    changes.push((provider_keyring_entry(provider)?, None));
    let original = changes.iter().map(|(entry, _)| match entry.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(KeyringError::NoEntry) => Ok(None),
        Err(error) => Err(format!("无法读取删除前的供应商配置：{error}")),
    }).collect::<Result<Vec<_>, _>>()?;
    let updated = changes.iter().map(|(_, value)| value.clone()).collect::<Vec<_>>();
    commit_deletion(&original, &updated, |index, value| {
        let entry = &changes[index].0;
        match value {
            Some(value) => entry.set_password(value),
            None => match entry.delete_credential() { Err(KeyringError::NoEntry) => Ok(()), result => result },
        }.map_err(|error| format!("无法保存供应商删除操作：{error}"))
    })
}

fn commit_deletion(original: &[Option<String>], updated: &[Option<String>], mut write: impl FnMut(usize, Option<&str>) -> Result<(), String>) -> Result<(), String> {
    for (index, value) in updated.iter().enumerate() {
        if let Err(error) = write(index, value.as_deref()) {
            // Also restore the failed write in case the store committed before returning an error.
            let mut failures = Vec::new();
            for rollback in (0..=index).rev() {
                if let Err(error) = write(rollback, original[rollback].as_deref()) { failures.push(error); }
            }
            return if failures.is_empty() { Err(error) }
                else { Err(format!("{error}；恢复原配置失败：{}", failures.join("；"))) };
        }
    }
    Ok(())
}

pub(crate) fn new_custom_provider_id() -> Result<String, String> {
    loop {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
        let sequence = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let id = format!("custom-{:032x}", stamp + u128::from(sequence));
        match provider_keyring_entry(&id)?.get_password() {
            Err(KeyringError::NoEntry) => return Ok(id),
            Ok(_) => continue,
            Err(error) => return Err(format!("无法创建供应商标识：{error}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletion_restores_credentials_and_lists_after_each_failed_write() {
        for originally_absent in [false, true] {
            let original = vec![(!originally_absent).then(|| "enabled".into()), Some("custom".into()), Some("active".into()), Some("full credential".into())];
            let updated = vec![Some("[]".into()), Some("[]".into()), Some("deepseek".into()), None];
            for failed_index in 0..updated.len() {
                let mut stored = original.clone();
                let mut failed = false;
                let error = commit_deletion(&original, &updated, |index, value| {
                    stored[index] = value.map(str::to_owned);
                    if index == failed_index && !failed { failed = true; return Err("injected write failure".into()); }
                    Ok(())
                }).unwrap_err();
                assert_eq!(error, "injected write failure");
                assert_eq!(stored, original, "failed write {failed_index}");
            }
            let mut stored = original.clone();
            commit_deletion(&original, &updated, |index, value| { stored[index] = value.map(str::to_owned); Ok(()) }).unwrap();
            assert_eq!(stored, updated);
        }
    }

    #[test]
    fn deletion_reports_rollback_failure_and_attempts_remaining_restores() {
        let original = vec![Some("enabled".into()), Some("custom".into()), Some("credential".into())];
        let updated = vec![Some("[]".into()), Some("[]".into()), None];
        let mut calls = Vec::new();
        let error = commit_deletion(&original, &updated, |index, value| {
            calls.push((index, value.map(str::to_owned)));
            match (index, value) {
                (2, None) => Err("delete failed".into()),
                (1, Some("custom")) => Err("restore failed".into()),
                _ => Ok(()),
            }
        }).unwrap_err();
        assert!(error.contains("delete failed") && error.contains("restore failed"));
        assert_eq!(calls.last(), Some(&(0, Some("enabled".into()))));
    }
    #[test]
    fn accepts_legacy_and_independent_ids_only() {
        assert!(is_custom_provider("openai"));
        assert!(is_custom_provider("custom-0123456789abcdef0123456789abcdef"));
        for id in ["deepseek", "custom-", "custom-../secret", "custom-zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"] {
            assert!(!is_custom_provider(id));
        }
    }

    #[test]
    fn custom_instances_keep_their_identity_in_order_and_authentication() {
        let first = "custom-00000000000000000000000000000001";
        let second = "custom-00000000000000000000000000000002";
        assert!(crate::supported_provider(first));
        let ordered = crate::apply_provider_order(vec![first.into(), second.into(), "openai".into()],
            &[second.into(), first.into()]);
        assert_eq!(ordered, vec![second, first, "openai"]);
        let endpoint = "https://demo.openai.azure.com/openai/deployments/test/chat/completions";
        let request = crate::authenticated_request(reqwest::Client::new().get(endpoint), first, "instance-key", endpoint)
            .build().unwrap();
        assert_eq!(request.headers().get("api-key").unwrap(), "instance-key");
        assert!(request.headers().get("authorization").is_none());
    }
}
