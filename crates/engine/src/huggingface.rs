use std::path::PathBuf;

use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::error::EngineError;

pub const DEFAULT_HF_BASE_URL: &str = "https://huggingface.co";
pub const HF_MIRROR_BASE_URL: &str = "https://hf-mirror.com";

/// Search summary returned by Hugging Face's `/api/models` endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HuggingFaceModelSummary {
    pub id: String,
    pub downloads: u64,
    pub likes: u64,
    pub gated: bool,
    pub pipeline_tag: Option<String>,
    pub last_modified: Option<String>,
}

/// Downloadable repository file entry with optional LFS SHA-256 digest and detected GGUF quant tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HuggingFaceFileEntry {
    pub path: String,
    pub size_bytes: Option<u64>,
    pub sha256: Option<String>,
    pub download_url: String,
    pub is_gguf: bool,
    pub quantization: Option<String>,
}

/// Resolved file list for a Hugging Face model repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct HuggingFaceModelPlan {
    pub repo_id: String,
    pub revision: String,
    pub mirror_base_url: String,
    pub files: Vec<HuggingFaceFileEntry>,
    pub gguf_variants: Vec<String>,
}

/// Normalizes a Hugging Face host or mirror base URL (defaults to `https://huggingface.co`).
pub fn normalize_hf_mirror(raw: Option<&str>) -> String {
    let trimmed = raw.unwrap_or("").trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return DEFAULT_HF_BASE_URL.to_owned();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    }
}

/// Returns the default local LM Studio models folder if present (or expected Windows/Unix path).
pub fn default_lm_studio_models_dir() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)?;
    let primary = home.join(".lmstudio").join("models");
    if primary.exists() {
        return Some(primary);
    }
    let cache_alt = home.join(".cache").join("lm-studio").join("models");
    if cache_alt.exists() {
        return Some(cache_alt);
    }
    Some(primary)
}

/// Extracts GGUF quantization tag from a filename (e.g. `Q4_K_M`, `Q8_0`, `IQ4_XS`, `F16`, `BF16`).
pub fn detect_gguf_quantization(filename: &str) -> Option<String> {
    if !filename.to_ascii_lowercase().ends_with(".gguf") {
        return None;
    }
    let re = Regex::new(r"(?i)(?:^|[-_.])(I?Q\d(?:_[0-9A-Z]+)*|B?F16|F32)(?:[-_.]|$)").ok()?;
    let stem = filename
        .rsplit('/')
        .next()
        .unwrap_or(filename)
        .trim_end_matches(".gguf")
        .trim_end_matches(".GGUF");
    re.captures(stem)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_ascii_uppercase())
}

/// Parses a Hugging Face repo ID from either `owner/model` or a full URL like `https://huggingface.co/owner/model`.
pub fn parse_hf_repo_id(input: &str) -> Option<String> {
    let trimmed = input.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(parsed) = url::Url::parse(trimmed) {
        let segs: Vec<&str> = parsed
            .path_segments()
            .map(|it| it.filter(|s| !s.is_empty()).collect())
            .unwrap_or_default();
        if segs.len() >= 2 {
            let start = if segs[0] == "datasets" { 1 } else { 0 };
            if segs.len() >= start + 2 {
                return Some(format!("{}/{}", segs[start], segs[start + 1]));
            }
        }
        return None;
    }
    let parts: Vec<&str> = trimmed.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() == 2 && !parts[0].contains(' ') && !parts[1].contains(' ') {
        Some(format!("{}/{}", parts[0], parts[1]))
    } else {
        None
    }
}

/// Parses the JSON array returned by `GET /api/models?search=...`.
pub fn parse_hf_search_json(raw_json: &str) -> Result<Vec<HuggingFaceModelSummary>, EngineError> {
    let arr: Vec<serde_json::Value> = serde_json::from_str(raw_json)
        .map_err(|e| EngineError::Serialization(format!("invalid Hugging Face search JSON: {e}")))?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(id) = item.get("id").and_then(|v| v.as_str()) else {
            continue;
        };
        let gated = match item.get("gated") {
            Some(serde_json::Value::Bool(b)) => *b,
            Some(serde_json::Value::String(s)) => !s.is_empty() && s != "false",
            _ => false,
        };
        out.push(HuggingFaceModelSummary {
            id: id.to_owned(),
            downloads: item.get("downloads").and_then(|v| v.as_u64()).unwrap_or(0),
            likes: item.get("likes").and_then(|v| v.as_u64()).unwrap_or(0),
            gated,
            pipeline_tag: item
                .get("pipeline_tag")
                .and_then(|v| v.as_str())
                .map(str::to_owned),
            last_modified: item
                .get("lastModified")
                .and_then(|v| v.as_str())
                .map(str::to_owned),
        });
    }
    Ok(out)
}

/// Parses the JSON array returned by `GET /api/models/{repo}/tree/{revision}?recursive=true`.
pub fn parse_hf_tree_json(
    repo_id: &str,
    revision: &str,
    mirror_base_url: &str,
    raw_json: &str,
    quant_filter: Option<&str>,
) -> Result<HuggingFaceModelPlan, EngineError> {
    let arr: Vec<serde_json::Value> = serde_json::from_str(raw_json)
        .map_err(|e| EngineError::Serialization(format!("invalid Hugging Face tree JSON: {e}")))?;
    let base = normalize_hf_mirror(Some(mirror_base_url));
    let filter_norm = quant_filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_uppercase());

    let mut files = Vec::new();
    let mut gguf_variants = Vec::new();
    for entry in arr {
        if entry.get("type").and_then(|v| v.as_str()) != Some("file") {
            continue;
        }
        let Some(path) = entry.get("path").and_then(|v| v.as_str()) else {
            continue;
        };
        let is_gguf = path.to_ascii_lowercase().ends_with(".gguf");
        let quantization = detect_gguf_quantization(path);
        if let Some(ref q) = quantization
            && !gguf_variants.contains(q)
        {
            gguf_variants.push(q.clone());
        }
        if let Some(ref target_q) = filter_norm
            && (!is_gguf || quantization.as_deref() != Some(target_q.as_str()))
        {
            continue;
        }
        let lfs = entry.get("lfs");
        let size_bytes = lfs
            .and_then(|l| l.get("size"))
            .or_else(|| entry.get("size"))
            .and_then(|v| v.as_u64());
        let sha256 = lfs
            .and_then(|l| l.get("oid"))
            .and_then(|v| v.as_str())
            .map(str::to_owned);
        files.push(HuggingFaceFileEntry {
            path: path.to_owned(),
            size_bytes,
            sha256,
            download_url: format!("{base}/{repo_id}/resolve/{revision}/{path}"),
            is_gguf,
            quantization,
        });
    }
    gguf_variants.sort();

    Ok(HuggingFaceModelPlan {
        repo_id: repo_id.to_owned(),
        revision: revision.to_owned(),
        mirror_base_url: base,
        files,
        gguf_variants,
    })
}

/// Searches Hugging Face models by keyword, forwarding optional bearer token only to the HF API host.
pub async fn search_huggingface_models(
    client: &Client,
    query: &str,
    limit: u32,
    token: Option<&str>,
    mirror_base: Option<&str>,
) -> Result<Vec<HuggingFaceModelSummary>, EngineError> {
    let base = normalize_hf_mirror(mirror_base);
    let capped = limit.clamp(1, 50);
    let encoded_q = url::form_urlencoded::byte_serialize(query.trim().as_bytes()).collect::<String>();
    let endpoint = format!("{base}/api/models?search={encoded_q}&sort=downloads&direction=-1&limit={capped}");
    let mut req = client.get(&endpoint);
    if let Some(tok) = token.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.bearer_auth(tok);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| EngineError::Io(format!("Hugging Face search failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(EngineError::Io(format!(
            "Hugging Face search returned HTTP {}",
            resp.status().as_u16()
        )));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| EngineError::Io(format!("failed reading Hugging Face search body: {e}")))?;
    parse_hf_search_json(&body)
}

/// Lists downloadable files (including SHA-256 digests and detected GGUF quantizations) for a model repo.
pub async fn list_huggingface_model_files(
    client: &Client,
    repo_or_url: &str,
    revision: Option<&str>,
    quant_filter: Option<&str>,
    token: Option<&str>,
    mirror_base: Option<&str>,
) -> Result<HuggingFaceModelPlan, EngineError> {
    let repo_id = parse_hf_repo_id(repo_or_url).ok_or_else(|| {
        EngineError::InvalidInput(format!("invalid Hugging Face repository '{repo_or_url}'"))
    })?;
    let rev = revision
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("main");
    let base = normalize_hf_mirror(mirror_base);
    let endpoint = format!("{base}/api/models/{repo_id}/tree/{rev}?recursive=true");
    let mut req = client.get(&endpoint);
    if let Some(tok) = token.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.bearer_auth(tok);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| EngineError::Io(format!("Hugging Face model tree failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(EngineError::Io(format!(
            "Hugging Face model API returned HTTP {} (gated repos require an access token)",
            resp.status().as_u16()
        )));
    }
    let body = resp
        .text()
        .await
        .map_err(|e| EngineError::Io(format!("failed reading Hugging Face model body: {e}")))?;
    parse_hf_tree_json(&repo_id, rev, &base, &body, quant_filter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_repo_ids_gguf_quants_and_mirror_urls() {
        assert_eq!(
            parse_hf_repo_id("Qwen/Qwen3-8B-GGUF").as_deref(),
            Some("Qwen/Qwen3-8B-GGUF")
        );
        assert_eq!(
            parse_hf_repo_id("https://huggingface.co/meta-llama/Llama-3.2-3B").as_deref(),
            Some("meta-llama/Llama-3.2-3B")
        );
        assert_eq!(
            detect_gguf_quantization("qwen3-8b-q4_k_m.gguf").as_deref(),
            Some("Q4_K_M")
        );
        assert_eq!(
            detect_gguf_quantization("model-IQ4_XS.gguf").as_deref(),
            Some("IQ4_XS")
        );
        assert_eq!(detect_gguf_quantization("config.json"), None);
        assert_eq!(
            normalize_hf_mirror(Some("hf-mirror.com/")),
            "https://hf-mirror.com"
        );
    }

    #[test]
    fn parses_tree_json_and_filters_gguf_variant() {
        let json = r#"[
          {"type":"file","path":"config.json","size":512},
          {"type":"file","path":"Qwen3-Q4_K_M.gguf","lfs":{"size":4900000000,"oid":"abc123"}},
          {"type":"file","path":"Qwen3-Q8_0.gguf","lfs":{"size":8500000000,"oid":"def456"}}
        ]"#;
        let all = parse_hf_tree_json("Qwen/Qwen3-8B-GGUF", "main", HF_MIRROR_BASE_URL, json, None)
            .expect("all files");
        assert_eq!(all.files.len(), 3);
        assert_eq!(all.gguf_variants, vec!["Q4_K_M", "Q8_0"]);
        assert_eq!(
            all.files[1].download_url,
            "https://hf-mirror.com/Qwen/Qwen3-8B-GGUF/resolve/main/Qwen3-Q4_K_M.gguf"
        );
        assert_eq!(all.files[1].sha256.as_deref(), Some("abc123"));

        let filtered = parse_hf_tree_json(
            "Qwen/Qwen3-8B-GGUF",
            "main",
            DEFAULT_HF_BASE_URL,
            json,
            Some("q4_k_m"),
        )
        .expect("filtered");
        assert_eq!(filtered.files.len(), 1);
        assert_eq!(filtered.files[0].path, "Qwen3-Q4_K_M.gguf");
    }
}
