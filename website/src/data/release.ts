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
  version: "1.0.0",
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
      filename: "DriveShift_1.0.0_x64_en-US.msi",
      sizeLabel: "4.90 MB",
      sha256: "3AFA4C098CCF5CACE888D70F417DC66E0167F004BA35F7C95E51FE805326B88E",
      downloadUrl: "./downloads/DriveShift_1.0.0_x64_en-US.msi",
      recommended: true,
    },
    {
      id: "portable",
      title: "Bản Portable (.zip)",
      badge: "Không cần cài",
      description:
        "Giải nén là chạy ngay DriveShift.exe (kèm README.txt) — lý tưởng để mang theo USB hoặc trải nghiệm nhanh mà không ghi Registry.",
      filename: "DriveShift_1.0.0_x64-portable.zip",
      sizeLabel: "4.62 MB",
      sha256: "0CE29D280B7BEEFF21F85C0A47F02253B046BB4DB839FDB4EA8B2DF5F4509CE8",
      downloadUrl: "./downloads/DriveShift_1.0.0_x64-portable.zip",
    },
    {
      id: "standalone",
      title: "Tệp chạy độc lập (.exe)",
      badge: "1 tệp duy nhất",
      description:
        "Tệp thực thi thuần Rust duy nhất, không cần cài đặt hay giải nén — thuận tiện kiểm định trực tiếp mã SHA-256 hoặc quét VirusTotal trước khi mở.",
      filename: "DriveShift_1.0.0_x64-standalone.exe",
      sizeLabel: "13.90 MB",
      sha256: "7AA2515180099E3A088956306FDAE8C74BDAFBD7F26BFFFF5866CA1C3AB65F10",
      downloadUrl: "./downloads/DriveShift_1.0.0_x64-standalone.exe",
    },
  ] as ReleaseArtifact[],
};
