export interface ReleaseArtifact {
  id: "msi" | "portable" | "standalone" | "cli";
  titleVi: string;
  titleEn: string;
  badgeVi: string;
  badgeEn: string;
  descriptionVi: string;
  descriptionEn: string;
  filename: string;
  sizeLabel: string;
  sha256: string;
  downloadUrl: string;
  recommended?: boolean;
}

/**
 * Release metadata wired to real build outputs from `npm run tauri build -- --bundles msi`
 * and `cargo build --release -p drive-cli`.
 */
export const RELEASE_INFO = {
  version: "4.1.0",
  releaseDate: "20/12/2026",
  requirements: "Windows 10 (1809+) & Windows 11 (x64)",
  githubRepoUrl: "https://github.com/imvoka3701/driver-shift",
  sha256SumsUrl:
    "https://github.com/imvoka3701/driver-shift/releases/latest/download/SHA256SUMS.txt",
  artifacts: [
    {
      id: "msi",
      titleVi: "Bộ cài Windows Installer (.msi)",
      titleEn: "Windows Installer (.msi)",
      badgeVi: "Khuyến nghị",
      badgeEn: "Recommended",
      descriptionVi:
        "Chuẩn Microsoft WiX kèm Net-Safety Watchdog độc lập, Anti-Ads YouTube/Spotify Web/SoundCloud, Floating RAM Pill, Privacy Shield Windows 11 & tự khôi phục mạng khi gỡ cài.",
      descriptionEn:
        "Standard Microsoft WiX installer with independent Net-Safety Watchdog, YouTube/Spotify Web/SoundCloud Anti-Ads, Floating RAM Pill, Win11 Privacy Shield & safe uninstall hook.",
      filename: "DriveShift_4.1.0_x64_en-US.msi",
      sizeLabel: "~16 MB",
      sha256: "SEE-GITHUB-RELEASES-SHA256SUMS",
      downloadUrl:
        "https://github.com/imvoka3701/driver-shift/releases/latest/download/DriveShift_4.1.0_x64_en-US.msi",
      recommended: true,
    },
    {
      id: "portable",
      titleVi: "Bản Portable + Watchdog + CLI (.zip)",
      titleEn: "Portable Bundle + Watchdog + CLI (.zip)",
      badgeVi: "Không cần cài",
      badgeEn: "Zero Install",
      descriptionVi:
        "Gồm DriveShift.exe, driveshift-watchdog.exe, driveshift-cli.exe và rescue.bat — giải nén chạy ngay không cần quyền Admin.",
      descriptionEn:
        "Includes DriveShift.exe, driveshift-watchdog.exe, driveshift-cli.exe, and rescue.bat — extract and run immediately asInvoker.",
      filename: "DriveShift_4.1.0_x64-portable.zip",
      sizeLabel: "~19 MB",
      sha256: "SEE-GITHUB-RELEASES-SHA256SUMS",
      downloadUrl:
        "https://github.com/imvoka3701/driver-shift/releases/latest/download/DriveShift_4.1.0_x64-portable.zip",
    },
    {
      id: "standalone",
      titleVi: "Ứng dụng độc lập (.exe)",
      titleEn: "Standalone App (.exe)",
      badgeVi: "1 tệp duy nhất",
      badgeEn: "Single Binary",
      descriptionVi:
        "Tệp thực thi thuần Rust duy nhất, 0 DLL ngoài — thuận tiện kiểm định SHA-256 hoặc quét VirusTotal trực tiếp.",
      descriptionEn:
        "Single Pure-Rust desktop executable with zero external DLL dependencies — verify SHA-256 or scan on VirusTotal directly.",
      filename: "DriveShift_4.1.0_x64-standalone.exe",
      sizeLabel: "~31 MB",
      sha256: "SEE-GITHUB-RELEASES-SHA256SUMS",
      downloadUrl:
        "https://github.com/imvoka3701/driver-shift/releases/latest/download/DriveShift_4.1.0_x64-standalone.exe",
    },
    {
      id: "cli",
      titleVi: "Công cụ dòng lệnh CLI (.exe)",
      titleEn: "Headless Pure-Rust CLI (.exe)",
      badgeVi: "Lập trình viên",
      badgeEn: "Developers & Scripts",
      descriptionVi:
        "driveshift-cli.exe cực gọn: lập kế hoạch giải phóng GB, quản lý Anti-Ads, kiểm tra luật Autopilot & xuất --json.",
      descriptionEn:
        "Ultra-lean driveshift-cli.exe: solve GB storage plans, manage Anti-Ads, evaluate rules & re-attach vaults with --json output.",
      filename: "driveshift-cli_4.1.0_x64.exe",
      sizeLabel: "~4 MB",
      sha256: "SEE-GITHUB-RELEASES-SHA256SUMS",
      downloadUrl:
        "https://github.com/imvoka3701/driver-shift/releases/latest/download/driveshift-cli_4.1.0_x64.exe",
    },
  ] as ReleaseArtifact[],
};
