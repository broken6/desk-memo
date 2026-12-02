import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { EMPTY_DATA, type AppData } from "../types/todo";

export async function loadData(): Promise<AppData> {
  try {
    return await invoke<AppData>("get_data");
  } catch (err) {
    console.error("get_data failed, using defaults", err);
    return structuredClone(EMPTY_DATA);
  }
}

export async function saveData(data: AppData): Promise<void> {
  try {
    await invoke("save_data", { data });
  } catch (err) {
    console.error("save_data failed", err);
  }
}

export async function exportBackup(format: "json" | "markdown"): Promise<string> {
  return await invoke<string>("export_data", { format });
}

export async function togglePinMode(): Promise<boolean> {
  return await invoke<boolean>("toggle_pin_mode");
}

export async function toggleLock(): Promise<boolean> {
  return await invoke<boolean>("toggle_lock_internal");
}

export async function setAutostart(enabled: boolean): Promise<void> {
  await invoke("set_autostart", { enabled });
}

export function onEvent(event: string, handler: (payload: unknown) => void) {
  return listen(event, (e) => handler(e.payload));
}
