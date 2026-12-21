//! Windows' own "Notifications" switch (Settings > System > Notifications), used to keep
//! app notifications quiet during a game. It is a per-user registry value; missing means on.

use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\PushNotifications";
const VALUE: &str = "ToastEnabled";

/// 1 = notifications on, 0 = off.
pub fn get() -> u32 {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(KEY, KEY_READ)
        .and_then(|k| k.get_value::<u32, _>(VALUE))
        .unwrap_or(1)
}

pub fn set(on: u32) -> Result<(), String> {
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey_with_flags(KEY, KEY_READ | KEY_WRITE)
        .map_err(|e| format!("Bildirim ayarı açılamadı: {e}"))?;
    k.set_value(VALUE, &on).map_err(|e| format!("Bildirim ayarı yazılamadı: {e}"))
}
