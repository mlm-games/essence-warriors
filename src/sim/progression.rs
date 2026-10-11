//! Progression: what coins and essence buy, and what a run banks when it
//! ends. The save is the only state that outlives a run, so this is the one
//! place that reads and writes it.

use bevy_ecs::prelude::*;

use super::heroes::{self, CharacterId};
use super::save::{SaveData, SaveGame};
use super::state::{Intents, RunState, SfxCue, queue_sfx};
use super::weapons::{self, Rarity, WeaponId};

/// Essence price of a gun: rarity is the whole curve. A common costs nothing,
/// a mythical costs everything, and the three middle tiers walk between them.
pub fn weapon_price(id: WeaponId) -> i64 {
    match weapons::def(id).rarity {
        Rarity::Common => 0,
        Rarity::Uncommon => 1_500,
        Rarity::Rare => 3_500,
        Rarity::VeryRare => 6_000,
        Rarity::Epic => 10_000,
        Rarity::Legendary => 18_000,
        Rarity::Mythical => 30_000,
    }
}

/// The starter is always carried; everything else is bought or forged.
pub fn owns_weapon(data: &SaveData, id: WeaponId) -> bool {
    matches!(id, super::weapons::WeaponId::Magpin) || data.weapons.contains(&id)
}

/// The warrior a run starts with: the saved pick when it is still owned, the
/// starter when it is not.
pub fn playable(data: &SaveData, wanted: CharacterId) -> CharacterId {
    if heroes::owns(data, wanted) {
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
    used: &[u32; super::weapons::COUNT],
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
    if !heroes::owns(save, character) {
        save.characters.push(character);
    }
    for id in weapons::ALL {
        let shots = used[id as usize];
        if shots == 0 {
            continue;
        }
        let key = super::weapons::def(id).name.to_lowercase();
        let total = save.uses.get(&key).copied().unwrap_or(0) + shots;
        save.uses.insert(key, total);
    }
}

/// The forge. A weapon has to be *picked up* a number of times set by its
/// rarity, not fired a flat number of times: two for a common, six for a very
/// rare. The counter is on picks, so it only moves when a new gun arrives.
pub fn record_pick(save: &mut SaveData, id: WeaponId, rarity: Rarity) {
    let key = super::weapons::def(id).name.to_lowercase();
    let picks = save.picks.get(&key).copied().unwrap_or(0) + 1;
    save.picks.insert(key, picks);
    if picks >= rarity.forge_picks() && !owns_weapon(save, id) {
        save.weapons.push(id);
    }
}

/// How far a weapon is through the forge, by table index.
pub fn forge_progress(data: &SaveData, id: WeaponId) -> u32 {
    data.picks
        .get(&super::weapons::def(id).name.to_lowercase())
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
            && heroes::owns(&save.data, id)
        {
            save.data.selected = Some(id);
            selected = true;
        }
        if let Some(index) = intents.buy_character
            && let Some(id) = heroes::from_index(index)
            && !heroes::owns(&save.data, id)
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
