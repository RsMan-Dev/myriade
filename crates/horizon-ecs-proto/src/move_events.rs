//! The game events of a movement (`Entity.move`: `checkFallDamage`, `applyMovementEmissionAndPlaySound`, `updateFluidInteraction`): `step`,
//! `swim`, `flap`, `hit_ground`, `splash`, each with its entity as the source, for the vibration listeners (sculk sensors, the warden), and
//! the sounds of the same movement (step, swim, splash). The game events are off unless the host asks (`MoveEventsOn`), the sounds never;
//! only an entity that moved this tick (or the tick before, to see it stop) is visited, a resting one costs nothing.
use crate::behaviours::move_emission::{Cfg, Flap, Params};
use crate::behaviours::swim_sound::{splash_volume, swim_sound, SwimSounds};
use crate::cow::{is_monster, Body, Clock, Contact, FluidState, Level, Moving, Pos, Rng, TypeName, Vel};
use crate::mount::Mount;
use crate::species::swim::splash_sound;
use crate::goals::Events;
use bevy_ecs::prelude::*;
use horizon_core::geometry::Vec3;

/// Set by the host while a vibration listener may hear (a sculk block is loaded, a mod hears game events).
#[derive(Resource, Default)]
pub struct MoveEventsOn(pub bool);

/// `Entity.moveDist` / `nextStep` (apart: the state of the walk, sparse, inserted at the first movement seen) and what the last tick left.
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub struct StepState {
    last: Vec3,
    dist: f32,
    next: f32,
    was_ground: bool,
    was_water: bool,
    fall: f64,
    /// The velocity of the last row seen and of the row before it: a splash reads the second (`checkFallDamage` runs at the end of `move`,
    /// before the velocity is updated, so it sees the velocity the movement used; the water is read one row later here).
    v1: [f64; 3],
    v2: [f64; 3],
}

/// `moveDist` / `nextStep` and `wasTouchingWater` kept while the creature stands (the fields live as long as the entity): the walk goes on from
/// them, and the next movement sees the water it left.
#[derive(Component, Clone, Copy, Debug)]
#[component(storage = "SparseSet")]
pub struct StepCarry {
    dist: f32,
    next: f32,
    was_water: bool,
}

/// `Pose.CROUCHING` and `Pose.SWIMMING`.
const POSE_CROUCHING: u8 = 5;
const POSE_SWIMMING: u8 = 3;

fn on(g: Option<Res<MoveEventsOn>>) -> bool {
    g.is_some_and(|g| g.0)
}

type Visit<'a> = (
    Entity,
    &'a Pos,
    &'a Contact,
    &'a FluidState,
    &'a Body,
    Option<&'a mut StepState>,
    Option<&'a crate::pose_state::PoseOverride>,
    Option<&'a Cfg>,
    Has<Moving>,
    Option<&'a mut Rng>,
    Option<&'a Vel>,
    Has<crate::behaviours::elder_curse::Silent>,
    Option<&'a mut SwimSounds>,
    Option<&'a Mount>,
    Has<crate::cow::GrowAt>,
);

/// The pitch of a splash or a swim, drawn from the entity's stream (`1` for one without a stream).
fn splash_pitch(rng: Option<&mut Rng>) -> f32 {
    rng.map_or(1.0, |r| {
        let a = (r.next_u32() >> 8) as f32 / 16_777_216.0;
        let b = (r.next_u32() >> 8) as f32 / 16_777_216.0;
        (a - b) * 0.4 + 1.0
    })
}

/// `Entity.moveDist += 0.6 * horizontal distance`, then the emission when it passes `nextStep`. The distance is the one between this tick's
/// position and the last seen, which is the applied movement (a `do_move` is the only thing that moves a visited entity).
pub fn move_events(
    clock: Res<Clock>,
    level: Res<Level>,
    heard: Option<Res<MoveEventsOn>>,
    mut ev: ResMut<Events>,
    mut cmd: Commands,
    mut q: Query<Visit, Or<(With<Moving>, With<StepState>)>>,
    names: Query<&TypeName>,
    carry: Query<&StepCarry>,
) {
    // The sounds of a movement play for the players whatever listens; only its game events wait for a vibration listener.
    let heard = on(heard);
    for (e, p, c, fs, b, st, pose, cfg, moving, mut rng, vel, silent, mut sw, mount, baby) in &mut q {
        // An object, an orb or a primed TNT does not step, swim or flap: only its splash and its state are kept.
        let still = b.object || b.orb || b.tnt;
        let cfg: Params = cfg.map_or(Params::DEFAULT, |c| *c.0);
        // A first sight takes the water the last stop left; an entity never seen before starts in its current water (no splash on its first tick).
        let (d0, n0, w0) = carry.get(e).map_or((0.0, 1.0, fs.in_water), |k| (k.dist, k.next, k.was_water));
        let first = st.is_none();
        let mut fresh = StepState { last: p.0, dist: d0, next: n0, was_ground: c.on_ground, was_water: w0, fall: 0.0, v1: [0.0; 3], v2: [0.0; 3] };
        let cur = vel.map_or([0.0; 3], |v| [v.0.x, v.0.y, v.0.z]);
        if first {
            (fresh.v1, fresh.v2) = (cur, cur);
        }
        let s: &mut StepState = match st {
            Some(s) => s.into_inner(),
            None => &mut fresh,
        };
        let at = [p.0.x, p.0.y, p.0.z];
        let pose = pose.map_or(0, |o| o.0);
        let sneaking = pose == POSE_CROUCHING;
        let (dx, dz) = (p.0.x - s.last.x, p.0.z - s.last.z);
        s.dist += (0.6_f64 * (dx * dx + dz * dz).sqrt()) as f32;
        // `getOnPos` air: nothing under the feet and not in a fluid.
        let air = !c.on_ground && !fs.in_water;
        if cfg.events && !still {
            if air {
                if heard && flaps(&cfg, e, clock.of(e), c.on_ground) {
                    ev.host.game_event_by(e, "minecraft:flap", at, false, sneaking, cfg.dampens);
                }
            } else if s.dist > s.next {
                // `vibrationAndSoundEffectsFromBlock`: a step on the ground (not swimming); else, in water, a swim.
                let stepped = c.on_ground && pose != POSE_SWIMMING;
                if stepped || fs.in_water {
                    s.next = if cfg.step_gap > 0.0 { s.dist + cfg.step_gap } else { s.dist.floor() + 1.0 };
                }
                if stepped {
                    // `playStepSound`: the step sound of the block under the feet (`getOnPos`, 0.2 below), at 0.15 of its volume.
                    if cfg.sounds {
                        let (x, y, z) = (p.0.x.floor() as i32, (p.0.y - 0.2).floor() as i32, p.0.z.floor() as i32);
                        let facts = level.mw.0.facts.get(level.mw.0.world.block(x, y, z));
                        if !(&*facts.name == "minecraft:air" || facts.name.ends_with("_air")) {
                            let own = names.get(e).ok().and_then(|n| crate::entity_voice::step_of(n.0));
                            let src = crate::entity_voice::source_of(names.get(e).map_or("", |n| n.0));
                            match own {
                                Some((n, v)) => ev.host.sound_from(src, if baby { crate::entity_voice::baby_step(n) } else { n }, at, v, 1.0),
                                None => ev.host.sound_from(src, facts.sounds.step.to_string(), at, facts.sounds.volume * 0.15, facts.sounds.pitch),
                            }
                        }
                    }
                    if heard {
                        ev.host.game_event_by(e, "minecraft:step", at, true, sneaking, cfg.dampens);
                    }
                } else if fs.in_water {
                    // `waterSwimSound` (before the event): the species' own sound, `entity.generic.swim` without a `SwimSounds`; its volume is
                    // the speed (`min(1, 0.35 * |v|)`, the horizontal part at 0.2), `playSwimSound`'s for a species that has its own.
                    if cfg.sounds && !silent {
                        let [x, y, z] = vel.map_or([0.0; 3], |v| [v.0.x, v.0.y, v.0.z]);
                        let f = ((x * x * 0.2 + y * y + z * z * 0.2).sqrt() as f32 * 0.35).min(1.0);
                        let (name, volume) = match sw.as_deref_mut() {
                            Some(sw) => {
                                let ridden = mount.is_some_and(|m| m.rider.is_some());
                                let name = match sw.baby {
                                    Some(b) if baby => b,
                                    _ => swim_sound(&sw.sounds, c.on_ground, ridden, &mut sw.steps),
                                };
                                (name, splash_volume(sw.law, c.on_ground, f))
                            }
                            None => ("entity.generic.swim", f),
                        };
                        ev.host.sound_from(crate::entity_voice::source_of(names.get(e).map_or("", |n| n.0)), name.to_string(), at, volume, splash_pitch(rng.as_deref_mut()));
                    }
                    if heard {
                        ev.host.game_event_by(e, "minecraft:swim", at, false, sneaking, cfg.dampens);
                    }
                }
            }
        }
        // `updateFluidInteraction`: entering water splashes (not an orb: `ExperienceOrb.doWaterSplashEffect` is empty, game event included).
        // `checkFallDamage`: a landing after a fall hits the ground.
        if !s.was_water && fs.in_water && !b.orb {
            if heard {
                ev.host.game_event_by(e, "minecraft:splash", at, false, sneaking, cfg.dampens);
            }
            // `Entity.doWaterSplashSound`: the species' splash, its volume the speed (`min(1, 0.2 * |v|)`) and a pitch from the entity's stream.
            if !silent {
                // An object's splash reads the velocity its tick left: its water is measured after its move (`item_fluids_again`).
                let [x, y, z] = if still { cur } else { s.v2 };
                let speed = ((x * x * 0.2 + y * y + z * z * 0.2).sqrt() as f32 * 0.2).min(1.0);
                let pitch = splash_pitch(rng.as_deref_mut());
                let name = names.get(e).map_or("", |n| n.0);
                // Under 0.25 the species' splash (`getSwimSplashSound`), else `getSwimHighSpeedSplashSound`, which no species overrides: the generic one.
                let sound = if speed < 0.25 { splash_sound(name, is_monster(name)) } else { "entity.generic.splash" };
                ev.host.sound_from(crate::entity_voice::source_of(name), sound, at, speed, pitch);
            }
        }
        if heard && !s.was_ground && c.on_ground && s.fall > 0.0 {
            ev.host.game_event_by(e, "minecraft:hit_ground", at, true, sneaking, cfg.dampens);
        }
        (s.v2, s.v1) = (s.v1, cur);
        s.fall = if c.on_ground { 0.0 } else { c.fall_distance.max(s.fall) };
        (s.last, s.was_ground, s.was_water) = (p.0, c.on_ground, fs.in_water);
        // The tick that stopped it (`travel` took `Moving` off) is the last one seen: a landing is in it.
        if !moving {
            cmd.entity(e).remove::<StepState>().insert(StepCarry { dist: s.dist, next: s.next, was_water: s.was_water });
        } else if first {
            cmd.entity(e).insert(*s);
        }
    }
}

/// `isFlapping()` of the entity's type, `age` being its own tick count.
fn flaps(cfg: &Params, e: Entity, age: u64, on_ground: bool) -> bool {
    match cfg.flap {
        Flap::Never => false,
        Flap::Airborne => !on_ground,
        Flap::Every { period, flying_only, offset } => {
            let shift = if offset { u64::from(e.index().index()) * 3 } else { 0 };
            (!flying_only || !on_ground) && (age + shift) % u64::from(period) == 0
        }
    }
}

pub fn register(s: &mut bevy_ecs::schedule::Schedule) {
    s.add_systems(move_events.after(crate::cow::travel).after(crate::locomotion::fly::travel).after(crate::item::item_fluids_again));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flap_periods() {
        let e = Entity::PLACEHOLDER;
        let bee = Params { flap: Flap::Every { period: 2, flying_only: true, offset: false }, ..Params::DEFAULT };
        assert!(flaps(&bee, e, 4, false) && !flaps(&bee, e, 5, false) && !flaps(&bee, e, 4, true));
        let allay = Params { flap: Flap::Airborne, ..Params::DEFAULT };
        assert!(flaps(&allay, e, 7, false) && !flaps(&allay, e, 7, true));
        assert!(!flaps(&Params::DEFAULT, e, 0, false));
    }

    /// A dropped object falling onto a lake: its splash volume is the speed it had when it entered (`vy` -0.115, `0.2 * 0.115`).
    #[test]
    fn object_splash_volume_is_the_entry_speed() {
        let mut h = crate::cow::Herd::with_slab_awake(8, true, false);
        h.fill_water(4);
        let at = Vec3::new(0.5, 5.06, 0.5);
        let e = crate::item::drop_item(&mut h.world, myriade_engine_lib::items::ItemStack::new("minecraft:cod", 1), at, Vec3::new(0.0, 0.0, 0.0), 0);
        let mut trace = Vec::new();
        let mut volumes = Vec::new();
        for _ in 0..6 {
            h.tick();
            trace.push((h.world.get::<Pos>(e).unwrap().0.y, h.world.get::<Vel>(e).unwrap().0.y));
            for ev in h.world.resource_mut::<Events>().host.drain() {
                if let crate::host_out::HostEvent::Sound { name, volume, .. } = ev {
                    if name == "entity.generic.splash" {
                        volumes.push(volume);
                    }
                }
            }
        }
        assert_eq!(volumes.len(), 1, "one splash on entering the water, trace (y, vy) {trace:?}");
        assert!((volumes[0] - 0.023).abs() < 0.0005, "volume {} expected 0.023, trace (y, vy) {trace:?}", volumes[0]);
    }

    /// A stack thrown as a death throws it (`spawn_at_location`: up 0.2) in a lake, it rises out and falls back in: its splash is the
    /// speed it had at the entry (`vy` -0.115, `0.2 * 0.115`), not the speed of the row before.
    #[test]
    fn thrown_loot_splash_reads_the_entry_speed() {
        let mut h = crate::cow::Herd::with_slab_awake(8, true, false);
        h.fill_water(106);
        let at = Vec3::new(0.5, 103.2, 0.5);
        let mut rng = horizon_core::random::LegacyRandom::new(7);
        let e = crate::item::spawn_at_location(&mut h.world, myriade_engine_lib::items::ItemStack::new("minecraft:cod", 1), at, &mut rng);
        let mut trace = Vec::new();
        let mut volumes = Vec::new();
        let mut sound_tick = None;
        for _ in 0..80 {
            h.tick();
            trace.push((h.world.get::<Pos>(e).unwrap().0.y, h.world.get::<Vel>(e).unwrap().0.y));
            for ev in h.world.resource_mut::<Events>().host.drain() {
                if let crate::host_out::HostEvent::Sound { name, volume, .. } = ev {
                    if name == "entity.generic.splash" {
                        volumes.push(volume);
                        sound_tick = Some(trace.len() - 1);
                    }
                }
            }
        }
        assert_eq!(volumes.len(), 1, "one splash on re-entering the water, trace (y, vy) {trace:?}");
        assert!((volumes[0] - 0.023).abs() < 0.001, "volume {} expected 0.023, trace (y, vy) {trace:?}", volumes[0]);
        // The splash is in the tick whose end puts the bottom of the box under the surface (lake top 106, a source at 8/9).
        let surface = 106.0 + 8.0 / 9.0;
        let t = sound_tick.unwrap();
        assert!(trace[t].0 < surface && trace[t - 1].0 > surface, "splash tick {t} not the entry, trace (y, vy) {trace:?}");
    }

    /// A cod at rest (v = 0) in deep water: each tick takes the lift of the water (+0.005, `FishMoveControl`); the speed under 0.003 is
    /// dropped before the control (`LivingEntity.aiStep`), so the rise is 0.005 a tick (103.050 at the tenth tick, as vanilla).
    #[test]
    fn cod_at_rest_in_deep_water_is_lifted_from_its_first_tick() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        let mut h = crate::cow::Herd::with_slab_awake(8, true, false);
        for x in -7..8 {
            for z in -7..8 {
                h.set_block(x, 1, z, "minecraft:stone");
                for y in 100..=110 {
                    h.set_block(x, y, z, "minecraft:water");
                }
            }
        }
        h.tick();
        let table = h.world.resource::<crate::cow::SpeciesTable>().0.clone();
        let sp = *table.iter().find(|s| s.name == "minecraft:cod").unwrap();
        let e = crate::cow::spawn_species(&mut h.world, &sp, 0.5, 0.5, 9);
        h.world.get_mut::<crate::cow::ActiveUntil>(e).unwrap().0 = u64::MAX;
        let y0 = 103.0;
        h.teleport(e, Vec3::new(0.5, y0, 0.5));
        h.world.get_mut::<Vel>(e).unwrap().0 = Vec3::new(0.0, 0.0, 0.0);
        let mut trace = Vec::new();
        for _ in 0..10 {
            h.tick();
            trace.push(h.world.get::<Pos>(e).unwrap().0.y);
            assert!(h.world.get::<crate::locomotion::SwimMode>(e).is_some(), "in the water mode from tick 1, trace y {trace:?}");
        }
        for (n, y) in trace.iter().enumerate() {
            let want = y0 + 0.005 * (n as f64 + 1.0);
            assert!((y - want).abs() < 1e-6, "tick {} at y0 + 0.005 * {}, trace y {trace:?}", n + 1, n + 1);
        }
    }
}
