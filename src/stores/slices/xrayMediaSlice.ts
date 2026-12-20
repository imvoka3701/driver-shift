import { formatBytes } from "../../lib/format";
import { api } from "../../lib/tauri";
import {
  extractErrMessage,
  type AppSliceCreator,
  type XrayMediaSlice,
} from "./types";

export const createXrayMediaSlice: AppSliceCreator<XrayMediaSlice> = (
  set,
  get
) => ({
  xrayReport: null,
  xrayToken: null,
  xrayScanning: false,
  xrayCleaning: false,

  photoReport: null,
  photoToken: null,
  photoScanning: false,
  photoResolving: false,
  photoSimilarityLevel: "NEAR_DUPLICATE",

  leftoverReport: null,
  leftoverToken: null,
  leftoverScanning: false,
  leftoverCleaning: false,

  compactorInspection: null,
  compactorToken: null,
  compactorAlgorithm: "XPRESS8K",
  compactorVerifyBlake3: true,
  compactorBusy: false,
  compactorLastResult: null,
  compactorLastDecompress: null,

  gameReport: null,
  gameToken: null,
  gameBusy: false,
  gameMovingId: null,
  gameLastResult: null,
  gameLastError: null,
  gameFilterQuery: "",

  runXrayScan: async (rootPath, includeAds = true) => {
    const isEn = get().bootstrap?.settings.language === "en";
    set({ xrayScanning: true });
    try {
      const signed = await api.scanDiskXray({
        rootPath,
        minFileBytes: 1024 * 1024,
        includeAds,
        maxResultsPerBucket: 150,
      });
      set({
        xrayReport: signed.report,
        xrayToken: signed.actionToken,
        xrayScanning: false,
      });
      get().pushToast(
        "success",
        isEn
          ? `Scanned ${signed.report.totalFiles.toLocaleString()} files in ${signed.report.durationMs} ms.`
          : `Đã quét ${signed.report.totalFiles.toLocaleString()} tệp trong ${signed.report.durationMs} ms.`
      );
    } catch (err) {
      set({ xrayScanning: false });
      const msg = extractErrMessage(err);
      const isCancelled = msg.toLowerCase().includes("cancel");
      get().pushToast(
        isCancelled ? "info" : "error",
        isCancelled
          ? isEn
            ? "Scan cancelled."
            : "Đã hủy quét."
          : isEn
            ? `Scan failed: ${msg}`
            : `Lỗi quét tệp: ${msg}`
      );
    }
  },

  cancelActiveXrayScan: async () => {
    await api.cancelXrayScan();
  },

  recycleSelectedXrayItems: async (paths) => {
    const token = get().xrayToken;
    const report = get().xrayReport;
    if (!token || !report || paths.length === 0) return null;
    const isEn = get().bootstrap?.settings.language === "en";
    set({ xrayCleaning: true });
    try {
      const res = await api.recycleXrayItems(paths, token);
      set({ xrayCleaning: false });
      const mb = (res.cleanedBytes / (1024 * 1024)).toFixed(1);
      get().pushToast(
        res.failures.length === 0 ? "success" : "warning",
        isEn
          ? `Moved ${res.recycledCount} item(s) (${mb} MB) to Recycle Bin.`
          : `Đã đưa ${res.recycledCount} mục (${mb} MB) vào Thùng rác (khôi phục được).`
      );
      await Promise.all([
        get().refreshDrives(),
        get().runXrayScan(report.rootPath, true),
      ]);
      return res;
    } catch (err) {
      set({ xrayCleaning: false });
      get().pushToast(
        "error",
        isEn
          ? `Could not move to Recycle Bin: ${extractErrMessage(err)}`
          : `Không thể đưa vào Thùng rác: ${extractErrMessage(err)}`
      );
      return null;
    }
  },

  setPhotoSimilarityLevel: (photoSimilarityLevel) =>
    set({ photoSimilarityLevel }),

  runPhotoScan: async (rootPath, overrideLevel) => {
    const isEn = get().bootstrap?.settings.language === "en";
    const level = overrideLevel ?? get().photoSimilarityLevel;
    set({ photoScanning: true, photoSimilarityLevel: level });
    try {
      const signed = await api.scanSimilarPhotos({
        rootPath,
        similarityLevel: level,
        minFileBytes: 8 * 1024,
        maxGroups: 80,
        includeThumbnails: true,
      });
      set({
        photoReport: signed.report,
        photoToken: signed.actionToken,
        photoScanning: false,
      });
      const mb = (signed.report.totalReclaimableBytes / (1024 * 1024)).toFixed(
        1
      );
      get().pushToast(
        "success",
        isEn
          ? `Scanned ${signed.report.scannedImages} photos: ${signed.report.groups.length} group(s) (${mb} MB).`
          : `Đã quét ${signed.report.scannedImages} ảnh: ${signed.report.groups.length} nhóm trùng (${mb} MB).`
      );
    } catch (err) {
      set({ photoScanning: false });
      const msg = extractErrMessage(err);
      const isCancelled = msg.toLowerCase().includes("cancel");
      get().pushToast(
        isCancelled ? "info" : "error",
        isCancelled
          ? isEn
            ? "Photo scan cancelled."
            : "Đã hủy quét ảnh."
          : isEn
            ? `Photo scan failed: ${msg}`
            : `Lỗi quét ảnh: ${msg}`
      );
    }
  },

  cancelActivePhotoScan: async () => {
    await api.cancelPhotoScan();
  },

  resolveSelectedPhotos: async (keepPath, duplicatePaths, action) => {
    const token = get().photoToken;
    const report = get().photoReport;
    if (!token || !report || duplicatePaths.length === 0) return null;
    const isEn = get().bootstrap?.settings.language === "en";
    set({ photoResolving: true });
    try {
      const res = await api.resolvePhotoDuplicates(
        { keepPath, duplicatePaths, action },
        token
      );
      set({ photoResolving: false });
      const mb = (res.reclaimedBytes / (1024 * 1024)).toFixed(1);
      get().pushToast(
        res.failures.length === 0 ? "success" : "warning",
        action === "HARDLINK"
          ? isEn
            ? `Merged ${res.processedCount} photo(s) and freed ${mb} MB.`
            : `Đã gộp ${res.processedCount} ảnh và tiết kiệm ${mb} MB.`
          : isEn
            ? `Moved ${res.processedCount} photo(s) (${mb} MB) to Recycle Bin.`
            : `Đã đưa ${res.processedCount} ảnh (${mb} MB) vào Thùng rác.`
      );
      await Promise.all([
        get().refreshDrives(),
        get().runPhotoScan(report.rootPath, report.similarityLevel),
      ]);
      return res;
    } catch (err) {
      set({ photoResolving: false });
      get().pushToast(
        "error",
        isEn
          ? `Photo cleanup failed: ${extractErrMessage(err)}`
          : `Lỗi xử lý ảnh: ${extractErrMessage(err)}`
      );
      return null;
    }
  },

  runLeftoverScan: async (minSizeMb = 5, minStaleDays = 14) => {
    const isEn = get().bootstrap?.settings.language === "en";
    set({ leftoverScanning: true });
    try {
      const signed = await api.discoverOrphanedLeftovers(
        minSizeMb,
        minStaleDays
      );
      set({
        leftoverReport: signed.report,
        leftoverToken: signed.actionToken,
        leftoverScanning: false,
      });
      const mb = (signed.report.totalReclaimableBytes / (1024 * 1024)).toFixed(
        1
      );
      get().pushToast(
        "success",
        isEn
          ? `Found ${signed.report.candidates.length} leftover folder(s) (${mb} MB).`
          : `Tìm thấy ${signed.report.candidates.length} thư mục tàn dư (${mb} MB).`
      );
    } catch (err) {
      set({ leftoverScanning: false });
      const msg = extractErrMessage(err);
      const isCancelled = msg.toLowerCase().includes("cancel");
      get().pushToast(
        isCancelled ? "info" : "error",
        isCancelled
          ? isEn
            ? "Scan cancelled."
            : "Đã hủy quét tàn dư."
          : isEn
            ? `Scan failed: ${msg}`
            : `Lỗi quét tàn dư: ${msg}`
      );
    }
  },

  cancelActiveLeftoverScan: async () => {
    await api.cancelLeftoverScan();
  },

  recycleSelectedLeftovers: async (paths) => {
    const token = get().leftoverToken;
    if (!token || paths.length === 0) return null;
    const isEn = get().bootstrap?.settings.language === "en";
    set({ leftoverCleaning: true });
    try {
      const res = await api.recycleLeftoverFolders(paths, token);
      set({ leftoverCleaning: false });
      const mb = (res.cleanedBytes / (1024 * 1024)).toFixed(1);
      get().pushToast(
        res.failures.length === 0 ? "success" : "warning",
        isEn
          ? `Moved ${res.recycledCount} leftover folder(s) (${mb} MB) to Recycle Bin.`
          : `Đã đưa ${res.recycledCount} thư mục tàn dư (${mb} MB) vào Thùng rác.`
      );
      await Promise.all([get().refreshDrives(), get().runLeftoverScan()]);
      return res;
    } catch (err) {
      set({ leftoverCleaning: false });
      get().pushToast(
        "error",
        isEn
          ? `Cleanup failed: ${extractErrMessage(err)}`
          : `Không thể dọn tàn dư: ${extractErrMessage(err)}`
      );
      return null;
    }
  },

  setCompactorAlgorithm: (compactorAlgorithm) => set({ compactorAlgorithm }),
  setCompactorVerifyBlake3: (compactorVerifyBlake3) =>
    set({ compactorVerifyBlake3 }),

  inspectCompactorFolder: async (folderPath) => {
    const isEn = get().bootstrap?.settings.language === "en";
    set({
      compactorBusy: true,
      compactorLastResult: null,
      compactorLastDecompress: null,
    });
    try {
      const signed = await api.inspectCompressionCandidate(folderPath);
      set({
        compactorInspection: signed.inspection,
        compactorToken: signed.actionToken,
        compactorBusy: false,
      });
      const estMb = (
        signed.inspection.estimatedAdditionalSavingsBytes /
        (1024 * 1024)
      ).toFixed(1);
      get().pushToast(
        "info",
        isEn
          ? `Can save approx. ${estMb} MB in place.`
          : `Ước tính tiết kiệm thêm khoảng ${estMb} MB ngay trên ổ đĩa.`
      );
    } catch (err) {
      set({ compactorBusy: false });
      get().pushToast(
        "error",
        isEn
          ? `Inspection failed: ${extractErrMessage(err)}`
          : `Không thể phân tích thư mục: ${extractErrMessage(err)}`
      );
    }
  },

  runCompressFolder: async (folderPath) => {
    const token = get().compactorToken;
    const algorithm = get().compactorAlgorithm;
    const verifyBlake3 = get().compactorVerifyBlake3;
    const isEn = get().bootstrap?.settings.language === "en";
    if (!token) return null;
    set({ compactorBusy: true, compactorLastDecompress: null });
    try {
      const res = await api.compressFolderInPlace(
        folderPath,
        algorithm,
        verifyBlake3,
        token
      );
      set({
        compactorBusy: false,
        compactorToken: null,
        compactorLastResult: res,
      });
      const savedMb = (res.bytesSaved / (1024 * 1024)).toFixed(1);
      get().pushToast(
        "success",
        isEn
          ? `Compressed ${res.compressedFiles} files and saved ${savedMb} MB.`
          : `Đã nén gọn ${res.compressedFiles} tệp, tiết kiệm ${savedMb} MB.`
      );
      await Promise.all([
        get().refreshDrives(),
        get().inspectCompactorFolder(folderPath),
      ]);
      return res;
    } catch (err) {
      set({ compactorBusy: false });
      get().pushToast(
        "error",
        isEn
          ? `Compression failed: ${extractErrMessage(err)}`
          : `Lỗi nén thư mục: ${extractErrMessage(err)}`
      );
      return null;
    }
  },

  runDecompressFolder: async (folderPath) => {
    const isEn = get().bootstrap?.settings.language === "en";
    set({ compactorBusy: true, compactorLastResult: null });
    try {
      const res = await api.decompressFolderInPlace(folderPath);
      set({ compactorBusy: false, compactorLastDecompress: res });
      get().pushToast(
        "success",
        isEn
          ? `Restored ${res.decompressedFiles} file(s) to original size.`
          : `Đã giải nén ${res.decompressedFiles} tệp về nguyên bản.`
      );
      await Promise.all([
        get().refreshDrives(),
        get().inspectCompactorFolder(folderPath),
      ]);
      return res;
    } catch (err) {
      set({ compactorBusy: false });
      get().pushToast(
        "error",
        isEn
          ? `Decompression failed: ${extractErrMessage(err)}`
          : `Lỗi giải nén: ${extractErrMessage(err)}`
      );
      return null;
    }
  },

  cancelActiveCompactor: async () => {
    await api.cancelCompactor();
  },

  setGameFilterQuery: (gameFilterQuery) => set({ gameFilterQuery }),

  discoverGames: async () => {
    const isEn = get().bootstrap?.settings.language === "en";
    set({ gameBusy: true });
    try {
      const signed = await api.discoverInstalledGames();
      set({
        gameReport: signed.report,
        gameToken: signed.actionToken,
        gameBusy: false,
      });
    } catch (err) {
      set({ gameBusy: false });
      get().pushToast(
        "error",
        isEn
          ? `Game discovery failed: ${extractErrMessage(err)}`
          : `Lỗi quét game: ${extractErrMessage(err)}`
      );
    }
  },

  cancelActiveGameOp: async () => {
    await api.cancelGameOperation();
  },

  relocateGame: async (request) => {
    const token = get().gameToken;
    const isEn = get().bootstrap?.settings.language === "en";
    if (!token) return null;
    set({
      gameBusy: true,
      gameMovingId: request.gameId,
      gameLastResult: null,
      gameLastError: null,
    });
    try {
      const res = await api.relocateGameNative(request, token);
      set({
        gameBusy: false,
        gameMovingId: null,
        gameLastResult: res,
        gameLastError: null,
      });
      const sizeText = formatBytes(res.bytesMoved);
      get().pushToast(
        "success",
        isEn
          ? `Moved game (${sizeText}) & synced launcher cleanly!`
          : `Đã chuyển game (${sizeText}) và lưu vào Lịch sử thành công!`
      );
      await Promise.all([
        get().refreshDrives(),
        get().discoverGames(),
        get().refreshJobs(),
        get().refreshVault(),
      ]);
      return res;
    } catch (err) {
      const msg = extractErrMessage(err);
      set({ gameBusy: false, gameMovingId: null, gameLastError: msg });
      get().pushToast(
        "error",
        isEn
          ? `Game relocation failed: ${msg}`
          : `Không thể chuyển game: ${msg}`
      );
      void get().refreshJobs();
      return null;
    }
  },
});
