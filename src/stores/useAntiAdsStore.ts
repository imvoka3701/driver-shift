import { create } from "zustand";
import { api } from "../lib/tauri";
import type {
  AntiAdsDiag,
  AntiAdsFilterListsMeta,
  AntiAdsInventory,
  AntiAdsLayerState,
  AntiAdsStartupRecoveryInfo,
  AntiAdsStatus,
  CleanMediaPlatform,
} from "../types";
import { useAppStore } from "./useAppStore";

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function getPreviewScenario(): string | null {
  if (isTauriRuntime() || typeof window === "undefined") return null;
  const params = new URLSearchParams(window.location.search);
  return params.get("antiadsPreview");
}

function buildPreviewFixture(scenario: string): {
  status: AntiAdsStatus;
  inventory: AntiAdsInventory;
  diag: AntiAdsDiag;
  recovery: AntiAdsStartupRecoveryInfo | null;
} {
  const now = new Date().toISOString();
  const baseSkipped = [
    {
      adapter_name: "Loopback Pseudo-Interface 1",
      interface_index: 1,
      state: "connected",
      has_v4_gateway: false,
      has_v6_gateway: false,
      reason_code: "NO_GATEWAY_LOOPBACK",
      detail: "Giao diện loopback nội bộ Windows",
    },
    {
      adapter_name: "Ethernet",
      interface_index: 4,
      state: "disconnected",
      has_v4_gateway: false,
      has_v6_gateway: false,
      reason_code: "ADAPTER_DISCONNECTED",
      detail: "Cáp mạng chưa cắm",
    },
    {
      adapter_name: "vEthernet (Default Switch)",
      interface_index: 19,
      state: "connected",
      has_v4_gateway: false,
      has_v6_gateway: false,
      reason_code: "VIRTUAL_OR_VPN_ADAPTER",
      detail: "Card mạng ảo Hyper-V / WSL",
    },
    {
      adapter_name: "Ethernet 2",
      interface_index: 22,
      state: "connected",
      has_v4_gateway: false,
      has_v6_gateway: false,
      reason_code: "NO_DEFAULT_GATEWAY",
      detail: "Không có default gateway ra Internet",
    },
  ];

  const connectedExt = {
    connected: true,
    extension_id: "lnnfahpphmneplcmmkjemehbikbpdjgk",
    origin: "chrome-extension://lnnfahpphmneplcmmkjemehbikbpdjgk/",
    extension_version: "0.1.0",
    enabled: true,
    rules_loaded: 15147,
    rules_planned: 15147,
    enabled_rulesets_count: 9,
    total_rulesets_count: 10,
    quota_available: 314853,
    quota_shortfall: 0,
    cosmetic_domains_count: 12859,
    cosmetic_selectors_total: 29672,
    yt_hook_loaded: true,
    registered_scripts_count: 4,
    host_pid: 14356,
    browser_hint: "Edge/159.0.0.0",
    last_seen_at: now,
  };

  let status: AntiAdsStatus;
  let loaded = false;
  let recovery: AntiAdsStartupRecoveryInfo | null = null;

  if (scenario === "on") {
    loaded = true;
    status = {
      master: "ON",
      layer_a: "ON",
      layer_b: "ON",
      layer_c: "ON",
      layer_d: "ON",
      dns_owner: "AntiAds",
      reason_code: null,
      detail:
        "Lớp A (142,329 rules) + Lớp B (127.0.0.1:53 / [::1]:53, 97,410 domains) đang hoạt động",
      pid: 20680,
      exe_path: "C:\\Program Files\\DriveShift\\driveshift-app.exe",
      timestamp: now,
      is_elevated: false,
      blocking_modal: false,
      warnings: ["PORT_53_DETECTED_OK"],
      port_53_shared_with: [
        {
          protocol: "UDP",
          local_addr: "0.0.0.0:53",
          pid: 3368,
          process_name: "svchost.exe",
          services: ["SharedAccess"],
          is_self: false,
          overlaps_loopback: true,
        },
      ],
      port_53_probe: {
        target_v4: "127.0.0.1:53",
        target_v6: "[::1]:53",
        b1_domain: "ad.doubleclick.net",
        b1_v4_answers: ["0.0.0.0"],
        b1_v4_ok: true,
        b1_v6_answers: ["::"],
        b1_v6_ok: true,
        b2_domain: "example.com",
        b2_answers: ["93.184.216.34"],
        b2_ok: true,
        b3_domain: "wikipedia.org",
        b3_rcode: 0,
        b3_answers: [],
        b3_ok: true,
        verdict: "PORT53_DETECTED_OK",
        detail: "Live UDP probe xác nhận Lớp B trả lời đúng trên 127.0.0.1:53 & [::1]:53",
        elapsed_ms: 23,
      },
      layer_b_bind_v4: "127.0.0.1:53",
      layer_b_bind_v6: "[::1]:53",
      warp_detected: false,
      doh_bypass_detected: false,
      doh_warning_vi: null,
      extension_status: connectedExt,
      active_adapters: ["Wi-Fi"],
      skipped_adapters: baseSkipped,
      recovered_on_startup: null,
    };
  } else if (scenario === "degraded") {
    loaded = true;
    status = {
      master: "DEGRADED",
      layer_a: "ON",
      layer_b: "BLOCKED_UAC",
      layer_c: "ON",
      layer_d: "ON",
      dns_owner: "System",
      reason_code: "ELEVATION_CANCELLED",
      detail:
        "Người dùng bấm No trên hộp thoại UAC (ERROR_CANCELLED 1223) — chạy chế độ Degraded",
      pid: 20680,
      exe_path: "C:\\Program Files\\DriveShift\\driveshift-app.exe",
      timestamp: now,
      is_elevated: false,
      blocking_modal: false,
      warnings: ["ELEVATION_CANCELLED"],
      port_53_shared_with: [],
      port_53_probe: null,
      layer_b_bind_v4: null,
      layer_b_bind_v6: null,
      warp_detected: false,
      doh_bypass_detected: false,
      doh_warning_vi: null,
      extension_status: connectedExt,
      active_adapters: ["Wi-Fi"],
      skipped_adapters: baseSkipped,
      recovered_on_startup: null,
    };
  } else if (scenario === "not_installed") {
    loaded = true;
    status = {
      master: "ON",
      layer_a: "ON",
      layer_b: "ON",
      layer_c: "NOT_INSTALLED",
      layer_d: "NOT_INSTALLED",
      dns_owner: "AntiAds",
      reason_code: null,
      detail:
        "Lớp A (142,329 rules) + Lớp B (127.0.0.1:53 / [::1]:53, 97,410 domains) đang hoạt động",
      pid: 20680,
      exe_path: "C:\\Program Files\\DriveShift\\driveshift-app.exe",
      timestamp: now,
      is_elevated: false,
      blocking_modal: false,
      warnings: ["PORT_53_DETECTED_OK"],
      port_53_shared_with: [],
      port_53_probe: null,
      layer_b_bind_v4: "127.0.0.1:53",
      layer_b_bind_v6: "[::1]:53",
      warp_detected: false,
      doh_bypass_detected: false,
      doh_warning_vi: null,
      extension_status: null,
      active_adapters: ["Wi-Fi"],
      skipped_adapters: baseSkipped,
      recovered_on_startup: null,
    };
  } else if (scenario === "recovery") {
    recovery = {
      wal_found: true,
      wal_path: "%LOCALAPPDATA%\\DriveShift\\antiads\\dns_wal.json",
      wal_pid: 18442,
      recovered: false,
      wal_deleted: false,
      needs_uac: true,
      auto_uac_attempted: true,
      blocking_modal: true,
      reason_code: "RECOVERY_AUTO_ELEVATION_CANCELLED",
      adapters: [],
      detail:
        "Phát hiện tệp WAL từ phiên đóng đột ngột (PID 18442) — DNS trên Wi-Fi vẫn đang trỏ 127.0.0.1. Bấm Khôi phục DNS ngay để trả lại DHCP gốc.",
      pid: 20680,
      exe_path: "C:\\Program Files\\DriveShift\\driveshift-app.exe",
      timestamp: now,
    };
    status = {
      master: "DEGRADED",
      layer_a: "OFF",
      layer_b: "DEGRADED",
      layer_c: "NOT_INSTALLED",
      layer_d: "NOT_INSTALLED",
      dns_owner: "System",
      reason_code: "RECOVERY_AUTO_ELEVATION_CANCELLED",
      detail: recovery.detail,
      pid: 20680,
      exe_path: "C:\\Program Files\\DriveShift\\driveshift-app.exe",
      timestamp: now,
      is_elevated: false,
      blocking_modal: true,
      warnings: ["RECOVERY_AUTO_ELEVATION_CANCELLED"],
      port_53_shared_with: [],
      port_53_probe: null,
      layer_b_bind_v4: null,
      layer_b_bind_v6: null,
      warp_detected: false,
      doh_bypass_detected: false,
      doh_warning_vi: null,
      extension_status: null,
      active_adapters: ["Wi-Fi"],
      skipped_adapters: baseSkipped,
      recovered_on_startup: recovery,
    };
  } else {
    // Default "off" scenario (matches Section 4.3 Case 1)
    status = {
      master: "OFF",
      layer_a: "OFF",
      layer_b: "OFF",
      layer_c: "NOT_INSTALLED",
      layer_d: "NOT_INSTALLED",
      dns_owner: "System",
      reason_code: null,
      detail: "Anti-Ads tắt (chưa bật Lớp A/B — L13 consent required)",
      pid: 20680,
      exe_path: "C:\\Program Files\\DriveShift\\driveshift-app.exe",
      timestamp: now,
      is_elevated: false,
      blocking_modal: false,
      warnings: ["WARP_BYPASS_LIMITATION", "BROWSER_DOH_BYPASS", "PORT_53_SHARED"],
      port_53_shared_with: [],
      port_53_probe: null,
      layer_b_bind_v4: null,
      layer_b_bind_v6: null,
      warp_detected: true,
      doh_bypass_detected: true,
      doh_warning_vi: "DNS của bạn đang đi vòng qua lớp chặn tên miền",
      extension_status: null,
      active_adapters: ["Wi-Fi"],
      skipped_adapters: baseSkipped,
      recovered_on_startup: null,
    };
  }

  const inventory: AntiAdsInventory = {
    pid: 20680,
    exe_path: "C:\\Program Files\\DriveShift\\driveshift-app.exe",
    timestamp: now,
    canonical_lists_dir: "%LOCALAPPDATA%\\DriveShift\\antiads\\lists",
    bench_list_path_flag: null,
    lists_missing: false,
    rules_formula: "layer_a_valid_rules + layer_b_unique_hosts",
    layer_a_loaded: loaded,
    layer_a_source_kind: loaded ? "bundled_resource_merged_list" : "unloaded",
    layer_a_list_path: "%LOCALAPPDATA%\\DriveShift\\antiads\\lists\\merged_real_lists.txt",
    layer_a_stats: loaded
      ? {
          cache_key_sha256: "8267085a33d14c89a9ee258a8345d234",
          from_cache: true,
          valid_rule_count: 142329,
          skipped_malformed_count: 0,
          cache_bytes: 6585057,
          compile_ms: 131,
          audit: {
            total_lines: 150954,
            blank_lines: 1200,
            comment_and_header_lines: 1793,
            duplicate_lines: 5632,
            valid_unique_rules: 142329,
            valid_network_rules: 100437,
            valid_cosmetic_rules: 41892,
            malformed_unique_lines: 0,
            accounting_exact: true,
            malformed_by_reason: {},
            malformed_samples: [],
          },
        }
      : null,
    layer_a_file_valid_rules: 142329,
    layer_a_file_non_comment_lines: 147961,
    layer_b_loaded: loaded && status.layer_b === "ON",
    layer_b_source_kind:
      loaded && status.layer_b === "ON" ? "bundled_resource_domain_blocklist" : "unloaded",
    layer_b_list_path:
      "%LOCALAPPDATA%\\DriveShift\\antiads\\lists\\antiads-domain-blocklist.txt",
    layer_b_file_planned_unique_hosts: 97410,
    layer_b_file_planned_entries: 97410,
    layer_b_unique_domains: loaded && status.layer_b === "ON" ? 97410 : 0,
    layer_b_hickory_entries: loaded && status.layer_b === "ON" ? 97410 : 0,
    layer_b_silent_drops: 0,
    rules_match_inventory: true,
    rules_loaded_total:
      loaded ? (status.layer_b === "ON" ? 239739 : 142329) : 0,
    rules_planned_total: 239739,
  };

  const diag: AntiAdsDiag = {
    status,
    inventory,
    memory: {
      pid: 20680,
      working_set_bytes: 49_807_360,
      peak_working_set_bytes: 53_477_376,
      private_bytes: 36_175_872,
      working_set_mb: 47.5,
      peak_working_set_mb: 51.0,
      private_mb: 34.5,
    },
    footprint_breakdown: loaded
      ? {
          startup_before_ipc_and_ui: {
            pid: 20680,
            working_set_bytes: 28_000_000,
            peak_working_set_bytes: 29_000_000,
            private_bytes: 18_000_000,
            working_set_mb: 26.7,
            peak_working_set_mb: 27.6,
            private_mb: 17.2,
          },
          app_base_and_ipc_before_enable: {
            pid: 20680,
            working_set_bytes: 30_000_000,
            peak_working_set_bytes: 31_000_000,
            private_bytes: 19_500_000,
            working_set_mb: 28.6,
            peak_working_set_mb: 29.6,
            private_mb: 18.6,
          },
          after_layer_a: {
            pid: 20680,
            working_set_bytes: 37_000_000,
            peak_working_set_bytes: 39_000_000,
            private_bytes: 24_800_000,
            working_set_mb: 35.3,
            peak_working_set_mb: 37.2,
            private_mb: 23.6,
          },
          after_layer_b: {
            pid: 20680,
            working_set_bytes: 49_807_360,
            peak_working_set_bytes: 53_477_376,
            private_bytes: 36_175_872,
            working_set_mb: 47.5,
            peak_working_set_mb: 51.0,
            private_mb: 34.5,
          },
          ipc_and_app_runtime_ws_delta_mb: 1.9,
          ipc_and_app_runtime_private_delta_mb: 1.4,
          layer_a_ws_delta_mb: 6.7,
          layer_a_private_delta_mb: 5.0,
          layer_a_peak_delta_mb: 7.6,
          layer_a_from_cache: true,
          layer_a_cache_bytes: 6585057,
          layer_b_ws_delta_mb: 12.21,
          layer_b_private_delta_mb: 11.32,
          layer_b_peak_delta_mb: 13.58,
          layer_b_unique_domains: 97410,
          layer_b_hickory_entries: 97410,
          total_enable_ws_delta_mb: 18.91,
          total_enable_private_delta_mb: 16.32,
          total_enable_peak_delta_mb: 21.18,
          layer_b_exceeds_15mb_budget: false,
          layer_b_reduction_proposals: [],
        }
      : null,
    port_53_all_listeners: status.port_53_shared_with,
    network: {
      all_adapters: [],
      eligible_adapters: [],
      skipped_adapters: baseSkipped,
      warp_service_running: status.warp_detected,
      warp_dns_active: status.warp_detected,
    },
    wal_path: "%LOCALAPPDATA%\\DriveShift\\antiads\\dns_wal.json",
    wal_exists: status.layer_b === "ON" || status.blocking_modal,
    wal_snapshot: null,
    last_elevation: null,
    doh_bypass: {
      bypass_detected: status.doh_bypass_detected,
      warning_vi: status.doh_warning_vi,
      probes: [
        {
          source: "Microsoft Edge",
          path: "HKLM/HKCU Policies\\Edge\\DnsOverHttpsMode",
          detected_value: status.doh_bypass_detected ? "automatic" : "off",
          bypasses_layer_b: status.doh_bypass_detected,
        },
        {
          source: "Google Chrome",
          path: "HKLM/HKCU Policies\\Chrome\\DnsOverHttpsMode",
          detected_value: "off",
          bypasses_layer_b: false,
        },
        {
          source: "Mozilla Firefox",
          path: "prefs.js network.trr.mode",
          detected_value: "not_installed",
          bypasses_layer_b: false,
        },
      ],
    },
    dns_stats: {
      day: now.slice(0, 10),
      total_blocked: 0,
      by_layer: {},
      by_category: {},
      by_domain: {},
    },
    startup_recovery: recovery,
  };

  return { status, inventory, diag, recovery };
}

interface AntiAdsStoreState {
  status: AntiAdsStatus | null;
  inventory: AntiAdsInventory | null;
  diag: AntiAdsDiag | null;
  listsMeta: AntiAdsFilterListsMeta | null;
  recovery: AntiAdsStartupRecoveryInfo | null;
  recoveryModalOpen: boolean;
  loading: boolean;
  busy: boolean;
  updatingLists: boolean;
  launchingMedia: CleanMediaPlatform | null;
  diagLoading: boolean;
  checkingExtension: boolean;
  recovering: boolean;
  celebrationKey: number;

  // Read-only initial query (NEVER enables Anti-Ads — L13!)
  loadInitial: () => Promise<void>;
  refreshStatusAndInventory: () => Promise<AntiAdsStatus | null>;
  loadDiag: () => Promise<AntiAdsDiag | null>;

  // Explicit user-initiated actions only
  enableMaster: (options?: { installYoutubeCa?: boolean }) => Promise<void>;
  disableMaster: () => Promise<void>;
  recoverDnsNow: () => Promise<void>;
  installYoutubeCa: () => Promise<void>;
  removeYoutubeCa: () => Promise<void>;
  runProxySelfTest: () => Promise<void>;
  syncStoreExtension: (chromeStoreId?: string, edgeStoreId?: string) => Promise<void>;
  emergencyRescue: () => Promise<void>;
  updateListsNow: () => Promise<void>;
  launchCleanMedia: (
    platform: CleanMediaPlatform,
    options?: { launch?: boolean; createShortcut?: boolean }
  ) => Promise<void>;

  // Live event handlers from Tauri backend
  applyStatusEvent: (status: AntiAdsStatus) => void;
  applyRecoveredEvent: (info: AntiAdsStartupRecoveryInfo) => void;
}

function isProtectedState(s: AntiAdsLayerState | undefined): boolean {
  return s === "ON";
}

export const useAntiAdsStore = create<AntiAdsStoreState>((set, get) => ({
  status: null,
  inventory: null,
  diag: null,
  listsMeta: null,
  recovery: null,
  recoveryModalOpen: false,
  loading: false,
  busy: false,
  updatingLists: false,
  launchingMedia: null,
  diagLoading: false,
  checkingExtension: false,
  recovering: false,
  celebrationKey: 0,

  loadInitial: async () => {
    const scenario = getPreviewScenario();
    if (scenario) {
      const fx = buildPreviewFixture(scenario);
      set({
        status: fx.status,
        inventory: fx.inventory,
        diag: fx.diag,
        recovery: fx.recovery,
        recoveryModalOpen: Boolean(fx.status.blocking_modal || fx.recovery?.blocking_modal),
        loading: false,
      });
      return;
    }

    set({ loading: true });
    try {
      const [status, inventory, listsMeta] = await Promise.all([
        api.antiadsStatus(),
        api.antiadsInventory().catch(() => null),
        api.antiadsGetListsMeta().catch(() => null),
      ]);
      const rec = status.recovered_on_startup ?? get().recovery;
      set({
        status,
        inventory: inventory ?? get().inventory,
        listsMeta: listsMeta ?? get().listsMeta,
        recovery: rec,
        recoveryModalOpen: Boolean(status.blocking_modal || rec?.blocking_modal),
      });
    } catch {
      // Fail quietly on initial probe; UI displays retry button cleanly
    } finally {
      set({ loading: false });
    }
  },

  refreshStatusAndInventory: async () => {
    const scenario = getPreviewScenario();
    if (scenario) {
      const fx = buildPreviewFixture(scenario);
      set({
        status: fx.status,
        inventory: fx.inventory,
        diag: fx.diag,
      });
      return fx.status;
    }

    set({ checkingExtension: true });
    try {
      const [status, inventory] = await Promise.all([
        api.antiadsStatus(),
        api.antiadsInventory().catch(() => null),
      ]);
      const prev = get().status;
      const becameOn = !isProtectedState(prev?.master) && isProtectedState(status.master);
      set((state) => ({
        status,
        inventory: inventory ?? state.inventory,
        recoveryModalOpen: Boolean(status.blocking_modal || state.recovery?.blocking_modal),
        celebrationKey: becameOn ? state.celebrationKey + 1 : state.celebrationKey,
      }));
      return status;
    } catch {
      return null;
    } finally {
      set({ checkingExtension: false });
    }
  },

  loadDiag: async () => {
    const scenario = getPreviewScenario();
    if (scenario) {
      const fx = buildPreviewFixture(scenario);
      set({ diag: fx.diag, status: fx.status, inventory: fx.inventory });
      return fx.diag;
    }

    set({ diagLoading: true });
    try {
      const diag = await api.antiadsDiag();
      set({
        diag,
        status: diag.status,
        inventory: diag.inventory,
      });
      return diag;
    } catch {
      return null;
    } finally {
      set({ diagLoading: false });
    }
  },

  enableMaster: async (options) => {
    if (get().busy) return;
    const isEn = useAppStore.getState().bootstrap?.settings.language === "en";
    const pushToast = useAppStore.getState().pushToast;
    const installYoutubeCa = options?.installYoutubeCa ?? true;

    const scenario = getPreviewScenario();
    if (scenario) {
      set({ busy: true });
      await new Promise((r) => setTimeout(r, 420));
      const fx = buildPreviewFixture("on");
      set((s) => ({
        status: fx.status,
        inventory: fx.inventory,
        diag: fx.diag,
        busy: false,
        celebrationKey: s.celebrationKey + 1,
      }));
      return;
    }

    // Optimistically reflect STARTING state while awaiting UAC / engine load
    set((state) => ({
      busy: true,
      status: state.status
        ? { ...state.status, master: "STARTING" }
        : state.status,
    }));

    try {
      const res = await api.antiadsEnable({
        enableLayerA: true,
        enableLayerB: false,
        applySystemDns: false,
        allowUac: false,
        enableLocalProxy: true,
        applySystemProxy: true,
        enableYoutubeMitm: true,
        installYoutubeCa,
      });
      const becameOn = res.status.master === "ON";
      set((state) => ({
        status: res.status,
        inventory: res.inventory,
        recoveryModalOpen: Boolean(res.status.blocking_modal),
        celebrationKey: becameOn ? state.celebrationKey + 1 : state.celebrationKey,
      }));

      // Truthful feedback without ever faking green or retrying UAC (D3/G1/L10)
      if (res.status.reason_code === "ELEVATION_CANCELLED") {
        pushToast(
          "warning",
          isEn
            ? "UAC prompt was declined — Layer B could not write system DNS (Degraded mode)."
            : "Bạn đã chọn Không (No) trên hộp thoại UAC — Lớp B chưa thể ghi DNS hệ thống."
        );
      } else if (res.status.master === "ON") {
        pushToast(
          "success",
          isEn
            ? "Anti-Ads protection enabled."
            : "Đã bật bảo vệ Anti-Ads thành công."
        );
      } else if (
        res.status.master === "DEGRADED" ||
        res.status.master === "OVERRIDDEN"
      ) {
        pushToast(
          "warning",
          res.status.detail ||
            (isEn
              ? "Anti-Ads started in degraded mode."
              : "Anti-Ads đang hoạt động ở chế độ giới hạn.")
        );
      } else if (res.status.master === "ERROR") {
        pushToast(
          "error",
          res.status.detail ||
            (isEn
              ? "Failed to enable Anti-Ads."
              : "Không thể bật Anti-Ads.")
        );
      }
    } catch (err) {
      pushToast("error", String(err));
      await get().refreshStatusAndInventory();
    } finally {
      set({ busy: false });
    }
  },

  disableMaster: async () => {
    if (get().busy) return;
    const isEn = useAppStore.getState().bootstrap?.settings.language === "en";
    const pushToast = useAppStore.getState().pushToast;

    const scenario = getPreviewScenario();
    if (scenario) {
      set({ busy: true });
      await new Promise((r) => setTimeout(r, 320));
      const fx = buildPreviewFixture("off");
      set({ status: fx.status, inventory: fx.inventory, diag: fx.diag, busy: false });
      return;
    }

    set({ busy: true });
    try {
      const res = await api.antiadsDisable({ allowUac: false });
      const inv = await api.antiadsInventory().catch(() => null);
      set((state) => ({
        status: res.status,
        inventory: inv ?? state.inventory,
        recoveryModalOpen: Boolean(res.status.blocking_modal),
      }));
      if (res.status.master === "OFF") {
        pushToast(
          "info",
          isEn
            ? "Anti-Ads disabled; System Proxy and original DNS restored."
            : "Đã tắt Anti-Ads, khôi phục System Proxy và DNS gốc."
        );
      } else if (res.status.reason_code === "ELEVATION_CANCELLED") {
        pushToast(
          "warning",
          isEn
            ? "UAC declined — system DNS could not be restored automatically."
            : "Bạn đã từ chối UAC — chưa thể khôi phục DNS hệ thống."
        );
      }
    } catch (err) {
      pushToast("error", String(err));
      await get().refreshStatusAndInventory();
    } finally {
      set({ busy: false });
    }
  },

  recoverDnsNow: async () => {
    if (get().recovering) return;
    const isEn = useAppStore.getState().bootstrap?.settings.language === "en";
    const pushToast = useAppStore.getState().pushToast;

    const scenario = getPreviewScenario();
    if (scenario) {
      set({ recovering: true });
      await new Promise((r) => setTimeout(r, 400));
      const fx = buildPreviewFixture("off");
      set({
        status: fx.status,
        inventory: fx.inventory,
        recovery: null,
        recoveryModalOpen: false,
        recovering: false,
      });
      pushToast(
        "success",
        isEn
          ? "Original network DNS restored cleanly."
          : "Đã khôi phục DNS mạng gốc thành công."
      );
      return;
    }

    set({ recovering: true });
    try {
      const rec = await api.antiadsRecoverDns(true);
      const latestStatus = await api.antiadsStatus().catch(() => get().status);
      const stillBlocked = Boolean(rec.blocking_modal || latestStatus?.blocking_modal);
      set({
        recovery: rec,
        status: latestStatus,
        recoveryModalOpen: stillBlocked,
      });
      if (rec.recovered && !stillBlocked) {
        pushToast(
          "success",
          isEn
            ? "Original network DNS restored cleanly."
            : "Đã khôi phục DNS mạng gốc thành công."
        );
      } else {
        pushToast(
          "warning",
          rec.detail ||
            (isEn
              ? "UAC confirmation is still required to restore network DNS."
              : "Vẫn cần xác nhận UAC để khôi phục DNS gốc.")
        );
      }
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      set({ recovering: false });
    }
  },

  installYoutubeCa: async () => {
    if (get().busy) return;
    const isEn = useAppStore.getState().bootstrap?.settings.language === "en";
    const pushToast = useAppStore.getState().pushToast;
    set({ busy: true });
    try {
      const updated = await api.antiadsInstallYoutubeCa();
      set({ status: updated });
      if (updated.ca_trusted) {
        pushToast(
          "success",
          isEn
            ? "Local YouTube filter certificate trusted — YouTube ads will now be stripped directly!"
            : "Đã kích hoạt chứng chỉ lọc YouTube cục bộ (100% ngân hàng/ví vẫn đi thẳng)!"
        );
      } else if (updated.ca_declined) {
        pushToast(
          "warning",
          isEn
            ? "Certificate confirmation declined — Tier 1 Proxy still blocks web ads."
            : "Bạn đã từ chối cài chứng chỉ — Proxy tầng 1 vẫn chặn quảng cáo web bình thường."
        );
      }
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      set({ busy: false });
    }
  },

  removeYoutubeCa: async () => {
    if (get().busy) return;
    const isEn = useAppStore.getState().bootstrap?.settings.language === "en";
    const pushToast = useAppStore.getState().pushToast;
    set({ busy: true });
    try {
      const updated = await api.antiadsRemoveYoutubeCa();
      set({ status: updated });
      pushToast(
        "info",
        isEn
          ? "Removed DriveShift local YouTube CA from Windows CurrentUser\\Root."
          : "Đã gỡ sạch chứng chỉ lọc YouTube cục bộ khỏi Windows."
      );
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      set({ busy: false });
    }
  },

  runProxySelfTest: async () => {
    const isEn = useAppStore.getState().bootstrap?.settings.language === "en";
    const pushToast = useAppStore.getState().pushToast;
    try {
      const res = await api.antiadsProxySelfTest();
      set((state) => ({
        status: state.status
          ? { ...state.status, proxy_self_test: res }
          : state.status,
      }));
      pushToast(
        res.passed ? "success" : "warning",
        res.passed
          ? isEn
            ? `Self-test PASS on ${res.proxy_addr} (ad.doubleclick.net blocked 403, banks bypassed)`
            : `Kiểm chứng PASS (${res.proxy_addr}): chặn thật ad.doubleclick.net (403) & giữ ngân hàng đi thẳng`
          : res.detail
      );
    } catch (err) {
      pushToast("error", String(err));
    }
  },

  syncStoreExtension: async (chromeStoreId?: string, edgeStoreId?: string) => {
    const isEn = useAppStore.getState().bootstrap?.settings.language === "en";
    const pushToast = useAppStore.getState().pushToast;
    try {
      const updated = await api.antiadsSyncStoreExtension(chromeStoreId, edgeStoreId);
      set({ status: updated });
      pushToast(
        "info",
        updated.store_registry_sync?.detail ||
          (isEn ? "Browser sync complete." : "Đã đồng bộ trình duyệt.")
      );
    } catch (err) {
      pushToast("error", String(err));
    }
  },

  emergencyRescue: async () => {
    if (get().busy) return;
    const isEn = useAppStore.getState().bootstrap?.settings.language === "en";
    const pushToast = useAppStore.getState().pushToast;
    set({ busy: true });
    try {
      const updated = await api.antiadsEmergencyRescue();
      set({ status: updated });
      pushToast(
        "success",
        isEn
          ? "Windows network proxy restored cleanly (zero Admin required)."
          : "Đã khôi phục cài đặt mạng Windows gốc thành công (không cần Admin)."
      );
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      set({ busy: false });
    }
  },

  updateListsNow: async () => {
    if (get().updatingLists) return;
    const isEn = useAppStore.getState().bootstrap?.settings.language === "en";
    const pushToast = useAppStore.getState().pushToast;
    set({ updatingLists: true });
    try {
      const res = await api.antiadsUpdateListsNow();
      set({ listsMeta: res.meta });
      await get().refreshStatusAndInventory();
      pushToast(
        res.changed ? "success" : "info",
        res.changed
          ? isEn
            ? `Updated ${res.meta.valid_rules.toLocaleString()} rules & ${res.meta.unique_domains.toLocaleString()} domains (${(res.duration_ms / 1000).toFixed(1)}s).`
            : `Đã cập nhật ${res.meta.valid_rules.toLocaleString()} quy tắc & ${res.meta.unique_domains.toLocaleString()} tên miền QC (${(res.duration_ms / 1000).toFixed(1)}s).`
          : isEn
            ? "Filter lists are already up to date (SHA-256 verified)."
            : "Bộ lọc đã ở phiên bản mới nhất (đã xác thực SHA-256)."
      );
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      set({ updatingLists: false });
    }
  },

  launchCleanMedia: async (platform, options) => {
    if (get().launchingMedia) return;
    const launch = options?.launch ?? true;
    const createShortcut = options?.createShortcut ?? false;
    const pushToast = useAppStore.getState().pushToast;
    set({ launchingMedia: platform });
    try {
      // 1-Click Magic: when launching a clean media window while shield is OFF, auto-enable first!
      if (launch && get().status?.master !== "ON") {
        await get().enableMaster();
      }
      const res = await api.antiadsLaunchCleanMedia(platform, launch, createShortcut);
      pushToast("success", res.detail);
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      set({ launchingMedia: null });
    }
  },

  applyStatusEvent: (status) => {
    const prev = get().status;
    const becameOn = !isProtectedState(prev?.master) && isProtectedState(status.master);
    set((state) => ({
      status,
      recovery: status.recovered_on_startup ?? state.recovery,
      recoveryModalOpen: Boolean(
        status.blocking_modal || status.recovered_on_startup?.blocking_modal
      ),
      celebrationKey: becameOn ? state.celebrationKey + 1 : state.celebrationKey,
    }));
    // Refresh inventory quietly whenever desktop layers change state
    if (prev?.layer_a !== status.layer_a || prev?.layer_b !== status.layer_b) {
      void api
        .antiadsInventory()
        .then((inventory) => set({ inventory }))
        .catch(() => {});
    }
  },

  applyRecoveredEvent: (info) => {
    const isEn = useAppStore.getState().bootstrap?.settings.language === "en";
    const pushToast = useAppStore.getState().pushToast;
    set({
      recovery: info,
      recoveryModalOpen: Boolean(info.blocking_modal),
    });
    if (info.recovered && !info.blocking_modal) {
      pushToast(
        "success",
        isEn
          ? "Automatically restored original DNS after previous unexpected shutdown."
          : "Đã tự động khôi phục DNS gốc sau lần tắt đột ngột."
      );
    }
  },
}));
