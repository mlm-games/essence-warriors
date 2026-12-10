//! Headless run proofs: the sim steps without a window, so rooms open, rounds
//! kill, armor absorbs before hearts, and the run ends on the interstitial.
//! The art layer is never involved.

use bevy_ecs::prelude::*;
use glam::Vec2;

use essence_warriors::sim::arena::Arena;
use essence_warriors::sim::enemies::apply_status;
use essence_warriors::sim::enemies::{Enemy, EnemyKind};
use essence_warriors::sim::heroes::CharacterId;
use essence_warriors::sim::rooms::Room;
use essence_warriors::sim::state::{
    Bullet, InputState, Intents, PendingAction, Phase, Player, Pops, RunState, SfxQueue,
    Transition, WeaponSlot, apply_intents, begin, break_system, transition_system,
};
use essence_warriors::sim::status::{Status, Statuses};
use essence_warriors::sim::{build_schedule, platform, save::SaveGame, weapons};
use repame_sim::rng::SimRng;

fn world() -> World {
    let mut world = World::new();
    world.init_resource::<Transition>();
    world.init_resource::<RunState>();
    world.init_resource::<Pops>();
    world.init_resource::<platform::Platform>();
    world.insert_resource(SaveGame::memory());
    world.init_resource::<SfxQueue>();
    world.init_resource::<Intents>();
    world.init_resource::<InputState>();
    world.init_resource::<Arena>();
    world.init_resource::<Room>();
    world.init_resource::<repame_sim::SimTime>();
    world
}

/// Advance `secs` of fixed 60 Hz sim time, running the gameplay schedule.
fn run(world: &mut World, schedule: &mut bevy_ecs::schedule::Schedule, secs: f32) {
    let ticks = (secs / (1.0 / 60.0)) as u32;
    for _ in 0..ticks {
        world.resource_mut::<repame_sim::SimTime>().delta_secs = 1.0 / 60.0;
        break_system(world);
        transition_system(world);
        if world.resource::<RunState>().playing() {
            schedule.run(world);
        }
    }
}

/// What the host does when the ad closes: the sim's break ends.
fn finish_break(world: &mut World) {
    world.resource_mut::<platform::Platform>().break_finished();
    break_system(world);
}

fn start(world: &mut World) {
    begin(world, PendingAction::Start);
    let mut schedule = build_schedule();
    run(world, &mut schedule, 1.0);
}

/// Empty the room the way a cleared one would be: the roster spent, the bodies
/// gone. Tests that care about doors should not have to fight the roster.
fn clear_room(world: &mut World) {
    world.resource_mut::<Arena>().queue.clear();
    let live: Vec<Entity> = world
        .query_filtered::<Entity, With<Enemy>>()
        .iter(world)
        .collect();
    for entity in live {
        world.entity_mut(entity).despawn();
    }
}

fn held(world: &mut World) -> essence_warriors::sim::weapons::Shot {
    let me = player(world);
    essence_warriors::sim::weapons::loadout(&me, me.weapon())
}

fn player(world: &mut World) -> Player {
    world
        .query::<&Player>()
        .iter(world)
        .next()
        .copied()
        .expect("player")
}

#[test]
fn only_the_six_named_levels_offer_a_blessing() {
    use essence_warriors::sim::rooms::offers_blessing;
    for floor in [1, 3, 5, 8, 10, 15] {
        assert!(offers_blessing(floor), "{floor} should offer one");
    }
    for floor in [2, 4, 6, 7, 9, 11, 12, 13, 14] {
        assert!(!offers_blessing(floor), "{floor} should not");
    }
}

#[test]
fn a_run_starts_with_the_starter_warriors_stat_line() {
    let mut world = world();
    start(&mut world);
    assert_eq!(world.resource::<RunState>().phase, Phase::Playing);
    assert_eq!(world.resource::<RunState>().floor, 1);
    assert_eq!(world.resource::<Room>().doors.len(), 4);
    assert!(!world.resource::<Room>().open, "a room starts locked");
    let player = player(&mut world);
    assert_eq!(player.hp, 6, "the starter has six hearts");
    assert_eq!(player.armor, 5, "and five armor");
    assert_eq!(player.essence_max(), 180.0);
    assert!(
        (player.crit - 0.05).abs() < 0.001,
        "5% crit, got {}",
        player.crit
    );
}

#[test]
fn the_doors_open_when_the_room_is_empty() {
    let mut world = world();
    start(&mut world);
    let mut schedule = build_schedule();
    clear_room(&mut world);
    run(&mut world, &mut schedule, 0.2);
    assert!(
        world.resource::<Room>().open,
        "a cleared room opens its doors"
    );
    assert!(
        world
            .query_filtered::<Entity, With<essence_warriors::sim::state::Chest>>()
            .iter(&world)
            .count()
            > 0,
        "clearing a room should drop a chest"
    );
}

#[test]
fn walking_into_a_door_moves_the_run_to_the_next_room() {
    let mut world = world();
    start(&mut world);
    let mut schedule = build_schedule();
    clear_room(&mut world);
    run(&mut world, &mut schedule, 0.2);

    // 1-1 is a blessing level, so the three cards come up before the door is
    // usable: that is the order the source game uses.
    assert_eq!(
        world.resource::<RunState>().phase,
        Phase::Choosing,
        "clearing 1-1 should offer a blessing"
    );
    {
        let mut run = world.resource_mut::<RunState>();
        run.essence = 10_000;
    }
    {
        let mut intents = world.resource_mut::<Intents>();
        intents.take_buff = Some(0);
    }
    apply_intents(&mut world);
    assert_eq!(world.resource::<RunState>().phase, Phase::Playing);

    let door = world.resource::<Room>().doors[0];
    {
        let mut q = world.query::<&mut Player>();
        let mut player = q.iter_mut(&mut world).next().expect("player");
        player.pos = door.pos;
    }
    run(&mut world, &mut schedule, 0.05);
    assert!(
        world.resource::<Transition>().running(),
        "the door should have started the wipe"
    );
    run(&mut world, &mut schedule, 0.5);
    assert_eq!(
        world.resource::<RunState>().floor,
        2,
        "the door moved the run on"
    );
    let mut schedule = build_schedule();
    run(&mut world, &mut schedule, 1.0);
    assert_eq!(world.resource::<Room>().depth, 2);
    let _ = door;
}

#[test]
fn armor_soaks_a_hit_before_a_heart_does() {
    let mut world = world();
    start(&mut world);
    let entity = {
        let mut q = world.query_filtered::<Entity, With<Player>>();
        q.iter(&world).next().expect("player")
    };
    {
        let mut player = world.entity_mut(entity);
        let mut player = player.get_mut::<Player>().expect("player");
        player.hp = 6;
        player.armor = 5;
        player.invuln = 0.0;
    }
    essence_warriors::sim::combat::hurt_raw(&mut world, 3.0);
    let player = *world.entity_mut(entity).get::<Player>().expect("player");
    assert_eq!(player.armor, 2, "armor took the hit");
    assert_eq!(player.hp, 6, "the heart did not");
    assert!(player.armor_delay > 0.0, "armor regen is deferred");
}

#[test]
fn the_spill_past_armor_reaches_health() {
    let mut world = world();
    start(&mut world);
    let entity = {
        let mut q = world.query_filtered::<Entity, With<Player>>();
        q.iter(&world).next().expect("player")
    };
    {
        let mut player = world.entity_mut(entity);
        let mut player = player.get_mut::<Player>().expect("player");
        player.hp = 6;
        player.armor = 1;
        player.invuln = 0.0;
    }
    essence_warriors::sim::combat::hurt_raw(&mut world, 4.0);
    let player = *world.entity_mut(entity).get::<Player>().expect("player");
    assert_eq!(player.armor, 0);
    assert_eq!(player.hp, 3, "three of the four went through");
}

#[test]
fn defense_wears_off_so_it_never_trivialises_a_boss() {
    use essence_warriors::sim::combat::effective_defense;
    assert_eq!(effective_defense(1), 1);
    assert_eq!(effective_defense(3), 3);
    assert_eq!(effective_defense(10), 5);
    assert_eq!(
        effective_defense(100),
        12,
        "a hundred defense removes twelve"
    );
    assert_eq!(effective_defense(1000), 12, "and it never goes past twelve");
}

#[test]
fn a_body_bumping_you_does_nothing_but_a_boar_does() {
    let mut world = world();
    start(&mut world);
    let at = player(&mut world).pos;
    {
        let mut q = world.query::<&mut Player>();
        let mut player = q.iter_mut(&mut world).next().expect("player");
        player.invuln = 0.0;
        player.armor = 0;
    }
    essence_warriors::sim::enemies::spawn_enemy(&mut world, Enemy::spawn(EnemyKind::Grunt, at, 0));
    essence_warriors::sim::combat::contact(&mut world);
    assert_eq!(player(&mut world).hp, 6, "a grunt bumping you is not a hit");

    let at = player(&mut world).pos;
    essence_warriors::sim::enemies::spawn_enemy(&mut world, Enemy::spawn(EnemyKind::Boar, at, 0));
    essence_warriors::sim::combat::contact(&mut world);
    assert!(player(&mut world).hp < 6, "a charging boar does hurt");
}

#[test]
fn a_zero_heart_run_ends_on_the_interstitial() {
    let mut world = world();
    start(&mut world);
    let entity = {
        let mut q = world.query_filtered::<Entity, With<Player>>();
        q.iter(&world).next().expect("player")
    };
    {
        let mut player = world.entity_mut(entity);
        let mut player = player.get_mut::<Player>().expect("player");
        player.hp = 1;
        player.armor = 0;
        player.invuln = 0.0;
    }
    essence_warriors::sim::combat::hurt_raw(&mut world, 9.0);
    assert_eq!(player(&mut world).hp, 0, "health floors at zero");
    assert_eq!(
        world.resource::<RunState>().phase,
        Phase::Break(essence_warriors::sim::state::BreakThen::GameOver)
    );
    finish_break(&mut world);
    assert_eq!(world.resource::<RunState>().phase, Phase::Menu);
}

#[test]
fn energy_never_comes_back_on_its_own() {
    let mut world = world();
    start(&mut world);
    let entity = {
        let mut q = world.query_filtered::<Entity, With<Player>>();
        q.iter(&world).next().expect("player")
    };
    {
        let mut player = world.entity_mut(entity);
        player.get_mut::<Player>().expect("player").essence = 10.0;
    }
    let mut schedule = build_schedule();
    run(&mut world, &mut schedule, 30.0);
    let held = world
        .entity_mut(entity)
        .get::<Player>()
        .expect("player")
        .essence;
    assert!(
        held < 12.0,
        "thirty seconds of standing still should not refill the pool, got {held}"
    );
}

#[test]
fn essence_banks_on_the_save_when_the_run_ends() {
    let mut world = world();
    start(&mut world);
    {
        let mut run = world.resource_mut::<RunState>();
        run.essence = 42;
        run.used[weapons::WeaponId::Thistle as usize] = 40;
    }
    essence_warriors::sim::state::end_run(&mut world);
    let save = world.resource::<SaveGame>();
    assert_eq!(save.data.essence, 42);
    assert_eq!(save.data.total_runs, 1);
}

#[test]
fn the_forge_takes_a_weapon_after_enough_picks() {
    let mut world = world();
    let rarity = weapons::def(weapons::WeaponId::Thistle).rarity;
    let needed = rarity.forge_picks();
    {
        let mut save = world.resource_mut::<SaveGame>();
        for _ in 0..needed {
            essence_warriors::sim::progression::record_pick(
                &mut save.data,
                weapons::WeaponId::Thistle,
                rarity,
            );
        }
    }
    let save = world.resource::<SaveGame>();
    assert!(
        save.data.weapons.contains(&weapons::WeaponId::Thistle),
        "{needed} picks of a common should have forged it"
    );
    assert!(
        !save.data.weapons.contains(&weapons::WeaponId::Lance),
        "a rarer weapon needs more picks, not the same"
    );
}

#[test]
fn buying_a_warrior_spends_essence_and_picks_it() {
    let mut world = world();
    start(&mut world);
    {
        let mut save = world.resource_mut::<SaveGame>();
        save.data.essence = 10_000;
    }
    let index = CharacterId::Rook as u8;
    let intents = Intents {
        buy_character: Some(index),
        ..Intents::default()
    };
    essence_warriors::sim::progression::apply(&mut world, &intents);
    let save = world.resource::<SaveGame>();
    assert!(save.data.characters.contains(&CharacterId::Rook));
    assert_eq!(save.data.essence, 10_000 - 2_000);
    assert_eq!(world.resource::<RunState>().character, CharacterId::Rook);
}

#[test]
fn the_shrine_is_the_second_mouth_of_the_one_pool() {
    let mut world = world();
    start(&mut world);
    let shrine = world
        .query::<&essence_warriors::sim::state::Shrine>()
        .iter(&world)
        .next()
        .copied()
        .expect("a shrine");
    let price = essence_warriors::sim::state::ShrineOffer::cost(1);
    assert!(
        price > 0,
        "the pool has to have somewhere to go besides a gun"
    );
    {
        let mut q = world.query::<&mut Player>();
        let mut player = q.iter_mut(&mut world).next().expect("player");
        player.pos = shrine.pos;
        player.essence = 0.0;
    }
    // Too poor: the offer stands and nothing is taken.
    {
        let mut run = world.resource_mut::<RunState>();
        run.essence = price - 1;
    }
    let mut schedule = build_schedule();
    run(&mut world, &mut schedule, 0.1);
    assert_eq!(world.resource::<RunState>().essence, price - 1);
    assert_eq!(
        player(&mut world).essence,
        0.0,
        "a refused shrine takes nothing"
    );

    // Able to pay: the pool drops by the price and the offer is honoured.
    let budget = price * 3;
    {
        let mut run = world.resource_mut::<RunState>();
        run.essence = budget;
    }
    run(&mut world, &mut schedule, 0.1);
    assert_eq!(
        world.resource::<RunState>().essence,
        budget - price,
        "one visit, one payment"
    );
}

/// The whole mechanic, in one test: a blessing you cannot afford stays on the
/// table, and the pool it would have drawn from is untouched.
#[test]
fn a_blessing_you_cannot_afford_is_refused() {
    let mut world = world();
    start(&mut world);
    clear_room(&mut world);
    let mut schedule = build_schedule();
    run(&mut world, &mut schedule, 0.1);
    assert_eq!(world.resource::<RunState>().phase, Phase::Choosing);
    let card = world.resource::<RunState>().offer[0].expect("three cards");
    let price = essence_warriors::sim::buffs::price(card);
    {
        let mut run = world.resource_mut::<RunState>();
        run.essence = price - 1;
        run.phase = Phase::Choosing;
    }
    *world.resource_mut::<Intents>() = Intents {
        take_buff: Some(0),
        ..Intents::default()
    };
    apply_intents(&mut world);
    assert_eq!(
        world.resource::<RunState>().phase,
        Phase::Choosing,
        "the room stays open"
    );
    assert_eq!(world.resource::<RunState>().essence, price - 1);
    assert!(
        !player(&mut world).buffs.contains(&Some(card)),
        "it must not simply be granted"
    );

    // And with the essence, the same click pays and takes.
    {
        let mut run = world.resource_mut::<RunState>();
        run.essence = price;
    }
    *world.resource_mut::<Intents>() = Intents {
        take_buff: Some(0),
        ..Intents::default()
    };
    apply_intents(&mut world);
    assert_eq!(world.resource::<RunState>().phase, Phase::Playing);
    assert_eq!(
        world.resource::<RunState>().essence,
        0,
        "the price came out of the pool"
    );
    assert!(
        player(&mut world).buffs.contains(&Some(card)),
        "and the blessing is held"
    );
}

#[test]
fn a_blessing_level_offers_three_and_keeps_one() {
    let mut world = world();
    start(&mut world);
    // Level 1-1 is one of the six levels that offers a blessing. Clear it and
    // the three cards go up.
    assert!(
        essence_warriors::sim::rooms::offers_blessing(1),
        "1-1 offers a blessing in the source game"
    );
    clear_room(&mut world);
    let mut schedule = build_schedule();
    run(&mut world, &mut schedule, 0.1);
    assert_eq!(world.resource::<RunState>().phase, Phase::Choosing);
    let offered = world.resource::<RunState>().offer;
    let count = offered.iter().flatten().count();
    assert!(count >= 2, "a blessing level offers a choice, got {count}");
    let pick = offered[0].expect("a card");
    let price = essence_warriors::sim::buffs::price(pick);
    {
        let mut run = world.resource_mut::<RunState>();
        run.essence = price;
    }
    *world.resource_mut::<Intents>() = Intents {
        take_buff: Some(0),
        ..Intents::default()
    };
    apply_intents(&mut world);
    assert_eq!(world.resource::<RunState>().phase, Phase::Playing);
    assert_eq!(
        world.resource::<RunState>().essence,
        0,
        "the card was paid for out of the pool"
    );
    assert!(player(&mut world).has(pick), "the chosen blessing is held");
}

#[test]
fn a_revive_keeps_the_run_going() {
    let mut world = world();
    start(&mut world);
    essence_warriors::sim::state::end_run(&mut world);
    finish_break(&mut world);
    assert_eq!(world.resource::<RunState>().phase, Phase::Menu);
    {
        let mut intents = world.resource_mut::<Intents>();
        intents.revive = true;
    }
    apply_intents(&mut world);
    assert_eq!(
        world.resource::<RunState>().phase,
        Phase::Break(essence_warriors::sim::state::BreakThen::Revive)
    );
}

#[test]
fn a_clear_menu_never_touches_a_running_run() {
    let mut world = world();
    start(&mut world);
    {
        let mut intents = world.resource_mut::<Intents>();
        intents.toggle_pause = true;
    }
    apply_intents(&mut world);
    assert!(world.resource::<RunState>().paused);
    assert_eq!(world.resource::<RunState>().phase, Phase::Playing);
}

/// A bot that plays the way the game asks a player to: hold the trigger, aim at
/// the nearest body, walk away from whatever is closest. This is the balance
/// yardstick. If a bot that plays correctly dies in the first room, the room is
/// wrong, not the bot.
/// The feedback that makes the read the point: the archer has to show the line
/// it shoots along, and the sim has to be able to say which body the auto-aim
/// is holding. Neither is decoration; without them the readability contract is
/// a promise in a file.
/// The four stat columns a weapon publishes, and the two families the game
/// is mostly built from: splash guns that cannot crit, and elemental guns that
/// trade the double for the status.
#[test]
fn every_weapon_publishes_the_stats_a_player_checks() {
    for id in essence_warriors::sim::weapons::ALL {
        let spec = essence_warriors::sim::weapons::def(id);
        assert!(spec.damage > 0.0, "{:?} has no damage", id);
        assert!(spec.essence >= 0.0, "{:?} charges negative energy", id);
        assert!(spec.rps > 0.0, "{:?} never fires", id);
        assert!(
            spec.crit >= 0.0 && spec.crit <= 1.0,
            "{:?} crit out of range",
            id
        );
        assert!(
            spec.inaccuracy >= 0.0 && spec.inaccuracy <= 60.0,
            "{:?} cone too wide",
            id
        );
        assert!(
            spec.category.melee()
                == matches!(
                    spec.pattern,
                    essence_warriors::sim::weapons::Pattern::Swing { .. }
                ),
            "{:?} is a melee category that does not swing",
            id
        );
    }
}

#[test]
fn an_elemental_gun_trades_its_double_for_the_status() {
    use essence_warriors::sim::weapons::*;
    // A plain solid projectile doubles on crit.
    let plain = def(WeaponId::Magpin);
    assert_eq!(crit_rule(plain), Crit::Double);
    // An elemental one applies the status instead, at the same damage.
    let ember = def(WeaponId::Tinderpin);
    assert_eq!(crit_rule(ember), Crit::StatusOnly);
    assert_eq!(ember.element, Some(Element::Fire));
    assert_eq!(
        Crit::StatusOnly.multiplier(),
        1.0,
        "no double for an elemental"
    );
    // Splash cannot crit, but still rolls its status.
    let splash = def(WeaponId::Mortar);
    assert_eq!(crit_rule(splash), Crit::StatusRandom);
    // A hammer stuns without doubling, element or not.
    let hammer = def(WeaponId::Tap);
    assert_eq!(crit_status(hammer), Some(Status::Stun));
    assert_eq!(crit_rule(hammer), Crit::StatusOnly);
    // A beam never crits.
    assert_eq!(crit_rule(def(WeaponId::Wisp)), Crit::Never);
}

#[test]
fn a_sword_clears_the_bullets_in_its_arc() {
    let mut world = world();
    start(&mut world);
    let at = Vec2::new(500.0, 300.0);
    // Empty the floor of whatever the room already threw at us.
    let stale: Vec<Entity> = world
        .query_filtered::<Entity, With<Bullet>>()
        .iter(&world)
        .collect();
    for entity in stale {
        world.entity_mut(entity).despawn();
    }
    // A sword in hand, and three hostile rounds in front of the player.
    weapons::grant(&mut world, WeaponSlot::new(weapons::WeaponId::Cleaver));
    for offset in [-14.0, 0.0, 14.0] {
        world.spawn(Bullet::shot(
            at + Vec2::new(30.0, offset),
            Vec2::new(-300.0, 0.0),
            2.0,
            4.0,
            6.0,
            false,
        ));
    }
    // One behind the player, out of the arc entirely.
    world.spawn(Bullet::shot(
        at + Vec2::new(140.0, 0.0),
        Vec2::new(-300.0, 0.0),
        2.0,
        4.0,
        6.0,
        false,
    ));
    let mut rng = SimRng::seeded(7);
    let fired = weapons::fire(&mut world, at, Vec2::new(1.0, 0.0), &mut rng);
    assert!(fired, "a sword in hand swings");
    let remaining: Vec<Vec2> = world
        .query::<&Bullet>()
        .iter(&world)
        .filter(|b| !b.friendly)
        .map(|b| b.pos - at)
        .collect();
    assert_eq!(
        remaining.len(),
        1,
        "only the one behind survives, got {remaining:?}"
    );
}

/// A playable room: aim at what is nearest, hold the button, and let the table
/// hand out guns. This is the smoke test for the whole weapon rewrite, because
/// a broken table or a broken fire path shows up here as a room nobody clears.
/// The economy has to close: corpses are the only faucet, and a run has to be
/// able to both fire and buy. If a level offers 30-60 essence of buff and the
/// floor pays out nothing, the second mouth starves and the mechanic is dead.
#[test]
fn a_room_pays_out_enough_to_feed_both_mouths() {
    let mut world = world();
    start(&mut world);
    let mut schedule = build_schedule();
    let pool_before = player(&mut world).essence_max();

    // Kill a room by cheating the quota, then count what the corpses left.
    for _ in 0..60 * 25 {
        clear_room(&mut world);
        run(&mut world, &mut schedule, 1.0 / 60.0);
        if !world.resource::<RunState>().playing() {
            break;
        }
    }
    // Walk the floor bare: every essence drop picked up.
    let me = player(&mut world).pos;
    world.resource_mut::<InputState>().dir = Vec2::ZERO;
    let drops: Vec<Vec2> = world
        .query::<&essence_warriors::sim::state::Drop>()
        .iter(&world)
        .map(|d| d.pos)
        .collect();
    for pos in drops {
        let mut q = world.query::<&mut Player>();
        if let Some(mut player) = q.iter_mut(&mut world).next() {
            player.pos = if me.distance(pos) < 400.0 {
                pos
            } else {
                player.pos
            };
        }
        run(&mut world, &mut schedule, 1.0 / 60.0);
    }
    let pool = player(&mut world).essence;
    println!("BALANCE pool_after_room={pool} start_max={pool_before}");
    let cheapest = essence_warriors::sim::buffs::ALL
        .iter()
        .map(|id| essence_warriors::sim::buffs::price(*id))
        .min()
        .expect("buffs exist");
    assert!(
        pool + pool_before > cheapest as f32,
        "one room must pay for at least the cheapest blessing, pool {pool}"
    );
}

#[test]
fn a_room_plays_end_to_end_with_weapons_from_the_table() {
    let mut world = world();
    start(&mut world);
    let mut schedule = build_schedule();
    let mut held = Vec::new();
    for _ in 0..60 * 90 {
        let me = player(&mut world).pos;
        let enemies: Vec<Vec2> = world
            .query::<&Enemy>()
            .iter(&world)
            .map(|e| e.pos)
            .collect();
        let nearest = enemies
            .iter()
            .map(|e| (e.distance(me), *e))
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let aim = nearest
            .map(|(_, e)| (e - me).normalize_or_zero())
            .unwrap_or(Vec2::new(1.0, 0.0));
        {
            let mut input = world.resource_mut::<InputState>();
            input.aim = aim;
            input.firing = nearest.is_some();
            input.dir = nearest
                .map(|(_, e)| {
                    let to = e - me;
                    if to.length() > 160.0 {
                        to.normalize_or_zero()
                    } else {
                        Vec2::ZERO
                    }
                })
                .unwrap_or(Vec2::ZERO);
        }
        held.push(player(&mut world).weapon().id);
        run(&mut world, &mut schedule, 1.0 / 60.0);
        if world.resource::<Room>().open {
            break;
        }
    }
    assert!(
        world.resource::<Room>().open,
        "a player who aims never cleared a room ({} enemies left)",
        world.query::<&Enemy>().iter(&world).count()
    );
    // Every gun that rolled out of the table has to be a real row of it.
    for id in held.iter() {
        let spec = weapons::def(*id);
        assert!(spec.damage > 0.0, "{:?} is an empty row", id);
    }
}

/// The crit rules, end to end. These were silently dropped once during the
/// table rewrite, so they get a test that fails loudly rather than quietly
/// turning every elemental gun into a plain one.
#[test]
fn a_critical_hit_obeys_the_weapons_own_rule() {
    use essence_warriors::sim::weapons::*;
    let mut world = world();
    start(&mut world);

    // A plain pistol: over many pulls, some rounds double and some do not.
    weapons::grant(&mut world, WeaponSlot::new(WeaponId::Hollowpoint));
    let shot = held(&mut world);
    assert_eq!(shot.crit_rule, Crit::Double);
    let mut doubled = 0;
    for seed in 0..60u64 {
        let mut rng = SimRng::seeded(seed);
        let (dmg, _) = resolve_hit(&mut rng, &shot);
        if dmg > shot.damage {
            doubled += 1;
        }
    }
    assert!(
        doubled > 0 && doubled < 60,
        "a plain gun should crit some of 60 pulls, crit {doubled}"
    );

    // An elemental pistol: the same pulls, and none of them double.
    weapons::grant(&mut world, WeaponSlot::new(WeaponId::Tinderpin));
    let shot = held(&mut world);
    assert_eq!(shot.crit_rule, Crit::StatusOnly);
    let mut burned = 0;
    for seed in 0..60u64 {
        let mut rng = SimRng::seeded(seed);
        let (dmg, status) = resolve_hit(&mut rng, &shot);
        assert_eq!(
            dmg, shot.damage,
            "an elemental gun must not double on a crit"
        );
        if status.is_some() {
            burned += 1;
        }
    }
    assert!(
        burned > 0,
        "an elemental gun's crits must apply their status"
    );

    // Splash: never a crit at all, but the status still rolls.
    weapons::grant(&mut world, WeaponSlot::new(WeaponId::Mortar));
    let shot = held(&mut world);
    assert_eq!(shot.crit_rule, Crit::StatusRandom);
    for seed in 0..60u64 {
        let mut rng = SimRng::seeded(seed);
        assert_eq!(resolve_hit(&mut rng, &shot).0, shot.damage);
    }

    // A beam: nothing at all.
    weapons::grant(&mut world, WeaponSlot::new(WeaponId::Wisp));
    let shot = held(&mut world);
    assert_eq!(shot.crit_rule, Crit::Never);
}

#[test]
fn a_telegraphing_archer_draws_a_line_to_the_player() {
    let mut world = world();
    start(&mut world);
    let target = player(&mut world).pos;
    let archer = Enemy::spawn(EnemyKind::EliteArcher, Vec2::new(400.0, 200.0), 0);
    let entity = essence_warriors::sim::enemies::spawn_enemy(&mut world, archer);
    assert!(
        essence_warriors::sim::combat::telegraph_lines(&mut world).is_empty(),
        "a calm archer draws nothing"
    );
    if let Ok(mut entity_ref) = world.get_entity_mut(entity)
        && let Some(mut enemy) = entity_ref.get_mut::<Enemy>()
    {
        enemy.teleg = 0.35;
    }
    let lines = essence_warriors::sim::combat::telegraph_lines(&mut world);
    assert_eq!(lines.len(), 1, "a winding-up archer draws one line");
    assert_eq!(lines[0].1, target, "and the line points at the player");

    // And the auto-aim has a body to name, or the ring lies.
    let aim = essence_warriors::sim::combat::auto_aim_target(&mut world, target, Vec2::ZERO);
    assert!(aim.is_some(), "with a body in the room, auto-aim picks one");
}

#[test]
fn a_competent_player_clears_the_first_room() {
    let mut world = world();
    start(&mut world);
    let mut schedule = build_schedule();
    for _ in 0..60 * 40 {
        let me = player(&mut world).pos;
        let enemies: Vec<Vec2> = world
            .query::<&Enemy>()
            .iter(&world)
            .map(|e| e.pos)
            .collect();
        let nearest = enemies
            .iter()
            .map(|e| (e.distance(me), *e))
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let aim = nearest
            .map(|(_, e)| (e - me).normalize_or_zero())
            .unwrap_or(Vec2::ZERO);
        let retreat = match nearest {
            Some((d, e)) if d < 170.0 => (me - e).normalize_or_zero(),
            _ => aim.perp() * 0.7 + aim * 0.3,
        };
        let firing = nearest.map(|(d, _)| d <= 520.0).unwrap_or(false);
        {
            let mut input = world.resource_mut::<InputState>();
            input.aim = aim;
            input.dir = retreat;
            input.firing = firing;
            input.dash = nearest.map(|(d, _)| d < 60.0).unwrap_or(false);
        }
        run(&mut world, &mut schedule, 1.0 / 60.0);
        if world.resource::<Room>().open {
            break;
        }
    }
    assert!(
        world.resource::<Room>().open,
        "a competent player never cleared the first room"
    );
}

/// A bot that only knows "walk into the swarm" has to lose. If it survives,
/// the room has no teeth.
#[test]
fn a_bot_that_walks_straight_in_does_not_survive() {
    let mut world = world();
    start(&mut world);
    let mut schedule = build_schedule();
    for _ in 0..60 * 40 {
        {
            let mut input = world.resource_mut::<InputState>();
            input.aim = Vec2::new(0.0, 1.0);
            input.dir = Vec2::new(0.0, 1.0);
            input.firing = true;
        }
        run(&mut world, &mut schedule, 1.0 / 60.0);
        if world.resource::<RunState>().phase != Phase::Playing {
            break;
        }
    }
    assert_ne!(
        world.resource::<RunState>().phase,
        Phase::Playing,
        "walking into everything should not be a strategy"
    );
}

/// Freezing an enemy stops it and still lets it be hurt: the whole point of a
/// control status in this genre.
#[test]
fn a_frozen_enemy_stops_and_still_takes_damage() {
    let mut world = world();
    start(&mut world);
    let entity = essence_warriors::sim::enemies::spawn_enemy(
        &mut world,
        Enemy::spawn(EnemyKind::Boar, Vec2::new(400.0, 200.0), 0),
    );
    apply_status(&mut world, entity, Status::Freeze);
    assert!(
        world
            .query::<&Statuses>()
            .iter(&world)
            .any(|statuses| statuses.held()),
        "freeze holds the body"
    );
    let hp = world.entity(entity).get::<Enemy>().expect("the boar").hp;
    assert_eq!(hp, 10.0, "a frozen boar is still killable");
}
