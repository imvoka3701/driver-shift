//! Zero-LLM Deterministic Multi-Constraint Intent Command Parser (`< 1 ms`, 100% Offline, VI + EN).
//!
//! Powers the `Ctrl+K` Omnibar inside DriveShift v4.0: parses natural Vietnamese (both with
//! diacritics and ASCII-normalized) and English multi-constraint storage intents into strongly
//! typed actions with zero cloud calls, zero token costs, and zero hallucination risk:
//! - Goal Solver with Exclusions: `"trống 40gb ổ C trừ Steam, Adobe"`, `"free 30gb on C exclude riot"`
//! - Deep Disk X-Ray & Hidden/ADS: `"quét file ẩn ổ C"`, `"xray drive D"`, `"tìm ADS"`
//! - Perceptual Photo Dedup: `"tìm ảnh trùng trong Pictures"`, `"find similar photos"`
//! - Orphaned App Leftovers: `"dọn tàn dư app đã gỡ"`, `"clean app leftovers"`
//! - In-Place NTFS LZX Compactor: `"nén thư mục Genshin"`, `"compress Android SDK"`, `"nén LZX"`
//! - Game-Aware Native Relocator: `"chuyển game Valorant sang ổ D"`, `"move Riot games to E:"`
//! - Safe Caches, Smart Presets, BLAKE3 Duplicates, Survival Kit Vault, and Tray Guardian Rules.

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
        #[serde(default, rename = "excludeTerms")]
        exclude_terms: Vec<String>,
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
    ScanXray {
        #[serde(rename = "rootPath")]
        root_path: String,
        #[serde(rename = "focusHidden")]
        focus_hidden: bool,
        #[serde(rename = "summaryVi")]
        summary_vi: String,
        #[serde(rename = "summaryEn")]
        summary_en: String,
    },
    ScanSimilarPhotos {
        #[serde(rename = "rootPath")]
        root_path: Option<String>,
        #[serde(rename = "summaryVi")]
        summary_vi: String,
        #[serde(rename = "summaryEn")]
        summary_en: String,
    },
    ScanLeftovers {
        #[serde(rename = "summaryVi")]
        summary_vi: String,
        #[serde(rename = "summaryEn")]
        summary_en: String,
    },
    CompressFolder {
        #[serde(rename = "targetQuery")]
        target_query: Option<String>,
        #[serde(rename = "summaryVi")]
        summary_vi: String,
        #[serde(rename = "summaryEn")]
        summary_en: String,
    },
    OpenGameRelocator {
        #[serde(rename = "gameQuery")]
        game_query: Option<String>,
        #[serde(rename = "targetDrive")]
        target_drive: Option<String>,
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
    let (main_clause, exclude_terms) = split_exclusions(&norm);
    let source_drive = extract_requested_drive(&main_clause).unwrap_or_else(|| "C:".into());
    let strategy = detect_strategy(&main_clause);
    let parsed_bytes = extract_size_bytes(&main_clause);

    // 1. Reinstall Windows / Portable Vault / USB Relink
    if contains_any(
        &main_clause,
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
            &main_clause,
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
        &main_clause,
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

    // 3. Perceptual Photo & Visual Media Deduplicator (before generic duplicate scan!)
    if contains_any(
        &main_clause,
        &[
            "anh trung",
            "anh giong",
            "anh mo",
            "loc anh",
            "hinh trung",
            "similar photo",
            "duplicate photo",
            "photo dedup",
            "blurry photo",
            "anh chup man hinh",
            "screenshots",
        ],
    ) {
        let root_path = extract_folder_hint(raw, &main_clause);
        let loc_vi = root_path
            .as_deref()
            .map(|p| format!(" trong {p}"))
            .unwrap_or_default();
        let loc_en = root_path
            .as_deref()
            .map(|p| format!(" in {p}"))
            .unwrap_or_default();
        return ParsedIntent::ScanSimilarPhotos {
            root_path,
            summary_vi: format!("Quét lọc ảnh trùng / ảnh mờ / ảnh chụp màn hình{loc_vi}"),
            summary_en: format!("Scan similar, blurry & screenshot photos{loc_en}"),
        };
    }

    // 4. Deep Disk X-Ray, Hidden Files & NTFS ADS Inspector
    if contains_any(
        &main_clause,
        &[
            "file an",
            "tep an",
            "thu muc an",
            "hidden file",
            "hidden",
            "x-ray",
            "xray",
            "ntfs ads",
            "alternate data stream",
            "luong an",
            "quet file an",
        ],
    ) {
        let focus_hidden = contains_any(
            &main_clause,
            &["file an", "tep an", "thu muc an", "hidden", "ads", "luong an"],
        );
        let root_path = format!("{source_drive}\\");
        return ParsedIntent::ScanXray {
            root_path: root_path.clone(),
            focus_hidden,
            summary_vi: if focus_hidden {
                format!("Quét X-Ray tệp ẩn & NTFS ADS trên {root_path}")
            } else {
                format!("Phân tích X-Ray chuyên sâu phân loại tệp trên {root_path}")
            },
            summary_en: if focus_hidden {
                format!("Run X-Ray hidden files & NTFS ADS scan on {root_path}")
            } else {
                format!("Run deep Disk X-Ray scan on {root_path}")
            },
        };
    }

    // 5. Orphaned App Leftover Hunter
    if contains_any(
        &main_clause,
        &[
            "tan du",
            "app da go",
            "ung dung da go",
            "leftover",
            "orphaned",
            "rac appdata",
            "don appdata",
        ],
    ) {
        return ParsedIntent::ScanLeftovers {
            summary_vi: "Quét thư mục tàn dư ứng dụng đã gỡ trong AppData (Thùng rác)".into(),
            summary_en: "Scan orphaned AppData leftovers of uninstalled apps (Recycle Bin)".into(),
        };
    }

    // 6. In-Place NTFS WOF LZX / XPRESS Compression
    if contains_any(
        &main_clause,
        &[
            "nen thu muc",
            "nen lzx",
            "nen xpress",
            "nen wof",
            "nen ntfs",
            "nen game",
            "nen tai cho",
            "compress ",
            "compact ",
            "lzx",
        ],
    ) || main_clause.starts_with("nen ")
        || main_clause == "compress"
        || main_clause == "nen"
    {
        let target_query = extract_compress_target(raw);
        let suffix_vi = target_query
            .as_deref()
            .map(|q| format!(" ({q})"))
            .unwrap_or_default();
        let suffix_en = target_query
            .as_deref()
            .map(|q| format!(" ({q})"))
            .unwrap_or_default();
        return ParsedIntent::CompressFolder {
            target_query,
            summary_vi: format!("Mở công cụ nén trong suốt NTFS WOF LZX tại chỗ{suffix_vi}"),
            summary_en: format!("Open in-place NTFS WOF LZX compactor{suffix_en}"),
        };
    }

    // 7. Game-Aware Native Relocator (Riot / Valorant / LoL / Genshin / Steam / Epic)
    if contains_any(
        &main_clause,
        &[
            "chuyen game",
            "di chuyen game",
            "move game",
            "relocate game",
            "game relocator",
            "valorant",
            "lien minh",
            "league of legends",
            "tft",
            "genshin",
            "honkai",
            "star rail",
            "zenless",
            "hoyoverse",
            "riot game",
        ],
    ) {
        let target_drive = extract_target_drive(&main_clause);
        let game_query = extract_game_query(&main_clause);
        let game_label = game_query.as_deref().unwrap_or("Game").to_string();
        let dst_vi = target_drive
            .as_deref()
            .map(|d| format!(" sang ổ {d}"))
            .unwrap_or_default();
        let dst_en = target_drive
            .as_deref()
            .map(|d| format!(" to {d}"))
            .unwrap_or_default();
        return ParsedIntent::OpenGameRelocator {
            game_query,
            target_drive,
            summary_vi: format!(
                "Mở Game Relocator gốc (Riot/Steam/Epic/HoYo) — chuyển {game_label}{dst_vi}"
            ),
            summary_en: format!(
                "Open Native Game Relocator (Riot/Steam/Epic/HoYo) — move {game_label}{dst_en}"
            ),
        };
    }

    // 8. Duplicate File Scan (BLAKE3 / Hardlink)
    if contains_any(
        &main_clause,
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

    // 9. Explicit Goal-Based Free Space Target (supports multi-constraint exclusions!)
    if let Some(bytes) = parsed_bytes {
        if bytes >= 50 * 1024 * 1024 {
            let gb_label = format_size_short(bytes);
            let excl_vi = if exclude_terms.is_empty() {
                String::new()
            } else {
                format!(" · trừ {}", exclude_terms.join(", "))
            };
            let excl_en = if exclude_terms.is_empty() {
                String::new()
            } else {
                format!(" · excluding {}", exclude_terms.join(", "))
            };
            return ParsedIntent::SolveGoal {
                target_bytes: bytes,
                source_drive: source_drive.clone(),
                strategy,
                exclude_terms,
                summary_vi: format!(
                    "Lập kế hoạch giải phóng {gb_label} trên ổ {source_drive} ({}){excl_vi}",
                    strategy_label_vi(strategy)
                ),
                summary_en: format!(
                    "Solve plan to free {gb_label} on {source_drive} ({}){excl_en}",
                    strategy_label_en(strategy)
                ),
            };
        }
    }

    // 10. Safe Cache Cleaner (without a specific GB target)
    if contains_any(
        &main_clause,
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

    // 11. Specific Ecosystem / App Presets
    if let Some((cat, label_vi, label_en)) = detect_preset_category(&main_clause) {
        return ParsedIntent::FilterPresets {
            category: Some(cat),
            query: None,
            summary_vi: format!("Lọc gợi ý chuyển nhóm {label_vi}"),
            summary_en: format!("Filter Smart Presets for {label_en}"),
        };
    }

    // 12. Generic "free space / giai phong" without numeric GB -> default 25 GB Balanced goal!
    if contains_any(
        &main_clause,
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
        let excl_vi = if exclude_terms.is_empty() {
            String::new()
        } else {
            format!(" · trừ {}", exclude_terms.join(", "))
        };
        let excl_en = if exclude_terms.is_empty() {
            String::new()
        } else {
            format!(" · excluding {}", exclude_terms.join(", "))
        };
        return ParsedIntent::SolveGoal {
            target_bytes: default_bytes,
            source_drive: source_drive.clone(),
            strategy,
            exclude_terms,
            summary_vi: format!("Lập kế hoạch giải phóng nhanh 25 GB trên ổ {source_drive}{excl_vi}"),
            summary_en: format!("Solve quick 25 GB cleanup plan on {source_drive}{excl_en}"),
        };
    }

    unknown_with_hints(raw)
}

/// Splits multi-constraint exclusions like `"trong 40gb o c tru steam, adobe"` into
/// `("trong 40gb o c", vec!["steam", "adobe"])`.
fn split_exclusions(norm: &str) -> (String, Vec<String>) {
    const MARKERS: &[&str] = &[
        " ngoai tru ",
        " khong tinh ",
        " khong xoa ",
        " bo qua ",
        " tru ",
        " excluding ",
        " exclude ",
        " except ",
        " without ",
        " skip ",
    ];
    let mut best: Option<(usize, usize)> = None;
    for marker in MARKERS {
        if let Some(pos) = norm.find(marker) {
            if best.map(|(p, _)| pos < p).unwrap_or(true) {
                best = Some((pos, marker.len()));
            }
        }
    }
    let Some((pos, len)) = best else {
        return (norm.to_string(), Vec::new());
    };
    let main = norm[..pos].trim().to_string();
    let tail = norm[pos + len..].trim();
    let mut terms = Vec::new();
    for chunk in tail.split([',', ';', '+', '/']) {
        for sub in chunk.split(" va ").flat_map(|s| s.split(" and ")) {
            let cleaned = sub
                .trim()
                .trim_start_matches("thu muc ")
                .trim_start_matches("folder ")
                .trim();
            if cleaned.len() >= 2 && !terms.iter().any(|t| t == cleaned) {
                terms.push(cleaned.to_string());
            }
        }
    }
    (main, terms)
}

fn extract_folder_hint(raw: &str, norm: &str) -> Option<String> {
    // Explicit Windows path like D:\Photos or C:\Users\...\Pictures
    for tok in raw.split_whitespace() {
        let cleaned = tok.trim_matches(['"', '\'', ',', ';']);
        if cleaned.len() >= 3
            && cleaned.as_bytes()[0].is_ascii_alphabetic()
            && cleaned.as_bytes()[1] == b':'
            && (cleaned.as_bytes()[2] == b'\\' || cleaned.as_bytes()[2] == b'/')
        {
            return Some(cleaned.replace('/', "\\"));
        }
    }
    if contains_any(norm, &["pictures", "thu vien anh", "hinh anh"]) {
        return Some("Pictures".into());
    }
    if contains_any(norm, &["downloads", "tai ve"]) {
        return Some("Downloads".into());
    }
    if contains_any(norm, &["desktop", "man hinh chinh"]) {
        return Some("Desktop".into());
    }
    None
}

fn extract_compress_target(raw: &str) -> Option<String> {
    let norm = fold_vietnamese_ascii(raw);
    const PREFIXES: &[&str] = &[
        "nen thu muc ",
        "nen folder ",
        "nen game ",
        "nen lzx ",
        "nen xpress ",
        "nen wof ",
        "nen ntfs ",
        "nen tai cho ",
        "nen ",
        "compress folder ",
        "compress ",
        "compact ",
    ];
    for p in PREFIXES {
        if let Some(byte_pos) = norm.find(p) {
            // Convert ASCII-folded byte offset into character offset (1:1 with `raw` Unicode chars!)
            let char_skip = norm[..byte_pos].chars().count() + p.chars().count();
            let rest: String = raw.chars().skip(char_skip).collect();
            let rest_clean = rest
                .trim()
                .trim_end_matches(" lzx")
                .trim_end_matches(" LZX")
                .trim();
            if !rest_clean.is_empty()
                && !matches!(
                    rest_clean.to_ascii_lowercase().as_str(),
                    "lzx" | "xpress" | "xpress8k" | "xpress16k" | "wof" | "ntfs"
                )
            {
                return Some(rest_clean.to_string());
            }
        }
    }
    None
}

fn extract_target_drive(norm: &str) -> Option<String> {
    for marker in ["sang ", "qua ", "den ", "to ", "into "] {
        if let Some(pos) = norm.find(marker) {
            if let Some(d) = extract_requested_drive(&norm[pos + marker.len()..]) {
                return Some(d);
            }
        }
    }
    None
}

fn extract_game_query(norm: &str) -> Option<String> {
    const KNOWN_GAMES: &[(&str, &str)] = &[
        ("valorant", "VALORANT"),
        ("lien minh", "League of Legends"),
        ("league of legends", "League of Legends"),
        ("lol", "League of Legends"),
        ("tft", "TFT"),
        ("genshin", "Genshin Impact"),
        ("honkai", "Honkai: Star Rail"),
        ("star rail", "Honkai: Star Rail"),
        ("zenless", "Zenless Zone Zero"),
        ("riot", "Riot Games"),
        ("steam", "Steam"),
        ("epic", "Epic Games"),
    ];
    for (needle, label) in KNOWN_GAMES {
        if norm.contains(needle) {
            return Some((*label).to_string());
        }
    }
    None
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
            "trống 40gb ổ C trừ Steam".into(),
            "chuyển game Valorant sang ổ D".into(),
            "quét file ẩn ổ C".into(),
            "tìm ảnh trùng trong Pictures".into(),
            "nén thư mục Genshin".into(),
            "dọn tàn dư app đã gỡ".into(),
        ],
        suggestions_en: vec![
            "free 40gb on C: exclude Steam".into(),
            "move game Valorant to D:".into(),
            "scan hidden files on C:".into(),
            "find similar photos in Pictures".into(),
            "compress Genshin folder".into(),
            "clean app leftovers".into(),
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
