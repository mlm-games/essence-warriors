//! Save data. The local file is the authority (`localStorage` on wasm);
//! the cloud copy is merged at boot and pushed back on dirty.

use bevy_ecs::prelude::Resource;
use game_utils::save::SaveManager;
use game_utils::save_store::SaveStore;
use game_utils::storage::FsStorage;
use repame_save::{AppId, SaveError, SaveFile};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::heroes::CharacterId;
use super::weapons::WeaponId;

const APP: AppId = AppId::new("com.mlm-games.essence-warriors");

const SAVE_FILE: &str = "save.ron";

/// The identity this game used before the move onto `repame-save`, and the
/// directory it stamped its saves into. Read once, while [`SAVE_FILE`] does
/// not exist yet; never written.
const LEGACY_APP: &str = "EssenceWarriors";

const LEGACY_FILE: &str = "essence-warriors.json";

/// The cloud key `Bridge.storage` holds this save under.
pub const CLOUD_KEY: &str = "essence_warriors_save";
/// Bumping this drops fields a newer schema no longer understands.
pub const SCHEMA: u32 = 3;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SaveData {
    #[serde(default)]
    pub schema: u32,
    #[serde(default)]
    pub essence: i64,
    #[serde(default)]
    pub best_floor: u32,
    #[serde(default)]
    pub best_run_essence: i32,
    #[serde(default)]
    pub total_runs: u32,
    #[serde(default)]
    pub wins: u32,
    #[serde(default)]
    pub loops: u32,
    #[serde(default)]
    pub muted: bool,
    /// Warriors bought with essence, by table index order in the save file.
    #[serde(default)]
    pub characters: Vec<CharacterId>,
    #[serde(default)]
    pub selected: Option<CharacterId>,
    /// Weapons taken to the armory by the forge or bought outright.
    #[serde(default)]
    pub weapons: Vec<WeaponId>,
    /// Times a weapon has been picked up, by lowercase name, so the forge can
    /// count toward its rarity-scaled requirement.
    #[serde(default)]
    pub picks: BTreeMap<String, u32>,
    /// Shots fired per weapon, kept for the armory's "how much have I used it"
    /// line.
    #[serde(default)]
    pub uses: BTreeMap<String, u32>,
}

impl SaveData {
    pub fn character(&self) -> CharacterId {
        self.selected.unwrap_or(CharacterId::Volt)
    }
}

/// `store` is absent for a save that never touches the player's file: the
/// first boot before a store exists, and the sim's headless tests.
#[derive(Resource, Clone, Debug)]
pub struct SaveGame {
    pub data: SaveData,
    /// The local file has moved on; the shell owes the cloud a copy.
    pub cloud_dirty: bool,
    store: Option<SaveFile>,
}

impl Default for SaveGame {
    fn default() -> Self {
        Self::new()
    }
}

impl SaveGame {
    pub fn new() -> Self {
        Self::with_store(Some(SaveFile::new(APP, SAVE_FILE, SCHEMA)))
    }

    /// A save that never touches the player's file: the first boot before a
    /// store exists, and the sim's headless tests.
    pub fn memory() -> Self {
        Self::with_store(None)
    }

    fn with_store(store: Option<SaveFile>) -> Self {
        let mut save = Self {
            data: SaveData::default(),
            cloud_dirty: false,
            store,
        };
        match save.store.as_ref().map(|file| file.load::<SaveData>()) {
            Some(Ok(Some(loaded))) => save.data = loaded,
            Some(Ok(None)) => save.adopt_legacy(),
            // A corrupt file left no data behind: the legacy copy is the only
            // progress left, so it is adopted rather than reset to defaults.
            Some(Err(error @ SaveError::Corrupt { .. })) => {
                log::warn!("essence-warriors: {error}");
                save.adopt_legacy();
            }
            // Unreadable is a refusal: a file that may still be intact is never
            // replaced by an older copy.
            Some(Err(error)) => log::warn!("essence-warriors: {error}"),
            None => {}
        }
        // The envelope carries the stamp now; the payload keeps its own for a
        // save older builds still read.
        save.data.schema = save.data.schema.max(SCHEMA);
        save
    }

    /// Carry a save written before the move onto `repame-save` across: raw JSON
    /// under [`LEGACY_APP`]'s data directory. The old file is left in place, so
    /// an older build still finds it.
    fn adopt_legacy(&mut self) {
        let dir = SaveManager::new("com", "mlm-games", LEGACY_APP, LEGACY_FILE, 1).data_dir();
        let Some(bytes) = SaveStore::new(dir, LEGACY_FILE)
            .load(&SaveStore::<FsStorage>::is_intact_json, &[])
            .data
        else {
            return;
        };
        match serde_json::from_slice::<SaveData>(&bytes) {
            Ok(data) => {
                self.data = data;
                self.save_data();
            }
            Err(error) => log::warn!("essence-warriors: {LEGACY_FILE}: {error}"),
        }
    }

    pub fn save_data(&mut self) {
        if let Some(store) = &self.store
            && let Err(error) = store.save(&self.data)
        {
            log::warn!("essence-warriors: {error}");
        }
        self.cloud_dirty = true;
    }

    /// Fold the cloud copy into the local one, keeping the better of the two
    /// per field. Takes raw JSON because a field it cannot make sense of is
    /// left alone rather than reset to its default. Returns whether anything
    /// moved.
    pub fn apply_cloud(&mut self, cloud: &serde_json::Value) -> bool {
        if !cloud.is_object() {
            return false;
        }
        let before = serde_json::to_string(&self.data).unwrap_or_default();
        // The cloud holds an absolute total, not a delta: it is what the last
        // device pushed. Only the larger of the two may be adopted, or every
        // boot credits the same essence again.
        self.field(cloud, "essence", |data, value: i64| {
            data.essence = data.essence.max(value);
        });
        self.field(cloud, "best_floor", |data, value: u32| {
            data.best_floor = data.best_floor.max(value);
        });
        self.field(cloud, "best_run_essence", |data, value: i32| {
            data.best_run_essence = data.best_run_essence.max(value);
        });
        self.field(cloud, "total_runs", |data, value: u32| {
            data.total_runs = data.total_runs.max(value);
        });
        self.field(cloud, "wins", |data, value: u32| {
            data.wins = data.wins.max(value);
        });
        self.field(cloud, "loops", |data, value: u32| {
            data.loops = data.loops.max(value);
        });
        self.field(cloud, "characters", |data, value: Vec<CharacterId>| {
            for id in value {
                if !data.characters.contains(&id) {
                    data.characters.push(id);
                }
            }
        });
        self.field(cloud, "weapons", |data, value: Vec<WeaponId>| {
            for id in value {
                if !data.weapons.contains(&id) {
                    data.weapons.push(id);
                }
            }
        });
        self.field(cloud, "uses", |data, value: BTreeMap<String, u32>| {
            for (key, count) in value {
                let entry = data.uses.entry(key).or_insert(0);
                *entry = (*entry).max(count);
            }
        });
        self.field(cloud, "picks", |data, value: BTreeMap<String, u32>| {
            for (key, count) in value {
                let entry = data.picks.entry(key).or_insert(0);
                *entry = (*entry).max(count);
            }
        });
        if let Some(muted) = cloud.get("muted").and_then(|v| v.as_bool()) {
            self.data.muted = muted;
        }
        let changed = serde_json::to_string(&self.data).unwrap_or_default() != before;
        if changed {
            self.save_data();
        }
        changed
    }

    fn field<T: DeserializeOwned>(
        &mut self,
        cloud: &serde_json::Value,
        key: &str,
        apply: impl FnOnce(&mut SaveData, T),
    ) {
        if let Some(value) = cloud
            .get(key)
            .and_then(|v| serde_json::from_value::<T>(v.clone()).ok())
        {
            apply(&mut self.data, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cloud copy is an absolute total that stays in the cloud after a
    /// push. Crediting it again on every boot minted essence; only a larger
    /// total may ever move the local one.
    #[test]
    fn a_boot_never_credits_the_same_cloud_total_twice() {
        let mut save = SaveGame::memory();
        save.data.essence = 4_000;
        save.data.total_runs = 12;
        save.data.wins = 3;
        let cloud = serde_json::json!({
            "essence": 4_000,
            "total_runs": 12,
            "wins": 3,
        });

        for boot in 1..=3 {
            assert!(!save.apply_cloud(&cloud), "boot {boot} moved something");
            assert_eq!(save.data.essence, 4_000, "boot {boot} minted essence");
            assert_eq!(save.data.total_runs, 12, "boot {boot} doubled the runs");
            assert_eq!(save.data.wins, 3, "boot {boot} doubled the wins");
        }

        let richer = serde_json::json!({ "essence": 9_500, "wins": 5 });
        assert!(
            save.apply_cloud(&richer),
            "a richer cloud copy lifts the totals"
        );
        assert_eq!(save.data.essence, 9_500);
        assert_eq!(save.data.wins, 5);
        assert_eq!(save.data.total_runs, 12, "and leaves the rest alone");
    }
}
