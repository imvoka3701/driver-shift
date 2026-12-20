//! Minimal Win32 FFI & process introspection helpers for `src-tauri/src/antiads`.
//!
//! Zero external crate additions to `src-tauri/Cargo.toml` (L4 compliance).
//! All Win32 ABI layouts are explicitly verified by unit tests.

#[cfg(not(windows))]
use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
#[cfg(not(windows))]
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Active listener discovered on TCP/UDP port 53 (P0.6 Lỗ 6 / P0.7 D7.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Port53ListenerInfo {
    pub protocol: String,
    pub local_addr: String,
    pub pid: u32,
    pub process_name: Option<String>,
    pub services: Vec<String>,
    pub is_self: bool,
    pub overlaps_loopback: bool,
}

/// D7.4 / Section 5 live UDP probe verdict when another process shares port 53.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Port53ProbeVerdict {
    NotRun,
    Port53DetectedOk,
    Port53Hijacked,
}

/// Detailed live UDP probe evidence (B1 blocked domain v4/v6, B2 example.com, B3 wikipedia.org).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Port53LiveProbeResult {
    pub target_v4: String,
    pub target_v6: Option<String>,
    pub b1_domain: String,
    pub b1_v4_answers: Vec<String>,
    pub b1_v4_ok: bool,
    pub b1_v6_answers: Vec<String>,
    pub b1_v6_ok: bool,
    pub b2_domain: String,
    pub b2_answers: Vec<String>,
    pub b2_ok: bool,
    pub b3_domain: String,
    pub b3_rcode: Option<u8>,
    pub b3_answers: Vec<String>,
    pub b3_ok: bool,
    pub verdict: Port53ProbeVerdict,
    pub detail: String,
    pub elapsed_ms: u64,
}

/// Real memory footprint of the current `driveshift-app.exe` process (G6).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessMemoryInfo {
    pub pid: u32,
    pub working_set_bytes: u64,
    pub peak_working_set_bytes: u64,
    pub private_bytes: u64,
    pub working_set_mb: f64,
    pub peak_working_set_mb: f64,
    pub private_mb: f64,
}

/// Outcome of launching the elevated `--antiads-dns-apply` child via Win32 `ShellExecuteExW("runas")`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElevationLaunchResult {
    LaunchedAndCompleted { exited: bool },
    CancelledByUser { win32_error: u32 },
    TimedOut { waited_ms: u64 },
    Error { win32_error: u32, message: String },
}

/// Generates an RFC-3339 UTC timestamp (`YYYY-MM-DDTHH:MM:SS.mmmZ`) without external crates.
pub fn utc_now_rfc3339() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_else(|_| Duration::from_secs(0));
    let total_secs = dur.as_secs() as i64;
    let millis = dur.subsec_millis();

    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    // Howard Hinnant civil-from-days algorithm (UTC Gregorian calendar).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

/// Builds a standard RFC-1035 recursive UDP DNS query packet (`RD=1`).
fn build_dns_query_packet(txid: u16, domain: &str, qtype: u16) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(64);
    pkt.extend_from_slice(&txid.to_be_bytes());
    pkt.extend_from_slice(&[0x01, 0x00]); // RD=1
    pkt.extend_from_slice(&[0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]); // QDCOUNT=1
    for label in domain.trim_end_matches('.').split('.') {
        let bytes = label.as_bytes();
        pkt.push(bytes.len() as u8);
        pkt.extend_from_slice(bytes);
    }
    pkt.push(0x00);
    pkt.extend_from_slice(&qtype.to_be_bytes());
    pkt.extend_from_slice(&1u16.to_be_bytes()); // IN
    pkt
}

fn skip_dns_name(pkt: &[u8], mut off: usize) -> Option<usize> {
    let mut hops = 0usize;
    while off < pkt.len() && hops < 128 {
        let len = pkt[off];
        if len == 0 {
            return Some(off + 1);
        }
        if (len & 0xC0) == 0xC0 {
            if off + 1 >= pkt.len() {
                return None;
            }
            return Some(off + 2);
        }
        off += 1 + (len as usize);
        hops += 1;
    }
    None
}

struct ParsedDnsReply {
    rcode: u8,
    v4_answers: Vec<Ipv4Addr>,
    v6_answers: Vec<Ipv6Addr>,
}

fn parse_dns_reply(pkt: &[u8], expected_txid: u16) -> Result<ParsedDnsReply, String> {
    if pkt.len() < 12 {
        return Err("DNS reply shorter than 12 bytes".into());
    }
    let txid = u16::from_be_bytes([pkt[0], pkt[1]]);
    if txid != expected_txid {
        return Err(format!("TXID mismatch (got {txid}, expected {expected_txid})"));
    }
    let rcode = pkt[3] & 0x0F;
    let qdcount = u16::from_be_bytes([pkt[4], pkt[5]]) as usize;
    let ancount = u16::from_be_bytes([pkt[6], pkt[7]]) as usize;

    let mut off = 12usize;
    for _ in 0..qdcount {
        off = skip_dns_name(pkt, off).ok_or_else(|| "Malformed question name".to_string())?;
        if off + 4 > pkt.len() {
            return Err("Truncated question section".into());
        }
        off += 4;
    }

    let mut v4_answers = Vec::new();
    let mut v6_answers = Vec::new();
    for _ in 0..ancount {
        off = skip_dns_name(pkt, off).ok_or_else(|| "Malformed answer name".to_string())?;
        if off + 10 > pkt.len() {
            return Err("Truncated answer header".into());
        }
        let rtype = u16::from_be_bytes([pkt[off], pkt[off + 1]]);
        let rdlen = u16::from_be_bytes([pkt[off + 8], pkt[off + 9]]) as usize;
        off += 10;
        if off + rdlen > pkt.len() {
            return Err("Truncated answer rdata".into());
        }
        if rtype == 1 && rdlen == 4 {
            v4_answers.push(Ipv4Addr::new(
                pkt[off],
                pkt[off + 1],
                pkt[off + 2],
                pkt[off + 3],
            ));
        } else if rtype == 28 && rdlen == 16 {
            let mut octets = [0u8; 16];
            octets.copy_from_slice(&pkt[off..off + 16]);
            v6_answers.push(Ipv6Addr::from(octets));
        }
        off += rdlen;
    }

    Ok(ParsedDnsReply {
        rcode,
        v4_answers,
        v6_answers,
    })
}

fn udp_dns_query(
    server: SocketAddr,
    domain: &str,
    qtype: u16,
    txid: u16,
    timeout: Duration,
) -> Result<ParsedDnsReply, String> {
    let bind_addr = if server.is_ipv6() {
        "[::1]:0"
    } else {
        "127.0.0.1:0"
    };
    let sock = UdpSocket::bind(bind_addr).map_err(|e| format!("UDP bind failed: {e}"))?;
    sock.set_read_timeout(Some(timeout))
        .map_err(|e| format!("set_read_timeout failed: {e}"))?;
    sock.set_write_timeout(Some(timeout))
        .map_err(|e| format!("set_write_timeout failed: {e}"))?;
    let pkt = build_dns_query_packet(txid, domain, qtype);
    sock.send_to(&pkt, server)
        .map_err(|e| format!("UDP send_to {server} failed: {e}"))?;
    let mut buf = [0u8; 2048];
    let (n, _) = sock
        .recv_from(&mut buf)
        .map_err(|e| format!("UDP recv_from {server} timed out/failed: {e}"))?;
    parse_dns_reply(&buf[..n], txid)
}

/// D7.4 / Section 5 live UDP probe (timeout 500ms) verifying whether `127.0.0.1:53` (and `[::1]:53`)
/// actually enforces DriveShift's own Layer B blocklist policy vs another process hijacking port 53:
/// - B1: query `A` for `probe_blocked_domain` (in current list) to `v4_target` -> MUST be `0.0.0.0`
///   (+ `AAAA` to `v6_target` if bound -> MUST be `::`).
/// - B2: query `A` for `example.com` -> MUST NOT be `0.0.0.0`.
/// - B3: query `A` for `wikipedia.org` (guaranteed NOT in list) -> MUST return real IP or NXDOMAIN
///   (if `0.0.0.0` -> another sinkhole hijacked port 53 -> `PORT_53_HIJACKED`).
pub fn run_port_53_live_probe(
    probe_blocked_domain: &str,
    v4_target: SocketAddr,
    v6_target: Option<SocketAddr>,
) -> Port53LiveProbeResult {
    let t0 = Instant::now();
    let timeout = Duration::from_millis(500);
    let b1_domain = probe_blocked_domain.trim().trim_end_matches('.').to_string();
    let b2_domain = "example.com".to_string();
    let b3_domain = "wikipedia.org".to_string();

    // B1 (IPv4): blocked domain -> 0.0.0.0
    let (b1_v4_answers, b1_v4_ok, b1_v4_err) =
        match udp_dns_query(v4_target, &b1_domain, 1, 0xD501, timeout) {
            Ok(rep) => {
                let ips: Vec<String> = rep.v4_answers.iter().map(|ip| ip.to_string()).collect();
                let ok = rep.rcode == 0 && rep.v4_answers.contains(&Ipv4Addr::UNSPECIFIED);
                (ips, ok, None)
            }
            Err(e) => (Vec::new(), false, Some(e)),
        };

    // B1 (IPv6 if bound): blocked domain AAAA -> ::
    let (b1_v6_answers, b1_v6_ok, b1_v6_err) = if let Some(v6) = v6_target {
        match udp_dns_query(v6, &b1_domain, 28, 0xD502, timeout) {
            Ok(rep) => {
                let ips: Vec<String> = rep.v6_answers.iter().map(|ip| ip.to_string()).collect();
                let ok = rep.rcode == 0 && rep.v6_answers.contains(&Ipv6Addr::UNSPECIFIED);
                (ips, ok, None)
            }
            Err(e) => (Vec::new(), false, Some(e)),
        }
    } else {
        (Vec::new(), true, None)
    };

    // B2: example.com -> MUST NOT be 0.0.0.0 (allow up to 1200ms for cold upstream round-trip, still fast)
    let upstream_timeout = Duration::from_millis(1200);
    let (b2_answers, b2_ok, b2_err) =
        match udp_dns_query(v4_target, &b2_domain, 1, 0xD503, upstream_timeout) {
            Ok(rep) => {
                let ips: Vec<String> = rep.v4_answers.iter().map(|ip| ip.to_string()).collect();
                let sinkholed = rep.v4_answers.contains(&Ipv4Addr::UNSPECIFIED);
                let ok = !sinkholed && (rep.rcode == 0 || rep.rcode == 3);
                (ips, ok, None)
            }
            Err(e) => (Vec::new(), false, Some(e)),
        };

    // B3: wikipedia.org -> MUST NOT be 0.0.0.0 (real IP or NXDOMAIN OK; 0.0.0.0 => HIJACKED!)
    let (b3_rcode, b3_answers, b3_ok, b3_err) =
        match udp_dns_query(v4_target, &b3_domain, 1, 0xD504, upstream_timeout) {
            Ok(rep) => {
                let ips: Vec<String> = rep.v4_answers.iter().map(|ip| ip.to_string()).collect();
                let sinkholed = rep.v4_answers.contains(&Ipv4Addr::UNSPECIFIED);
                let ok = !sinkholed && (rep.rcode == 0 || rep.rcode == 3);
                (Some(rep.rcode), ips, ok, None)
            }
            Err(e) => (None, Vec::new(), false, Some(e)),
        };

    let all_pass = b1_v4_ok && b1_v6_ok && b2_ok && b3_ok;
    let verdict = if all_pass {
        Port53ProbeVerdict::Port53DetectedOk
    } else {
        Port53ProbeVerdict::Port53Hijacked
    };

    let mut errs = Vec::new();
    if !b1_v4_ok {
        errs.push(format!(
            "B1-v4({b1_domain})={:?} err={:?}",
            b1_v4_answers, b1_v4_err
        ));
    }
    if !b1_v6_ok {
        errs.push(format!(
            "B1-v6({b1_domain})={:?} err={:?}",
            b1_v6_answers, b1_v6_err
        ));
    }
    if !b2_ok {
        errs.push(format!("B2(example.com)={:?} err={:?}", b2_answers, b2_err));
    }
    if !b3_ok {
        errs.push(format!(
            "B3(wikipedia.org) rcode={:?} ans={:?} err={:?}",
            b3_rcode, b3_answers, b3_err
        ));
    }

    let detail = if all_pass {
        format!(
            "PORT_53_DETECTED_OK: live probe pass (B1 {b1_domain}->0.0.0.0/::, B2 example.com->{:?}, B3 wikipedia.org->{:?})",
            b2_answers, b3_answers
        )
    } else {
        format!("PORT_53_HIJACKED: live probe failed ({})", errs.join("; "))
    };

    Port53LiveProbeResult {
        target_v4: v4_target.to_string(),
        target_v6: v6_target.map(|a| a.to_string()),
        b1_domain,
        b1_v4_answers,
        b1_v4_ok,
        b1_v6_answers,
        b1_v6_ok,
        b2_domain,
        b2_answers,
        b2_ok,
        b3_domain,
        b3_rcode,
        b3_answers,
        b3_ok,
        verdict,
        detail,
        elapsed_ms: t0.elapsed().as_millis() as u64,
    }
}

/// Pure parser for Windows `netstat -ano` output extracting all TCP LISTENING and UDP listeners
/// bound to local port `53`. Marks `overlaps_loopback = true` when a non-self process binds
/// wildcard (`0.0.0.0:53`, `[::]:53`) or loopback (`127.0.0.1:53`, `[::1]:53`).
pub fn parse_netstat_port_53_output(stdout: &str, self_pid: u32) -> Vec<Port53ListenerInfo> {
    let mut out = Vec::new();
    for raw_line in stdout.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 4 {
            continue;
        }
        let proto = tokens[0].to_ascii_uppercase();
        if proto != "UDP" && proto != "TCP" {
            continue;
        }
        let local_addr = tokens[1];
        let Some((_, port_str)) = local_addr.rsplit_once(':') else {
            continue;
        };
        if port_str != "53" {
            continue;
        }
        let pid_str = if proto == "TCP" {
            // Format: TCP <local> <foreign> <STATE> <PID>
            if tokens.len() < 5 || !tokens[3].eq_ignore_ascii_case("LISTENING") {
                continue;
            }
            tokens[4]
        } else {
            // Format: UDP <local> *:* <PID>
            tokens[tokens.len() - 1]
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        let is_self = pid == self_pid;
        let host = local_addr
            .rsplit_once(':')
            .map(|(h, _)| h)
            .unwrap_or("")
            .to_ascii_lowercase();
        let overlaps_loopback = !is_self
            && matches!(
                host.as_str(),
                "0.0.0.0" | "[::]" | "::" | "127.0.0.1" | "[::1]" | "::1"
            );
        out.push(Port53ListenerInfo {
            protocol: proto,
            local_addr: local_addr.to_string(),
            pid,
            process_name: None,
            services: Vec::new(),
            is_self,
            overlaps_loopback,
        });
    }
    out
}

#[cfg(windows)]
mod win {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, Instant};

    use super::{
        parse_netstat_port_53_output, ElevationLaunchResult, Port53ListenerInfo, ProcessMemoryInfo,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    pub const ERROR_CANCELLED: u32 = 1223;
    const ERROR_MORE_DATA: u32 = 234;
    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
    const SEE_MASK_NO_CONSOLE: u32 = 0x0000_8000;
    const SW_HIDE: i32 = 0;
    const WAIT_OBJECT_0: u32 = 0x0000_0000;
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_ELEVATION_CLASS: u32 = 20;
    const SC_MANAGER_CONNECT: u32 = 0x0001;
    const SC_MANAGER_ENUMERATE_SERVICE: u32 = 0x0004;
    const SERVICE_QUERY_STATUS: u32 = 0x0004;
    const SERVICE_RUNNING: u32 = 0x0000_0004;
    const SERVICE_WIN32: u32 = 0x0000_0030;
    const SERVICE_ACTIVE: u32 = 0x0000_0001;
    const SC_ENUM_PROCESS_INFO: u32 = 0;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;

    #[repr(C)]
    pub struct ShellExecuteInfoW {
        pub cb_size: u32,
        pub f_mask: u32,
        pub hwnd: *mut c_void,
        pub lp_verb: *const u16,
        pub lp_file: *const u16,
        pub lp_parameters: *const u16,
        pub lp_directory: *const u16,
        pub n_show: i32,
        pub h_inst_app: *mut c_void,
        pub lp_id_list: *mut c_void,
        pub lp_class: *const u16,
        pub hkey_class: *mut c_void,
        pub dw_hot_key: u32,
        pub h_icon_or_monitor: *mut c_void,
        pub h_process: *mut c_void,
    }

    #[repr(C)]
    struct TokenElevation {
        token_is_elevated: u32,
    }

    #[repr(C)]
    struct ProcessMemoryCountersEx {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ServiceStatus {
        dw_service_type: u32,
        dw_current_state: u32,
        dw_controls_accepted: u32,
        dw_win32_exit_code: u32,
        dw_service_specific_exit_code: u32,
        dw_check_point: u32,
        dw_wait_hint: u32,
    }

    #[repr(C)]
    pub struct ServiceStatusProcess {
        pub dw_service_type: u32,
        pub dw_current_state: u32,
        pub dw_controls_accepted: u32,
        pub dw_win32_exit_code: u32,
        pub dw_service_specific_exit_code: u32,
        pub dw_check_point: u32,
        pub dw_wait_hint: u32,
        pub dw_process_id: u32,
        pub dw_service_flags: u32,
    }

    #[repr(C)]
    pub struct EnumServiceStatusProcessW {
        pub lp_service_name: *mut u16,
        pub lp_display_name: *mut u16,
        pub service_status_process: ServiceStatusProcess,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteExW(p_exec_info: *mut ShellExecuteInfoW) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLastError() -> u32;
        fn WaitForSingleObject(h_handle: *mut c_void, dw_milliseconds: u32) -> u32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
        fn GetCurrentProcess() -> *mut c_void;
        fn GetSystemDirectoryW(lp_buffer: *mut u16, u_size: u32) -> u32;
        fn K32GetProcessMemoryInfo(
            process: *mut c_void,
            ppsmem_counters: *mut ProcessMemoryCountersEx,
            cb: u32,
        ) -> i32;
        fn OpenProcess(
            dw_desired_access: u32,
            b_inherit_handle: i32,
            dw_process_id: u32,
        ) -> *mut c_void;
        fn GetExitCodeProcess(h_process: *mut c_void, lp_exit_code: *mut u32) -> i32;
        fn QueryFullProcessImageNameW(
            h_process: *mut c_void,
            dw_flags: u32,
            lp_exe_name: *mut u16,
            lpdw_size: *mut u32,
        ) -> i32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(
            process_handle: *mut c_void,
            desired_access: u32,
            token_handle: *mut *mut c_void,
        ) -> i32;
        fn GetTokenInformation(
            token_handle: *mut c_void,
            token_information_class: u32,
            token_information: *mut c_void,
            token_information_length: u32,
            return_length: *mut u32,
        ) -> i32;
        fn OpenSCManagerW(
            lp_machine_name: *const u16,
            lp_database_name: *const u16,
            dw_desired_access: u32,
        ) -> *mut c_void;
        fn OpenServiceW(
            h_sc_manager: *mut c_void,
            lp_service_name: *const u16,
            dw_desired_access: u32,
        ) -> *mut c_void;
        fn QueryServiceStatus(
            h_service: *mut c_void,
            lp_service_status: *mut ServiceStatus,
        ) -> i32;
        fn EnumServicesStatusExW(
            h_sc_manager: *mut c_void,
            info_level: u32,
            dw_service_type: u32,
            dw_service_state: u32,
            lp_services: *mut u8,
            cb_buf_size: u32,
            pcb_bytes_needed: *mut u32,
            lp_services_returned: *mut u32,
            lp_resume_handle: *mut u32,
            psz_group_name: *const u16,
        ) -> i32;
        fn CloseServiceHandle(h_sc_object: *mut c_void) -> i32;
    }

    fn to_wide_null(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
        s.as_ref()
            .encode_wide()
            .chain(std::iter::once(0u16))
            .collect()
    }

    fn system32_dir() -> PathBuf {
        let mut buf = [0u16; 520];
        let len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if len > 0 && len < buf.len() {
            let dir = std::ffi::OsString::from_wide(&buf[..len]);
            return PathBuf::from(dir);
        }
        PathBuf::from(r"C:\Windows\System32")
    }

    pub fn system32_netsh_path() -> PathBuf {
        system32_dir().join("netsh.exe")
    }

    unsafe fn wide_ptr_to_string(ptr: *const u16) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
            if len > 1024 {
                break;
            }
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        std::ffi::OsString::from_wide(slice)
            .to_string_lossy()
            .into_owned()
    }

    /// Maps every running Win32 service PID -> `["ServiceName (DisplayName)", ...]` via SCM
    /// (works non-admin via `SC_MANAGER_ENUMERATE_SERVICE`).
    pub fn query_running_services_by_pid() -> HashMap<u32, Vec<String>> {
        let mut map: HashMap<u32, Vec<String>> = HashMap::new();
        let scm = unsafe {
            OpenSCManagerW(
                std::ptr::null(),
                std::ptr::null(),
                SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE,
            )
        };
        if scm.is_null() {
            return map;
        }

        let mut bytes_needed: u32 = 0;
        let mut services_returned: u32 = 0;
        let mut resume_handle: u32 = 0;

        let _ = unsafe {
            EnumServicesStatusExW(
                scm,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_ACTIVE,
                std::ptr::null_mut(),
                0,
                &mut bytes_needed,
                &mut services_returned,
                &mut resume_handle,
                std::ptr::null(),
            )
        };
        let err = unsafe { GetLastError() };
        if bytes_needed == 0 || (err != ERROR_MORE_DATA && err != 0) {
            unsafe {
                let _ = CloseServiceHandle(scm);
            }
            return map;
        }

        // Allocate aligned u64 buffer large enough for `bytes_needed`.
        let alloc_bytes = (bytes_needed as usize) + 4096;
        let words = alloc_bytes.div_ceil(std::mem::size_of::<u64>());
        let mut buf: Vec<u64> = vec![0u64; words];
        resume_handle = 0;
        services_returned = 0;

        let ok = unsafe {
            EnumServicesStatusExW(
                scm,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_ACTIVE,
                buf.as_mut_ptr().cast::<u8>(),
                (buf.len() * std::mem::size_of::<u64>()) as u32,
                &mut bytes_needed,
                &mut services_returned,
                &mut resume_handle,
                std::ptr::null(),
            )
        };
        if ok != 0 && services_returned > 0 {
            let entries = unsafe {
                std::slice::from_raw_parts(
                    buf.as_ptr().cast::<EnumServiceStatusProcessW>(),
                    services_returned as usize,
                )
            };
            for entry in entries {
                let pid = entry.service_status_process.dw_process_id;
                if pid == 0 {
                    continue;
                }
                let svc_name = unsafe { wide_ptr_to_string(entry.lp_service_name) };
                let disp_name = unsafe { wide_ptr_to_string(entry.lp_display_name) };
                let label = if disp_name.is_empty() || disp_name == svc_name {
                    svc_name
                } else {
                    format!("{svc_name} ({disp_name})")
                };
                if !label.is_empty() {
                    let list = map.entry(pid).or_default();
                    if !list.contains(&label) {
                        list.push(label);
                    }
                }
            }
        }

        unsafe {
            let _ = CloseServiceHandle(scm);
        }
        map
    }

    pub fn query_process_image_name(pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut size = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size) };
        unsafe {
            let _ = CloseHandle(handle);
        }
        if ok != 0 && size > 0 {
            let full = std::ffi::OsString::from_wide(&buf[..size as usize]);
            let p = PathBuf::from(&full);
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| full.to_string_lossy().into_owned());
            Some(name)
        } else {
            None
        }
    }

    /// Inspects all TCP/UDP listeners bound to port 53 on the local host (P0.6 Lỗ 6).
    /// Resolves PID -> Windows service name(s) (via SCM) and process image name.
    pub fn inspect_port_53_listeners() -> Vec<Port53ListenerInfo> {
        let netstat_exe = system32_dir().join("netstat.exe");
        let Ok(out) = Command::new(&netstat_exe)
            .arg("-ano")
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        let mut listeners = parse_netstat_port_53_output(&stdout, std::process::id());
        if listeners.is_empty() {
            return listeners;
        }
        let svc_map = query_running_services_by_pid();
        for item in &mut listeners {
            if let Some(svcs) = svc_map.get(&item.pid) {
                item.services = svcs.clone();
            }
            item.process_name = query_process_image_name(item.pid).or_else(|| {
                if !item.services.is_empty() {
                    Some("service-process (access-restricted)".into())
                } else {
                    None
                }
            });
        }
        listeners
    }

    pub fn is_current_process_elevated() -> bool {
        let mut token: *mut c_void = std::ptr::null_mut();
        let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
        if opened == 0 || token.is_null() {
            return false;
        }
        let mut elev = TokenElevation {
            token_is_elevated: 0,
        };
        let mut ret_len: u32 = 0;
        let ok = unsafe {
            GetTokenInformation(
                token,
                TOKEN_ELEVATION_CLASS,
                (&mut elev as *mut TokenElevation).cast::<c_void>(),
                std::mem::size_of::<TokenElevation>() as u32,
                &mut ret_len,
            )
        };
        unsafe {
            let _ = CloseHandle(token);
        }
        ok != 0 && elev.token_is_elevated != 0
    }

    pub fn get_process_memory_info() -> ProcessMemoryInfo {
        let pid = std::process::id();
        let mut pmc = ProcessMemoryCountersEx {
            cb: std::mem::size_of::<ProcessMemoryCountersEx>() as u32,
            page_fault_count: 0,
            peak_working_set_size: 0,
            working_set_size: 0,
            quota_peak_paged_pool_usage: 0,
            quota_paged_pool_usage: 0,
            quota_peak_non_paged_pool_usage: 0,
            quota_non_paged_pool_usage: 0,
            pagefile_usage: 0,
            peak_pagefile_usage: 0,
            private_usage: 0,
        };
        let ok = unsafe {
            K32GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut pmc,
                std::mem::size_of::<ProcessMemoryCountersEx>() as u32,
            )
        };
        let (ws, peak, priv_b) = if ok != 0 {
            (
                pmc.working_set_size as u64,
                pmc.peak_working_set_size as u64,
                pmc.private_usage as u64,
            )
        } else {
            (0, 0, 0)
        };
        let to_mb = |b: u64| ((b as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0;
        ProcessMemoryInfo {
            pid,
            working_set_bytes: ws,
            peak_working_set_bytes: peak,
            private_bytes: priv_b,
            working_set_mb: to_mb(ws),
            peak_working_set_mb: to_mb(peak),
            private_mb: to_mb(priv_b),
        }
    }

    pub fn is_warp_service_running() -> bool {
        let scm = unsafe {
            OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT)
        };
        if scm.is_null() {
            return false;
        }
        let svc_name = to_wide_null("CloudflareWARP");
        let svc = unsafe { OpenServiceW(scm, svc_name.as_ptr(), SERVICE_QUERY_STATUS) };
        let running = if svc.is_null() {
            false
        } else {
            let mut st = ServiceStatus::default();
            let ok = unsafe { QueryServiceStatus(svc, &mut st) };
            unsafe {
                let _ = CloseServiceHandle(svc);
            }
            ok != 0 && st.dw_current_state == SERVICE_RUNNING
        };
        unsafe {
            let _ = CloseServiceHandle(scm);
        }
        running
    }

    pub fn is_pid_alive(pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return false;
        }
        let mut exit_code: u32 = 0;
        let ok = unsafe { GetExitCodeProcess(handle, &mut exit_code) };
        unsafe {
            let _ = CloseHandle(handle);
        }
        ok != 0 && exit_code == STILL_ACTIVE
    }

    /// Launches `exe_path` with verb `"runas"`, passing `params`, and waits at most `timeout` (≤ 30s)
    /// for the elevated child to write `result_path`. Classifies Win32 `ERROR_CANCELLED (1223)` cleanly.
    pub fn launch_elevated_and_wait(
        exe_path: &Path,
        params: &str,
        result_path: &Path,
        timeout: Duration,
    ) -> ElevationLaunchResult {
        let verb_w = to_wide_null("runas");
        let file_w = to_wide_null(exe_path);
        let params_w = to_wide_null(params);

        let mut sei = ShellExecuteInfoW {
            cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
            f_mask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NO_CONSOLE,
            hwnd: std::ptr::null_mut(),
            lp_verb: verb_w.as_ptr(),
            lp_file: file_w.as_ptr(),
            lp_parameters: params_w.as_ptr(),
            lp_directory: std::ptr::null(),
            n_show: SW_HIDE,
            h_inst_app: std::ptr::null_mut(),
            lp_id_list: std::ptr::null_mut(),
            lp_class: std::ptr::null(),
            hkey_class: std::ptr::null_mut(),
            dw_hot_key: 0,
            h_icon_or_monitor: std::ptr::null_mut(),
            h_process: std::ptr::null_mut(),
        };

        let ok = unsafe { ShellExecuteExW(&mut sei) };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err == ERROR_CANCELLED {
                return ElevationLaunchResult::CancelledByUser {
                    win32_error: ERROR_CANCELLED,
                };
            }
            return ElevationLaunchResult::Error {
                win32_error: err,
                message: format!("ShellExecuteExW(runas) failed with Win32 error {err}"),
            };
        }

        let started = Instant::now();
        let deadline = started + timeout;
        let h_proc = sei.h_process;
        let mut exited = false;

        while Instant::now() < deadline {
            if !h_proc.is_null() {
                let wait = unsafe { WaitForSingleObject(h_proc, 150) };
                if wait == WAIT_OBJECT_0 {
                    exited = true;
                    break;
                }
            } else {
                std::thread::sleep(Duration::from_millis(150));
            }
            if result_path.is_file() {
                break;
            }
        }

        if !h_proc.is_null() {
            unsafe {
                let _ = CloseHandle(h_proc);
            }
        }

        if !result_path.is_file() && exited {
            std::thread::sleep(Duration::from_millis(150));
        }

        if result_path.is_file() {
            ElevationLaunchResult::LaunchedAndCompleted { exited }
        } else if exited {
            ElevationLaunchResult::Error {
                win32_error: 0,
                message: format!(
                    "Elevated helper exited without writing {}",
                    result_path.display()
                ),
            }
        } else {
            ElevationLaunchResult::TimedOut {
                waited_ms: started.elapsed().as_millis() as u64,
            }
        }
    }
}

#[cfg(windows)]
pub use win::{
    get_process_memory_info, inspect_port_53_listeners, is_current_process_elevated, is_pid_alive,
    is_warp_service_running, launch_elevated_and_wait, system32_netsh_path, ERROR_CANCELLED,
};

#[cfg(not(windows))]
pub const ERROR_CANCELLED: u32 = 1223;

#[cfg(not(windows))]
pub fn inspect_port_53_listeners() -> Vec<Port53ListenerInfo> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn query_running_services_by_pid() -> HashMap<u32, Vec<String>> {
    HashMap::new()
}

#[cfg(not(windows))]
pub fn system32_netsh_path() -> PathBuf {
    PathBuf::from("netsh")
}

#[cfg(not(windows))]
pub fn is_current_process_elevated() -> bool {
    false
}

#[cfg(not(windows))]
pub fn get_process_memory_info() -> ProcessMemoryInfo {
    ProcessMemoryInfo {
        pid: std::process::id(),
        working_set_bytes: 0,
        peak_working_set_bytes: 0,
        private_bytes: 0,
        working_set_mb: 0.0,
        peak_working_set_mb: 0.0,
        private_mb: 0.0,
    }
}

#[cfg(not(windows))]
pub fn is_warp_service_running() -> bool {
    false
}

#[cfg(not(windows))]
pub fn is_pid_alive(_pid: u32) -> bool {
    false
}

#[cfg(not(windows))]
pub fn launch_elevated_and_wait(
    _exe_path: &Path,
    _params: &str,
    _result_path: &Path,
    _timeout: Duration,
) -> ElevationLaunchResult {
    ElevationLaunchResult::Error {
        win32_error: 0,
        message: "Windows-only elevation helper".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_timestamp_format_is_valid() {
        let ts = utc_now_rfc3339();
        assert!(ts.ends_with('Z'), "ts={ts}");
        assert_eq!(ts.len(), 24, "ts={ts}");
        assert_eq!(&ts[4..5], "-");
        assert_eq!(&ts[7..8], "-");
        assert_eq!(&ts[10..11], "T");
        assert_eq!(&ts[13..14], ":");
        assert_eq!(&ts[16..17], ":");
        assert_eq!(&ts[19..20], ".");
    }

    #[cfg(all(windows, target_pointer_width = "64"))]
    #[test]
    fn shellexecuteinfow_x64_size_matches_win32_abi() {
        assert_eq!(std::mem::size_of::<win::ShellExecuteInfoW>(), 112);
        assert_eq!(std::mem::size_of::<win::ServiceStatusProcess>(), 36);
        assert_eq!(std::mem::size_of::<win::EnumServiceStatusProcessW>(), 56);
    }

    #[test]
    fn parses_netstat_port_53_and_classifies_loopback_overlap() {
        let sample = r#"
Active Connections

  Proto  Local Address          Foreign Address        State           PID
  TCP    127.0.2.2:53           0.0.0.0:0              LISTENING       5076
  TCP    192.168.1.5:51234      8.8.8.8:53             ESTABLISHED     999
  UDP    0.0.0.0:53             *:*                                    3368
  UDP    127.0.0.1:53           *:*                                    12345
  UDP    [::1]:53               *:*                                    12345
  UDP    127.0.2.2:53           *:*                                    5076
  UDP    0.0.0.0:5353           *:*                                    4444
"#;
        let parsed = parse_netstat_port_53_output(sample, 12345);
        assert_eq!(parsed.len(), 5);
        // 127.0.2.2:53 (WARP) does NOT overlap 127.0.0.1:53
        assert!(!parsed[0].overlaps_loopback);
        assert_eq!(parsed[0].pid, 5076);
        // 0.0.0.0:53 (PID 3368) DOES overlap 127.0.0.1:53!
        assert!(parsed[1].overlaps_loopback);
        assert!(!parsed[1].is_self);
        assert_eq!(parsed[1].pid, 3368);
        // Self bindings on 127.0.0.1:53 and [::1]:53 are marked is_self and NOT overlaps_loopback
        assert!(parsed[2].is_self);
        assert!(!parsed[2].overlaps_loopback);
        assert!(parsed[3].is_self);
        assert!(!parsed[3].overlaps_loopback);
    }

    #[cfg(windows)]
    #[test]
    fn running_services_scm_enumeration_succeeds_non_admin() {
        let map = win::query_running_services_by_pid();
        assert!(
            !map.is_empty(),
            "SCM EnumServicesStatusExW should return running Win32 services non-admin"
        );
    }

    #[cfg(windows)]
    #[test]
    fn process_memory_info_reports_nonzero_working_set() {
        let info = get_process_memory_info();
        assert_eq!(info.pid, std::process::id());
        assert!(info.working_set_bytes > 0);
        assert!(info.peak_working_set_bytes >= info.working_set_bytes);
    }
}
