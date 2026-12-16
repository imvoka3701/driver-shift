import { useEffect, useState } from "react";
import { ArrowDownToLine, Globe, Moon, Sun } from "lucide-react";
import { RELEASE_INFO } from "../data/release";
import { BrandMark } from "./BrandMark";

export type SiteLang = "vi" | "en";

interface NavbarProps {
  dark: boolean;
  lang: SiteLang;
  onToggleTheme: () => void;
  onToggleLang: () => void;
}

const SCROLL_SPY_IDS = [
  "autopilot-demo",
  "vs-agents",
  "video-tour",
  "architecture",
  "download",
  "faq",
];

export function Navbar({
  dark,
  lang,
  onToggleTheme,
  onToggleLang,
}: NavbarProps) {
  const isEn = lang === "en";
  const [scrolled, setScrolled] = useState(false);
  const [activeId, setActiveId] = useState<string>("");

  const navLinks = [
    {
      href: "#vs-agents",
      id: "vs-agents",
      label: isEn ? "vs AI Agents" : "So với AI Agent",
    },
    {
      href: "#video-tour",
      id: "video-tour",
      label: isEn ? "Walkthrough" : "Xem hoạt động",
    },
    {
      href: "#architecture",
      id: "architecture",
      label: isEn ? "Rust Engine" : "Lõi Rust",
    },
    {
      href: "#download",
      id: "download",
      label: isEn ? "Download" : "Tải về",
    },
    {
      href: "#faq",
      id: "faq",
      label: isEn ? "FAQ" : "Hỏi đáp",
    },
  ];

  useEffect(() => {
    const onScroll = () => {
      setScrolled(window.scrollY > 12);
      if (window.scrollY < 180) {
        setActiveId("");
        return;
      }
      const probeY = window.scrollY + 180;
      let current = "";
      for (const id of SCROLL_SPY_IDS) {
        const el = document.getElementById(id);
        if (el && el.offsetTop <= probeY) {
          current = id;
        }
      }
      setActiveId(current);
    };
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  }, []);

  const isDownloadActive = activeId === "download";

  return (
    <header
      className={`sticky top-0 z-[55] isolate px-3 pt-2.5 pb-1.5 sm:px-6 sm:pt-3 ${
        scrolled ? "navbar-canopy-scrolled" : ""
      }`}
    >
      <div
        className={`relative mx-auto flex h-14 max-w-6xl items-center justify-between gap-2 sm:gap-4 rounded-xl px-3 sm:px-4 transition-all duration-200 ${
          scrolled
            ? "nav-shell-scrolled"
            : "border border-transparent bg-transparent"
        }`}
      >
        {/* Brand Identity */}
        <a href="#" className="group flex shrink-0 items-center gap-2.5">
          <BrandMark size={28} />
          <div className="flex items-baseline gap-2">
            <span className="text-[14.5px] font-bold tracking-[0.02em] uppercase text-[var(--fg)] whitespace-nowrap">
              DriveShift
            </span>
            <span className="hidden rounded border border-[var(--line-strong)] bg-[var(--bg-muted)] px-1.5 py-0.5 font-mono text-[10.5px] font-semibold text-[var(--fg-muted)] sm:inline">
              v{RELEASE_INFO.version}
            </span>
          </div>
        </a>

        {/* Primary Navigation */}
        <nav
          aria-label={isEn ? "Primary navigation" : "Điều hướng chính"}
          className="hidden items-center gap-0.5 lg:gap-1 text-[13px] font-medium text-[var(--fg-muted)] md:flex"
        >
          {navLinks.map((link) => {
            const active = activeId === link.id;
            return (
              <a
                key={link.href}
                href={link.href}
                className={`whitespace-nowrap rounded-lg px-2.5 lg:px-3 py-1.5 transition ${
                  active
                    ? "bg-[var(--accent-soft)] text-[var(--accent)] font-semibold"
                    : "hover:bg-[var(--bg-muted)] hover:text-[var(--fg)]"
                }`}
              >
                {link.label}
              </a>
            );
          })}
        </nav>

        {/* Actions: Language + GitHub + Theme + Vermilion CTA */}
        <div className="flex shrink-0 items-center gap-1.5 sm:gap-2">
          <button
            type="button"
            onClick={onToggleLang}
            className="inline-flex h-8 shrink-0 cursor-pointer items-center gap-1 rounded-lg border border-[var(--line)] bg-[var(--bg-elevated)] px-2 font-mono text-[11px] font-bold text-[var(--fg-muted)] hover:border-[var(--line-strong)] hover:text-[var(--fg)] transition"
            title="Switch Language (VI / EN)"
            aria-label="Switch Language"
          >
            <Globe className="h-3.5 w-3.5 text-[var(--accent)]" />
            <span>{lang.toUpperCase()}</span>
          </button>

          <a
            href={RELEASE_INFO.githubRepoUrl}
            target="_blank"
            rel="noopener noreferrer"
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border border-[var(--line)] bg-[var(--bg-elevated)] text-[var(--fg-muted)] hover:border-[var(--line-strong)] hover:text-[var(--fg)] transition"
            title="GitHub Repository"
            aria-label="GitHub repository"
          >
            <svg
              viewBox="0 0 24 24"
              fill="currentColor"
              className="h-4 w-4"
              aria-hidden="true"
            >
              <path d="M12 2C6.477 2 2 6.484 2 12.017c0 4.425 2.865 8.18 6.839 9.504.5.092.682-.217.682-.483 0-.237-.008-.868-.013-1.703-2.782.605-3.369-1.343-3.369-1.343-.454-1.158-1.11-1.466-1.11-1.466-.908-.62.069-.608.069-.608 1.003.07 1.53 1.032 1.53 1.032.892 1.53 2.341 1.088 2.91.832.092-.647.35-1.088.636-1.338-2.22-.253-4.555-1.113-4.555-4.951 0-1.093.39-1.988 1.029-2.688-.103-.253-.446-1.272.098-2.65 0 0 .84-.27 2.75 1.026A9.564 9.564 0 0 1 12 6.844a9.59 9.59 0 0 1 2.504.337c1.909-1.296 2.747-1.027 2.747-1.027.546 1.379.202 2.398.1 2.651.64.7 1.028 1.595 1.028 2.688 0 3.848-2.339 4.695-4.566 4.943.359.309.678.92.678 1.855 0 1.338-.012 2.419-.012 2.747 0 .268.18.58.688.482A10.02 10.02 0 0 0 22 12.017C22 6.484 17.522 2 12 2Z" />
            </svg>
          </a>

          <button
            type="button"
            onClick={onToggleTheme}
            className="flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-lg border border-[var(--line)] bg-[var(--bg-elevated)] text-[var(--fg-muted)] hover:border-[var(--line-strong)] hover:text-[var(--fg)] transition"
            title={
              dark
                ? isEn
                  ? "Switch to Light Mode"
                  : "Chuyển sang giao diện Sáng"
                : isEn
                  ? "Switch to Dark Mode"
                  : "Chuyển sang giao diện Tối"
            }
            aria-label="Toggle color theme"
          >
            {dark ? (
              <Sun className="h-3.5 w-3.5 text-[#ff5a1f]" />
            ) : (
              <Moon className="h-3.5 w-3.5" />
            )}
          </button>

          <a
            href="#download"
            className={`btn-vermilion inline-flex h-8 shrink-0 items-center gap-1.5 whitespace-nowrap rounded-lg px-3 sm:px-3.5 text-[12.5px] ${
              isDownloadActive ? "ring-2 ring-[#ff5a1f]/50" : ""
            }`}
          >
            <ArrowDownToLine className="h-3.5 w-3.5 shrink-0" />
            <span className="sm:hidden">{isEn ? "Get" : "Tải"}</span>
            <span className="hidden sm:inline">
              {isEn ? "Download Free" : "Tải miễn phí"}
            </span>
          </a>
        </div>
      </div>
    </header>
  );
}
