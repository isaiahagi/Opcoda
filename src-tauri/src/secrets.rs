//! API keys live in the operating system's credential store, not in settings.json.

use anyhow::{Context, Result};

const SERVICE: &str = "Opcoda";

fn entry(provider_id: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, provider_id).context("opening the credential store")
}

pub fn get_api_key(provider_id: &str) -> Option<String> {
    entry(provider_id).ok()?.get_password().ok().filter(|k| !k.is_empty())
}

/// An empty key removes the stored one.
pub fn set_api_key(provider_id: &str, key: &str) -> Result<()> {
    let entry = entry(provider_id)?;
    let key = key.trim();
    if key.is_empty() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e).context("removing the API key"),
        }
    } else {
        entry.set_password(key).context("saving the API key")
    }
}
