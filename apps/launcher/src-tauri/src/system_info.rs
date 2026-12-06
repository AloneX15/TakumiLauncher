//! What the PC has, to tune the game for it.
//!
//! Read on demand only (when a game starts or Ajustes asks), never cached or polled: each call is a couple
//! of system queries that take microseconds, so the launcher keeps nothing resident for it.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Gpu {
    pub name: String,
    pub vendor: &'static str,
    pub dedicated_vram_mb: u64,
    /// Integrated in the CPU (Intel, AMD APUs): shares the system memory.
    pub integrated: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SystemProfile {
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub logical_cpus: u32,
    pub gpus: Vec<Gpu>,
    /// An integrated and a dedicated GPU: Windows may run the game on the slow one.
    pub hybrid_graphics: bool,
    pub laptop: bool,
}

impl SystemProfile {
    /// The GPU the game should use: the dedicated one if there is one.
    pub fn main_gpu(&self) -> Option<&Gpu> {
        self.gpus
            .iter()
            .find(|gpu| !gpu.integrated)
            .or_else(|| self.gpus.first())
    }
}

/// Reads the profile now. GPUs are only enumerated when `with_gpus` (DXGI is the slowest part).
pub fn read(with_gpus: bool) -> SystemProfile {
    let (total_ram_mb, available_ram_mb) = platform::memory();
    let gpus = if with_gpus { platform::gpus() } else { Vec::new() };
    let hybrid_graphics = gpus.iter().any(|g| g.integrated) && gpus.iter().any(|g| !g.integrated);
    SystemProfile {
        total_ram_mb,
        available_ram_mb,
        logical_cpus: std::thread::available_parallelism().map_or(2, |n| n.get() as u32),
        gpus,
        hybrid_graphics,
        laptop: platform::has_battery(),
    }
}

fn vendor_name(id: u32) -> &'static str {
    match id {
        0x10DE => "NVIDIA",
        0x1002 | 0x1022 => "AMD",
        0x8086 => "Intel",
        0x1414 => "Microsoft",
        _ => "",
    }
}

/// Intel GPUs (except Arc) and AMD APUs share system memory; NVIDIA GPUs are always dedicated.
fn is_integrated(vendor_id: u32, name: &str, dedicated_vram_mb: u64) -> bool {
    match vendor_id {
        0x8086 => !name.contains("Arc"),
        0x1002 | 0x1022 => dedicated_vram_mb < 1024,
        _ => false,
    }
}

#[cfg(windows)]
mod platform {
    use super::{is_integrated, vendor_name, Gpu};
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    pub fn memory() -> (u64, u64) {
        unsafe {
            let mut status: MEMORYSTATUSEX = std::mem::zeroed();
            status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut status) == 0 {
                return (0, 0);
            }
            (status.ullTotalPhys / (1024 * 1024), status.ullAvailPhys / (1024 * 1024))
        }
    }

    pub fn has_battery() -> bool {
        unsafe {
            let mut status: SYSTEM_POWER_STATUS = std::mem::zeroed();
            // 128 = no system battery, 255 = unknown.
            GetSystemPowerStatus(&mut status) != 0 && status.BatteryFlag != 128 && status.BatteryFlag != 255
        }
    }

    pub fn gpus() -> Vec<Gpu> {
        use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
        let mut found = Vec::new();
        let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
            return found;
        };
        for index in 0.. {
            let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
                break;
            };
            let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
                continue;
            };
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 != 0 {
                continue; // "Microsoft Basic Render Driver"
            }
            let end = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..end]).trim().to_string();
            let dedicated_vram_mb = desc.DedicatedVideoMemory as u64 / (1024 * 1024);
            // The same adapter can be listed once per output.
            if found.iter().any(|g: &Gpu| g.name == name) {
                continue;
            }
            found.push(Gpu {
                integrated: is_integrated(desc.VendorId, &name, dedicated_vram_mb),
                vendor: vendor_name(desc.VendorId),
                dedicated_vram_mb,
                name,
            });
        }
        found
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Gpu;

    pub fn memory() -> (u64, u64) {
        let text = std::fs::read_to_string("/proc/meminfo").unwrap_or_default();
        let field = |key: &str| {
            text.lines()
                .find(|line| line.starts_with(key))
                .and_then(|line| line.split_whitespace().nth(1))
                .and_then(|kb| kb.parse::<u64>().ok())
                .map_or(0, |kb| kb / 1024)
        };
        (field("MemTotal:"), field("MemAvailable:"))
    }

    pub fn has_battery() -> bool {
        std::path::Path::new("/sys/class/power_supply/BAT0").exists()
    }

    pub fn gpus() -> Vec<Gpu> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_gpus() {
        assert!(is_integrated(0x8086, "Intel(R) UHD Graphics 630", 128));
        assert!(!is_integrated(0x8086, "Intel(R) Arc(TM) A770", 16000));
        assert!(!is_integrated(0x10DE, "NVIDIA GeForce RTX 3060", 12000));
        assert!(is_integrated(0x1002, "AMD Radeon(TM) Graphics", 512));
        assert!(!is_integrated(0x1002, "AMD Radeon RX 6700 XT", 12000));
    }

    #[test]
    fn reads_this_pc() {
        let profile = read(true);
        assert!(profile.total_ram_mb > 0);
        assert!(profile.available_ram_mb <= profile.total_ram_mb);
        assert!(profile.logical_cpus >= 1);
    }
}
