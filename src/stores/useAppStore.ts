import { create } from "zustand";
import { createAppsUpdateSlice } from "./slices/appsUpdateSlice";
import { createAutopilotSlice } from "./slices/autopilotSlice";
import { createBoostRepairSlice } from "./slices/boostRepairSlice";
import { createGuardianSettingsSlice } from "./slices/guardianSettingsSlice";
import { createSecurityHealthSlice } from "./slices/securityHealthSlice";
import { createSystemToolsSlice } from "./slices/systemToolsSlice";
import type { AppStoreState } from "./slices/types";
import { createVaultTransferSlice } from "./slices/vaultTransferSlice";
import { createXrayMediaSlice } from "./slices/xrayMediaSlice";

export type { LockModalState, ToastMessage } from "./slices/types";

export const useAppStore = create<AppStoreState>((...a) => ({
  ...createGuardianSettingsSlice(...a),
  ...createAutopilotSlice(...a),
  ...createXrayMediaSlice(...a),
  ...createVaultTransferSlice(...a),
  ...createSystemToolsSlice(...a),
  ...createBoostRepairSlice(...a),
  ...createAppsUpdateSlice(...a),
  ...createSecurityHealthSlice(...a),
}));
