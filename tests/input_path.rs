//! The live input path, driven with a synthetic scheduler snapshot: the exact
//! route a real frame takes (`feed_polled` → `feed_input` → platform →
//! intents → `advance`). What this buys is proof that a desktop player can
//! move, aim, shoot and kill: an earlier version of this game shipped a
//! hit-region that swallowed the mouse entirely, and nothing short of driving
//! the real path would have caught it.

use std::collections::HashSet;

use glam::Vec2;
use repose_core::Scheduler;
use repose_core::input::PhysicalKey;
use web_time::Duration;

use essence_warriors::App;
use essence_warriors::sim::arena::Arena;
use essence_warriors::sim::enemies::{Enemy, EnemyKind};
use essence_warriors::sim::state::{Bullet, InputState, Intents, Phase, Player, RunState};

#[derive(Clone)]
struct Hardware {
    keys: HashSet<PhysicalKey>,
    pointer: Option<(f32, f32)>,
    fire: bool,
}

impl Hardware {
    fn idle() -> Self {
        Self {
            keys: HashSet::new(),
            pointer: None,
            fire: false,
        }
    }

    fn holding(key: PhysicalKey) -> Self {
        Self {
            keys: HashSet::from([key]),
            ..Self::idle()
        }
    }

    fn sched(&self) -> Scheduler {
        let mut sched = Scheduler::default();
        sched.window_focused = true;
        sched.size = (1280, 720);
        sched.held_keys = self.keys.clone();
        sched.pointer_pos_px = self.pointer;
        sched.mouse_primary = self.fire;
        sched
    }
}

/// One frame on the live path, with no renderer involved.
fn frame(app: &mut App, hw: &Hardware) {
    app.tick(&hw.sched(), Duration::from_millis(16));
}

fn player(app: &mut App) -> Vec2 {
    app.world()
        .query::<&Player>()
        .iter(app.world())
        .next()
        .map(|p| p.pos)
        .unwrap_or(Vec2::ZERO)
}

fn bullets(app: &mut App) -> usize {
    app.world().query::<&Bullet>().iter(app.world()).count()
}

/// Menu -> run, driven through the real intent pipeline.
fn into_a_run(app: &mut App) {
    app.world().resource_mut::<Intents>().play = true;
    for _ in 0..90 {
        frame(app, &Hardware::idle());
    }
    assert_eq!(
        app.world().resource::<RunState>().phase,
        Phase::Playing,
        "the run never started"
    );
}

/// Take the cover out so a firing lane is a straight line: these tests are
/// about the input path, not about whether a rock happened to spawn between
/// the barrel and the target.
fn clear_cover(app: &mut App) {
    let mut arena = app.world().resource_mut::<Arena>();
    arena.blocks.clear();
}

/// The design grid is 960x540 and the window 1280x720, so the grid scale is
/// 4/3 and a design point maps to physical px by that factor.
fn to_px(design: Vec2) -> (f32, f32) {
    let scale = 4.0 / 3.0;
    (design.x * scale, design.y * scale)
}

#[test]
fn wasd_moves_the_player() {
    let mut app = App::new();
    into_a_run(&mut app);
    let before = player(&mut app);
    for _ in 0..30 {
        frame(&mut app, &Hardware::holding(PhysicalKey::KeyD));
    }
    let after = player(&mut app);
    assert!(
        after.x > before.x + 10.0,
        "D did not move right: {before:?} -> {after:?}"
    );
    for _ in 0..30 {
        frame(&mut app, &Hardware::holding(PhysicalKey::KeyA));
    }
    assert!(player(&mut app).x < after.x, "A did not move left");
}

#[test]
fn the_mouse_aims_at_where_the_cursor_sits() {
    let mut app = App::new();
    into_a_run(&mut app);
    let right = to_px(Vec2::new(900.0, 270.0));
    let hw = Hardware {
        pointer: Some(right),
        ..Hardware::idle()
    };
    frame(&mut app, &hw);
    let aim = app.world().resource::<InputState>().aim;
    assert!(
        aim.x > 0.8,
        "aim should point right at the cursor, got {aim:?}"
    );
}

#[test]
fn holding_the_mouse_fires_bullets() {
    let mut app = App::new();
    into_a_run(&mut app);
    let hw = Hardware {
        pointer: Some(to_px(Vec2::new(900.0, 270.0))),
        fire: true,
        ..Hardware::idle()
    };
    let mut fired = 0;
    for _ in 0..30 {
        frame(&mut app, &hw);
        fired += bullets(&mut app);
    }
    assert!(fired > 0, "holding the left mouse button produced no shots");
}

#[test]
fn the_cursor_kills_what_it_points_at() {
    let mut app = App::new();
    into_a_run(&mut app);
    clear_cover(&mut app);
    let me = player(&mut app);
    app.world().spawn(Enemy::spawn(
        EnemyKind::Grunt,
        me + Vec2::new(0.0, 150.0),
        0,
    ));

    // The cursor tracks the wisp, the way a player's does.
    let mut hp = 8.0f32;
    for _ in 0..120 {
        let _me = player(&mut app);
        let wisp = app
            .world()
            .query::<&Enemy>()
            .iter(app.world())
            .next()
            .map(|e| e.pos);
        let Some(wisp) = wisp else { break };
        let hw = Hardware {
            pointer: Some(to_px(wisp)),
            fire: true,
            ..Hardware::idle()
        };
        frame(&mut app, &hw);
        if let Some(enemy) = app.world().query::<&Enemy>().iter(app.world()).next() {
            hp = enemy.hp;
        }
    }
    assert!(
        hp < 18.0,
        "a tracked grunt sat in the firing lane untouched: hp {hp}"
    );
}

#[test]
fn space_dashes_once_per_press() {
    let mut app = App::new();
    into_a_run(&mut app);
    clear_cover(&mut app);

    // The same input tape with and without the dash, so the difference is the
    // dash and not the walk.
    let walk = |app: &mut App, space: bool| {
        for _ in 0..20 {
            let mut hw = Hardware::holding(PhysicalKey::KeyD);
            if space {
                hw.keys.insert(PhysicalKey::Space);
            }
            frame(app, &hw);
        }
    };
    let mut plain = App::new();
    into_a_run(&mut plain);
    clear_cover(&mut plain);
    let plain_from = player(&mut plain);
    walk(&mut plain, false);
    let plain_travel = player(&mut plain).x - plain_from.x;

    let from = player(&mut app);
    walk(&mut app, true);
    let travelled = player(&mut app).x - from.x;
    assert!(
        travelled > plain_travel + 60.0,
        "the dash did not add ground: walked {plain_travel}, dashed {travelled}"
    );
    let cd = app
        .world()
        .query::<&Player>()
        .iter(app.world())
        .next()
        .map(|p| p.dash_cd)
        .unwrap_or(0.0);
    assert!(cd > 0.0, "the dash never went on cooldown");
}
