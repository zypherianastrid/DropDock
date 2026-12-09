use std::path::{Component, Path, PathBuf};

use regex::Regex;
use serde::{Deserialize, Serialize};
use specta::Type;
use url::Url;

use crate::error::EngineError;
use crate::models::{Category, RoutingRule, RuleConditionType};

/// Resolved destination folder and category produced by evaluating routing rules or defaults.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RoutingDecision {
    pub category: Category,
    pub target_dir: String,
    pub matched_rule_id: Option<String>,
    pub matched_rule_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RulesExportEnvelope {
    version: u32,
    rules: Vec<RoutingRule>,
}

/// Maps a category enum to its human-readable folder name inside a library root.
pub fn category_subfolder_name(category: Category) -> &'static str {
    match category {
        Category::Documents => "Documents",
        Category::Media => "Media & Video",
        Category::Applications => "Applications",
        Category::Compressed => "Compressed",
        Category::Others => "Others",
    }
}

/// Infers default file category from filename extension and optional Content-Type MIME.
pub fn default_category_for(filename: &str, mime_type: Option<&str>) -> Category {
    if let Some(ext) = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
    {
        match ext.as_str() {
            // Documents, Spreadsheets, Presentations, eBooks, Subtitles, Fonts, Code, Configs
            "pdf" | "fdf" | "xfdf" | "xps" | "oxps" | "doc" | "docx" | "docm" | "dot" | "dotx"
            | "dotm" | "rtf" | "odt" | "ott" | "fodt" | "pages" | "wpd" | "wps" | "txt"
            | "text" | "md" | "markdown" | "mdx" | "rst" | "adoc" | "asciidoc" | "org" | "tex"
            | "ltx" | "latex" | "bib" | "log" | "nfo" | "diz" | "readme" | "chm" | "hlp"
            | "man" | "info" | "ics" | "vcf" | "xls" | "xlsx" | "xlsm" | "xlsb" | "xlt"
            | "xltx" | "xltm" | "ods" | "ots" | "fods" | "numbers" | "csv" | "tsv" | "psv"
            | "dif" | "slk" | "parquet" | "feather" | "arrow" | "avro" | "orc" | "ppt" | "pptx"
            | "pptm" | "pot" | "potx" | "pps" | "ppsx" | "odp" | "otp" | "fodp" | "key"
            | "epub" | "mobi" | "azw" | "azw3" | "kf8" | "fb2" | "fbz" | "djvu" | "djv" | "lit"
            | "lrf" | "pdb" | "ibooks" | "srt" | "ass" | "ssa" | "vtt" | "sub" | "idx" | "sbv"
            | "dfxp" | "ttml" | "ttf" | "otf" | "woff" | "woff2" | "eot" | "fon" | "fnt"
            | "pfm" | "pfb" | "bdf" | "ttc" | "otc" | "html" | "htm" | "xhtml" | "css" | "scss"
            | "sass" | "less" | "styl" | "js" | "mjs" | "cjs" | "jsx" | "ts" | "mts" | "cts"
            | "tsx" | "py" | "pyw" | "pyi" | "pyc" | "pyd" | "ipynb" | "rs" | "go" | "c" | "h"
            | "cpp" | "hpp" | "cc" | "cxx" | "hxx" | "cs" | "fs" | "vb" | "java" | "class"
            | "kt" | "kts" | "swift" | "m" | "mm" | "rb" | "php" | "phtml" | "pl" | "pm"
            | "lua" | "r" | "rmd" | "jl" | "scala" | "dart" | "zig" | "nim" | "v" | "hs" | "ex"
            | "exs" | "erl" | "clj" | "cljs" | "groovy" | "gradle" | "cmake" | "wasm" | "wat"
            | "vue" | "svelte" | "astro" | "sol" | "graphql" | "gql" | "proto" | "json"
            | "json5" | "jsonc" | "jsonl" | "ndjson" | "yaml" | "yml" | "toml" | "xml" | "xsl"
            | "xslt" | "xsd" | "plist" | "ini" | "cfg" | "conf" | "env" | "properties" | "lock"
            | "gpx" | "kml" | "kmz" | "geojson" => return Category::Documents,

            // Video, Audio, Images, Vectors, 3D Models
            "mp4" | "m4v" | "mkv" | "mov" | "avi" | "wmv" | "flv" | "f4v" | "webm" | "ogv"
            | "mpeg" | "mpg" | "mpe" | "mpv" | "m2v" | "m2ts" | "vob" | "3gp" | "3g2" | "asf"
            | "rm" | "rmvb" | "divx" | "xvid" | "mxf" | "braw" | "r3d" | "swf" | "wtv"
            | "dvr-ms" | "m3u8" | "mpd" | "mp3" | "flac" | "wav" | "wave" | "aac" | "m4a"
            | "m4b" | "m4p" | "m4r" | "ogg" | "oga" | "opus" | "wma" | "aiff" | "aif" | "aifc"
            | "alac" | "ape" | "wv" | "mpc" | "amr" | "awb" | "au" | "snd" | "mid" | "midi"
            | "kar" | "mod" | "xm" | "it" | "s3m" | "ra" | "ram" | "ac3" | "dts" | "dtshd"
            | "dsf" | "dff" | "caf" | "mka" | "m3u" | "pls" | "xspf" | "jpg" | "jpeg" | "jpe"
            | "jfif" | "png" | "apng" | "webp" | "gif" | "avif" | "heic" | "heif" | "jxl"
            | "jp2" | "j2k" | "bmp" | "ico" | "cur" | "icns" | "tiff" | "tif" | "tga" | "pcx"
            | "ppm" | "pgm" | "pbm" | "pnm" | "exr" | "hdr" | "dds" | "ktx" | "ktx2" | "raw"
            | "cr2" | "cr3" | "crw" | "nef" | "nrw" | "arw" | "srf" | "sr2" | "dng" | "orf"
            | "rw2" | "pef" | "raf" | "3fr" | "iiq" | "mrw" | "x3f" | "svg" | "svgz" | "psd"
            | "psb" | "ai" | "eps" | "sketch" | "fig" | "xd" | "afdesign" | "afphoto" | "afpub"
            | "xcf" | "kra" | "clip" | "dwg" | "dxf" | "emf" | "wmf" | "indd" | "idml" | "obj"
            | "fbx" | "gltf" | "glb" | "stl" | "3ds" | "dae" | "blend" | "max" | "ma" | "mb"
            | "c4d" | "usdz" | "usd" | "usda" | "usdc" | "ply" | "step" | "stp" | "iges"
            | "igs" | "3mf" | "amf" | "vrm" => return Category::Media,

            // Applications, Installers, Mobile Packages, Scripts
            "exe" | "msi" | "msix" | "msixbundle" | "appx" | "appxbundle" | "msp" | "mst"
            | "dmg" | "pkg" | "mpkg" | "app" | "appimage" | "deb" | "rpm" | "flatpak"
            | "flatpakref" | "snap" | "run" | "dll" | "sys" | "ocx" | "cpl" | "scr" | "com"
            | "inf" | "drv" | "efi" | "vsix" | "nupkg" | "gem" | "whl" | "egg" | "jar" | "war"
            | "air" | "gadget" | "pif" | "apk" | "apks" | "apkm" | "xapk" | "aab" | "ipa"
            | "ipsw" | "bar" | "cod" | "bat" | "cmd" | "ps1" | "psm1" | "psd1" | "vbs" | "vbe"
            | "wsf" | "wsh" | "sh" | "bash" | "zsh" | "fish" | "ksh" | "csh" | "awk" | "sed"
            | "reg" | "command" => return Category::Applications,

            // Archives, Containers & Disk Images
            "zip" | "zipx" | "rar" | "rev" | "r00" | "7z" | "tar" | "gz" | "gzip" | "tgz"
            | "bz2" | "bzip2" | "tbz" | "tbz2" | "xz" | "txz" | "zst" | "zstd" | "tzst" | "lz"
            | "lz4" | "lzma" | "tlz" | "lzh" | "lha" | "cab" | "arj" | "ace" | "z" | "cpio"
            | "pea" | "sit" | "sitx" | "zoo" | "arc" | "pak" | "pk3" | "pk4" | "vpk" | "bsp"
            | "wad" | "asar" | "cbr" | "cbz" | "cb7" | "cbt" | "cba" | "ear" | "sar" | "xpi"
            | "crx" | "iso" | "img" | "ima" | "vhd" | "vhdx" | "vmdk" | "vdi" | "qcow"
            | "qcow2" | "ova" | "ovf" | "nrg" | "mdf" | "mds" | "cue" | "ccd" | "isz" | "daa"
            | "uif" | "wim" | "esd" | "swm" | "toast" | "cdr" => return Category::Compressed,
            _ => {}
        }
    }

    if let Some(raw_mime) = mime_type {
        let lower = raw_mime
            .split(';')
            .next()
            .unwrap_or(raw_mime)
            .trim()
            .to_ascii_lowercase();
        if lower.starts_with("video/") || lower.starts_with("audio/") || lower.starts_with("image/")
        {
            return Category::Media;
        }
        if lower.starts_with("text/") || lower == "application/pdf" {
            return Category::Documents;
        }
        if lower.contains("zip") || lower.contains("compressed") || lower.contains("tar") {
            return Category::Compressed;
        }
        if lower == "application/x-msdownload" || lower == "application/x-msi" {
            return Category::Applications;
        }
    }

    Category::Others
}

fn rule_matches(
    rule: &RoutingRule,
    url: &str,
    filename: &str,
    total_bytes: Option<u64>,
    mime_type: Option<&str>,
) -> bool {
    if !rule.enabled {
        return false;
    }

    match rule.condition_type {
        RuleConditionType::Extension => {
            let ext = Path::new(filename)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if ext.is_empty() {
                return false;
            }
            rule.pattern
                .split([',', ';', ' '])
                .map(|p| p.trim().trim_start_matches('.').to_ascii_lowercase())
                .filter(|p| !p.is_empty())
                .any(|p| p == ext)
        }
        RuleConditionType::Domain => {
            let Ok(parsed) = Url::parse(url) else {
                return false;
            };
            let Some(host) = parsed.host_str().map(str::to_ascii_lowercase) else {
                return false;
            };
            rule.pattern
                .split([',', ';', ' '])
                .map(|d| d.trim().to_ascii_lowercase())
                .filter(|d| !d.is_empty())
                .any(|d| host == d || host.ends_with(&format!(".{d}")))
        }
        RuleConditionType::UrlRegex => Regex::new(&rule.pattern).is_ok_and(|re| re.is_match(url)),
        RuleConditionType::SizeRange => {
            let Some(size) = total_bytes else {
                return false;
            };
            let min_ok = rule.min_size_bytes.is_none_or(|min| size >= min);
            let max_ok = rule.max_size_bytes.is_none_or(|max| size <= max);
            min_ok && max_ok
        }
        RuleConditionType::MimeType => {
            let Some(raw_mime) = mime_type else {
                return false;
            };
            let actual = raw_mime
                .split(';')
                .next()
                .unwrap_or(raw_mime)
                .trim()
                .to_ascii_lowercase();
            rule.pattern
                .split([',', ';'])
                .map(|p| p.trim().to_ascii_lowercase())
                .filter(|p| !p.is_empty())
                .any(|pat| {
                    if let Some(prefix) = pat.strip_suffix("/*") {
                        actual.starts_with(&format!("{prefix}/"))
                    } else {
                        actual == pat
                    }
                })
        }
    }
}

/// Evaluates sorted routing rules and falls back to default category subfolder inside `library_root`.
pub fn resolve_routing_target(
    rules: &[RoutingRule],
    library_root: &Path,
    url: &str,
    filename: &str,
    total_bytes: Option<u64>,
    mime_type: Option<&str>,
) -> RoutingDecision {
    let mut sorted: Vec<&RoutingRule> = rules.iter().collect();
    sorted.sort_by_key(|r| (r.priority, r.created_at));

    for rule in sorted {
        if rule_matches(rule, url, filename, total_bytes, mime_type) {
            let target_dir = if rule.target_dir.trim().is_empty() {
                library_root
                    .join(category_subfolder_name(rule.target_category))
                    .to_string_lossy()
                    .into_owned()
            } else {
                rule.target_dir.trim().to_owned()
            };
            return RoutingDecision {
                category: rule.target_category,
                target_dir,
                matched_rule_id: Some(rule.id.clone()),
                matched_rule_name: Some(rule.name.clone()),
            };
        }
    }

    let category = default_category_for(filename, mime_type);
    let target_dir = PathBuf::from(library_root)
        .join(category_subfolder_name(category))
        .to_string_lossy()
        .into_owned();

    RoutingDecision {
        category,
        target_dir,
        matched_rule_id: None,
        matched_rule_name: None,
    }
}

/// Returns curated built-in file routing rules preloaded into DropDock on first launch or restore.
pub fn default_builtin_routing_rules() -> Vec<RoutingRule> {
    struct BuiltinRuleSpec {
        id: &'static str,
        name: &'static str,
        enabled: bool,
        cond: RuleConditionType,
        pattern: &'static str,
        min_bytes: Option<u64>,
        max_bytes: Option<u64>,
        cat: Category,
    }

    let seed_ts: i64 = 1_700_000_000_000;
    let specs = [
        BuiltinRuleSpec {
            id: "builtin-disk-images",
            name: "Disk Images & ISOs",
            enabled: true,
            cond: RuleConditionType::Extension,
            pattern: ".iso,.img,.vhd,.vhdx,.dmg,.bin",
            min_bytes: None,
            max_bytes: None,
            cat: Category::Applications,
        },
        BuiltinRuleSpec {
            id: "builtin-windows-installers",
            name: "Windows Installers & Tools",
            enabled: true,
            cond: RuleConditionType::Extension,
            pattern: ".exe,.msi,.msix,.appx,.bat,.cmd,.ps1",
            min_bytes: None,
            max_bytes: None,
            cat: Category::Applications,
        },
        BuiltinRuleSpec {
            id: "builtin-mobile-packages",
            name: "Android & Mobile Packages",
            enabled: true,
            cond: RuleConditionType::Extension,
            pattern: ".apk,.apks,.xapk,.ipa,.aab",
            min_bytes: None,
            max_bytes: None,
            cat: Category::Applications,
        },
        BuiltinRuleSpec {
            id: "builtin-archives",
            name: "Compressed Archives & Backups",
            enabled: true,
            cond: RuleConditionType::Extension,
            pattern: ".zip,.rar,.7z,.tar,.gz,.tgz,.bz2,.xz,.zst,.cab",
            min_bytes: None,
            max_bytes: None,
            cat: Category::Compressed,
        },
        BuiltinRuleSpec {
            id: "builtin-documents",
            name: "Documents, PDFs & Spreadsheets",
            enabled: true,
            cond: RuleConditionType::Extension,
            pattern: ".pdf,.doc,.docx,.xls,.xlsx,.ppt,.pptx,.odt,.ods,.odp,.csv,.rtf,.epub",
            min_bytes: None,
            max_bytes: None,
            cat: Category::Documents,
        },
        BuiltinRuleSpec {
            id: "builtin-videos",
            name: "Videos & Recordings",
            enabled: true,
            cond: RuleConditionType::Extension,
            pattern: ".mp4,.mkv,.mov,.avi,.webm,.flv,.wmv,.m4v,.ts",
            min_bytes: None,
            max_bytes: None,
            cat: Category::Media,
        },
        BuiltinRuleSpec {
            id: "builtin-audio",
            name: "Music & Lossless Audio",
            enabled: true,
            cond: RuleConditionType::Extension,
            pattern: ".mp3,.flac,.wav,.aac,.ogg,.m4a,.opus,.wma",
            min_bytes: None,
            max_bytes: None,
            cat: Category::Media,
        },
        BuiltinRuleSpec {
            id: "builtin-images-design",
            name: "Images, Vectors & Design Files",
            enabled: true,
            cond: RuleConditionType::Extension,
            pattern: ".png,.jpg,.jpeg,.webp,.gif,.svg,.psd,.fig,.ai,.tiff",
            min_bytes: None,
            max_bytes: None,
            cat: Category::Media,
        },
        BuiltinRuleSpec {
            id: "builtin-fonts-subtitles",
            name: "Fonts & Video Subtitles",
            enabled: true,
            cond: RuleConditionType::Extension,
            pattern: ".ttf,.otf,.woff,.woff2,.srt,.ass,.vtt",
            min_bytes: None,
            max_bytes: None,
            cat: Category::Documents,
        },
        BuiltinRuleSpec {
            id: "builtin-github-releases",
            name: "GitHub Releases & Artifacts",
            enabled: true,
            cond: RuleConditionType::Domain,
            pattern: "github.com,githubusercontent.com,release-assets.githubusercontent.com",
            min_bytes: None,
            max_bytes: None,
            cat: Category::Applications,
        },
        BuiltinRuleSpec {
            id: "builtin-driver-mirrors",
            name: "Hardware Drivers & SDK Mirrors",
            enabled: true,
            cond: RuleConditionType::Domain,
            pattern: "nvidia.com,amd.com,intel.com,microsoft.com",
            min_bytes: None,
            max_bytes: None,
            cat: Category::Applications,
        },
        BuiltinRuleSpec {
            id: "builtin-git-tarballs",
            name: "Source Code Release Tarballs (Regex)",
            enabled: false,
            cond: RuleConditionType::UrlRegex,
            pattern: r"/archive/(refs/(heads|tags)/|v?\d).*\.(tar\.gz|zip)$",
            min_bytes: None,
            max_bytes: None,
            cat: Category::Compressed,
        },
        BuiltinRuleSpec {
            id: "builtin-media-streams",
            name: "Streaming Video & Audio MIME",
            enabled: false,
            cond: RuleConditionType::MimeType,
            pattern: "video/*,audio/*,application/x-iso9660-image",
            min_bytes: None,
            max_bytes: None,
            cat: Category::Media,
        },
        BuiltinRuleSpec {
            id: "builtin-large-files",
            name: "Large Downloads (>= 500 MB)",
            enabled: false,
            cond: RuleConditionType::SizeRange,
            pattern: "",
            min_bytes: Some(500 * 1024 * 1024),
            max_bytes: None,
            cat: Category::Others,
        },
    ];

    specs
        .into_iter()
        .enumerate()
        .map(|(idx, s)| RoutingRule {
            id: s.id.to_owned(),
            name: s.name.to_owned(),
            enabled: s.enabled,
            priority: i32::try_from(idx).unwrap_or(i32::MAX),
            condition_type: s.cond,
            pattern: s.pattern.to_owned(),
            min_size_bytes: s.min_bytes,
            max_size_bytes: s.max_bytes,
            target_category: s.cat,
            target_dir: String::new(),
            created_at: seed_ts + i64::try_from(idx).unwrap_or(0),
            updated_at: seed_ts + i64::try_from(idx).unwrap_or(0),
        })
        .collect()
}

/// Validates a routing rule before persistence or import.
pub fn validate_routing_rule(rule: &RoutingRule) -> Result<(), EngineError> {
    if rule.name.trim().is_empty() {
        return Err(EngineError::InvalidInput(
            "routing rule name cannot be empty".to_owned(),
        ));
    }
    if rule.condition_type != RuleConditionType::SizeRange && rule.pattern.trim().is_empty() {
        return Err(EngineError::InvalidInput(format!(
            "pattern in rule '{}' cannot be empty",
            rule.name
        )));
    }
    if rule.condition_type == RuleConditionType::SizeRange
        && let (Some(min_b), Some(max_b)) = (rule.min_size_bytes, rule.max_size_bytes)
        && min_b > max_b
    {
        return Err(EngineError::InvalidInput(format!(
            "minimum size cannot exceed maximum size in rule '{}'",
            rule.name
        )));
    }
    if rule.condition_type == RuleConditionType::UrlRegex {
        Regex::new(&rule.pattern).map_err(|err| {
            EngineError::InvalidInput(format!("invalid URL regex in rule '{}': {err}", rule.name))
        })?;
    }
    if Path::new(rule.target_dir.trim())
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(EngineError::InvalidInput(
            "target folder in rule cannot contain '..'".to_owned(),
        ));
    }
    Ok(())
}

/// Exports routing rules into a versioned JSON string.
pub fn export_rules_json(rules: &[RoutingRule]) -> Result<String, EngineError> {
    serde_json::to_string_pretty(&RulesExportEnvelope {
        version: 1,
        rules: rules.to_vec(),
    })
    .map_err(|err| EngineError::Serialization(err.to_string()))
}

/// Imports and validates routing rules JSON.
pub fn import_rules_json(raw: &str) -> Result<Vec<RoutingRule>, EngineError> {
    let envelope: RulesExportEnvelope = serde_json::from_str(raw)
        .map_err(|err| EngineError::Serialization(format!("invalid rules JSON: {err}")))?;
    if envelope.version != 1 {
        return Err(EngineError::InvalidInput(format!(
            "unsupported rules export version {}",
            envelope.version
        )));
    }
    for rule in &envelope.rules {
        validate_routing_rule(rule)?;
    }
    Ok(envelope.rules)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn evaluates_priority_rules_and_falls_back_to_default_categories() {
        let root = PathBuf::from("C:\\Users\\Demo\\Downloads");
        let rules = vec![
            RoutingRule {
                id: "r2".to_owned(),
                name: "Big Archives".to_owned(),
                enabled: true,
                priority: 2,
                condition_type: RuleConditionType::Extension,
                pattern: ".iso,.zip".to_owned(),
                min_size_bytes: None,
                max_size_bytes: None,
                target_category: Category::Compressed,
                target_dir: "D:\\Archives".to_owned(),
                created_at: 1,
                updated_at: 1,
            },
            RoutingRule {
                id: "r1".to_owned(),
                name: "GitHub Releases".to_owned(),
                enabled: true,
                priority: 1,
                condition_type: RuleConditionType::Domain,
                pattern: "github.com".to_owned(),
                min_size_bytes: None,
                max_size_bytes: None,
                target_category: Category::Applications,
                target_dir: "D:\\GitHub".to_owned(),
                created_at: 2,
                updated_at: 2,
            },
        ];

        // Priority 1 domain rule wins over extension rule
        let gh = resolve_routing_target(
            &rules,
            &root,
            "https://objects.github.com/release.zip",
            "release.zip",
            Some(5000),
            Some("application/zip"),
        );
        assert_eq!(gh.matched_rule_id.as_deref(), Some("r1"));
        assert_eq!(gh.target_dir, "D:\\GitHub");

        // Fallback category resolution when no rule matches
        let doc = resolve_routing_target(
            &rules,
            &root,
            "https://example.com/spec.pdf",
            "spec.pdf",
            Some(1024),
            Some("application/pdf"),
        );
        assert_eq!(doc.matched_rule_id, None);
        assert_eq!(doc.category, Category::Documents);
        assert!(doc.target_dir.ends_with("Documents"));
    }

    #[test]
    fn export_import_rules_validates_regex_and_traversal() {
        let rules = vec![RoutingRule {
            id: "r1".to_owned(),
            name: "Video Regex".to_owned(),
            enabled: true,
            priority: 0,
            condition_type: RuleConditionType::UrlRegex,
            pattern: r"\.mp4$".to_owned(),
            min_size_bytes: None,
            max_size_bytes: None,
            target_category: Category::Media,
            target_dir: "D:\\Videos".to_owned(),
            created_at: 1,
            updated_at: 1,
        }];
        let json = export_rules_json(&rules).expect("export");
        assert_eq!(import_rules_json(&json).expect("import").len(), 1);

        let bad_json = json.replace(r"\\.mp4$", "[unclosed(");
        assert!(import_rules_json(&bad_json).is_err());

        let empty_pattern = RoutingRule {
            pattern: "   ".to_owned(),
            condition_type: RuleConditionType::Extension,
            ..rules[0].clone()
        };
        assert!(validate_routing_rule(&empty_pattern).is_err());

        let inverted_sizes = RoutingRule {
            condition_type: RuleConditionType::SizeRange,
            pattern: String::new(),
            min_size_bytes: Some(2048),
            max_size_bytes: Some(512),
            ..rules[0].clone()
        };
        assert!(validate_routing_rule(&inverted_sizes).is_err());
    }

    #[test]
    fn builtin_routing_rules_validate_and_match_common_files() {
        let builtins = default_builtin_routing_rules();
        assert!(builtins.len() >= 12);
        for rule in &builtins {
            validate_routing_rule(rule).expect("valid built-in routing rule");
        }
        let root = PathBuf::from("C:\\Users\\Demo\\Downloads");
        let zip = resolve_routing_target(
            &builtins,
            &root,
            "https://cdn.example.com/archive.7z",
            "archive.7z",
            Some(10_000),
            None,
        );
        assert_eq!(zip.category, Category::Compressed);
        assert_eq!(zip.matched_rule_id.as_deref(), Some("builtin-archives"));

        let iso = resolve_routing_target(
            &builtins,
            &root,
            "https://releases.ubuntu.com/ubuntu.iso",
            "ubuntu.iso",
            Some(4_000_000_000),
            None,
        );
        assert_eq!(iso.category, Category::Applications);
        assert_eq!(iso.matched_rule_id.as_deref(), Some("builtin-disk-images"));
    }
}
