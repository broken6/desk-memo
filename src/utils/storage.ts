import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { AppData } from "../types/todo";
import type { SaveResult, Snapshot } from "./saveQueue";

export function loadData(): Promise<Snapshot> {
  return invoke<Snapshot>("get_data");
}

export function saveData(revision: number, data: AppData): Promise<SaveResult> {
  return invoke<SaveResult>("save_data", { revision, data });
}

export async function exportBackup(format: "json" | "markdown"): Promise<string> {
  return await invoke<string>("export_data", { format });
}

export async function togglePinMode(): Promise<void> {
  return await invoke<void>("toggle_pin_mode");
}

export async function toggleLock(): Promise<void> {
  return await invoke<void>("toggle_lock_internal");
}

export async function setAutostart(enabled: boolean): Promise<void> {
  await invoke("set_autostart", { enabled });
}

export function onEvent(event: string, handler: (payload: unknown) => void) {
  return listen(event, (e) => handler(e.payload));
}
