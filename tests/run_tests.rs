//! Headless run proofs: the sim steps without a window, so rooms open, shots
//! kill, the run ends on the interstitial. The art layer is never involved.

use bevy_ecs::prelude::*;
use glam::Vec2;

use essence_warriors::sim::arena::Arena;
use essence_warriors::sim::heroes::CharacterId;
use essence_warriors::sim::rooms::{Reward, Room};
use essence_warriors::sim::state::{
    InputState, Intents, PendingAction, Player, Pops, RunState, SfxQueue, Transition,
    apply_intents, begin, break_system, transition_system,
};
use essence_warriors::sim::{build_schedule, platform, save::SaveGame, weapons};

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
        .query_filtered::<Entity, With<essence_warriors::sim::enemies::Enemy>>()
        .iter(world)
        .collect();
    for entity in live {
        world.entity_mut(entity).despawn();
    }
}

#[test]
fn a_run_starts_with_a_player_in_a_room_with_doors() {
    let mut world = world();
    start(&mut world);
    assert_eq!(
        world.resource::<RunState>().phase,
        essence_warriors::sim::state::Phase::Playing
    );
    assert_eq!(world.resource::<RunState>().floor, 1);
    assert_eq!(world.resource::<Room>().doors.len(), 4);
    assert!(!world.resource::<Room>().open, "a room starts locked");
    let player = world
        .query::<&Player>()
        .iter(&world)
        .next()
        .expect("player");
    assert_eq!(player.hp, 3);
    assert_eq!(player.character, CharacterId::Volt);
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
}

#[test]
fn walking_into_a_door_takes_its_reward_and_builds_the_next_room() {
    let mut world = world();
    start(&mut world);
    let mut schedule = build_schedule();
    clear_room(&mut world);
    run(&mut world, &mut schedule, 0.2);

    let door = world
        .resource::<Room>()
        .doors
        .iter()
        .find(|door| door.reward == Reward::Heart)
        .copied()
        .unwrap_or(world.resource::<Room>().doors[0]);
    let reward = door.reward;
    let side = door.side;
    {
        let mut q = world.query::<&mut Player>();
        let mut player = q.iter_mut(&mut world).next().expect("player");
        player.hp = 1;
        player.pos = door.pos;
    }
    run(&mut world, &mut schedule, 0.05);
    assert!(
        world.resource::<Transition>().running(),
        "the door should have started the wipe"
    );
    // The wipe covers the swap: the floor only moves once the disc is shut.
    run(&mut world, &mut schedule, 0.5);
    assert_eq!(
        world.resource::<RunState>().floor,
        2,
        "the door did not move the run on"
    );
    run(&mut world, &mut schedule, 1.0);
    let hp = world
        .query::<&Player>()
        .iter(&world)
        .next()
        .expect("player")
        .hp;
    if reward == Reward::Heart {
        assert_eq!(hp, 2, "the heart door should have healed");
    }
    let _ = side;
}

#[test]
fn a_hit_costs_a_heart_and_the_run_ends_at_zero() {
    let mut world = world();
    start(&mut world);

    let entity = {
        let mut q = world.query_filtered::<Entity, With<Player>>();
        q.iter(&world).next().expect("player")
    };
    {
        let mut player = world.entity_mut(entity);
        player.get_mut::<Player>().expect("player").hp = 1;
        player.get_mut::<Player>().expect("player").invuln = 0.0;
    }
    essence_warriors::sim::combat::hurt(&mut world, 1);
    assert_eq!(
        world.entity_mut(entity).get::<Player>().expect("player").hp,
        0
    );
    assert_eq!(
        world.resource::<RunState>().phase,
        essence_warriors::sim::state::Phase::Break(
            essence_warriors::sim::state::BreakThen::GameOver
        )
    );
    finish_break(&mut world);
    assert_eq!(
        world.resource::<RunState>().phase,
        essence_warriors::sim::state::Phase::Menu
    );
}

#[test]
fn a_block_eats_the_hit_before_a_heart_does() {
    let mut world = world();
    start(&mut world);
    let entity = {
        let mut q = world.query_filtered::<Entity, With<Player>>();
        q.iter(&world).next().expect("player")
    };
    {
        let mut player = world.entity_mut(entity);
        let mut player = player.get_mut::<Player>().expect("player");
        player.hp = 3;
        player.shield = 1;
        player.invuln = 0.0;
    }
    essence_warriors::sim::combat::hurt(&mut world, 1);
    let player = *world.entity_mut(entity).get::<Player>().expect("player");
    assert_eq!(player.shield, 0, "the block should have been spent");
    assert_eq!(player.hp, 3, "a heart should not have gone");
    assert!(player.invuln > 0.0, "a block still buys mercy frames");
}

#[test]
fn essence_and_the_gun_uses_bank_on_the_save_when_the_run_ends() {
    let mut world = world();
    start(&mut world);
    {
        let mut run = world.resource_mut::<RunState>();
        run.essence = 42;
        run.used[weapons::WeaponId::Thistle as usize] = weapons::FORGE_USES;
    }
    essence_warriors::sim::state::end_run(&mut world);
    let save = world.resource::<SaveGame>();
    assert_eq!(save.data.essence, 42);
    assert_eq!(save.data.total_runs, 1);
    assert!(
        save.data.weapons.contains(&weapons::WeaponId::Thistle),
        "a weapon carried through the forge should have joined the armory"
    );
}

#[test]
fn buying_a_warrior_spends_essence_and_picks_it() {
    let mut world = world();
    start(&mut world);
    {
        let mut save = world.resource_mut::<SaveGame>();
        save.data.essence = 1_000;
    }
    let index = CharacterId::Bramble as u8;
    let intents = Intents {
        buy_character: Some(index),
        ..Intents::default()
    };
    essence_warriors::sim::progression::apply(&mut world, &intents);
    let save = world.resource::<SaveGame>();
    assert!(save.data.characters.contains(&CharacterId::Bramble));
    assert_eq!(save.data.essence, 1_000 - 150);
    assert_eq!(world.resource::<RunState>().character, CharacterId::Bramble);
}

#[test]
fn a_revive_keeps_the_run_going() {
    let mut world = world();
    start(&mut world);
    essence_warriors::sim::state::end_run(&mut world);
    finish_break(&mut world);
    assert_eq!(
        world.resource::<RunState>().phase,
        essence_warriors::sim::state::Phase::Menu
    );
    {
        let mut intents = world.resource_mut::<Intents>();
        intents.revive = true;
    }
    apply_intents(&mut world);
    assert_eq!(
        world.resource::<RunState>().phase,
        essence_warriors::sim::state::Phase::Break(essence_warriors::sim::state::BreakThen::Revive)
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
    assert_eq!(
        world.resource::<RunState>().phase,
        essence_warriors::sim::state::Phase::Playing
    );
}

/// A bot that plays the way the game asks a player to: hold the trigger, aim at
/// the nearest body, walk away from whatever is closest. This is the balance
/// yardstick. If a bot that plays correctly dies in the first room, the room is
/// wrong, not the bot.
#[test]
fn a_competent_player_clears_the_first_room() {
    use essence_warriors::sim::enemies::Enemy;
    let mut world = world();
    start(&mut world);
    let mut schedule = build_schedule();
    for _ in 0..60 * 40 {
        let me = world.query::<&Player>().iter(&world).next().map(|p| p.pos);
        let enemies: Vec<Vec2> = world
            .query::<&Enemy>()
            .iter(&world)
            .map(|e| e.pos)
            .collect();
        if let Some(me) = me {
            let nearest = enemies
                .iter()
                .map(|e| (e.distance(me), *e))
                .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            let aim = nearest
                .map(|(_, e)| (e - me).normalize_or_zero())
                .unwrap_or(Vec2::ZERO);
            let retreat = match nearest {
                Some((d, e)) if d < 150.0 => (me - e).normalize_or_zero(),
                _ => aim.perp() * 0.7 + aim * 0.3,
            };
            let firing = nearest.map(|(d, _)| d <= 520.0).unwrap_or(false);
            {
                let mut input = world.resource_mut::<InputState>();
                input.aim = aim;
                input.dir = retreat;
                input.firing = firing;
                input.dash = nearest.map(|(d, _)| d < 46.0).unwrap_or(false);
            }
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
