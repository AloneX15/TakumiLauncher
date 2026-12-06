//! Runs the game on the dedicated GPU of PCs with two (laptops with Intel/AMD + NVIDIA/AMD graphics).
//!
//! Windows decides per executable; left alone it often picks the integrated GPU for Java, which can cost
//! more than half the frame rate. The launcher sets the same per-app preference as Settings › Display ›
//! Graphics (`HKCU\Software\Microsoft\DirectX\UserGpuPreferences`), only for the Java runtimes it manages
//! itself — never for a Java the user chose — and removes it again when the setting is turned off.

use std::path::Path;

/// "High performance" in Windows' graphics settings.
#[cfg(windows)]
const HIGH_PERFORMANCE: &str = "GpuPreference=2;";

/// Applies the setting for `java` and says whether the game will be asked to use the dedicated GPU.
pub fn apply(runtimes_dir: &Path, java: &Path, hybrid: bool, prefer_dedicated: bool) -> bool {
    // Only our own runtimes: a user's Java is theirs to configure.
    if !java.starts_with(runtimes_dir) {
        return false;
    }
    let wanted = hybrid && prefer_dedicated;
    let path = java.to_string_lossy();
    let result = if wanted {
        platform::set(&path)
    } else {
        platform::remove(&path)
    };
    if let Err(error) = result {
        tracing::warn!("no se pudo ajustar la preferencia de GPU: {error}");
        return false;
    }
    wanted
}

#[cfg(windows)]
mod platform {
    use super::HIGH_PERFORMANCE;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    const KEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    pub fn set(executable: &str) -> Result<(), String> {
        unsafe {
            let mut key: HKEY = std::ptr::null_mut();
            let status = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(KEY).as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut key,
                std::ptr::null_mut(),
            );
            if status != ERROR_SUCCESS {
                return Err(format!("RegCreateKeyExW {status}"));
            }
            let data = wide(HIGH_PERFORMANCE);
            let status = RegSetValueExW(
                key,
                wide(executable).as_ptr(),
                0,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            );
            RegCloseKey(key);
            if status == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("RegSetValueExW {status}"))
            }
        }
    }

    pub fn remove(executable: &str) -> Result<(), String> {
        let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(KEY).as_ptr(), wide(executable).as_ptr()) };
        match status {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            other => Err(format!("RegDeleteKeyValueW {other}")),
        }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn set(_executable: &str) -> Result<(), String> {
        Ok(())
    }
    pub fn remove(_executable: &str) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_touches_a_users_own_java() {
        let runtimes = Path::new(r"C:\data\runtimes");
        assert!(!apply(
            runtimes,
            Path::new(r"C:\Program Files\Java\bin\java.exe"),
            true,
            true
        ));
    }

    /// Writes and removes a value for a fake executable path in the real registry.
    #[cfg(windows)]
    #[test]
    fn sets_and_removes_the_windows_preference() {
        let runtimes = std::env::temp_dir().join(format!("takumi-gpu-{}", uuid::Uuid::new_v4()));
        let java = runtimes.join("java-runtime-delta").join("bin").join("java.exe");
        assert!(apply(&runtimes, &java, true, true));
        assert!(!apply(&runtimes, &java, true, false));
        // Removing twice is fine.
        assert!(!apply(&runtimes, &java, false, true));
    }
}
