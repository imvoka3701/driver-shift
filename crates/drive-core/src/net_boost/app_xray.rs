//! Per-App Network X-Ray & Active Game Detector (100% Pure Rust, Win32 IPHelper, `asInvoker`).
//!
//! Reads live IPv4 TCP (`GetExtendedTcpTable`) & UDP (`GetExtendedUdpTable`) socket tables mapped
//! to process PIDs, names, executable paths, and per-process Win32 I/O counters so gamers can see
//! which background apps are consuming network sockets/bandwidth while playing Valorant, LoL, or CS2.

use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use windows::core::PWSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID,
    MIB_UDPROW_OWNER_PID, MIB_UDPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
};
use windows::Win32::Networking::WinSock::AF_INET;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetProcessIoCounters, OpenProcess, QueryFullProcessImageNameW, IO_COUNTERS, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AppNetCategory {
    ActiveGame,
    AntiCheatProtected,
    BackgroundBandwidthHog,
    VoiceChat,
    Browser,
    SystemProtected,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppNetworkEntry {
    pub pid: u32,
    pub process_name: String,
    pub exe_path: Option<String>,
    pub category: AppNetCategory,
    pub tcp_established_count: usize,
    pub tcp_total_count: usize,
    pub udp_socket_count: usize,
    pub io_total_bytes: u64,
    pub remote_endpoints: Vec<String>,
    pub can_throttle_ecoqos: bool,
    pub note_vi: String,
    pub note_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedGameProcess {
    pub pid: u32,
    pub process_name: String,
    pub game_label: String,
    pub tcp_connections: usize,
    pub udp_sockets: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppNetworkXrayReport {
    pub apps: Vec<AppNetworkEntry>,
    pub detected_games: Vec<DetectedGameProcess>,
    pub background_hog_count: usize,
    pub total_tcp_established: usize,
    pub total_udp_sockets: usize,
    pub sampled_at: String,
}

/// Known competitive game executables (NEVER throttled, prioritized by DSCP 46 QoS).
pub const KNOWN_GAME_EXES: &[(&str, &str)] = &[
    ("valorant-win64-shipping.exe", "Valorant"),
    ("valorant.exe", "Valorant"),
    ("league of legends.exe", "League of Legends"),
    ("cs2.exe", "Counter-Strike 2"),
    ("dota2.exe", "Dota 2"),
    ("r5apex.exe", "Apex Legends"),
    ("tslgame.exe", "PUBG"),
    ("overwatch.exe", "Overwatch 2"),
    ("fortniteclient-win64-shipping.exe", "Fortnite"),
    ("naraka.exe", "Naraka: Bladepoint"),
    ("deadlock.exe", "Deadlock"),
];

/// Anti-cheat & system-critical processes that MUST NEVER be throttled, suspended, or touched.
pub const NEVER_THROTTLE_EXES: &[&str] = &[
    "vgc.exe",
    "vgtray.exe",
    "riotclientservices.exe",
    "easyanticheat.exe",
    "easyanticheat_eos.exe",
    "battleye.exe",
    "bedaisy.exe",
    "faceitclient.exe",
    "system",
    "idle",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "dwm.exe",
    "explorer.exe",
    "audiodg.exe",
    "nvcontainer.exe",
    "amdrsserv.exe",
    "msmpeng.exe",
    "securityhealthservice.exe",
    "warp-svc.exe",
    "driveshift-app.exe",
    "driveshift-watchdog.exe",
];

/// Background downloaders, cloud sync & updaters notorious for causing Valorant/LoL/CS2 ping spikes.
pub const BACKGROUND_BANDWIDTH_HOG_EXES: &[&str] = &[
    "onedrive.exe",
    "onedrivestandaloneupdater.exe",
    "tiworker.exe",
    "mousocoreworker.exe",
    "usoclient.exe",
    "trustedinstaller.exe",
    "googleupdate.exe",
    "microsoftedgeupdate.exe",
    "dropbox.exe",
    "googledrivefs.exe",
    "creative cloud.exe",
    "cclibrary.exe",
    "adobedesktopservice.exe",
    "steamwebhelper.exe",
    "epicgameslauncher.exe",
    "epicwebhelper.exe",
    "battle.net.exe",
    "agent.exe",
    "qbittorrent.exe",
    "utorrent.exe",
    "bittorrent.exe",
    "idman.exe",
    "jdownloader2.exe",
    "zalo.exe",
    "telegram.exe",
];

const VOICE_CHAT_EXES: &[&str] = &["discord.exe", "zoom.exe", "ms-teams.exe", "teams.exe", "ts3client_win64.exe"];
const BROWSER_EXES: &[&str] = &["chrome.exe", "msedge.exe", "brave.exe", "browser.exe", "firefox.exe", "opera.exe", "vivaldi.exe"];

pub fn classify_app_network_category(process_name: &str, pid: u32) -> (AppNetCategory, Option<&'static str>) {
    if pid <= 4 || pid == std::process::id() {
        return (AppNetCategory::SystemProtected, None);
    }
    let lower = process_name.to_ascii_lowercase();
    if let Some(&(_, label)) = KNOWN_GAME_EXES.iter().find(|&&(exe, _)| exe == lower) {
        return (AppNetCategory::ActiveGame, Some(label));
    }
    if lower.contains("vgc")
        || lower.contains("vgtray")
        || lower.contains("anticheat")
        || lower.contains("battleye")
        || lower.contains("faceit")
    {
        return (AppNetCategory::AntiCheatProtected, None);
    }
    if NEVER_THROTTLE_EXES.contains(&lower.as_str()) {
        return (AppNetCategory::SystemProtected, None);
    }
    if BACKGROUND_BANDWIDTH_HOG_EXES.contains(&lower.as_str()) {
        return (AppNetCategory::BackgroundBandwidthHog, None);
    }
    if VOICE_CHAT_EXES.contains(&lower.as_str()) {
        return (AppNetCategory::VoiceChat, None);
    }
    if BROWSER_EXES.contains(&lower.as_str()) {
        return (AppNetCategory::Browser, None);
    }
    (AppNetCategory::Other, None)
}

fn enumerate_process_names() -> HashMap<u32, String> {
    let mut map = HashMap::new();
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return map;
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
        loop {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            map.insert(entry.th32ProcessID, name);
            if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                break;
            }
        }
    }
    let _ = unsafe { CloseHandle(snap) };
    map
}

fn query_process_exe_and_io(pid: u32) -> (Option<String>, u64) {
    if pid <= 4 {
        return (None, 0);
    }
    let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return (None, 0);
    };

    let mut path_buf = vec![0u16; 1024];
    let mut len = path_buf.len() as u32;
    let exe_path = if unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(path_buf.as_mut_ptr()),
            &mut len,
        )
    }
    .is_ok()
    {
        Some(String::from_utf16_lossy(&path_buf[..len as usize]))
    } else {
        None
    };

    let mut io = IO_COUNTERS::default();
    let io_total = if unsafe { GetProcessIoCounters(handle, &mut io) }.is_ok() {
        io.ReadTransferCount
            .saturating_add(io.WriteTransferCount)
            .saturating_add(io.OtherTransferCount)
    } else {
        0
    };

    let _ = unsafe { CloseHandle(handle) };
    (exe_path, io_total)
}

#[derive(Default)]
struct PidNetAgg {
    tcp_estab: usize,
    tcp_total: usize,
    udp_count: usize,
    remotes: HashSet<String>,
}

fn collect_ipv4_tcp_table(agg: &mut HashMap<u32, PidNetAgg>) -> usize {
    let mut size: u32 = 0;
    let _ = unsafe {
        GetExtendedTcpTable(
            None,
            &mut size,
            false,
            AF_INET.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        )
    };
    if size == 0 {
        return 0;
    }
    let mut buf = vec![0u8; (size as usize) + 1024];
    let mut actual_size = buf.len() as u32;
    let ret = unsafe {
        GetExtendedTcpTable(
            Some(buf.as_mut_ptr() as *mut _),
            &mut actual_size,
            false,
            AF_INET.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        )
    };
    if ret != 0 {
        return 0;
    }

    let table = unsafe { &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID) };
    let num_entries = table.dwNumEntries as usize;
    let rows_ptr = table.table.as_ptr();
    let max_possible = (buf.len().saturating_sub(4)) / std::mem::size_of::<MIB_TCPROW_OWNER_PID>();
    let count = num_entries.min(max_possible);
    let mut total_estab = 0usize;

    for i in 0..count {
        let row = unsafe { *rows_ptr.add(i) };
        let pid = row.dwOwningPid;
        let entry = agg.entry(pid).or_default();
        entry.tcp_total += 1;
        // MIB_TCP_STATE_ESTAB == 5
        if row.dwState == 5 {
            entry.tcp_estab += 1;
            total_estab += 1;
            let remote_ip = Ipv4Addr::from(row.dwRemoteAddr.to_ne_bytes());
            let remote_port = u16::from_be((row.dwRemotePort & 0xFFFF) as u16);
            if !remote_ip.is_loopback() && !remote_ip.is_unspecified() && entry.remotes.len() < 8 {
                entry.remotes.insert(format!("{remote_ip}:{remote_port}"));
            }
        }
    }
    total_estab
}

fn collect_ipv4_udp_table(agg: &mut HashMap<u32, PidNetAgg>) -> usize {
    let mut size: u32 = 0;
    let _ = unsafe {
        GetExtendedUdpTable(
            None,
            &mut size,
            false,
            AF_INET.0 as u32,
            UDP_TABLE_OWNER_PID,
            0,
        )
    };
    if size == 0 {
        return 0;
    }
    let mut buf = vec![0u8; (size as usize) + 1024];
    let mut actual_size = buf.len() as u32;
    let ret = unsafe {
        GetExtendedUdpTable(
            Some(buf.as_mut_ptr() as *mut _),
            &mut actual_size,
            false,
            AF_INET.0 as u32,
            UDP_TABLE_OWNER_PID,
            0,
        )
    };
    if ret != 0 {
        return 0;
    }

    let table = unsafe { &*(buf.as_ptr() as *const MIB_UDPTABLE_OWNER_PID) };
    let num_entries = table.dwNumEntries as usize;
    let rows_ptr = table.table.as_ptr();
    let max_possible = (buf.len().saturating_sub(4)) / std::mem::size_of::<MIB_UDPROW_OWNER_PID>();
    let count = num_entries.min(max_possible);

    for i in 0..count {
        let row = unsafe { *rows_ptr.add(i) };
        let entry = agg.entry(row.dwOwningPid).or_default();
        entry.udp_count += 1;
    }
    count
}

/// Samples live per-app network sockets (TCP + UDP) and detects active games & bandwidth hogs.
pub fn sample_app_network_xray() -> AppNetworkXrayReport {
    let proc_names = enumerate_process_names();
    let mut agg: HashMap<u32, PidNetAgg> = HashMap::new();
    let total_tcp_established = collect_ipv4_tcp_table(&mut agg);
    let total_udp_sockets = collect_ipv4_udp_table(&mut agg);

    let mut apps = Vec::new();
    let mut detected_games = Vec::new();
    let mut background_hog_count = 0usize;

    for (pid, stats) in agg {
        if stats.tcp_estab == 0 && stats.udp_count == 0 {
            continue;
        }
        let process_name = proc_names
            .get(&pid)
            .cloned()
            .unwrap_or_else(|| format!("PID {pid}"));
        let (category, game_label) = classify_app_network_category(&process_name, pid);
        let (exe_path, io_total_bytes) = query_process_exe_and_io(pid);

        if let Some(label) = game_label {
            detected_games.push(DetectedGameProcess {
                pid,
                process_name: process_name.clone(),
                game_label: label.into(),
                tcp_connections: stats.tcp_estab,
                udp_sockets: stats.udp_count,
            });
        }
        if category == AppNetCategory::BackgroundBandwidthHog {
            background_hog_count += 1;
        }

        let can_throttle_ecoqos = matches!(
            category,
            AppNetCategory::BackgroundBandwidthHog | AppNetCategory::Browser | AppNetCategory::Other
        );

        let (note_vi, note_en) = match category {
            AppNetCategory::ActiveGame => (
                "Game đang chạy — được ưu tiên tuyệt đối (DSCP 46), không bao giờ bóp tải.",
                "Active game — strictly prioritized (DSCP 46), never throttled.",
            ),
            AppNetCategory::AntiCheatProtected => (
                "Anti-Cheat bảo vệ cứng — tuyệt đối không can thiệp tiến trình.",
                "Protected Anti-Cheat — strictly untouched.",
            ),
            AppNetCategory::BackgroundBandwidthHog => (
                "Ứng dụng nền dễ gây nhảy ping (Ping Spike) — khuyên hạ tải EcoQoS khi chơi game.",
                "Background sync/updater prone to causing ping spikes — recommended to throttle in-game.",
            ),
            AppNetCategory::VoiceChat => (
                "Ứng dụng đàm thoại (Voice/Call) — giữ mượt, không hạ tải mặc định.",
                "Voice/call app — kept smooth by default.",
            ),
            AppNetCategory::Browser => (
                "Trình duyệt web — có thể hạ tải EcoQoS khi vào trận game.",
                "Web browser — optional EcoQoS throttle during matches.",
            ),
            AppNetCategory::SystemProtected => (
                "Tiến trình hệ thống Windows được bảo vệ.",
                "Protected Windows system process.",
            ),
            AppNetCategory::Other => (
                "Ứng dụng đang mở kết nối mạng.",
                "Application with active network sockets.",
            ),
        };

        let mut remotes: Vec<String> = stats.remotes.into_iter().collect();
        remotes.sort();
        remotes.truncate(5);

        apps.push(AppNetworkEntry {
            pid,
            process_name,
            exe_path,
            category,
            tcp_established_count: stats.tcp_estab,
            tcp_total_count: stats.tcp_total,
            udp_socket_count: stats.udp_count,
            io_total_bytes,
            remote_endpoints: remotes,
            can_throttle_ecoqos,
            note_vi: note_vi.into(),
            note_en: note_en.into(),
        });
    }

    // Sort: ActiveGame first, then BackgroundBandwidthHog, then by active sockets desc
    apps.sort_by_key(|a| {
        let rank = match a.category {
            AppNetCategory::ActiveGame => 0u8,
            AppNetCategory::BackgroundBandwidthHog => 1,
            AppNetCategory::Browser => 2,
            AppNetCategory::VoiceChat => 3,
            AppNetCategory::Other => 4,
            AppNetCategory::AntiCheatProtected => 5,
            AppNetCategory::SystemProtected => 6,
        };
        (
            rank,
            std::cmp::Reverse(a.tcp_established_count + a.udp_socket_count),
        )
    });

    AppNetworkXrayReport {
        apps,
        detected_games,
        background_hog_count,
        total_tcp_established,
        total_udp_sockets,
        sampled_at: Utc::now().to_rfc3339(),
    }
}
