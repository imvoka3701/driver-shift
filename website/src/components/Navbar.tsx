import { ArrowDownToLine, Moon, Sun } from "lucide-react";
import { RELEASE_INFO } from "../data/release";

interface NavbarProps {
  dark: boolean;
  onToggleTheme: () => void;
}

export function Navbar({ dark, onToggleTheme }: NavbarProps) {
  return (
    <header className="sticky top-0 z-50 border-b border-zinc-900/[0.07] bg-[#fafafa]/80 backdrop-blur-xl dark:border-white/[0.07] dark:bg-[#050608]/80">
      <div className="mx-auto flex h-16 max-w-6xl items-center justify-between gap-4 px-6">
        {/* Brand Monogram */}
        <a href="#" className="group flex items-center gap-2.5">
          <div className="flex h-8 w-8 items-center justify-center rounded-lg border border-zinc-900/10 bg-zinc-950 text-white shadow-xs transition group-hover:scale-[1.03] dark:border-white/15 dark:bg-white dark:text-zinc-950">
            <svg
              viewBox="0 0 24 24"
              fill="none"
              className="h-4 w-4"
              aria-hidden="true"
            >
              <path
                d="M4.5 9.5h11m0 0L12 6m3.5 3.5L12 13"
                stroke="currentColor"
                strokeWidth="2.3"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
              <rect
                x="4.5"
                y="16"
                width="15"
                height="2.6"
                rx="1.3"
                fill="currentColor"
              />
            </svg>
          </div>
          <div className="flex items-baseline gap-2">
            <span className="text-[15px] font-bold tracking-[-0.02em] text-zinc-950 dark:text-zinc-50">
              DriveShift
            </span>
            <span className="hidden font-mono text-[11px] font-medium text-zinc-400 sm:inline dark:text-zinc-500">
              v{RELEASE_INFO.version}
            </span>
          </div>
        </a>

        {/* Minimal Navigation */}
        <nav className="hidden items-center gap-7 text-[13px] font-medium text-zinc-600 md:flex dark:text-zinc-400">
          <a
            href="#bento"
            className="transition hover:text-zinc-950 dark:hover:text-white"
          >
            Tính năng
          </a>
          <a
            href="#architecture"
            className="transition hover:text-zinc-950 dark:hover:text-white"
          >
            Cơ chế an toàn
          </a>
          <a
            href="#download"
            className="transition hover:text-zinc-950 dark:hover:text-white"
          >
            Tải về &amp; SHA-256
          </a>
          <a
            href="#faq"
            className="transition hover:text-zinc-950 dark:hover:text-white"
          >
            Hỏi đáp
          </a>
        </nav>

        {/* Actions */}
        <div className="flex items-center gap-2">
          <a
            href={RELEASE_INFO.githubRepoUrl}
            target="_blank"
            rel="noopener noreferrer"
            className="flex h-8 w-8 items-center justify-center rounded-lg border border-zinc-900/10 text-zinc-600 transition hover:bg-zinc-900/5 hover:text-zinc-950 dark:border-white/10 dark:text-zinc-400 dark:hover:bg-white/[0.06] dark:hover:text-white"
            title="Xem mã nguồn trên GitHub"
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
            className="flex h-8 w-8 items-center justify-center rounded-lg border border-zinc-900/10 text-zinc-600 transition hover:bg-zinc-900/5 hover:text-zinc-950 dark:border-white/10 dark:text-zinc-400 dark:hover:bg-white/[0.06] dark:hover:text-white"
            title={dark ? "Chuyển sang giao diện Sáng" : "Chuyển sang giao diện Tối"}
            aria-label="Chuyển giao diện Sáng / Tối"
          >
            {dark ? <Sun className="h-3.5 w-3.5" /> : <Moon className="h-3.5 w-3.5" />}
          </button>

          <a
            href="#download"
            className="inline-flex h-8 items-center gap-1.5 rounded-lg bg-zinc-950 px-3.5 text-[12.5px] font-semibold text-white transition hover:bg-zinc-800 dark:bg-white dark:text-zinc-950 dark:hover:bg-zinc-200"
          >
            <ArrowDownToLine className="h-3.5 w-3.5" />
            <span>Tải miễn phí</span>
          </a>
        </div>
      </div>
    </header>
  );
}
