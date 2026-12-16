import { useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Archive,
  CornerDownLeft,
  Cpu,
  FolderOpen,
  Gamepad2,
  Search,
  ShieldCheck,
  Terminal,
  Zap,
} from "lucide-react";
import { formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { api } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";
import type { ParsedIntent } from "../types";

const QUICK_COMMANDS_VI = [
  "trống 40gb ổ C trừ Steam",
  "chuyển game Valorant sang ổ D",
  "quét file ẩn ổ C",
  "tìm ảnh trùng trong Pictures",
  "nén thư mục Genshin",
  "dọn tàn dư app đã gỡ",
];

const QUICK_COMMANDS_EN = [
  "free 40gb on C: exclude Steam",
  "move game Valorant to D:",
  "scan hidden files on C:",
  "find similar photos in Pictures",
  "compress Genshin folder",
  "clean app leftovers",
];

interface LocalSearchHit {
  id: string;
  kind: "PRESET" | "GAME" | "VAULT";
  title: string;
  path: string;
  sizeBytes: number;
}

export function CommandPalette() {
  const open = useAppStore((s) => s.commandPaletteOpen);
  const setOpen = useAppStore((s) => s.setCommandPaletteOpen);
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const setCockpitSubTab = useAppStore((s) => s.setCockpitSubTab);
  const setVaultSubTab = useAppStore((s) => s.setVaultSubTab);
  const setPresetCategoryFilter = useAppStore((s) => s.setPresetCategoryFilter);
  const setVaultAutoOpenSurvivalKit = useAppStore(
    (s) => s.setVaultAutoOpenSurvivalKit
  );
  const solveAutopilotPlan = useAppStore((s) => s.solveAutopilotPlan);
  const loadSafeCaches = useAppStore((s) => s.loadSafeCaches);
  const loadPresets = useAppStore((s) => s.loadPresets);
  const runDuplicateScan = useAppStore((s) => s.runDuplicateScan);
  const runXrayScan = useAppStore((s) => s.runXrayScan);
  const runPhotoScan = useAppStore((s) => s.runPhotoScan);
  const runLeftoverScan = useAppStore((s) => s.runLeftoverScan);
  const inspectCompactorFolder = useAppStore((s) => s.inspectCompactorFolder);
  const setGameFilterQuery = useAppStore((s) => s.setGameFilterQuery);
  const discoverGames = useAppStore((s) => s.discoverGames);
  const addDroppedPaths = useAppStore((s) => s.addDroppedPaths);
  const presets = useAppStore((s) => s.presets);
  const gameReport = useAppStore((s) => s.gameReport);
  const relocatedItems = useAppStore((s) => s.relocatedItems);
  const bootstrap = useAppStore((s) => s.bootstrap);
  const lang = useLanguage();
  const isEn = lang === "en";

  const [query, setQuery] = useState("");
  const [parsed, setParsed] = useState<ParsedIntent | null>(null);
  const [latencyUs, setLatencyUs] = useState<number | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  // Global Ctrl+K & Escape shortcut
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setOpen(!useAppStore.getState().commandPaletteOpen);
      } else if (
        e.key === "Escape" &&
        useAppStore.getState().commandPaletteOpen
      ) {
        e.preventDefault();
        setOpen(false);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [setOpen]);

  useEffect(() => {
    if (open) {
      setQuery("");
      setParsed(null);
      setLatencyUs(null);
      setTimeout(() => inputRef.current?.focus(), 20);
    }
  }, [open]);

  // Deterministic live Rust intent parsing on every keystroke (<1 ms)
  useEffect(() => {
    if (!open) return;
    const trimmed = query.trim();
    if (!trimmed) {
      setParsed(null);
      setLatencyUs(null);
      return;
    }
    let cancelled = false;
    const t0 = performance.now();
    void api.parseIntent(trimmed).then((res) => {
      if (cancelled) return;
      setParsed(res);
      setLatencyUs(Math.max(1, Math.round((performance.now() - t0) * 1000)));
    });
    return () => {
      cancelled = true;
    };
  }, [query, open]);

  // Instant Local Search across discovered Presets, Games, and Relocated Vault Items
  const localHits = useMemo<LocalSearchHit[]>(() => {
    const q = query.trim().toLowerCase();
    if (q.length < 2) return [];
    const out: LocalSearchHit[] = [];

    for (const g of gameReport?.games ?? []) {
      if (`${g.title} ${g.installPath}`.toLowerCase().includes(q)) {
        out.push({
          id: `g-${g.id}`,
          kind: "GAME",
          title: g.title,
          path: g.installPath,
          sizeBytes: g.sizeBytes,
        });
      }
    }
    for (const p of presets) {
      if (`${p.name} ${p.path}`.toLowerCase().includes(q)) {
        out.push({
          id: `p-${p.id}`,
          kind: "PRESET",
          title: p.name,
          path: p.path,
          sizeBytes: p.sizeBytes,
        });
      }
    }
    for (const v of relocatedItems) {
      if (
        `${v.originalPath} ${v.currentTargetPath}`.toLowerCase().includes(q)
      ) {
        const name = v.originalPath.split(/[\\/]/).pop() ?? v.originalPath;
        out.push({
          id: `v-${v.id}`,
          kind: "VAULT",
          title: name,
          path: v.originalPath,
          sizeBytes: v.sizeBytes,
        });
      }
    }
    return out.slice(0, 5);
  }, [query, presets, gameReport, relocatedItems]);

  const executeIntent = async (intent: ParsedIntent) => {
    setOpen(false);
    switch (intent.type) {
      case "SOLVE_GOAL": {
        setActiveTab("autopilot");
        const gb = Math.max(1, Math.round(intent.targetBytes / 1024 ** 3));
        await solveAutopilotPlan({
          targetGb: gb,
          sourceDrive: intent.sourceDrive,
          strategy: intent.strategy,
          excludeTerms: intent.excludeTerms ?? [],
        });
        break;
      }
      case "CLEAN_CACHES": {
        setActiveTab("cockpit");
        setCockpitSubTab("scanner");
        await loadSafeCaches();
        break;
      }
      case "FILTER_PRESETS": {
        setActiveTab("cockpit");
        setCockpitSubTab("presets");
        setPresetCategoryFilter(intent.category ?? "ALL");
        await loadPresets(20);
        break;
      }
      case "SCAN_DUPLICATES": {
        setActiveTab("cockpit");
        setCockpitSubTab("dedup");
        const root = bootstrap?.userProfilePath ?? "C:\\Users";
        await runDuplicateScan(root, intent.minSizeMb);
        break;
      }
      case "SCAN_XRAY": {
        setActiveTab("cockpit");
        setCockpitSubTab("xray");
        await runXrayScan(intent.rootPath, true);
        break;
      }
      case "SCAN_SIMILAR_PHOTOS": {
        setActiveTab("cockpit");
        setCockpitSubTab("photos");
        const profile = bootstrap?.userProfilePath ?? "C:\\Users";
        const resolved = intent.rootPath
          ? intent.rootPath.includes(":\\")
            ? intent.rootPath
            : `${profile}\\${intent.rootPath}`
          : `${profile}\\Pictures`;
        await runPhotoScan(resolved);
        break;
      }
      case "SCAN_LEFTOVERS": {
        setActiveTab("cockpit");
        setCockpitSubTab("optimize");
        await runLeftoverScan(5, 14);
        break;
      }
      case "COMPRESS_FOLDER": {
        setActiveTab("cockpit");
        setCockpitSubTab("optimize");
        if (intent.targetQuery) {
          const q = intent.targetQuery.toLowerCase();
          const matchedPreset = presets.find((p) =>
            `${p.name} ${p.path}`.toLowerCase().includes(q)
          );
          const matchedGame = gameReport?.games.find((g) =>
            `${g.title} ${g.installPath}`.toLowerCase().includes(q)
          );
          const path = matchedGame?.installPath ?? matchedPreset?.path;
          if (path) {
            await inspectCompactorFolder(path);
          }
        }
        break;
      }
      case "OPEN_GAME_RELOCATOR": {
        setActiveTab("cockpit");
        setCockpitSubTab("games");
        setGameFilterQuery(intent.gameQuery ?? "");
        if (!gameReport) {
          await discoverGames();
        }
        break;
      }
      case "INSPECT_VAULT": {
        setActiveTab("vault");
        setVaultSubTab("links");
        if (intent.reattachMode) {
          setVaultAutoOpenSurvivalKit(true);
        }
        break;
      }
      case "OPEN_RULES": {
        setActiveTab("guardian");
        break;
      }
      case "UNKNOWN":
        break;
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = query.trim();
    if (!trimmed) return;
    const intent = parsed ?? (await api.parseIntent(trimmed));
    if (intent.type !== "UNKNOWN") {
      await executeIntent(intent);
    }
  };

  const quickChips = isEn ? QUICK_COMMANDS_EN : QUICK_COMMANDS_VI;

  return (
    <AnimatePresence>
      {open && (
        <div
          className="fixed inset-0 z-50 flex items-start justify-center bg-black/60 pt-[10vh] px-4 backdrop-blur-[2px]"
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) setOpen(false);
          }}
        >
          <motion.div
            initial={{ opacity: 0, y: -10, scale: 0.985 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -8, scale: 0.985 }}
            transition={{ duration: 0.14 }}
            className="w-full max-w-[640px] overflow-hidden rounded-xl border border-[var(--border-strong)] bg-[var(--bg-card)] shadow-2xl"
          >
            {/* Input Bar */}
            <form
              onSubmit={handleSubmit}
              className="hairline-b flex items-center gap-3 px-4 py-3.5"
            >
              <Search className="h-4 w-4 shrink-0 text-[var(--accent)]" />
              <input
                ref={inputRef}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder={
                  isEn
                    ? 'Ask offline (e.g. "free 40gb on C: exclude Steam", "move Valorant to D:")...'
                    : 'Gõ lệnh ghép không cần AI (VD: "trống 40gb ổ C trừ Steam", "chuyển Valorant sang D:")...'
                }
                className="w-full bg-transparent text-[14px] font-medium text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none"
              />
              <kbd className="shrink-0 rounded border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-muted)]">
                ESC
              </kbd>
            </form>

            {/* Live Deterministic Rust Intent Preview + Instant Local Search */}
            <div className="p-3.5 space-y-3">
              {parsed ? (
                <div className="space-y-2.5">
                  <div className="flex items-center justify-between text-[11px]">
                    <span className="inline-flex items-center gap-1.5 font-mono font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                      <Cpu className="h-3.5 w-3.5 text-[var(--accent)]" />
                      {isEn
                        ? "Multi-Constraint Rust Parser"
                        : "Bộ phân tích lệnh ghép Rust thuần"}
                    </span>
                    <span className="font-mono text-[10.5px] text-[var(--ok)]">
                      {latencyUs ? `${(latencyUs / 1000).toFixed(2)} ms` : "<1 ms"}{" "}
                      · 0 tokens · Offline
                    </span>
                  </div>

                  {parsed.type !== "UNKNOWN" ? (
                    <button
                      type="button"
                      onClick={() => void executeIntent(parsed)}
                      className="flex w-full items-center justify-between gap-3 rounded-lg border border-[var(--accent)]/40 bg-[var(--accent-soft)] px-3.5 py-3 text-left transition hover:border-[var(--accent)]"
                    >
                      <div className="min-w-0">
                        <div className="flex items-center gap-2">
                          <span className="rounded bg-[var(--accent)] px-1.5 py-0.5 font-mono text-[10px] font-bold text-white">
                            {parsed.type}
                          </span>
                          <span className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
                            {isEn ? parsed.summaryEn : parsed.summaryVi}
                          </span>
                        </div>
                        <p className="mt-1 text-[11.5px] text-[var(--text-secondary)]">
                          {isEn
                            ? "Zero-hallucination dry-run preview executes before any byte moves."
                            : "Chạy Dry-Run kiểm tra an toàn trước khi đụng bất kỳ byte dữ liệu nào."}
                        </p>
                      </div>
                      <span className="inline-flex shrink-0 items-center gap-1 rounded border border-[var(--border-strong)] bg-[var(--bg-card)] px-2 py-1 font-mono text-[11px] font-semibold text-[var(--text-primary)]">
                        Enter
                        <CornerDownLeft className="h-3 w-3" />
                      </span>
                    </button>
                  ) : localHits.length === 0 ? (
                    <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-3">
                      <p className="text-[12px] font-medium text-[var(--text-secondary)]">
                        {isEn
                          ? "No exact storage command matched. Try one of these instant intents:"
                          : "Chưa khớp lệnh lưu trữ. Thử chọn nhanh một trong các lệnh sau:"}
                      </p>
                      <div className="mt-2 flex flex-wrap gap-1.5">
                        {(isEn
                          ? parsed.suggestionsEn
                          : parsed.suggestionsVi
                        ).map((sug) => (
                          <button
                            key={sug}
                            type="button"
                            onClick={() => setQuery(sug)}
                            className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-card)] px-2.5 py-1 font-mono text-[11px] text-[var(--text-primary)] hover:border-[var(--accent)] transition"
                          >
                            {sug}
                          </button>
                        ))}
                      </div>
                    </div>
                  ) : null}

                  {/* Instant Local Search Results */}
                  {localHits.length > 0 && (
                    <div className="space-y-1.5 pt-1">
                      <p className="font-mono text-[10.5px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                        {isEn
                          ? "Instant Local Matches (Jump Directly)"
                          : "Khớp nhanh trên máy (Thao tác tức thì)"}
                      </p>
                      {localHits.map((hit) => (
                        <div
                          key={hit.id}
                          className="flex items-center justify-between gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2"
                        >
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-2">
                              <span className="rounded bg-[var(--bg-card)] px-1.5 py-0.5 font-mono text-[9.5px] font-bold text-[var(--accent)]">
                                {hit.kind}
                              </span>
                              <span className="truncate text-[12.5px] font-semibold text-[var(--text-primary)]">
                                {hit.title}
                              </span>
                              <span className="font-mono text-[11px] text-[var(--text-muted)] tabular-nums">
                                {formatBytes(hit.sizeBytes)}
                              </span>
                            </div>
                            <p className="truncate font-mono text-[10.5px] text-[var(--text-muted)]">
                              {hit.path}
                            </p>
                          </div>

                          <div className="flex shrink-0 items-center gap-1.5">
                            {hit.kind === "VAULT" ? (
                              <button
                                type="button"
                                onClick={() => {
                                  setOpen(false);
                                  setActiveTab("vault");
                                }}
                                className="rounded bg-[var(--bg-card)] px-2 py-1 text-[11px] font-semibold text-[var(--text-primary)] hover:text-[var(--accent)]"
                              >
                                Vault
                              </button>
                            ) : (
                              <>
                                <button
                                  type="button"
                                  onClick={() => {
                                    setOpen(false);
                                    if (hit.kind === "GAME") {
                                      setActiveTab("cockpit");
                                      setCockpitSubTab("games");
                                      setGameFilterQuery(hit.title);
                                    } else {
                                      setActiveTab("cockpit");
                                      setCockpitSubTab("manual");
                                      void addDroppedPaths([hit.path]);
                                    }
                                  }}
                                  className="inline-flex items-center gap-1 rounded bg-[var(--accent)] px-2 py-1 text-[11px] font-semibold text-white"
                                >
                                  {hit.kind === "GAME" ? (
                                    <Gamepad2 className="h-3 w-3" />
                                  ) : (
                                    <FolderOpen className="h-3 w-3" />
                                  )}
                                  <span>{isEn ? "Move" : "Chuyển"}</span>
                                </button>
                                <button
                                  type="button"
                                  onClick={() => {
                                    setOpen(false);
                                    setActiveTab("cockpit");
                                    setCockpitSubTab("optimize");
                                    void inspectCompactorFolder(hit.path);
                                  }}
                                  className="inline-flex items-center gap-1 rounded bg-[var(--bg-card)] px-2 py-1 text-[11px] font-semibold text-[var(--text-primary)] hover:text-[var(--accent)]"
                                >
                                  <Archive className="h-3 w-3" />
                                  <span>LZX</span>
                                </button>
                              </>
                            )}
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              ) : (
                <div className="space-y-2.5">
                  <div className="flex items-center justify-between text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                    <span className="inline-flex items-center gap-1.5">
                      <Zap className="h-3.5 w-3.5 text-[var(--accent)]" />
                      {isEn
                        ? "Multi-Constraint Offline Intents"
                        : "Lệnh ghép tức thì (Không cần AI)"}
                    </span>
                    <span className="inline-flex items-center gap-1 font-mono text-[10px] text-[var(--ok)]">
                      <ShieldCheck className="h-3 w-3" />
                      100% Pure Rust
                    </span>
                  </div>
                  <div className="grid grid-cols-2 gap-1.5">
                    {quickChips.map((chip) => (
                      <button
                        key={chip}
                        type="button"
                        onClick={() => setQuery(chip)}
                        className="flex items-center gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-2 text-left font-mono text-[11.5px] text-[var(--text-primary)] hover:border-[var(--accent)]/60 transition"
                      >
                        <Terminal className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                        <span className="truncate">{chip}</span>
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </div>
          </motion.div>
        </div>
      )}
    </AnimatePresence>
  );
}
