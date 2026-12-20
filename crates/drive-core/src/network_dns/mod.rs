//! Phase 5.4: DNS Guard, Real Latency Probe, Native `DnsFlushResolverCache` & DoH Presets.
//!
//! Pure-Rust replacement for *IObit DNS Protect*:
//! - Reads active network adapters & real DNS servers via Win32 `GetAdaptersAddresses`.
//! - Probes real HTTPS/DoH TCP RTT to Cloudflare (`1.1.1.1`), Google (`8.8.8.8`), and
//!   Quad9 (`9.9.9.9`) in parallel with strict 900 ms timeouts (zero admin required).
//! - Flushes the Windows DNS resolver cache directly via `dnsapi.dll!DnsFlushResolverCache`
//!   (`LOAD_LIBRARY_SEARCH_SYSTEM32`, zero PowerShell!).
//! - Applies clean DNS + Windows 11 DNS-over-HTTPS (DoH) presets with strict adapter
//!   allowlist validation (zero command injection) and graceful `asInvoker` `needs_admin` reporting.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::{DriveShiftError, Result};

/// D1 / G2 single-owner arbitration code when Anti-Ads Layer B owns system DNS.
pub const DNS_OWNED_BY_ANTIADS_CODE: &str = "DNS_OWNED_BY_ANTIADS";

static ANTIADS_OWNS_DNS: AtomicBool = AtomicBool::new(false);

/// Updates in-process DNS ownership lock held by Anti-Ads Layer B (D1).
pub fn set_antiads_owns_dns(owned: bool) {
    ANTIADS_OWNS_DNS.store(owned, Ordering::SeqCst);
}

/// Returns `true` when Anti-Ads Layer B owns system DNS (in-process lock or active WAL on disk).
pub fn is_antiads_owning_dns() -> bool {
    if ANTIADS_OWNS_DNS.load(Ordering::SeqCst) {
        return true;
    }
    let state_root = crate::antiads::config::resolve_antiads_dir();
    crate::antiads::dns_sinkhole::wal_path_for(&state_root).is_file()
}

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const IF_OPER_STATUS_UP: i32 = 1;
const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DnsPreset {
    Cloudflare,
    Google,
    Quad9,
    AutomaticDhcp,
}

impl DnsPreset {
    pub fn servers(&self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Cloudflare => (
                "1.1.1.1",
                "1.0.0.1",
                "https://cloudflare-dns.com/dns-query",
            ),
            Self::Google => ("8.8.8.8", "8.8.4.4", "https://dns.google/dns-query"),
            Self::Quad9 => (
                "9.9.9.9",
                "149.112.112.112",
                "https://dns.quad9.net/dns-query",
            ),
            Self::AutomaticDhcp => ("", "", ""),
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Cloudflare => "Cloudflare 1.1.1.1 (DoH)",
            Self::Google => "Google 8.8.8.8 (DoH)",
            Self::Quad9 => "Quad9 9.9.9.9 (DoH Security)",
            Self::AutomaticDhcp => "DHCP Tự động (Router / ISP)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DnsTrustLevel {
    TrustedPublic,
    LocalRouter,
    UnknownExternal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsServerInfo {
    pub address: String,
    pub trust_level: DnsTrustLevel,
    pub provider_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkAdapterDns {
    pub friendly_name: String,
    pub description: String,
    pub is_up: bool,
    pub dns_servers: Vec<DnsServerInfo>,
    pub has_suspicious_dns: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsProviderLatency {
    pub preset: DnsPreset,
    pub name: String,
    pub primary_ip: String,
    pub secondary_ip: String,
    pub doh_template: String,
    pub latency_ms: Option<u32>,
    pub reachable: bool,
    pub description_vi: String,
    pub description_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsStatusReport {
    pub adapters: Vec<NetworkAdapterDns>,
    pub providers: Vec<DnsProviderLatency>,
    pub any_suspicious_dns: bool,
    pub fastest_preset: Option<DnsPreset>,
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsFlushResult {
    pub flushed: bool,
    pub duration_ms: u64,
    pub message_vi: String,
    pub message_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsApplyResult {
    pub adapter_name: String,
    pub preset: DnsPreset,
    pub applied: bool,
    pub doh_configured: bool,
    pub needs_admin: bool,
    pub message_vi: String,
    pub message_en: String,
    pub manual_command: Option<String>,
}

/// Classifies an IP address into Trusted Public DNS, Local/LAN Router DNS, or Unknown External DNS.
pub fn classify_dns_ip(addr: &str) -> DnsServerInfo {
    let trimmed = addr.trim();
    match trimmed {
        "1.1.1.1" | "1.0.0.1" | "1.1.1.2" | "1.0.0.2" | "1.1.1.3" | "1.0.0.3"
        | "2606:4700:4700::1111" | "2606:4700:4700::1001" => DnsServerInfo {
            address: trimmed.into(),
            trust_level: DnsTrustLevel::TrustedPublic,
            provider_label: "Cloudflare DNS".into(),
        },
        "8.8.8.8" | "8.8.4.4" | "2001:4860:4860::8888" | "2001:4860:4860::8844" => DnsServerInfo {
            address: trimmed.into(),
            trust_level: DnsTrustLevel::TrustedPublic,
            provider_label: "Google Public DNS".into(),
        },
        "9.9.9.9" | "149.112.112.112" | "9.9.9.11" | "2620:fe::fe" | "2620:fe::9" => {
            DnsServerInfo {
                address: trimmed.into(),
                trust_level: DnsTrustLevel::TrustedPublic,
                provider_label: "Quad9 Security DNS".into(),
            }
        }
        "94.140.14.14" | "94.140.15.15" => DnsServerInfo {
            address: trimmed.into(),
            trust_level: DnsTrustLevel::TrustedPublic,
            provider_label: "AdGuard DNS".into(),
        },
        "208.67.222.222" | "208.67.220.220" => DnsServerInfo {
            address: trimmed.into(),
            trust_level: DnsTrustLevel::TrustedPublic,
            provider_label: "Cisco OpenDNS".into(),
        },
        _ => {
            if is_local_or_private_dns(trimmed) {
                DnsServerInfo {
                    address: trimmed.into(),
                    trust_level: DnsTrustLevel::LocalRouter,
                    provider_label: "Router LAN / ISP nội bộ".into(),
                }
            } else {
                DnsServerInfo {
                    address: trimmed.into(),
                    trust_level: DnsTrustLevel::UnknownExternal,
                    provider_label: "DNS bên ngoài chưa rõ nguồn".into(),
                }
            }
        }
    }
}

fn is_local_or_private_dns(addr: &str) -> bool {
    let Ok(ip) = addr.parse::<IpAddr>() else {
        return false;
    };
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                // CGNAT 100.64.0.0/10 (common for ISP/Tailscale/Warp DNS)
                || (o[0] == 100 && (o[1] & 0xC0) == 64)
        }
        IpAddr::V6(v6) => {
            let segs = v6.segments();
            v6.is_loopback()
                || (segs[0] & 0xfe00) == 0xfc00 // ULA fc00::/7
                || (segs[0] & 0xffc0) == 0xfe80 // Link-local fe80::/10
                || (segs[0] == 0xfec0 && segs[1] == 0 && segs[2] == 0 && segs[3] == 0xffff) // Windows auto site-local DNS
        }
    }
}

/// Inspects active network adapters' DNS configuration and runs parallel real latency probes
/// against Cloudflare, Google, and Quad9 DoH endpoints.
pub fn inspect_dns_status() -> Result<DnsStatusReport> {
    let adapters = enumerate_active_adapters_dns()?;
    let any_suspicious_dns = adapters.iter().any(|a| a.has_suspicious_dns);

    let specs = [
        (
            DnsPreset::Cloudflare,
            "Cloudflare 1.1.1.1",
            "1.1.1.1",
            "1.0.0.1",
            "https://cloudflare-dns.com/dns-query",
            "Tốc độ phân giải nhanh nhất toàn cầu, mã hóa DNS-over-HTTPS chống nghe lén.",
            "Fastest global resolver with encrypted DNS-over-HTTPS privacy.",
        ),
        (
            DnsPreset::Google,
            "Google 8.8.8.8",
            "8.8.8.8",
            "8.8.4.4",
            "https://dns.google/dns-query",
            "Ổn định cao tại Việt Nam, tương thích tốt với mọi ISP và nền tảng game.",
            "High uptime and broad ISP compatibility with native DoH support.",
        ),
        (
            DnsPreset::Quad9,
            "Quad9 9.9.9.9",
            "9.9.9.9",
            "149.112.112.112",
            "https://dns.quad9.net/dns-query",
            "Tự động chặn tên miền mã độc, lừa đảo (phishing) ngay ở tầng phân giải DNS.",
            "Blocks known malware and phishing domains directly at DNS resolution.",
        ),
    ];

    let providers: Vec<DnsProviderLatency> = std::thread::scope(|s| {
        let handles: Vec<_> = specs
            .iter()
            .map(|spec| {
                s.spawn(move || {
                    let ip_v4: Ipv4Addr = spec.2.parse().unwrap_or(Ipv4Addr::new(1, 1, 1, 1));
                    let latency_ms = probe_doh_tcp_latency(ip_v4, 443, Duration::from_millis(900));
                    DnsProviderLatency {
                        preset: spec.0,
                        name: spec.1.into(),
                        primary_ip: spec.2.into(),
                        secondary_ip: spec.3.into(),
                        doh_template: spec.4.into(),
                        reachable: latency_ms.is_some(),
                        latency_ms,
                        description_vi: spec.5.into(),
                        description_en: spec.6.into(),
                    }
                })
            })
            .collect();

        handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .collect()
    });

    let fastest_preset = providers
        .iter()
        .filter_map(|p| p.latency_ms.map(|ms| (p.preset, ms)))
        .min_by_key(|&(_, ms)| ms)
        .map(|(preset, _)| preset);

    Ok(DnsStatusReport {
        adapters,
        providers,
        any_suspicious_dns,
        fastest_preset,
        checked_at: chrono::Utc::now().to_rfc3339(),
    })
}

fn probe_doh_tcp_latency(ip: Ipv4Addr, port: u16, timeout: Duration) -> Option<u32> {
    let addr = SocketAddr::new(IpAddr::V4(ip), port);
    let started = Instant::now();
    match TcpStream::connect_timeout(&addr, timeout) {
        Ok(_stream) => Some(started.elapsed().as_millis().min(u32::MAX as u128) as u32),
        Err(_) => None,
    }
}

#[cfg(windows)]
fn enumerate_active_adapters_dns() -> Result<Vec<NetworkAdapterDns>> {
    use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS};
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_INCLUDE_PREFIX, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6};

    let mut size: u32 = 32 * 1024;
    let mut buf: Vec<u8> = vec![0u8; size as usize];

    for _ in 0..3 {
        let rc = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC.0 as u32,
                GAA_FLAG_INCLUDE_PREFIX,
                None,
                Some(buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
                &mut size,
            )
        };
        if rc == ERROR_SUCCESS.0 {
            break;
        }
        if rc == ERROR_BUFFER_OVERFLOW.0 {
            buf.resize(size.max(64 * 1024) as usize, 0);
            continue;
        }
        return Err(DriveShiftError::Win32 {
            operation: "GetAdaptersAddresses".into(),
            code: rc,
            message: "Không thể đọc danh sách card mạng Windows.".into(),
        });
    }

    let mut out = Vec::new();
    let mut cur = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();

    while !cur.is_null() {
        let adapter = unsafe { &*cur };
        cur = adapter.Next;

        if adapter.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
            continue;
        }
        let is_up = adapter.OperStatus.0 == IF_OPER_STATUS_UP;
        if !is_up {
            continue;
        }

        let friendly_name = unsafe { pwstr_to_string(adapter.FriendlyName.0) };
        let description = unsafe { pwstr_to_string(adapter.Description.0) };

        let mut dns_servers = Vec::new();
        let mut dns_ptr = adapter.FirstDnsServerAddress;
        while !dns_ptr.is_null() {
            let dns_entry = unsafe { &*dns_ptr };
            dns_ptr = dns_entry.Next;
            let sa = dns_entry.Address.lpSockaddr;
            if sa.is_null() {
                continue;
            }
            let family = unsafe { (*sa).sa_family };
            let ip_str = if family == AF_INET {
                let sin = unsafe { &*(sa.cast::<SOCKADDR_IN>()) };
                let octets = unsafe { sin.sin_addr.S_un.S_un_b };
                let ip = Ipv4Addr::new(octets.s_b1, octets.s_b2, octets.s_b3, octets.s_b4);
                Some(ip.to_string())
            } else if family == AF_INET6 {
                let sin6 = unsafe { &*(sa.cast::<SOCKADDR_IN6>()) };
                let bytes = unsafe { sin6.sin6_addr.u.Byte };
                let ip = Ipv6Addr::from(bytes);
                Some(ip.to_string())
            } else {
                None
            };

            if let Some(ip_s) = ip_str {
                if !dns_servers.iter().any(|d: &DnsServerInfo| d.address == ip_s) {
                    dns_servers.push(classify_dns_ip(&ip_s));
                }
            }
        }

        let has_suspicious_dns = dns_servers
            .iter()
            .any(|d| d.trust_level == DnsTrustLevel::UnknownExternal);

        if !friendly_name.is_empty() {
            out.push(NetworkAdapterDns {
                friendly_name,
                description,
                is_up,
                dns_servers,
                has_suspicious_dns,
            });
        }
    }

    Ok(out)
}

#[cfg(not(windows))]
fn enumerate_active_adapters_dns() -> Result<Vec<NetworkAdapterDns>> {
    Ok(Vec::new())
}

#[cfg(windows)]
unsafe fn pwstr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while len < 512 && *ptr.add(len) != 0 {
        len += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
}

/// Flushes the Windows DNS resolver cache instantaneously using `dnsapi.dll!DnsFlushResolverCache`
/// loaded exclusively from `%SystemRoot%\System32` (works under `asInvoker`, zero PowerShell!).
#[cfg(windows)]
pub fn flush_dns_cache() -> Result<DnsFlushResult> {
    use windows::core::{PCSTR, PCWSTR};
    use windows::Win32::Foundation::FreeLibrary;
    use windows::Win32::System::LibraryLoader::{
        GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };

    use crate::win_api::to_wide_null;

    let started = Instant::now();
    let dll_wide = to_wide_null("dnsapi.dll");
    let module = unsafe { LoadLibraryExW(PCWSTR(dll_wide.as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
        .map_err(|e| DriveShiftError::Win32 {
            operation: "LoadLibraryExW(dnsapi.dll)".into(),
            code: e.code().0 as u32,
            message: "Không thể nạp thư viện hệ thống dnsapi.dll.".into(),
        })?;

    let proc_opt = unsafe { GetProcAddress(module, PCSTR(c"DnsFlushResolverCache".as_ptr().cast())) };
    let flushed = if let Some(proc_fn) = proc_opt {
        let flush_fn: unsafe extern "system" fn() -> i32 = unsafe { std::mem::transmute(proc_fn) };
        unsafe { flush_fn() != 0 }
    } else {
        false
    };
    unsafe {
        let _ = FreeLibrary(module);
    }

    let duration_ms = started.elapsed().as_millis() as u64;
    if flushed {
        Ok(DnsFlushResult {
            flushed: true,
            duration_ms,
            message_vi: format!(
                "Đã xóa sạch bộ đệm DNS Windows tức thì ({duration_ms} ms) qua Win32 dnsapi.dll."
            ),
            message_en: format!(
                "Flushed Windows DNS resolver cache instantly ({duration_ms} ms) via Win32 dnsapi.dll."
            ),
        })
    } else {
        Err(DriveShiftError::Other(
            "DnsFlushResolverCache trả về thất bại.".into(),
        ))
    }
}

#[cfg(not(windows))]
pub fn flush_dns_cache() -> Result<DnsFlushResult> {
    Ok(DnsFlushResult {
        flushed: true,
        duration_ms: 0,
        message_vi: "Đã xóa bộ đệm DNS.".into(),
        message_en: "DNS cache flushed.".into(),
    })
}

/// Validates that `adapter_name` matches a real enumerated adapter and contains no shell
/// metacharacters (zero command injection).
pub fn validate_adapter_name(adapter_name: &str) -> Result<String> {
    let trimmed = adapter_name.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(DriveShiftError::Blocked {
            code: "INVALID_ADAPTER_NAME".into(),
            reason: "Tên card mạng không hợp lệ.".into(),
        });
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() || matches!(c, '&' | '|' | ';' | '<' | '>' | '"' | '`' | '$'))
    {
        return Err(DriveShiftError::Blocked {
            code: "INVALID_ADAPTER_NAME".into(),
            reason: "Tên card mạng chứa ký tự đặc biệt bị cấm.".into(),
        });
    }
    Ok(trimmed.to_string())
}

/// Applies a clean DNS preset (and Windows 11 DoH encryption template) to an active adapter.
/// Under standard `asInvoker`, Windows may require elevation for `netsh` DNS changes; in that
/// case this returns `applied: false, needs_admin: true` along with the exact transparent command.
pub fn apply_clean_dns_preset(adapter_name: &str, preset: DnsPreset) -> Result<DnsApplyResult> {
    // D1 / G2: Single DNS adapter owner arbitration (AntiAds > network_dns).
    if is_antiads_owning_dns() {
        return Err(DriveShiftError::Blocked {
            code: DNS_OWNED_BY_ANTIADS_CODE.into(),
            reason: "DNS đang do Anti-Ads quản".into(),
        });
    }

    let clean_adapter = validate_adapter_name(adapter_name)?;

    // Ensure the adapter actually exists on this machine
    let live_adapters = enumerate_active_adapters_dns()?;
    if !live_adapters
        .iter()
        .any(|a| a.friendly_name.eq_ignore_ascii_case(&clean_adapter))
    {
        return Err(DriveShiftError::Blocked {
            code: "ADAPTER_NOT_FOUND".into(),
            reason: format!("Không tìm thấy card mạng đang hoạt động '{clean_adapter}'."),
        });
    }

    let netsh_path = format!(
        r"{}\System32\netsh.exe",
        std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())
    );

    if preset == DnsPreset::AutomaticDhcp {
        let manual = format!(
            "netsh interface ip set dns name=\"{clean_adapter}\" source=dhcp"
        );
        let out = Command::new(&netsh_path)
            .args([
                "interface",
                "ip",
                "set",
                "dns",
                &format!("name={clean_adapter}"),
                "source=dhcp",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| DriveShiftError::io(&netsh_path, e))?;

        let combined = format!(
            "{} {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        if out.status.success() {
            let _ = flush_dns_cache();
            return Ok(DnsApplyResult {
                adapter_name: clean_adapter,
                preset,
                applied: true,
                doh_configured: false,
                needs_admin: false,
                message_vi: "Đã khôi phục DNS tự động (DHCP) từ Router/ISP thành công.".into(),
                message_en: "Restored automatic DHCP DNS successfully.".into(),
                manual_command: None,
            });
        }
        let needs_admin = looks_like_elevation_required(&combined);
        return Ok(DnsApplyResult {
            adapter_name: clean_adapter,
            preset,
            applied: false,
            doh_configured: false,
            needs_admin,
            message_vi: if needs_admin {
                "Windows yêu cầu quyền Quản trị viên (Administrator) để thay đổi DNS card mạng. DriveShift chạy an toàn ở chế độ không quyền Admin (asInvoker)."
                    .into()
            } else {
                format!("Không thể khôi phục DHCP DNS: {}", combined.trim())
            },
            message_en: if needs_admin {
                "Windows requires Administrator elevation to modify network adapter DNS settings."
                    .into()
            } else {
                format!("Failed to restore DHCP DNS: {}", combined.trim())
            },
            manual_command: Some(manual),
        });
    }

    let (primary, secondary, doh_template) = preset.servers();
    let manual = format!(
        "netsh interface ip set dns name=\"{clean_adapter}\" static {primary} && netsh interface ip add dns name=\"{clean_adapter}\" {secondary} index=2 && netsh dns add encryption server={primary} dohtemplate={doh_template} autoupgrade=yes udpfallback=no"
    );

    let out_primary = Command::new(&netsh_path)
        .args([
            "interface",
            "ip",
            "set",
            "dns",
            &format!("name={clean_adapter}"),
            "static",
            primary,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| DriveShiftError::io(&netsh_path, e))?;

    let combined = format!(
        "{} {}",
        String::from_utf8_lossy(&out_primary.stdout),
        String::from_utf8_lossy(&out_primary.stderr)
    );
    if !out_primary.status.success() {
        let needs_admin = looks_like_elevation_required(&combined);
        return Ok(DnsApplyResult {
            adapter_name: clean_adapter,
            preset,
            applied: false,
            doh_configured: false,
            needs_admin,
            message_vi: if needs_admin {
                "Windows yêu cầu quyền Quản trị viên (Administrator) để đổi DNS & bật DoH trên card mạng. Bạn có thể sao chép lệnh chuẩn bên dưới hoặc chạy với quyền Quản trị."
                    .into()
            } else {
                format!("Không thể áp dụng DNS {}: {}", primary, combined.trim())
            },
            message_en: if needs_admin {
                "Windows requires Administrator elevation to change adapter DNS & enable DoH. You can copy the exact command below."
                    .into()
            } else {
                format!("Failed to apply DNS {}: {}", primary, combined.trim())
            },
            manual_command: Some(manual),
        });
    }

    // Add secondary DNS
    let _ = Command::new(&netsh_path)
        .args([
            "interface",
            "ip",
            "add",
            "dns",
            &format!("name={clean_adapter}"),
            secondary,
            "index=2",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();

    // Configure Windows 11 native DoH encryption template (best-effort)
    let doh_out = Command::new(&netsh_path)
        .args([
            "dns",
            "add",
            "encryption",
            &format!("server={primary}"),
            &format!("dohtemplate={doh_template}"),
            "autoupgrade=yes",
            "udpfallback=no",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let doh_configured = doh_out.is_ok_and(|o| o.status.success());
    let _ = flush_dns_cache();

    Ok(DnsApplyResult {
        adapter_name: clean_adapter,
        preset,
        applied: true,
        doh_configured,
        needs_admin: false,
        message_vi: format!(
            "Đã áp dụng {} ({primary} / {secondary}) thành công{}.",
            preset.display_name(),
            if doh_configured { " kèm mã hóa DoH Windows 11" } else { "" }
        ),
        message_en: format!(
            "Applied {} ({primary} / {secondary}) successfully{}.",
            preset.display_name(),
            if doh_configured { " with Windows 11 DoH encryption" } else { "" }
        ),
        manual_command: None,
    })
}

fn looks_like_elevation_required(output: &str) -> bool {
    let lower = output.to_ascii_lowercase();
    lower.contains("elevation")
        || lower.contains("administrator")
        || lower.contains("access is denied")
        || lower.contains("requested operation requires")
        || lower.contains("run as administrator")
}
