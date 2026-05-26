import { invoke } from "@tauri-apps/api/core";
import type { AppliedState, Region } from "./types";

export const api = {
  listRegions: () => invoke<Region[]>("list_regions"),
  currentRegion: () => invoke<AppliedState>("current_region"),
  applyRegion: (regionCode: string) => invoke<AppliedState>("apply_region", { regionCode }),
  revert: () => invoke<AppliedState>("revert"),
  isElevated: () => invoke<boolean>("is_elevated"),
  pingRegion: (endpoint: string) => invoke<number | null>("ping_region", { endpoint }),
  openUrl: (url: string) => invoke<string>("open_url", { url }),
};
