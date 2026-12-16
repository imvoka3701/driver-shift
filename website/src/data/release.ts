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
  version: "3.0.0",
  releaseDate: "16/12/2026",
  requirements: "Windows 10 (1809+) & Windows 11 (x64)",
  githubRepoUrl: "https://github.com/imvoka3701/driver-shift",
  sha256SumsUrl: "./downloads/SHA256SUMS.txt",
  artifacts: [
    {
      id: "msi",
      titleVi: "Bộ cài Windows Installer (.msi)",
      titleEn: "Windows Installer (.msi)",
      badgeVi: "Khuyến nghị",
      badgeEn: "Recommended",
      descriptionVi:
        "Chuẩn Microsoft WiX: tự tạo shortcut Start Menu, hỗ trợ Tray Guardian + menu chuột phải Explorer và cài ở quyền User (asInvoker) không cần Admin.",
      descriptionEn:
        "Standard Microsoft WiX installer: Start Menu shortcut, Tray Guardian + Explorer Context Menu ready, per-user asInvoker install.",
      filename: "DriveShift_3.0.0_x64_en-US.msi",
      sizeLabel: "5.51 MB",
      sha256: "0C2B82384D1F237269E39D0B1B08AE32B42BF20D47E252FDC8BFDE2C0A0FBE59",
      downloadUrl: "./downloads/DriveShift_3.0.0_x64_en-US.msi",
      recommended: true,
    },
    {
      id: "portable",
      titleVi: "Bản Portable + CLI (.zip)",
      titleEn: "Portable Bundle + CLI (.zip)",
      badgeVi: "Không cần cài",
      badgeEn: "Zero Install",
      descriptionVi:
        "Gồm cả DriveShift.exe (GUI) + driveshift-cli.exe + README.txt — giải nén chạy ngay từ USB mà không ghi Registry.",
      descriptionEn:
        "Includes DriveShift.exe (GUI) + driveshift-cli.exe + README.txt — extract and run straight from USB without touching Registry.",
      filename: "DriveShift_3.0.0_x64-portable.zip",
      sizeLabel: "6.64 MB",
      sha256: "B55171BB7518E7DBE6CE10E22A2D1ACF4C66030E26A2F24975E75B5BA8D755F9",
      downloadUrl: "./downloads/DriveShift_3.0.0_x64-portable.zip",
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
      filename: "DriveShift_3.0.0_x64-standalone.exe",
      sizeLabel: "16.01 MB",
      sha256: "712B47690869FE2FB15BCA693A6D0F3FC9A59F385AE7B77979415C19B8A62732",
      downloadUrl: "./downloads/DriveShift_3.0.0_x64-standalone.exe",
    },
    {
      id: "cli",
      titleVi: "Công cụ dòng lệnh CLI (.exe)",
      titleEn: "Headless Pure-Rust CLI (.exe)",
      badgeVi: "Lập trình viên",
      badgeEn: "Developers & Scripts",
      descriptionVi:
        "driveshift-cli.exe cực gọn: lập kế hoạch giải phóng GB, phân tích intent, kiểm tra luật Autopilot & xuất --json.",
      descriptionEn:
        "Ultra-lean driveshift-cli.exe: solve GB storage plans, parse intents, evaluate rules & re-attach vaults with --json output.",
      filename: "driveshift-cli_3.0.0_x64.exe",
      sizeLabel: "2.93 MB",
      sha256: "2527EFB95E7B9B8A92836C0491AC54A2BFF7DD0423E3A70F3F8B47123D85C084",
      downloadUrl: "./downloads/driveshift-cli_3.0.0_x64.exe",
    },
  ] as ReleaseArtifact[],
};
