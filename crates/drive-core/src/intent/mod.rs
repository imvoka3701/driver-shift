//! Zero-LLM Deterministic Intent Command Parser (`< 1 ms`, 100% Offline, VI + EN).
//!
//! Powers the `Ctrl+K` Omnibar inside DriveShift v3.0: parses natural Vietnamese (both with
//! diacritics and ASCII-normalized) and English storage intents into strongly typed actions
//! with zero cloud calls, zero token costs, and zero hallucination risk.

use serde::{Deserialize, Serialize};

use crate::presets::PresetCategory;
use crate::solver::SolveStrategy;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ParsedIntent {
    SolveGoal {
        #[serde(rename = "targetBytes")]
        target_bytes: u64,
        #[serde(rename = "sourceDrive")]
        source_drive: String,
        strategy: SolveStrategy,
        #[serde(rename = "summaryVi")]
        summary_vi: String,
        #[serde(rename = "summaryEn")]
        summary_en: String,
    },
    CleanCaches {
        #[serde(rename = "summaryVi")]
        summary_vi: String,
        #[serde(rename = "summaryEn")]
        summary_en: String,
    },
    FilterPresets {
        category: Option<PresetCategory>,
        query: Option<String>,
        #[serde(rename = "summaryVi")]
        summary_vi: String,
        #[serde(rename = "summaryEn")]
        summary_en: String,
    },
    ScanDuplicates {
        #[serde(rename = "minSizeMb")]
        min_size_mb: u64,
        #[serde(rename = "summaryVi")]
        summary_vi: String,
        #[serde(rename = "summaryEn")]
        summary_en: String,
    },
    InspectVault {
        #[serde(rename = "reattachMode")]
        reattach_mode: bool,
        #[serde(rename = "summaryVi")]
        summary_vi: String,
        #[serde(rename = "summaryEn")]
        summary_en: String,
    },
    OpenRules {
        #[serde(rename = "summaryVi")]
        summary_vi: String,
        #[serde(rename = "summaryEn")]
        summary_en: String,
    },
    Unknown {
        raw: String,
        #[serde(rename = "suggestionsVi")]
        suggestions_vi: Vec<String>,
        #[serde(rename = "suggestionsEn")]
        suggestions_en: Vec<String>,
    },
}

/// Parses a natural Vietnamese or English storage command into a deterministic `ParsedIntent`.
pub fn parse_command_intent(input: &str) -> ParsedIntent {
    let raw = input.trim();
    if raw.is_empty() {
        return unknown_with_hints(raw);
    }

    let norm = fold_vietnamese_ascii(raw);
    let source_drive = extract_requested_drive(&norm).unwrap_or_else(|| "C:".into());
    let strategy = detect_strategy(&norm);
    let parsed_bytes = extract_size_bytes(&norm);

    // 1. Reinstall Windows / Portable Vault / USB Relink
    if contains_any(
        &norm,
        &[
            "cai lai win",
            "reinstall",
            "survival",
            "portable vault",
            "reattach",
            "gan lai kho",
            "noi lai",
            "relink",
            "usb",
            "vault",
            "kho lien ket",
            "hoan tac",
            "restore",
        ],
    ) {
        let reattach_mode = contains_any(
            &norm,
            &[
                "cai lai",
                "reinstall",
                "survival",
                "reattach",
                "gan lai",
                "noi lai",
                "relink",
                "usb",
            ],
        );
        return ParsedIntent::InspectVault {
            reattach_mode,
            summary_vi: if reattach_mode {
                "Mở Bộ cứu hộ cài lại Windows & Tự nối lại Vault".into()
            } else {
                "Mở Kho liên kết (Vault) & kiểm tra Link Health".into()
            },
            summary_en: if reattach_mode {
                "Open Reinstall Survival Kit & USB Auto-Relink".into()
            } else {
                "Open Link Vault & verify Link Health".into()
            },
        };
    }

    // 2. Autopilot Rules / Tray Guardian
    if contains_any(
        &norm,
        &[
            "luat tu dong",
            "autopilot rule",
            "rules",
            "guardian",
            "tray",
            "chay ngam",
            "tu dong canh",
            "khay he thong",
        ],
    ) {
        return ParsedIntent::OpenRules {
            summary_vi: "Mở Luật Autopilot & System Tray Guardian".into(),
            summary_en: "Open Autopilot Rules & System Tray Guardian".into(),
        };
    }

    // 3. Duplicate File Scan (BLAKE3 / Hardlink)
    if contains_any(
        &norm,
        &[
            "file trung",
            "tep trung",
            "trung lap",
            "duplicate",
            "dedup",
            "hardlink",
            "gop file",
            "gop tep",
        ],
    ) {
        let min_size_mb = parsed_bytes
            .map(|b| (b / (1024 * 1024)).clamp(1, 2048))
            .unwrap_or(5);
        return ParsedIntent::ScanDuplicates {
            min_size_mb,
            summary_vi: format!("Quét tệp trùng lặp BLAKE3 (từ {min_size_mb} MB)"),
            summary_en: format!("Scan BLAKE3 duplicates (min {min_size_mb} MB)"),
        };
    }

    // 4. Explicit Goal-Based Free Space Target (e.g. "trống 30gb", "free 50gb c:", "giai phong 20 gb")
    if let Some(bytes) = parsed_bytes {
        if bytes >= 50 * 1024 * 1024 {
            let gb_label = format_size_short(bytes);
            return ParsedIntent::SolveGoal {
                target_bytes: bytes,
                source_drive: source_drive.clone(),
                strategy,
                summary_vi: format!(
                    "Lập kế hoạch giải phóng {gb_label} trên ổ {source_drive} ({})",
                    strategy_label_vi(strategy)
                ),
                summary_en: format!(
                    "Solve plan to free {gb_label} on {source_drive} ({})",
                    strategy_label_en(strategy)
                ),
            };
        }
    }

    // 5. Safe Cache Cleaner (without a specific GB target)
    if contains_any(
        &norm,
        &[
            "don rac",
            "don cache",
            "xoa cache",
            "clean cache",
            "clean temp",
            "shader",
            "crashdump",
            "thumbcache",
            "rac tam",
            "bo dem",
        ],
    ) {
        return ParsedIntent::CleanCaches {
            summary_vi: "Quét & dọn bộ đệm tái tạo an toàn (đưa vào Thùng rác)".into(),
            summary_en: "Scan & clean reconstructible safe caches (via Recycle Bin)".into(),
        };
    }

    // 6. Specific Ecosystem / App Presets
    if let Some((cat, label_vi, label_en)) = detect_preset_category(&norm) {
        return ParsedIntent::FilterPresets {
            category: Some(cat),
            query: None,
            summary_vi: format!("Lọc gợi ý chuyển nhóm {label_vi}"),
            summary_en: format!("Filter Smart Presets for {label_en}"),
        };
    }

    // 7. Generic "free space / giai phong" without a numeric GB -> default 25 GB Balanced goal!
    if contains_any(
        &norm,
        &[
            "giai phong",
            "trong o",
            "day o",
            "free space",
            "free up",
            "optimize",
            "toi uu o",
        ],
    ) {
        let default_bytes = 25 * 1024 * 1024 * 1024;
        return ParsedIntent::SolveGoal {
            target_bytes: default_bytes,
            source_drive: source_drive.clone(),
            strategy,
            summary_vi: format!("Lập kế hoạch giải phóng nhanh 25 GB trên ổ {source_drive}"),
            summary_en: format!("Solve quick 25 GB cleanup plan on {source_drive}"),
        };
    }

    unknown_with_hints(raw)
}

fn detect_preset_category(norm: &str) -> Option<(PresetCategory, &'static str, &'static str)> {
    if contains_any(norm, &["ollama", "huggingface", "lm studio", "ai model", "model ai", "llm", "comfy"]) {
        return Some((PresetCategory::AiModels, "AI Models", "AI Models"));
    }
    if contains_any(norm, &["steam", "epic", "riot", "game", "tro choi"]) {
        return Some((PresetCategory::Games, "Game Launchers", "Games"));
    }
    if contains_any(norm, &["wsl", "docker", "vhdx", "ubuntu"]) {
        return Some((PresetCategory::WslDocker, "WSL2 & Docker", "WSL2 & Docker"));
    }
    if contains_any(norm, &["iphone", "ipad", "itunes", "apple backup", "sao luu dien thoai"]) {
        return Some((PresetCategory::MobileBackup, "iPhone / iPad Backup", "iPhone Backups"));
    }
    if contains_any(norm, &["adobe", "capcut", "blender", "premiere", "davinci", "dung phim"]) {
        return Some((PresetCategory::Creative, "Dựng phim & 3D", "Creative & 3D"));
    }
    if contains_any(norm, &["android", "gradle", "cargo", "nuget", "npm", "dev", "sdk", "lap trinh"]) {
        return Some((PresetCategory::Developer, "Lập trình & SDK", "Developer & SDK"));
    }
    if contains_any(norm, &["zalo", "telegram", "discord", "nhan tin"]) {
        return Some((PresetCategory::Messaging, "Ứng dụng nhắn tin", "Messaging"));
    }
    if contains_any(norm, &["downloads", "videos", "documents", "tai ve"]) {
        return Some((PresetCategory::KnownFolder, "Thư mục Windows", "Known Folders"));
    }
    None
}

fn detect_strategy(norm: &str) -> SolveStrategy {
    if contains_any(norm, &["toi da", "maximum", "max", "het co", "tat ca"]) {
        SolveStrategy::Maximum
    } else if contains_any(norm, &["an toan nhat", "conservative", "nhe nhang", "chi rac"]) {
        SolveStrategy::Conservative
    } else {
        SolveStrategy::Balanced
    }
}

fn extract_requested_drive(norm: &str) -> Option<String> {
    let bytes = norm.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i].is_ascii_alphabetic() {
            let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let has_colon = i + 1 < bytes.len() && bytes[i + 1] == b':';
            if prev_ok && has_colon {
                return Some(format!("{}:", (bytes[i] as char).to_ascii_uppercase()));
            }
        }
    }
    // Also match Vietnamese "o c", "o d", "drive c"
    let tokens: Vec<&str> = norm.split_whitespace().collect();
    for pair in tokens.windows(2) {
        if (pair[0] == "o" || pair[0] == "drive")
            && pair[1].len() == 1
            && pair[1].as_bytes()[0].is_ascii_alphabetic()
        {
            return Some(format!("{}:", pair[1].to_ascii_uppercase()));
        }
    }
    None
}

fn extract_size_bytes(norm: &str) -> Option<u64> {
    let chars: Vec<char> = norm.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let start = i;
            let mut has_dot = false;
            while i < chars.len()
                && (chars[i].is_ascii_digit() || (!has_dot && (chars[i] == '.' || chars[i] == ',')))
            {
                if chars[i] == '.' || chars[i] == ',' {
                    has_dot = true;
                }
                i += 1;
            }
            let num_str: String = chars[start..i]
                .iter()
                .map(|&c| if c == ',' { '.' } else { c })
                .collect();
            let mut j = i;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            let unit_start = j;
            while j < chars.len() && chars[j].is_ascii_alphabetic() {
                j += 1;
            }
            let unit: String = chars[unit_start..j].iter().collect();
            if let Ok(val) = num_str.parse::<f64>() {
                if val > 0.0 {
                    let mult: Option<f64> = match unit.as_str() {
                        "gb" | "g" | "gib" => Some(1024.0 * 1024.0 * 1024.0),
                        "mb" | "m" | "mib" => Some(1024.0 * 1024.0),
                        "tb" | "t" | "tib" => Some(1024.0 * 1024.0 * 1024.0 * 1024.0),
                        _ => None,
                    };
                    if let Some(m) = mult {
                        return Some((val * m) as u64);
                    }
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| haystack.contains(n))
}

fn strategy_label_vi(s: SolveStrategy) -> &'static str {
    match s {
        SolveStrategy::Conservative => "Bảo thủ",
        SolveStrategy::Balanced => "Cân bằng",
        SolveStrategy::Maximum => "Tối đa",
    }
}

fn strategy_label_en(s: SolveStrategy) -> &'static str {
    match s {
        SolveStrategy::Conservative => "Conservative",
        SolveStrategy::Balanced => "Balanced",
        SolveStrategy::Maximum => "Maximum",
    }
}

fn format_size_short(bytes: u64) -> String {
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{:.0} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn unknown_with_hints(raw: &str) -> ParsedIntent {
    ParsedIntent::Unknown {
        raw: raw.to_string(),
        suggestions_vi: vec![
            "trống 30gb ổ C".into(),
            "dọn cache gpu".into(),
            "chuyển game".into(),
            "tìm file trùng > 20mb".into(),
            "khôi phục sau cài lại win".into(),
        ],
        suggestions_en: vec![
            "free 30gb on C:".into(),
            "clean safe caches".into(),
            "move ai models".into(),
            "find duplicates > 20mb".into(),
            "reinstall survival kit".into(),
        ],
    }
}

/// Folds Vietnamese Unicode characters into clean lowercase ASCII for zero-latency fuzzy matching.
pub fn fold_vietnamese_ascii(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ấ' | 'ầ'
            | 'ẩ' | 'ẫ' | 'ậ' | 'Á' | 'À' | 'Ả' | 'Ã' | 'Ạ' | 'Ă' | 'Ắ' | 'Ằ' | 'Ẳ' | 'Ẵ' | 'Ặ'
            | 'Â' | 'Ấ' | 'Ầ' | 'Ẩ' | 'Ẫ' | 'Ậ' => 'a',
            'đ' | 'Đ' => 'd',
            'é' | 'è' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ' | 'É' | 'È' | 'Ẻ'
            | 'Ẽ' | 'Ẹ' | 'Ê' | 'Ế' | 'Ề' | 'Ể' | 'Ễ' | 'Ệ' => 'e',
            'í' | 'ì' | 'ỉ' | 'ĩ' | 'ị' | 'Í' | 'Ì' | 'Ỉ' | 'Ĩ' | 'Ị' => 'i',
            'ó' | 'ò' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ớ' | 'ờ'
            | 'ở' | 'ỡ' | 'ợ' | 'Ó' | 'Ò' | 'Ỏ' | 'Õ' | 'Ọ' | 'Ô' | 'Ố' | 'Ồ' | 'Ổ' | 'Ỗ' | 'Ộ'
            | 'Ơ' | 'Ớ' | 'Ờ' | 'Ở' | 'Ỡ' | 'Ợ' => 'o',
            'ú' | 'ù' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' | 'Ú' | 'Ù' | 'Ủ'
            | 'Ũ' | 'Ụ' | 'Ư' | 'Ứ' | 'Ừ' | 'Ử' | 'Ữ' | 'Ự' => 'u',
            'ý' | 'ỳ' | 'ỷ' | 'ỹ' | 'ỵ' | 'Ý' | 'Ỳ' | 'Ỷ' | 'Ỹ' | 'Ỵ' => 'y',
            other => other.to_ascii_lowercase(),
        })
        .collect()
}
