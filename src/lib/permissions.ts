import { invoke } from "@tauri-apps/api/core";

export async function checkLaunchAtLogin(): Promise<boolean> {
  try {
    return await invoke<boolean>("check_launch_at_login");
  } catch {
    return false;
  }
}

export async function setLaunchAtLogin(enabled: boolean): Promise<boolean> {
  try {
    return await invoke<boolean>("set_launch_at_login", { enabled });
  } catch {
    return !enabled;
  }
}
