//! Progression: what essence buys and what a run banks when it ends. The save
//! is the only state that outlives a run, so this is the one place that reads
//! and writes it.

use bevy_ecs::prelude::*;

use super::heroes::{self, CharacterId};
use super::save::{SaveData, SaveGame};
use super::state::{Intents, RunState, SfxCue, queue_sfx};
use super::weapons::{self, FORGE_USES, WeaponId};

/// Essence prices for the armory, by weapon table index.
pub const WEAPON_PRICES: [i64; 5] = [0, 200, 450, 700, 1000];

pub fn weapon_price(id: WeaponId) -> i64 {
    WEAPON_PRICES[id as usize]
}

/// The starter is always carried; everything else is bought.
pub fn owns_weapon(data: &SaveData, id: WeaponId) -> bool {
    id == WeaponId::Sparks || data.weapons.contains(&id)
}

pub fn owns_character(data: &SaveData, id: CharacterId) -> bool {
    heroes::def(id).price == 0 || data.characters.contains(&id)
}

/// The warrior a run starts with: the saved pick when it is still owned, the
/// starter when it is not.
pub fn playable(data: &SaveData, wanted: CharacterId) -> CharacterId {
    if owns_character(data, wanted) {
        wanted
    } else {
        CharacterId::Volt
    }
}

/// A finished run: bank the essence, fold the deep run into the records, and
/// count every weapon the player carried so the forge can take it.
pub fn bank(
    save: &mut SaveData,
    gained: i64,
    floor: u32,
    loop_: u32,
    character: CharacterId,
    used: &[u32; 5],
) {
    save.essence += gained.max(0);
    save.total_runs += 1;
    save.best_floor = save.best_floor.max(floor);
    if floor >= super::state::MAX_FLOOR {
        save.wins += 1;
    }
    if loop_ > 0 {
        save.loops = save.loops.max(loop_);
    }
    save.best_run_essence = save.best_run_essence.max(gained as i32);
    if !owns_character(save, character) {
        save.characters.push(character);
    }
    for id in weapons::ALL {
        let shots = used[id as usize];
        if shots == 0 {
            continue;
        }
        let key = id.name().to_lowercase();
        let total = save.uses.get(&key).copied().unwrap_or(0) + shots;
        save.uses.insert(key, total);
        if total >= FORGE_USES && !owns_weapon(save, id) {
            save.weapons.push(id);
        }
    }
}

/// How far a weapon is through the forge, by table index.
pub fn forge_progress(data: &SaveData, id: WeaponId) -> u32 {
    data.uses
        .get(&id.name().to_lowercase())
        .copied()
        .unwrap_or(0)
}

/// Menu purchases and picks. Both spend from the same bank, and both refuse
/// rather than go negative.
pub fn apply(world: &mut World, intents: &Intents) {
    let mut bought = false;
    let mut broke = false;
    let mut selected = false;
    {
        let mut save = world.resource_mut::<SaveGame>();
        if let Some(index) = intents.select_character
            && let Some(id) = heroes::from_index(index)
            && owns_character(&save.data, id)
        {
            save.data.selected = Some(id);
            selected = true;
        }
        if let Some(index) = intents.buy_character
            && let Some(id) = heroes::from_index(index)
            && !owns_character(&save.data, id)
        {
            let price = heroes::def(id).price;
            if save.data.essence >= price {
                save.data.essence -= price;
                save.data.characters.push(id);
                save.data.selected = Some(id);
                bought = true;
            } else {
                broke = true;
            }
        }
        if let Some(index) = intents.buy_weapon
            && let Some(id) = weapons::from_index(index)
            && !owns_weapon(&save.data, id)
        {
            let price = weapon_price(id);
            if save.data.essence >= price {
                save.data.essence -= price;
                save.data.weapons.push(id);
                bought = true;
            } else {
                broke = true;
            }
        }
        if bought || selected {
            save.save_data();
        }
        world.resource_mut::<RunState>().character = save.data.character();
    }
    if bought {
        queue_sfx(world, SfxCue::Chest);
    } else if selected {
        queue_sfx(world, SfxCue::Ui);
    } else if broke {
        queue_sfx(world, SfxCue::Hurt);
    }
}
