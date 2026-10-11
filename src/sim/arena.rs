//! Arenas: cover blocks and the floor's enemy roster, both from a seed. Nine
//! templates worth of cover, tinted and reseeded per floor, beats authoring
//! fifteen rooms; a circle versus AABB push-out keeps everything out of the
//! rock.

use bevy_ecs::prelude::*;
use glam::Vec2;

use super::enemies::{EnemyKind, MAX_ENEMIES as MAX_LIVE};
use super::rng::Rng;
use super::state::WORLD;

#[derive(Resource, Clone, Debug, Default)]
pub struct Arena {
    pub blocks: Vec<Block>,
    pub queue: Vec<EnemyKind>,
    pub spawn_t: f32,
    pub loop_: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub min: Vec2,
    pub max: Vec2,
}

/// Seconds between spawns, so a floor never dumps its roster at once. The
/// first floors breathe: the opening floor is a lesson, not a swarm.
pub fn spawn_period(floor: u32) -> f32 {
    (1.15 - 0.13 * floor as f32).max(0.5)
}

/// How many enemies may be alive at once on this floor.
pub fn live_cap(floor: u32) -> usize {
    (3 + floor as usize).min(MAX_LIVE)
}

impl Block {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            min: Vec2::new(x, y),
            max: Vec2::new(x + w, y + h),
        }
    }
}

/// A spawn point on an edge, clear of the walls.
pub fn spawn_edge(rng: &mut Rng) -> Vec2 {
    let side = rng.randf();
    if side < 0.25 {
        Vec2::new(rng.range(80.0, WORLD[0] - 80.0), 76.0)
    } else if side < 0.5 {
        Vec2::new(rng.range(80.0, WORLD[0] - 80.0), WORLD[1] - 76.0)
    } else if side < 0.75 {
        Vec2::new(76.0, rng.range(80.0, WORLD[1] - 80.0))
    } else {
        Vec2::new(WORLD[0] - 76.0, rng.range(80.0, WORLD[1] - 80.0))
    }
}

pub fn build(floor: u32, loop_: u32) -> Arena {
    let mut rng =
        Rng::new(0xA3E7 ^ (floor as u64).wrapping_mul(0x9E37_79B9) ^ (loop_ as u64) << 32);
    let mut blocks = Vec::new();
    let wanted = (5 + floor / 3).min(12) as usize;
    let centre = Vec2::new(WORLD[0] * 0.5, WORLD[1] * 0.5);
    for _ in 0..wanted {
        for _ in 0..36 {
            let w = rng.range(64.0, 190.0);
            let h = rng.range(52.0, 150.0);
            let x = rng.range(90.0, WORLD[0] - w - 90.0);
            let y = rng.range(84.0, WORLD[1] - h - 84.0);
            let block = Block::new(x, y, w, h);
            let mid = (block.min + block.max) * 0.5;
            if mid.distance(centre) < 168.0 {
                continue;
            }
            if blocks
                .iter()
                .any(|other: &Block| overlaps(block, *other, 34.0))
            {
                continue;
            }
            blocks.push(block);
            break;
        }
    }
    Arena {
        blocks,
        queue: roster(floor),
        // The floor is already live when this is built, so the first spawn is
        // due a beat after the wipe opens: an empty arena reads as a broken
        // game, but so does an instant ambush.
        spawn_t: spawn_period(floor) * 0.7,
        loop_,
    }
}

fn overlaps(a: Block, b: Block, pad: f32) -> bool {
    a.min.x - pad < b.max.x
        && a.max.x + pad > b.min.x
        && a.min.y - pad < b.max.y
        && a.max.y + pad > b.min.y
}

fn roster(floor: u32) -> Vec<EnemyKind> {
    if let Some(boss) = boss_of(floor) {
        let adds = match floor {
            5 => 3,
            10 => 4,
            _ => 5,
        };
        let mut queue = std::iter::repeat_n(EnemyKind::Wisp, adds).collect::<Vec<_>>();
        queue.push(boss);
        return queue;
    }
    let quota = (4 + floor * 2) as usize;
    let pool: Vec<EnemyKind> = match floor {
        // Floor one is chasers only: a first-time player learns to move and
        // shoot before anything shoots back from across the room.
        1 => vec![EnemyKind::Wisp, EnemyKind::Wisp],
        2 => vec![EnemyKind::Wisp, EnemyKind::Wisp, EnemyKind::Spitter],
        3 | 4 => vec![EnemyKind::Wisp, EnemyKind::Spitter, EnemyKind::Ram],
        6..=8 => vec![
            EnemyKind::Wisp,
            EnemyKind::Spitter,
            EnemyKind::Ram,
            EnemyKind::Bloom,
        ],
        9 => vec![
            EnemyKind::Wisp,
            EnemyKind::Spitter,
            EnemyKind::Ram,
            EnemyKind::Bloom,
            EnemyKind::Weaver,
        ],
        _ => vec![
            EnemyKind::Wisp,
            EnemyKind::Spitter,
            EnemyKind::Ram,
            EnemyKind::Bloom,
            EnemyKind::Weaver,
            EnemyKind::Weaver,
        ],
    };
    let mut rng = Rng::new(0x5057 ^ (floor as u64).wrapping_mul(2654435761));
    let mut queue = Vec::with_capacity(quota);
    for _ in 0..quota {
        let pick = pool[(rng.randf() * pool.len() as f32) as usize % pool.len()];
        queue.push(pick);
    }
    queue
}

pub fn boss_of(floor: u32) -> Option<EnemyKind> {
    match floor {
        5 => Some(EnemyKind::Kiln),
        10 => Some(EnemyKind::Spire),
        15 => Some(EnemyKind::King),
        _ => None,
    }
}

/// Circle versus cover: push the circle out along the shallowest axis.
pub fn push_out(pos: Vec2, r: f32, blocks: &[Block]) -> Vec2 {
    let mut pos = pos;
    for block in blocks {
        let closest = pos.clamp(block.min, block.max);
        let delta = pos - closest;
        let dist = delta.length();
        if dist >= r {
            continue;
        }
        if dist > 1e-4 {
            pos = closest + delta / dist * r;
        } else {
            let left = (pos.x - block.min.x).abs();
            let right = (block.max.x - pos.x).abs();
            let up = (pos.y - block.min.y).abs();
            let down = (block.max.y - pos.y).abs();
            let shallow = left.min(right).min(up.min(down));
            if shallow == left {
                pos.x = block.min.x - r;
            } else if shallow == right {
                pos.x = block.max.x + r;
            } else if shallow == up {
                pos.y = block.min.y - r;
            } else {
                pos.y = block.max.y + r;
            }
        }
    }
    pos.clamp(
        Vec2::splat(r * 0.5),
        Vec2::new(WORLD[0] - r * 0.5, WORLD[1] - r * 0.5),
    )
}

/// Clamp to the arena walls only, for things that ignore cover.
pub fn walls(pos: Vec2, r: f32) -> Vec2 {
    pos.clamp(Vec2::splat(r), Vec2::new(WORLD[0] - r, WORLD[1] - r))
}
