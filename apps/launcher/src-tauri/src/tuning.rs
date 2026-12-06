//! Picks the game's memory for the PC it runs on.
//!
//! Pure functions over a [`SystemProfile`] and what the instance is (loader, number of mods), so the rules
//! are unit-tested. Too little heap stutters (constant garbage collection); too much leaves Windows short
//! and makes each collection longer, so the heap is sized to the instance and capped to what the PC can
//! spare.

use crate::settings::{MemoryMode, Settings, MIN_MEMORY_MB};
use crate::system_info::SystemProfile;
use types::ModLoader;

const MB_PER_GB: u32 = 1024;

#[derive(Debug, Clone, Copy)]
pub struct GameProfile {
    pub loader: ModLoader,
    /// Enabled mod jars in `<game dir>/mods`.
    pub mod_count: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HeapSource {
    Auto,
    Manual,
    Instance,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tuning {
    /// `-Xmx`.
    pub heap_mb: u32,
    /// `-Xms` when the game tuning is on.
    pub initial_heap_mb: u32,
    pub source: HeapSource,
    /// Most the PC can give the game without starving Windows.
    pub ceiling_mb: u32,
    /// Free memory was short at launch, so less is committed up front.
    pub low_free_memory: bool,
}

/// Rounds down to a multiple of 256 MB.
fn round(mb: u64) -> u32 {
    (mb.min(u32::MAX as u64) as u32) / 256 * 256
}

/// Leaves room for Windows, the launcher and the browser/Discord people keep open while playing.
pub fn ceiling_mb(total_ram_mb: u64) -> u32 {
    if total_ram_mb == 0 {
        return 4 * MB_PER_GB; // unknown PC: the old fixed default
    }
    let reserve = match total_ram_mb {
        0..=6144 => 2048,
        6145..=12288 => 3072,
        _ => 4096,
    };
    let by_reserve = total_ram_mb.saturating_sub(reserve);
    let by_share = total_ram_mb * 6 / 10;
    round(by_reserve.min(by_share)).max(MB_PER_GB)
}

/// What the instance needs. Vanilla: 4 GB when the PC has 16 GB or more (measured on 26.3: 13 garbage
/// collections and ~100 ms of pauses to reach the menu, against 16 and ~170 ms with 3 GB), 3 GB on 8 GB
/// PCs, 2 GB below. Modded: that, or 2 GB plus ~48 MB per mod if more, up to 10 GB.
pub fn need_mb(total_ram_mb: u64, game: &GameProfile) -> u32 {
    let base = match total_ram_mb {
        0 => 4 * MB_PER_GB,
        16384.. => 4 * MB_PER_GB,
        7168.. => 3 * MB_PER_GB,
        _ => 2 * MB_PER_GB,
    };
    match game.loader {
        ModLoader::Vanilla => base,
        // Rounded up to 256 MB.
        _ => round(2048 + 48 * game.mod_count as u64 + 255)
            .max(base)
            .min(10 * MB_PER_GB),
    }
}

pub fn plan(profile: &SystemProfile, game: &GameProfile, settings: &Settings, instance_mb: Option<u32>) -> Tuning {
    let ceiling = ceiling_mb(profile.total_ram_mb);
    let (heap, source) = match (instance_mb, settings.memory_mode()) {
        (Some(mb), _) => (mb, HeapSource::Instance),
        (None, MemoryMode::Manual) => (settings.memory_mb, HeapSource::Manual),
        (None, MemoryMode::Auto) => (need_mb(profile.total_ram_mb, game).min(ceiling), HeapSource::Auto),
    };
    let heap = heap.max(MIN_MEMORY_MB);

    // Commit half the heap up front (at least 1 GB), unless free memory is short right now: then only
    // what is free, so starting the game does not push Windows into paging.
    let mut initial = (heap / 2).max(MB_PER_GB).min(heap);
    let free = profile.available_ram_mb;
    let low_free_memory = free > 0 && free < heap as u64 + 1024;
    if low_free_memory {
        initial = initial.min(round(free.saturating_sub(1024)).max(512)).min(heap);
    }
    Tuning {
        heap_mb: heap,
        initial_heap_mb: initial,
        source,
        ceiling_mb: ceiling,
        low_free_memory,
    }
}

/// Mod jars the loader will load (disabled ones end in `.disabled`).
pub fn count_mods(game_dir: &std::path::Path) -> u32 {
    std::fs::read_dir(game_dir.join("mods"))
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.file_name().to_string_lossy().to_lowercase().ends_with(".jar"))
                .count() as u32
        })
        .unwrap_or(0)
}

/// "3 GB", "2,5 GB" (Spanish) / "2.5 GB" (English).
pub fn format_gb(mb: u32) -> String {
    let gb = mb as f64 / 1024.0;
    if (gb - gb.round()).abs() < 0.05 {
        format!("{} GB", gb.round() as u32)
    } else if types::i18n::lang() == types::i18n::Lang::En {
        format!("{:.1} GB", gb)
    } else {
        format!("{:.1} GB", gb).replace('.', ",")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pc(total_gb: u64, free_gb: u64) -> SystemProfile {
        SystemProfile {
            total_ram_mb: total_gb * 1024,
            available_ram_mb: free_gb * 1024,
            logical_cpus: 8,
            gpus: vec![],
            hybrid_graphics: false,
            laptop: false,
        }
    }

    fn game(loader: ModLoader, mods: u32) -> GameProfile {
        GameProfile {
            loader,
            mod_count: mods,
        }
    }

    fn auto() -> Settings {
        Settings {
            memory_mode: Some(MemoryMode::Auto),
            ..Settings::default()
        }
    }

    #[test]
    fn ceilings_leave_room_for_windows() {
        assert_eq!(ceiling_mb(4 * 1024), 2048);
        assert_eq!(ceiling_mb(8 * 1024), 4864);
        assert_eq!(ceiling_mb(16 * 1024), 9728);
        assert_eq!(ceiling_mb(32 * 1024), 19456);
        assert_eq!(ceiling_mb(2 * 1024), 1024);
        assert_eq!(ceiling_mb(0), 4096);
    }

    #[test]
    fn auto_heap_follows_the_instance_and_the_pc() {
        let table = [
            (4, ModLoader::Vanilla, 0, 2048),
            (8, ModLoader::Vanilla, 0, 3072),
            (16, ModLoader::Vanilla, 0, 4096),
            (32, ModLoader::Vanilla, 0, 4096),
            (8, ModLoader::Fabric, 0, 3072),
            (16, ModLoader::Fabric, 42, 4096),
            (16, ModLoader::Fabric, 80, 5888),
            (8, ModLoader::Forge, 200, 4864),
            (16, ModLoader::Forge, 200, 9728),
            (32, ModLoader::NeoForge, 400, 10240),
        ];
        for (gb, loader, mods, expected) in table {
            let tuning = plan(&pc(gb, gb), &game(loader, mods), &auto(), None);
            assert_eq!(tuning.heap_mb, expected, "{gb} GB, {loader:?}, {mods} mods");
            assert_eq!(tuning.source, HeapSource::Auto);
            assert!(tuning.heap_mb <= ceiling_mb(gb * 1024));
        }
    }

    #[test]
    fn user_choices_win() {
        let manual = Settings {
            memory_mode: Some(MemoryMode::Manual),
            memory_mb: 6144,
            ..Settings::default()
        };
        let tuning = plan(&pc(8, 8), &game(ModLoader::Vanilla, 0), &manual, None);
        assert_eq!((tuning.heap_mb, tuning.source), (6144, HeapSource::Manual));

        let tuning = plan(&pc(8, 8), &game(ModLoader::Vanilla, 0), &auto(), Some(3000));
        assert_eq!((tuning.heap_mb, tuning.source), (3000, HeapSource::Instance));
    }

    #[test]
    fn short_free_memory_commits_less_up_front() {
        let roomy = plan(&pc(16, 12), &game(ModLoader::Fabric, 42), &auto(), None);
        assert_eq!(roomy.initial_heap_mb, 2048);
        assert!(!roomy.low_free_memory);

        let tight = plan(&pc(16, 3), &game(ModLoader::Fabric, 42), &auto(), None);
        assert!(tight.low_free_memory);
        assert_eq!(tight.heap_mb, 4096);
        assert_eq!(tight.initial_heap_mb, 2048);

        let very_tight = plan(&pc(16, 1), &game(ModLoader::Fabric, 42), &auto(), None);
        assert_eq!(very_tight.initial_heap_mb, 512);
    }

    #[test]
    fn formats_sizes() {
        assert_eq!(format_gb(3072), "3 GB");
        assert_eq!(format_gb(2560), "2,5 GB");
        assert_eq!(format_gb(4864), "4,8 GB");
    }
}
