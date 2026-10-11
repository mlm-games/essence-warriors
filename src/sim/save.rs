//! Save data. The local file is the authority (`localStorage` on wasm);
//! the cloud copy is merged at boot and pushed back on dirty.

use bevy_ecs::prelude::Resource;
use game_utils::save::SaveManager;
use game_utils::save_store::SaveStore;
use game_utils::storage::FsStorage;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::heroes::CharacterId;
use super::weapons::WeaponId;

const APP: &str = "essence-warriors.json";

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

#[derive(Resource, Clone, Debug)]
pub struct SaveGame {
    pub data: SaveData,
    /// The local file has moved on; the shell owes the cloud a copy.
    pub cloud_dirty: bool,
    store: SaveStore<FsStorage>,
}

impl Default for SaveGame {
    fn default() -> Self {
        Self::new()
    }
}

impl SaveGame {
    pub fn new() -> Self {
        let manager = SaveManager::new("com", "mlm-games", "EssenceWarriors", APP, SCHEMA);
        let store = SaveStore::new(manager.data_dir(), APP);
        let mut data = SaveData {
            schema: SCHEMA,
            ..SaveData::default()
        };
        let loaded = store.load(&SaveStore::<FsStorage>::is_intact_json, &[]);
        if let Some(bytes) = loaded.data
            && let Ok(parsed) = serde_json::from_slice::<SaveData>(&bytes)
        {
            if parsed.schema > SCHEMA {
                log::warn!(
                    "essence-warriors: save schema {} is newer than {}, keeping it",
                    parsed.schema,
                    SCHEMA
                );
            }
            data = parsed;
        }
        data.schema = data.schema.max(SCHEMA);
        Self {
            data,
            cloud_dirty: false,
            store,
        }
    }

    /// A save that never touches the player's file: the first boot before a
    /// store exists, and the sim's headless tests.
    pub fn memory() -> Self {
        Self {
            data: SaveData {
                schema: SCHEMA,
                ..SaveData::default()
            },
            cloud_dirty: false,
            store: SaveStore::new(std::env::temp_dir(), APP),
        }
    }

    pub fn save_data(&mut self) {
        let Ok(bytes) = serde_json::to_vec(&self.data) else {
            return;
        };
        let _ = self.store.write(&bytes);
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
        self.field(cloud, "essence", |data, value: i64| {
            data.essence += value.max(0);
        });
        self.field(cloud, "best_floor", |data, value: u32| {
            data.best_floor = data.best_floor.max(value);
        });
        self.field(cloud, "best_run_essence", |data, value: i32| {
            data.best_run_essence = data.best_run_essence.max(value);
        });
        self.field(cloud, "total_runs", |data, value: u32| {
            data.total_runs += value;
        });
        self.field(cloud, "wins", |data, value: u32| {
            data.wins += value;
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
