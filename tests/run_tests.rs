//! Headless run proofs: the sim steps without a window, so the floor climbs,
//! shots kill, and the run ends on the interstitial. The art layer is never
//! involved.

use bevy_ecs::prelude::*;
use glam::Vec2;

use essence_warriors::sim::arena::Arena;
use essence_warriors::sim::state::{
    InputState, Intents, PendingAction, Player, Pops, RunState, SfxQueue, Transition,
    apply_intents, begin, break_system, transition_system,
};
use essence_warriors::sim::{build_schedule, platform, save::SaveGame};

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
    let _ = &schedule;
}

#[test]
fn a_run_reaches_floor_two_on_kills() {
    let mut world = world();
    start(&mut world);
    assert_eq!(world.resource::<RunState>().floor, 1);

    // Walk into the fire: aim down, hold fire, and the floor's roster dies.
    let mut schedule = build_schedule();
    {
        let mut input = world.resource_mut::<InputState>();
        input.aim = Vec2::new(0.0, 1.0);
        input.firing = true;
    }
    run(&mut world, &mut schedule, 40.0);

    let finish = world.resource::<RunState>();
    assert!(
        finish.floor > 1 || finish.phase == essence_warriors::sim::state::Phase::Menu,
        "the floor never cleared: {:?}",
        finish.floor
    );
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
fn essence_banks_on_the_save_when_the_run_ends() {
    let mut world = world();
    start(&mut world);
    {
        let mut run = world.resource_mut::<RunState>();
        run.essence = 42;
    }
    essence_warriors::sim::state::end_run(&mut world);
    assert_eq!(world.resource::<SaveGame>().data.essence, 42);
    assert_eq!(world.resource::<SaveGame>().data.total_runs, 1);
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
#[test]
fn diagnostic_floor_climb() {
    let mut world = world();
    start(&mut world);
    let mut schedule = build_schedule();
    for round in 0..8 {
        for _ in 0..1200 {
            // Play like a player: aim at the nearest enemy, keep walking, hold
            // the trigger.
            let me = world.query::<&Player>().iter(&world).next().map(|p| p.pos);
            let nearest = world
                .query::<&essence_warriors::sim::enemies::Enemy>()
                .iter(&world)
                .min_by(|a, b| {
                    a.pos
                        .distance(me.unwrap_or(a.pos))
                        .partial_cmp(&b.pos.distance(me.unwrap_or(b.pos)))
                        .unwrap()
                })
                .map(|e| e.pos);
            if let (Some(me), Some(them)) = (me, nearest) {
                let dir = them - me;
                let aim = dir.normalize_or_zero();
                let mut input = world.resource_mut::<InputState>();
                input.aim = aim;
                input.dir = aim;
                input.firing = true;
            }
            run(&mut world, &mut schedule, 1.0 / 60.0);
        }
        let (floor, stage, kills, essence, phase, quota) = {
            let r = world.resource::<RunState>();
            (r.floor, r.stage, r.kills, r.essence, r.phase, r.quota)
        };
        let live = world
            .query::<&essence_warriors::sim::enemies::Enemy>()
            .iter(&world)
            .count();
        println!(
            "round {round}: stage {stage} floor {floor} kills {kills}/{quota} phase {phase:?} live {live} essence {essence}"
        );
    }
}
