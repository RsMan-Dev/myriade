//! `TemptGoal`: a player within range holds a tempting item; the animal looks at the player and walks to it, stopping
//! 2.5 blocks away. An animal can have several (the pig: the carrot on a stick, then its foods), one entry each.
use super::*;
use crate::behaviours::cat_state::Trusting;
use crate::rules::cat_state::reduced;
use crate::rules::tempt::{frightened, calm_end, calm_left, calm_over, calm_resumed, in_reach, runs_this_tick, tempt_reach, within_stop};
use crate::hostile::PlayerState;
use crate::{cow::*, goals::*};
use horizon_core::geometry::Vec3;

#[derive(Clone, Copy, Debug)]
pub struct Params {
    pub speed: f64,
    /// The items that tempt, by name (resolved to ids once, at creation).
    pub items: &'static [&'static str],
    /// The distance at which the animal stops, and the range within which a player tempts.
    pub stop: f64,
    pub range: f64,
    /// The head's turn speed toward the player.
    pub look_y: f32,
    /// `calmDown`: ticks without temptation after the goal ended.
    pub calm: u64,
    /// A flier drifts straight toward the player (no path): the wish is set to the player's place.
    pub drift: bool,
    /// `canScare`: a close player that moves or turns scares the animal off (the species' own condition is read in `tempt_run`).
    pub scare: bool,
    /// A cat's `selectedPlayer`: a player the animal ignores the fright of, drawn and let go at random on the ticks.
    pub picks_player: bool,
}
impl Params {
    pub const DEFAULT: Self = Self { speed: 1.0, items: &[], stop: 2.5, range: 10.0, look_y: 95.0, calm: 100, drift: false, scare: false, picks_player: false };
}
/// One `TemptGoal`: its parameters and its state.
#[derive(Clone, Copy, Debug)]
pub struct Tempt {
    /// The items that tempt, a bit per item id.
    pub items: crate::items::ItemSet,
    pub speed: f64,
    pub stop: f64,
    pub range: f64,
    pub look_y: f32,
    pub calm: u64,
    pub drift: bool,
    pub scare: bool,
    /// The player's place when the goal last looked at it (`px`, `py`, `pz`): read by the fright.
    pub scare_at: [f64; 3],
    /// The player's view when the goal last looked at it (`pRotX`, `pRotY`).
    pub scare_look: (f32, f32),
    pub picks_player: bool,
    /// The player picked (`selectedPlayer`), whose fright does not count.
    pub selected: Option<u32>,
    pub calm_until: u64,
    /// The tick since which the calm-down stands still because the goal cannot be asked (0: it counts).
    pub paused_at: u64,
    pub player: u32,
    pub aim: (i32, i32),
    /// The first pass after `start` (`GoalSelector.tick` ticks the goal once without asking `canContinueToUse`): not scared.
    pub started: bool,
    /// The rank of the entry in the selector.
    pub slot: u8,
}
/// The tempt goals of the animal, by `Inst::nth` (one instance each: its own items, speed, calm-down and player).
#[derive(Component, Clone, Debug)]
pub struct Tempts(pub Vec<Tempt>);
/// A tempt goal runs: which instance (`nth`).
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub struct Tempting(pub u8);

pub static MODULE: Module = Module {
    name: "tempt",
    flags: MOVE | LOOK,
    after_change: Some(after_change),
    equip,
    can_use,
    start,
    stop,
    systems,
    requires: &[Cap::Locomotion, Cap::Head],
    ..Module::DEFAULT
};
fn equip(w: &mut World, e: Entity, inst: Inst, p: &'static (dyn std::any::Any + Sync)) {
    let p = params::<Params>(p);
    let items = crate::items::ItemSet::of(p.items);
    let range = crate::attr_mod::read(w, e, "tempt_range", p.range);
    let t = Tempt { items, speed: p.speed, stop: p.stop, range, look_y: p.look_y, calm: p.calm, drift: p.drift, scare: p.scare, scare_at: [0.0; 3], scare_look: (0.0, 0.0), picks_player: p.picks_player, selected: None, calm_until: 0, paused_at: 0, player: 0, aim: (i32::MIN, 0), started: false, slot: inst.slot };
    match w.get_mut::<Tempts>(e) {
        Some(mut ts) => {
            debug_assert_eq!(ts.0.len(), inst.nth as usize);
            ts.0.push(t);
        }
        None => {
            w.entity_mut(e).insert(Tempts(vec![t]));
        }
    }
}
fn systems(s: &mut Schedule, slot: GoalSlot) {
    s.add_systems((wake_on_player, wake_on_untempt, tempt_run).chain().in_set(slot));
}
/// A player took an item, put it away, came or went: the animals it newly draws are woken (those that were already in
/// range, and those whose goal runs, notice by themselves).
fn wake_on_player(clock: Res<Clock>, on: Res<Online>, idx: Res<Index>, cows: Query<(&Pos, &Tempts)>, mut reqs: ResMut<Requests>) {
    let d2 = |p: &Player, c: Vec3| (p.x - c.x).powi(2) + (p.y - c.y).powi(2) + (p.z - c.z).powi(2);
    for &(old, new) in &on.seen {
        let Some(n) = new else { continue };
        idx.for_radius(n.x, n.z, SCAN, |c| {
            let Ok((pos, ts)) = cows.get(c) else { return };
            for t in &ts.0 {
                let reach = tempt_reach(t.range).powi(2);
                let was = old.is_some_and(|o| o.holds_any(t.items) && d2(&o, pos.0) <= reach);
                if calm_over(clock.of(c), t.calm_until) &&n.holds_any(t.items) && d2(&n, pos.0) <= reach && !was {
                    reqs.0.push(Req::Start(c, t.slot));
                }
            }
        });
    }
}
/// A player put the item away, went out of range or left: the activities `tempted` held (the goat's ram and long jump) are asked again.
/// An event, not a poll.
fn wake_on_untempt(on: Res<Online>, idx: Res<Index>, cows: Query<(&Pos, &Tempts, &GoalSet, &crate::behaviours::long_jump::LongJumpState)>, mut reqs: ResMut<Requests>) {
    let d2 = |p: &Player, c: Vec3| (p.x - c.x).powi(2) + (p.y - c.y).powi(2) + (p.z - c.z).powi(2);
    for &(old, new) in &on.seen {
        let Some(o) = old else { continue };
        idx.for_radius(o.x, o.z, SCAN, |c| {
            let Ok((pos, ts, g, lj)) = cows.get(c) else { return };
            if !lj.gated() {
                return;
            }
            for t in &ts.0 {
                let reach = tempt_reach(t.range).powi(2);
                let held = |p: &Player| p.holds_any(t.items) && d2(p, pos.0) <= reach;
                if held(&o) && !new.is_some_and(|n| held(&n)) {
                    for m in [&crate::behaviours::ram::MODULE, &crate::behaviours::long_jump::MODULE] {
                        if let Some(s) = g.slot_of(m) {
                            reqs.0.push(Req::Start(c, s));
                        }
                    }
                }
            }
        });
    }
}
fn can_use(w: &mut World, e: Entity, inst: Inst) -> bool {
    let now = crate::cow::now_of(w, e);
    let Some(pos) = w.get::<Pos>(e).map(|p| p.0) else { return false };
    let Some(t) = w.get::<Tempts>(e).and_then(|ts| ts.0.get(inst.nth as usize).copied()) else { return false };
    if !calm_over(now, t.calm_until) {
        return false;
    }
    let mut best: Option<(u32, f64)> = None;
    let reach = tempt_reach(t.range);
    // `TemptGoal`: `forNonCombat().ignoreLineOfSight()`, so a spectator never tempts and an invisible player's range is scaled by its visibility.
    let ps = w.get_resource::<PlayerState>();
    w.resource::<Online>().for_near(pos.x, pos.z, reach, |p| {
        let d = d2(pos, Vec3::new(p.x, p.y, p.z));
        let visible = tempt_reach(t.range * ps.map_or(1.0, |s| s.visibility(p.id)));
        if ps.is_none_or(|s| !s.spectator(p.id)) && p.holds_any(t.items) && in_reach(d, visible) && best.is_none_or(|b| d < b.1) {
            best = Some((p.id, d));
        }
    });
    let Some((id, _)) = best else { return false };
    w.get_mut::<Tempts>(e).unwrap().0[inst.nth as usize].player = id;
    true
}
/// `TemptingSensor.forAnimal` as the goat's activities read it: a player within the range of a tempt goal holds one of its items (the calm-down
/// does not count). Read only by the ram and the long jump, when they are asked or prepare, never per tick of a resting animal.
pub fn tempted(w: &World, e: Entity) -> bool {
    let (Some(pos), Some(ts)) = (w.get::<Pos>(e).map(|p| p.0), w.get::<Tempts>(e)) else { return false };
    let mut found = false;
    for t in &ts.0 {
        let reach = tempt_reach(t.range);
        w.resource::<Online>().for_near(pos.x, pos.z, reach, |p| {
            found |= p.holds_any(t.items) && in_reach((p.x - pos.x).powi(2) + (p.y - pos.y).powi(2) + (p.z - pos.z).powi(2), reach);
        });
    }
    found
}
fn start(w: &mut World, e: Entity, inst: Inst) {
    let id = w.get::<Tempts>(e).unwrap().0[inst.nth as usize].player;
    let at = w.resource::<Online>().get(id).map(|p| [p.x, p.y, p.z]);
    let t = &mut w.get_mut::<Tempts>(e).unwrap().0[inst.nth as usize];
    t.aim = (i32::MIN, 0);
    t.started = true;
    if let Some(at) = at {
        t.scare_at = at;
    }
    w.entity_mut(e).insert(Tempting(inst.nth));
}
fn stop(w: &mut World, e: Entity, inst: Inst) {
    let now = crate::cow::now_of(w, e);
    w.entity_mut(e).remove::<Tempting>();
    stop_nav(w, e);
    // `calmDown = reducedTickDelay(100)`: no new temptation by this goal for 100 ticks, then it is looked at
    // again; the other tempt goal of the animal has its own.
    let mut ts = w.get_mut::<Tempts>(e).unwrap();
    let calm = ts.0[inst.nth as usize].calm;
    ts.0[inst.nth as usize].calm_until = calm_end(now, calm);
    arm(w, e, inst.slot, calm as i32);
}
/// `TemptGoal.canUse` counts its `calmDown` down each time the selector asks, and the selector asks only a goal that
/// could take its flags: while another goal of an equal or higher priority holds them, the calm-down stands still.
fn after_change(w: &mut World, e: Entity, c: Change) {
    let now = crate::cow::now_of(w, e);
    let Some(n) = w.get::<Tempts>(e).map(|t| t.0.len()) else { return };
    for i in 0..n {
        let (slot, calm_until, paused_at) = {
            let t = &w.get::<Tempts>(e).unwrap().0[i];
            (t.slot, t.calm_until, t.paused_at)
        };
        let g = w.get::<GoalSet>(e).unwrap();
        match c {
            Change::Started => {
                let blocked = !g.slot_running(slot) && !g.replaceable(slot);
                if blocked && calm_until > now && paused_at == 0 {
                    w.get_mut::<Tempts>(e).unwrap().0[i].paused_at = now;
                }
            }
            Change::Ended => {
                let free = g.replaceable(slot);
                if free && paused_at != 0 {
                    let t = &mut w.get_mut::<Tempts>(e).unwrap().0[i];
                    t.calm_until = calm_resumed(t.calm_until, now, t.paused_at);
                    t.paused_at = 0;
                    let left = calm_left(t.calm_until, now);
                    arm(w, e, slot, left as i32);
                }
            }
        }
    }
}
/// `TemptGoal.canContinueToUse` under `canScare`: whether the player scares the animal off. Otherwise its place (when it is
/// 6 blocks away or more) and its view are kept.
fn scared(t: &mut Tempt, at: Vec3, p: &Player) -> bool {
    let here = [p.x, p.y, p.z];
    let dist2 = d2(Vec3::new(p.x, p.y, p.z), at);
    let moved2: f64 = (0..3).map(|i| (here[i] - t.scare_at[i]).powi(2)).sum();
    let (dpitch, dyaw) = (f64::from(p.pitch) - f64::from(t.scare_look.0), f64::from(p.yaw) - f64::from(t.scare_look.1));
    if frightened(dist2, moved2, dpitch, dyaw) {
        return true;
    }
    if dist2 >= 36.0 {
        t.scare_at = here;
    }
    t.scare_look = (p.pitch, p.yaw);
    false
}
/// `TemptGoal.canContinueToUse` and `tick`: look at the player, stop near it, walk to it when its block changed. A scared
/// animal (`canScare`) lets it go; a cat picks the player it ignores the fright of (`CatTemptGoal.tick`, after the goal's tick).
fn tempt_run(
    clock: Res<Clock>,
    on: Res<Online>,
    mut q: Query<(Aim, &mut Tempts, &Tempting, Option<&Phase>, Option<&Trusting>, Option<&mut Rng>)>,
    mut reqs: ResMut<Requests>,
    mut cmd: Commands,
) {
    for ((e, pos, mut look, looking, following, asked), mut ts, inst, phase, trusting, rng) in &mut q {
        // `TemptGoal` continues and ticks on the selector's ticks only (tick + id even): one look and at most one path
        // search every other tick, as the `Mob`.
        let phase = phase.map_or(0, |p| p.0);
        let now = clock.of(e);
        if !runs_this_tick(now, phase) {
            continue;
        }
        let Some(t) = ts.0.get_mut(inst.0 as usize) else { continue };
        let first = std::mem::take(&mut t.started);
        let max_d = tempt_reach(t.range).powi(2);
        let p = on.get(t.player).filter(|p| p.holds_any(t.items) && d2(Vec3::new(p.x, p.y, p.z), pos.0) <= max_d);
        let Some(p) = p else {
            reqs.0.push(Req::End(e, t.slot));
            continue;
        };
        // `Ocelot.OcelotTemptGoal.canScare`: not while trusting; `CatTemptGoal.canScare`: not for the picked player.
        if t.scare && !first && trusting.is_none() && t.selected != Some(p.id) && scared(t, pos.0, &p) {
            reqs.0.push(Req::End(e, t.slot));
            continue;
        }
        aim(&mut cmd, e, &mut look, looking, [p.x, p.eye(), p.z], Some(t.look_y));
        if within_stop(d2(Vec3::new(p.x, p.y, p.z), pos.0), t.stop) {
            if following || asked || t.aim.0 != i32::MIN {
                t.aim = (i32::MIN, 0);
                cmd.queue(move |w: &mut World| stop_nav(w, e));
            }
        } else if t.drift {
            // `FlyingMoveControl` drift: no path, the wish is the player's place, read each tick by the flier's control.
            let at = [p.x, p.y, p.z];
            let speed = t.speed;
            cmd.queue(move |w: &mut World| crate::locomotion::fly::steer_to(w, e, at, speed));
        } else {
            let a = (p.x.floor() as i32, p.z.floor() as i32);
            if a != t.aim || (!following && !asked) {
                t.aim = a;
                go_to(&mut cmd, e, p.x, p.y, p.z, t.speed, 2);
            }
        }
        // `CatTemptGoal.tick`: an unpicked cat may pick the player (1 in 300), a picked one may let go (1 in 250).
        if let (true, Some(mut r)) = (t.picks_player, rng) {
            match t.selected {
                None if r.next_int(reduced(600)) == 0 => t.selected = Some(t.player),
                Some(_) if r.next_int(reduced(500)) == 0 => t.selected = None,
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tempted ocelot that does not trust (`scare`, no `Trusting`): a player 4 blocks away is read, stands still, then steps
    /// 0.2 block toward the animal's far side and scares it; from 6 blocks away on, it does not.
    #[test]
    fn a_player_who_moves_close_by_scares_a_tempted_ocelot_off() {
        let mut t = Tempt {
            items: crate::items::ItemSet::of(&[]),
            speed: 0.6,
            stop: 2.5,
            range: 10.0,
            look_y: 95.0,
            calm: 100,
            drift: false,
            scare: true,
            scare_at: [4.5, 1.0, 0.5],
            scare_look: (0.0, 0.0),
            picks_player: false,
            selected: None,
            calm_until: 0,
            paused_at: 0,
            player: 1,
            aim: (i32::MIN, 0),
            started: false,
            slot: 0,
        };
        let at = Vec3::new(0.5, 1.0, 0.5);
        let p = |x: f64| Player { id: 1, x, y: 1.0, z: 0.5, ..Default::default() };
        assert!(!scared(&mut t, at, &p(4.5)), "standing still: the goal goes on");
        assert!(scared(&mut t, at, &p(4.7)), "moved 0.2 block at 4 blocks: the goal ends");
        assert!(!scared(&mut t, at, &p(7.5)), "6 blocks away or more: nothing scares it");
        assert!(!scared(&mut t, at, &p(7.7)), "still far, moved again: nothing scares it");
    }
}

#[cfg(test)]
mod herd_tests {
    use super::*;
    use crate::behaviours::avoid_entity::{self, Avoid};
    use crate::species::Config;

    static TEMPT: tempt::Params = tempt::Params { speed: 0.6, items: &["minecraft:cod"], scare: true, ..tempt::Params::DEFAULT };
    static AVOID: avoid_entity::Params = avoid_entity::Params { what: Avoid::Player, max_dist: 16.0, walk: 0.8, sprint: 1.33, ..avoid_entity::Params::DEFAULT };
    static TEMPT_ONLY: [Entry; 1] = [Entry::new(&MODULE, 3, &TEMPT)];
    static TEMPT_AND_AVOID: [Entry; 2] = [Entry::new(&MODULE, 3, &TEMPT), Entry::new(&avoid_entity::MODULE, 4, &AVOID)];

    /// An animal of the named species whose goals are `entries` (the species table is not changed), settled on the ground.
    fn herd_with(name: &str, entries: &'static [Entry]) -> (Herd, Entity) {
        let mut h = Herd::with_slab_awake(20, false, false);
        let mut sp = *species_table().0.iter().find(|s| s.name == name).unwrap();
        sp.goals = Config { entries };
        let e = spawn_species(&mut h.world, &sp, 0.5, 0.5, 7);
        h.world.entity_mut(e).remove::<crate::brain::Brain>();
        for _ in 0..20 {
            h.tick();
        }
        (h, e)
    }
    fn put_player(h: &mut Herd, x: f64, z: f64, yaw: f32, pitch: f32, holding: bool) {
        let main = if holding { crate::items::item_id("minecraft:cod") } else { 0 };
        h.world.resource_mut::<Online>().set(Player { id: 1, x, y: 1.0, z, main, off: 0, yaw, pitch, ..Default::default() });
    }
    fn gap(h: &Herd, e: Entity, x: f64, z: f64) -> f64 {
        let p = h.world.get::<Pos>(e).unwrap().0;
        (p.x - x).hypot(p.z - z)
    }

    /// Six ocelots on a ring of 5 blocks round a still player who holds the fish and looks at yaw `yaw`. With `floor`, a
    /// floor of barriers at y 1 (the bench's enclosure) and the animals placed at y 1.0 inside it, with their own goals.
    /// Returns the distance to the player and the height of each animal at the tick 80.
    fn ring_approach(yaw: f32, floor: bool) -> Vec<(f64, f64, f32)> {
        let mut h = Herd::with_slab_awake(20, false, false);
        if floor {
            for x in -8..=8 {
                for z in -8..=8 {
                    h.set_block(x, 1, z, "minecraft:barrier");
                }
            }
        }
        let mut sp = *species_table().0.iter().find(|s| s.name == "minecraft:ocelot").unwrap();
        if !floor {
            sp.goals = Config { entries: &TEMPT_ONLY };
        }
        let es: Vec<Entity> = (0..6)
            .map(|i| {
                let a = i as f64 * std::f64::consts::TAU / 6.0;
                let e = spawn_species(&mut h.world, &sp, 0.5 + 5.0 * a.cos(), 0.5 + 5.0 * a.sin(), 7 + i);
                if !floor {
                    h.world.entity_mut(e).remove::<crate::brain::Brain>();
                } else {
                    h.world.get_mut::<Pos>(e).unwrap().0.y = 1.0;
                }
                e
            })
            .collect();
        for _ in 0..20 {
            h.tick();
        }
        h.world.resource_mut::<Online>().set(Player { id: 1, x: 0.5, y: 1.0, z: 0.5, main: crate::items::item_id("minecraft:cod"), off: 0, yaw, pitch: 0.0, ..Default::default() });
        for _ in 0..80 {
            h.tick();
        }
        es.iter()
            .map(|&e| {
                let p = h.world.get::<Pos>(e).unwrap().0;
                ((p.x - 0.5).hypot(p.z - 0.5), p.y, h.world.get::<crate::cow::Health>(e).map_or(0.0, |x| x.0))
            })
            .collect()
    }
    /// The bench (c) as measured in game (6 ocelots in a hollow box of barriers, the player on its floor, holding cod, yaw 0): vanilla
    /// has all six leave the floor and come to 2.1-2.4 blocks by the tick 80. `floor` is the barrier floor's y: stone under it, the
    /// ceiling 3 blocks above, walls on the four sides. Returns (y, distance to the player) of the six at the tick 80.
    /// The box with the six ocelots placed and the player online: the tick 0 of the walk (the player's event).
    fn barrier_box_setup(floor: i32, yaw: f32) -> (Herd, Vec<Entity>) {
        let mut h = Herd::with_slab_awake(20, false, false);
        for x in 0..=40 {
            for z in 0..=40 {
                h.set_block(x, floor - 1, z, "minecraft:stone");
                // The default level leaves stone ridges at x or z 20 up to y 2: the interior is cleared here.
                for y in floor..=floor + 3 {
                    let wall = y == floor || y == floor + 3 || x == 0 || x == 40 || z == 0 || z == 40;
                    h.set_block(x, y, z, if wall { "minecraft:barrier" } else { "minecraft:air" });
                }
            }
        }
        let sp = *species_table().0.iter().find(|s| s.name == "minecraft:ocelot").unwrap();
        let starts = [(25.0, 20.0), (22.5, 24.33), (17.5, 24.33), (15.0, 20.0), (17.5, 15.67), (22.5, 15.67)];
        let es: Vec<Entity> = starts
            .iter()
            .enumerate()
            .map(|(i, &(x, z))| {
                let e = spawn_species(&mut h.world, &sp, x, z, 7 + i as u64);
                // The spawn puts the box at y 1: the box moves with the position, or the ocelot is resolved from y 1 and falls.
                let dy = f64::from(floor) - h.world.get::<Pos>(e).unwrap().0.y;
                h.world.get_mut::<Pos>(e).unwrap().0.y += dy;
                let b = &mut h.world.get_mut::<crate::cow::Bounds>(e).unwrap().0;
                *b = b.move_by(Vec3::new(0.0, dy, 0.0));
                e
            })
            .collect();
        for _ in 0..30 {
            h.tick();
        }
        let py = f64::from(floor + 1);
        h.world.resource_mut::<Online>().set(Player { id: 1, x: 20.0, y: py, z: 20.0, main: crate::items::item_id("minecraft:cod"), off: 0, yaw, pitch: 0.0, ..Default::default() });
        (h, es)
    }
    fn barrier_box_arrivals(floor: i32, yaw: f32) -> Vec<(f64, f64)> {
        let (mut h, es) = barrier_box_setup(floor, yaw);
        for _ in 0..80 {
            h.tick();
        }
        es.iter()
            .map(|&e| {
                let p = h.world.get::<Pos>(e).unwrap().0;
                (p.y, (p.x - 20.0).hypot(p.z - 20.0))
            })
            .collect()
    }
    #[test]
    fn six_ocelots_in_a_barrier_box_all_come_to_a_still_player() {
        let r = barrier_box_arrivals(1, 0.0);
        assert!(r.iter().all(|&(y, d)| y >= 2.0 && d < 2.5), "not all six came out to a still player: {r:?}");
    }
    /// The same box with its floor at y 60 (the game's height, not the crate's y 1): the ground under it is the stone at y 59.
    #[test]
    fn six_ocelots_in_a_barrier_box_at_sixty_all_come_to_a_still_player() {
        let r = barrier_box_arrivals(60, 0.0);
        assert!(r.iter().all(|&(y, d)| y >= 61.0 && d < 2.5), "not all six came out to a still player at y 60: {r:?}");
    }

    #[test]
    fn six_ocelots_in_a_barrier_box_at_one_hundred_one_facing_ninety_come_out() {
        let (mut h, es) = barrier_box_setup(101, 90.0);
        for _ in 0..10 {
            h.tick();
        }
        let high = es.iter().all(|&e| h.world.get::<Pos>(e).is_some_and(|p| p.0.y > 101.5));
        for _ in 10..100 {
            h.tick();
        }
        let alive = es.iter().filter(|&&e| h.world.get::<Pos>(e).is_some()).count();
        assert!(high && alive == 6, "not all six above y 101.5 at 10 ticks, or not all alive at 100: high {high}, alive {alive}");
    }

    #[test]
    fn six_ocelots_in_a_zoned_barrier_box_start_when_the_fish_is_given() {
        let mut h = Herd::with_slab(20, false, false);
        for x in 0..=40 {
            for z in 0..=40 {
                h.set_block(x, 0, z, "minecraft:stone");
                // The default level leaves stone ridges at x or z 20 up to y 2: the interior is cleared here.
                for y in 1..=4 {
                    let wall = y == 1 || y == 4 || x == 0 || x == 40 || z == 0 || z == 40;
                    h.set_block(x, y, z, if wall { "minecraft:barrier" } else { "minecraft:air" });
                }
            }
        }
        let sp = *species_table().0.iter().find(|s| s.name == "minecraft:ocelot").unwrap();
        let starts = [(25.0, 20.0), (22.5, 24.33), (17.5, 24.33), (15.0, 20.0), (17.5, 15.67), (22.5, 15.67)];
        let es: Vec<Entity> = starts
            .iter()
            .enumerate()
            .map(|(i, &(x, z))| {
                let e = spawn_species(&mut h.world, &sp, x, z, 7 + i as u64);
                h.world.get_mut::<Pos>(e).unwrap().0.y = 1.0;
                e
            })
            .collect();
        h.world.resource_mut::<Online>().set(Player { id: 1, x: 20.0, y: 2.0, z: 20.0, main: 0, off: 0, yaw: 0.0, pitch: 0.0, ..Default::default() });
        for _ in 0..30 {
            h.tick();
        }
        h.world.resource_mut::<Online>().set(Player { id: 1, x: 20.0, y: 2.0, z: 20.0, main: crate::items::item_id("minecraft:cod"), off: 0, yaw: 0.0, pitch: 0.0, ..Default::default() });
        for _ in 0..2 {
            h.tick();
        }
        let tempted: Vec<bool> = es.iter().map(|&e| h.world.entity(e).contains::<Tempting>()).collect();
        assert!(tempted.iter().all(|&t| t), "not all six tempted two ticks after the fish: {tempted:?}");
        for _ in 0..78 {
            h.tick();
        }
        let r: Vec<(f64, f64)> = es
            .iter()
            .map(|&e| {
                let p = h.world.get::<Pos>(e).unwrap().0;
                (p.y, (p.x - 20.0).hypot(p.z - 20.0))
            })
            .collect();
        assert!(r.iter().all(|&(y, d)| y >= 2.0 && d < 2.5), "not all six came out to a still player: {r:?}");
    }
    /// Six ocelots on open ground, a still player holding the fish looking straight ahead: all come to less than 2.5 blocks
    /// by the tick 80 (vanilla's bench: 2.1 between the ticks 20 and 80).
    #[test]
    fn a_still_player_at_five_blocks_is_approached() {
        let d: Vec<f64> = ring_approach(0.0, false).iter().map(|x| x.0).collect();
        assert!(d.iter().all(|&x| x < 2.5), "not all at 2.5 blocks by the tick 80: {d:?}");
    }
    /// The memo of the head's rotation starts at 0 and `start` does not set it: the first check after the start compares the
    /// player's yaw of 90 with 0 and scares the animal off before it moves (`GoalSelector.tick` asks `canContinueToUse`).
    #[test]
    fn a_player_turned_ninety_degrees_at_the_start_scares_the_tempt_off() {
        let d: Vec<f64> = ring_approach(90.0, false).iter().map(|x| x.0).collect();
        assert!(d.iter().all(|&x| x > 4.5), "an animal moved toward a player turned 90 degrees: {d:?}");
    }
    /// The bench's enclosure floor (barriers at y 1, the animals inside it, with their own goals): all six come in at yaw 0.
    #[test]
    fn animals_placed_in_a_barrier_floor_come_to_a_still_player() {
        let d: Vec<f64> = ring_approach(0.0, true).iter().map(|x| x.0).collect();
        assert!(d.iter().all(|&x| x < 2.5), "not all at 2.5 blocks by the tick 80: {d:?}");
    }

    /// An ocelot with no player and nothing to do, placed at y 1.0 inside the barrier floor: it stays there and the barrier
    /// suffocates it (the floor of the bench: no push out of the block, its own movement only).
    #[test]
    fn a_mob_idle_in_a_barrier_stays_there_and_suffocates() {
        let mut h = Herd::with_slab_awake(20, false, false);
        for x in -8..=8 {
            for z in -8..=8 {
                h.set_block(x, 1, z, "minecraft:barrier");
            }
        }
        let sp = *species_table().0.iter().find(|s| s.name == "minecraft:ocelot").unwrap();
        let e = spawn_species(&mut h.world, &sp, 0.5, 0.5, 7);
        h.world.get_mut::<Pos>(e).unwrap().0.y = 1.0;
        for _ in 0..80 {
            h.tick();
        }
        let p = h.world.get::<Pos>(e).unwrap().0;
        let hp = h.world.get::<crate::cow::Health>(e).map_or(0.0, |x| x.0);
        assert!(p.y == 1.0 && (p.x - 0.5).hypot(p.z - 0.5) < 0.01, "the idle animal moved out of the barrier: {p:?}");
        assert!(hp < 10.0, "the barrier did not suffocate the idle animal: {hp}");
    }
    /// A stroll asked from inside the barrier floor (the attempt forced, as `RandomStrollGoal.trigger` does): the spot is
    /// raised above the solid it is in (`LandRandomPos.getPos` then `movePosUpOutOfSolid`) and the animal walks out onto it.
    #[test]
    fn a_stroll_from_inside_a_barrier_walks_out_onto_it() {
        let mut h = Herd::with_slab_awake(20, false, false);
        for x in -8..=8 {
            for z in -8..=8 {
                h.set_block(x, 1, z, "minecraft:barrier");
            }
        }
        let sp = *species_table().0.iter().find(|s| s.name == "minecraft:ocelot").unwrap();
        let e = spawn_species(&mut h.world, &sp, 0.5, 0.5, 7);
        h.world.get_mut::<Pos>(e).unwrap().0.y = 1.0;
        for _ in 0..4 {
            h.tick();
        }
        crate::behaviours::stroll::trigger(&mut h.world, e);
        for _ in 0..40 {
            h.tick();
        }
        assert!(h.world.get::<Pos>(e).unwrap().0.y >= 2.0, "the stroll did not walk out of the barrier: {:?}", h.world.get::<Pos>(e).map(|p| p.0));
    }
    /// An ocelot five blocks from a player who does not tempt it, placed inside the barrier floor: nothing in its goals moves it
    /// before its stroll is due (the look does not block the walk: its flag is LOOK alone), and the barrier suffocates it.
    #[test]
    fn an_animal_five_blocks_from_a_player_in_a_barrier_waits_for_its_stroll() {
        let mut h = Herd::with_slab_awake(20, false, false);
        for x in -8..=8 {
            for z in -8..=8 {
                h.set_block(x, 1, z, "minecraft:barrier");
            }
        }
        let sp = *species_table().0.iter().find(|s| s.name == "minecraft:ocelot").unwrap();
        let e = spawn_species(&mut h.world, &sp, 5.5, 0.5, 7);
        h.world.get_mut::<Pos>(e).unwrap().0.y = 1.0;
        for _ in 0..20 {
            h.tick();
        }
        h.world.resource_mut::<Online>().set(Player { id: 1, x: 0.5, y: 1.0, z: 0.5, yaw: 0.0, pitch: 0.0, ..Default::default() });
        for _ in 0..80 {
            h.tick();
        }
        let p = h.world.get::<Pos>(e).unwrap().0;
        assert!(p.y == 1.0 && (p.x - 5.5).abs() < 0.01, "moved before its stroll was due: {p:?}");
    }
    /// The same barrier floor with the player turned ninety degrees. The animals inside the floor have no line of sight to the
    /// player (their eye is in a full block, as `VoxelShape.clip` has it), so the avoid goal does not start: by the jar they stay
    /// where they are and suffocate. The others run. An animal may also walk out on its own stroll (1 in 120 per ask, as the jar
    /// draws it, with no hit needed since the stroll arms on no hit): it stands at y 2.0. Uncertain: the vanilla height of the six at the start was not measured.
    #[test]
    fn animals_placed_in_a_barrier_floor_run_from_a_turned_player_or_stay_and_suffocate() {
        let r = ring_approach(90.0, true);
        let bad: Vec<_> = r.iter().filter(|&&(d, y, hp)| !((y == 1.0 && d == 5.0 && hp < 10.0) || (y == 2.0 && d < 5.5) || d > 5.5)).collect();
        assert!(bad.is_empty(), "neither ran nor stayed and suffocated: {r:?}");
    }

    /// A tempted animal and a player 4 blocks away who steps 0.3 block sideways: the scare ends the tempt, and the avoid goal
    /// (asked again by the selector while the player is in range) runs from the player at once.
    #[test]
    fn a_tempted_animal_scared_off_runs_from_the_player_that_scared_it() {
        let (mut h, e) = herd_with("minecraft:ocelot", &TEMPT_AND_AVOID);
        put_player(&mut h, 4.5, 0.5, 0.0, 0.0, true);
        for _ in 0..3 {
            h.tick();
        }
        assert!(h.world.get::<Tempting>(e).is_some(), "not tempted at 4 blocks");
        put_player(&mut h, 4.5, 0.8, 0.0, 0.0, true);
        for _ in 0..4 {
            h.tick();
        }
        assert!(h.world.get::<Tempting>(e).is_none(), "the scare did not end the tempt");
        assert!(h.world.get::<avoid_entity::Avoiding>(e).is_some(), "no run from the player that scared it");
    }
    /// A tempted animal that has stopped near the player loses the tempt when the player turns its head by more than 5 degrees.
    #[test]
    fn a_stopped_tempted_animal_turned_away_from_loses_the_tempt() {
        let (mut h, e) = herd_with("minecraft:ocelot", &TEMPT_ONLY);
        put_player(&mut h, 2.5, 0.5, 0.0, 0.0, true);
        for _ in 0..30 {
            h.tick();
        }
        assert!(h.world.get::<Tempting>(e).is_some(), "not tempted at 2 blocks");
        put_player(&mut h, 2.5, 0.5, 10.0, 0.0, true);
        for _ in 0..4 {
            h.tick();
        }
        assert!(h.world.get::<Tempting>(e).is_none(), "a turned head did not end the tempt of a stopped animal");
    }
}
