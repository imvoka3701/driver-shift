export interface ReleaseArtifact {
  id: "msi" | "portable" | "standalone";
  title: string;
  badge: string;
  description: string;
  filename: string;
  sizeLabel: string;
  sha256: string;
  downloadUrl: string;
  recommended?: boolean;
}

/**
 * Release metadata wired to real build outputs from `npm run tauri build`.
 * Files in `website/public/downloads/` are all under 15 MB, so they can be
 * served directly on Cloudflare Pages / Vercel / GitHub Pages, or pointed
 * to GitHub Releases URLs when publishing public tags.
 */
export const RELEASE_INFO = {
  version: "2.0.0",
  releaseDate: "15/12/2026",
  requirements: "Windows 10 (1809+) & Windows 11 (x64)",
  githubRepoUrl: "https://github.com/imvoka3701/driver-shift",
  sha256SumsUrl: "./downloads/SHA256SUMS.txt",
  artifacts: [
    {
      id: "msi",
      title: "Bộ cài Windows Installer (.msi)",
      badge: "Khuyến nghị",
      description:
        "Chuẩn Microsoft Windows Installer (WiX): tự tạo shortcut Start Menu, gỡ cài đặt sạch sẽ qua Settings/Control Panel và cài ở quyền User không cần Admin.",
      filename: "DriveShift_2.0.0_x64_en-US.msi",
      sizeLabel: "5.15 MB",
      sha256: "3C48D7E771249D9D5B5B5ED7AD4DECDA03E70D9FC12F4A5C2EB29FEE61467BA6",
      downloadUrl: "./downloads/DriveShift_2.0.0_x64_en-US.msi",
      recommended: true,
    },
    {
      id: "portable",
      title: "Bản Portable (.zip)",
      badge: "Không cần cài",
      description:
        "Giải nén là chạy ngay DriveShift.exe (kèm README.txt) — lý tưởng để mang theo USB hoặc trải nghiệm nhanh mà không ghi Registry.",
      filename: "DriveShift_2.0.0_x64-portable.zip",
      sizeLabel: "4.87 MB",
      sha256: "14B413AB038D47EAFA1794D97F8F2EFFA088E338853A2D373E134050D9FFF3D8",
      downloadUrl: "./downloads/DriveShift_2.0.0_x64-portable.zip",
    },
    {
      id: "standalone",
      title: "Tệp chạy độc lập (.exe)",
      badge: "1 tệp duy nhất",
      description:
        "Tệp thực thi thuần Rust duy nhất, không cần cài đặt hay giải nén — thuận tiện kiểm định trực tiếp mã SHA-256 hoặc quét VirusTotal trước khi mở.",
      filename: "DriveShift_2.0.0_x64-standalone.exe",
      sizeLabel: "14.76 MB",
      sha256: "A2F3CE198A4056BB5FABE8AEB92F7AF3601E8F61239245E8F785A047A949DAAE",
      downloadUrl: "./downloads/DriveShift_2.0.0_x64-standalone.exe",
    },
  ] as ReleaseArtifact[],
};
