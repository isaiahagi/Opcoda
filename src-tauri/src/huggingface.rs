//! Searching Hugging Face for GGUF models.

use anyhow::{bail, Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::Duration;
use url::Url;

const HOST: &str = "https://huggingface.co";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HfModel {
    pub id: String,
    pub downloads: u64,
    pub likes: u64,
    pub pipeline: Option<String>,
    pub gated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HfFile {
    pub path: String,
    pub size: u64,
    #[serde(default)]
    pub sha256: Option<String>,
}

/// One downloadable build of a model, possibly split into several files.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HfVariant {
    pub name: String,
    pub quantization: Option<String>,
    pub size: u64,
    pub files: Vec<HfFile>,
    /// The name to give Ollama, when it can pull this build.
    pub ollama_model: Option<String>,
    /// A vision add-on, not a model by itself.
    pub projector: bool,
}

/// Client for the public internet (respects the system proxy).
pub fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("Opcoda/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_default()
    })
}

pub fn is_valid_repo(repo: &str) -> bool {
    let ok = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    matches!(repo.split_once('/'), Some((owner, name)) if ok(owner) && ok(name))
}

/// The name a repository file is saved under. Rejects anything that could leave the folder.
pub fn local_file_name(path: &str) -> Result<&str> {
    let safe_segments = path.split('/').all(|s| !s.is_empty() && s != "." && s != "..");
    let name = path.rsplit('/').next().unwrap_or_default();
    let safe_name = name.len() <= 200
        && name.to_ascii_lowercase().ends_with(".gguf")
        && !name.starts_with('.')
        && !crate::sandbox::is_device_name(name)
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-+ ()".contains(c));
    if !safe_segments || !safe_name || path.contains('\\') {
        bail!("Unexpected file name from Hugging Face: {path}");
    }
    Ok(name)
}

pub fn file_url(repo: &str, path: &str) -> Result<String> {
    let mut url = Url::parse(HOST)?;
    {
        let mut segments = url.path_segments_mut().map_err(|_| anyhow::anyhow!("bad address"))?;
        segments
            .extend(repo.split('/'))
            .push("resolve")
            .push("main")
            .extend(path.split('/'));
    }
    Ok(url.into())
}

async fn get_json(url: Url) -> Result<Value> {
    let response = client()
        .get(url)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .context("contacting Hugging Face")?;
    let status = response.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        bail!("This model is gated or private on Hugging Face");
    }
    if !status.is_success() {
        bail!("Hugging Face returned {status}");
    }
    response.json().await.context("reading the reply from Hugging Face")
}

pub async fn search(query: &str) -> Result<Vec<HfModel>> {
    let mut url = Url::parse(&format!("{HOST}/api/models"))?;
    url.query_pairs_mut()
        .append_pair("filter", "gguf")
        .append_pair("filter", "conversational")
        .append_pair("sort", "downloads")
        .append_pair("direction", "-1")
        .append_pair("limit", "30");
    if !query.trim().is_empty() {
        url.query_pairs_mut().append_pair("search", query.trim());
    }
    let body = get_json(url).await?;
    let list = body.as_array().cloned().unwrap_or_default();
    Ok(list
        .iter()
        .filter_map(|m| {
            let id = m.get("id").or_else(|| m.get("modelId"))?.as_str()?.to_string();
            if !is_valid_repo(&id) {
                return None;
            }
            Some(HfModel {
                downloads: m.get("downloads").and_then(Value::as_u64).unwrap_or(0),
                likes: m.get("likes").and_then(Value::as_u64).unwrap_or(0),
                pipeline: m.get("pipeline_tag").and_then(Value::as_str).map(str::to_string),
                gated: m.get("gated").is_some_and(|g| g != &Value::Bool(false)),
                id,
            })
        })
        .collect())
}

fn quantization(file_stem: &str) -> Option<String> {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern = PATTERN.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[-._])(IQ\d(?:_[A-Z0-9]+)*|Q\d(?:_[A-Z0-9]+)*|BF16|F16|F32)(?:$|[-._])")
            .expect("valid pattern")
    });
    pattern
        .captures_iter(file_stem)
        .last()
        .map(|c| c[1].to_ascii_uppercase())
}

pub fn group_variants(repo: &str, files: Vec<HfFile>) -> Vec<HfVariant> {
    static SPLIT: OnceLock<Regex> = OnceLock::new();
    let split = SPLIT.get_or_init(|| Regex::new(r"-\d{5}-of-\d{5}$").expect("valid pattern"));
    let mut groups: BTreeMap<String, Vec<HfFile>> = BTreeMap::new();
    for file in files {
        if local_file_name(&file.path).is_err() {
            continue;
        }
        let stem = &file.path[..file.path.len() - ".gguf".len()];
        let key = split.replace(stem, "").into_owned();
        groups.entry(key).or_default().push(file);
    }
    let mut variants: Vec<HfVariant> = groups
        .into_iter()
        .map(|(key, mut files)| {
            files.sort_by(|a, b| a.path.cmp(&b.path));
            let name = key.rsplit('/').next().unwrap_or(&key).to_string();
            let projector = name.to_ascii_lowercase().contains("mmproj");
            let quantization = quantization(&name);
            let ollama_model = (!projector && files.len() == 1)
                .then(|| quantization.as_ref().map(|q| format!("hf.co/{repo}:{q}")))
                .flatten();
            HfVariant {
                name,
                size: files.iter().map(|f| f.size).sum(),
                quantization,
                files,
                ollama_model,
                projector,
            }
        })
        .collect();
    variants.sort_by_key(|v| (v.projector, v.size));
    variants
}

pub async fn variants(repo: &str) -> Result<Vec<HfVariant>> {
    if !is_valid_repo(repo) {
        bail!("Invalid repository name");
    }
    let url = Url::parse(&format!("{HOST}/api/models/{repo}/tree/main?recursive=true"))?;
    let body = get_json(url).await?;
    let files = body
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|f| {
            let path = f.get("path")?.as_str()?.to_string();
            if f.get("type")?.as_str()? != "file" || !path.to_ascii_lowercase().ends_with(".gguf") {
                return None;
            }
            let size = f.pointer("/lfs/size").or_else(|| f.get("size"))?.as_u64()?;
            let sha256 = f
                .pointer("/lfs/oid")
                .and_then(Value::as_str)
                .filter(|s| s.len() == 64)
                .map(str::to_string);
            Some(HfFile { path, size, sha256 })
        })
        .collect();
    Ok(group_variants(repo, files))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, size: u64) -> HfFile {
        HfFile {
            path: path.into(),
            size,
            sha256: None,
        }
    }

    #[test]
    fn groups_builds_and_split_files() {
        let v = group_variants(
            "org/Model-GGUF",
            vec![
                file("Model-Q4_K_M.gguf", 40),
                file("big/Model-Q8_0-00002-of-00002.gguf", 50),
                file("big/Model-Q8_0-00001-of-00002.gguf", 50),
                file("mmproj-F16.gguf", 5),
            ],
        );
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].ollama_model.as_deref(), Some("hf.co/org/Model-GGUF:Q4_K_M"));
        assert_eq!(v[1].size, 100);
        assert_eq!(v[1].files.len(), 2);
        assert!(v[1].ollama_model.is_none());
        assert!(v[2].projector);
    }

    #[test]
    fn refuses_unsafe_names() {
        for bad in [
            "../x.gguf",
            "a/../../x.gguf",
            "x.exe",
            "CON.gguf",
            "a\\b.gguf",
            ".hidden.gguf",
            "a//b.gguf",
            "c:x.gguf",
        ] {
            assert!(local_file_name(bad).is_err(), "{bad}");
        }
        assert_eq!(local_file_name("sub/m.gguf").unwrap(), "m.gguf");
        assert!(is_valid_repo("unsloth/Qwen3-GGUF"));
        assert!(!is_valid_repo("../etc"));
        assert!(!is_valid_repo("a/b/c"));
    }

    #[test]
    fn builds_encoded_urls() {
        assert_eq!(
            file_url("o/r", "dir/a b.gguf").unwrap(),
            "https://huggingface.co/o/r/resolve/main/dir/a%20b.gguf"
        );
    }
}
