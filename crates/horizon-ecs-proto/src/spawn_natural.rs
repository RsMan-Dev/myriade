//! A birth by the level itself (`NaturalSpawner`, the spawner blocks, the reinforcements): the creature is made, finalized as the jar's
//! `Mob.finalizeSpawn` does for its reason, then told to the host (`addFreshEntityWithPassengers`). The group is the caller's: one per
//! group of a pack (`SpawnGroupData`, null again at each of `spawnCategoryForPosition`'s three groups).
use crate::cow::{Pos, Species};
use myriade_engine_lib::mobs::MobWorld;
use crate::spawn_finalize::{Group, Outcome};
use crate::spawn_mod_host::Verdict;
use crate::spawn_reason::SpawnReason;
use bevy_ecs::prelude::*;
use horizon_core::random::LegacyRandom;

/// `finalizeSpawn` of `e` for `reason` with the pack's `group`: the species' draws before and after the class's own, as the jar orders
/// them, on the biome of its place. `special` is the difficulty's special multiplier there.
pub fn finalize_in(w: &mut World, mw: &MobWorld<'_>, e: Entity, reason: SpawnReason, special: f32, group: Option<Group>, random: &mut impl horizon_core::random::RandomSource) -> Outcome {
    use crate::behaviours::spawn_draw::{When, draws_of, run};
    w.insert_resource(crate::spawn_finalize::Special(special));
    let class = crate::spawn_finalize::kind_of(w, e);
    let draws = draws_of(w, e);
    let at = w.get::<Pos>(e).map_or([0; 3], |p| [p.0.x.floor() as i32, p.0.y.floor() as i32, p.0.z.floor() as i32]);
    let zoom = w.get_resource::<crate::spawning::Spawner>().map_or_else(|| crate::spawn_biome::zoom_of(mw), |s| s.zoom);
    let biome = &mw.biomes.get(crate::spawn_biome::biome_at(mw, zoom, at[0], at[1], at[2])).name;
    let has = |tag: &str| mw.data.biome_has(tag, biome);
    let ctx = |w: &World| crate::rules::spawn_draw::Ctx { biome, biome_has: &has, special, baby: w.get::<crate::cow::GrowAt>(e).is_some() };
    let mut group = group.or(draws.and_then(|d| d.group));
    if let Some(d) = draws {
        let c = ctx(w);
        run(w, e, d, When::Before, &mut group, &c, random);
    }
    // `finalizeSpawn` draws the variant of a table species by the biome of its place, the group's value first (`Fox`, `Rabbit`).
    let table = crate::behaviours::variant::table_of(w, e).filter(|t| matches!(t.pick, crate::rules::variant::Pick::Rows));
    if let (Some(_), Some(p)) = (table, w.get::<Pos>(e).map(|p| p.0)) {
        let shared = match &group {
            Some(Group::Ageable { variant, .. } | Group::Shaped { variant, .. }) => *variant,
            _ => None,
        };
        crate::behaviours::variant::with_place(w, mw, [p.x, p.y, p.z], |w, place| {
            crate::behaviours::variant::draw_at_spawn(w, e, shared, place, random);
        });
    }
    let mut out = crate::spawn_finalize::finalize(w, e, class, group, reason, special, random);
    // The group keeps the variant of its first member: a geared class (`Fox`) leaves it unset in `finalize`.
    if let (Some(_), Some(v)) = (table, w.get::<crate::behaviours::variant::Variant>(e).copied()) {
        match &mut out.group {
            Some(Group::Ageable { variant, .. } | Group::Shaped { variant, .. }) if variant.is_none() => *variant = Some(v.0),
            _ => {}
        }
    }
    if let Some(d) = draws {
        let c = ctx(w);
        run(w, e, d, When::After, &mut out.group, &c, random);
    }
    out
}

/// `born`, then `finalizeSpawn` with the draws seeded by `seed`, then the `Spawned` event: the order of the jar, where the mob is
/// finalized before it joins the level. `group` is read and left for the next member of the same group.
pub fn born_finalized(w: &mut World, mw: &MobWorld<'_>, sp: &Species, at: [f64; 3], seed: u64, nearest_sqr: f64, reason: SpawnReason, group: &mut Option<Group>) -> Option<Entity> {
    born_finalized_with(w, mw, sp, at, seed, nearest_sqr, reason, group, &mut LegacyRandom::new(seed as i64))
}

/// `born_finalized` with the draws of `finalizeSpawn` taken from `random` (`ServerLevelAccessor.getRandom()`: the region's own at the
/// generation of a chunk).
pub fn born_finalized_with(w: &mut World, mw: &MobWorld<'_>, sp: &Species, at: [f64; 3], seed: u64, nearest_sqr: f64, reason: SpawnReason, group: &mut Option<Group>, random: &mut impl horizon_core::random::RandomSource) -> Option<Entity> {
    let e = crate::spawning::born(w, sp, at, seed, nearest_sqr);
    let block = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    if let Some(cost) = crate::spawn_cost::cost_at(w, mw, sp.name, block) {
        w.entity_mut(e).insert(crate::spawn_cost::ChargeBearer { charge: cost.charge });
    }
    // `MobSpawnEvent.FinalizeSpawn`, heard before the finalization reads the group and the difficulty (none when no mod listens).
    let verdict = crate::spawn_mod_host::lent(w).map_or(Verdict::Done(None), |h| h.finalize_spawn(sp.name, at, reason, group));
    match verdict {
        Verdict::Cancelled => {
            w.despawn(e);
            return None;
        }
        Verdict::Skipped => {}
        Verdict::Done(special) => {
            let special = special.unwrap_or_else(|| myriade_engine_lib::mobs::spawning::LocalDifficulty::at(mw.world, at).special());
            let out = finalize_in(w, mw, e, reason, special, group.take(), random);
            *group = out.group;
        }
    }
    crate::bridge::host_events_more::said_spawned(w, e, reason == SpawnReason::Natural, reason);
    Some(e)
}

#[cfg(test)]
mod tests {
    use super::finalize_in;
    use crate::behaviours::variant::{SNOW, Variant};
    use crate::cow::herd::Herd;
    use crate::cow::{species_table, Level, Species};
    use crate::spawning::{born, Kind};
    use crate::spawn_reason::SpawnReason;
    use bevy_ecs::prelude::*;
    use horizon_core::random::LegacyRandom;

    fn have() -> bool {
        crate::species::inscribe_every_module();
        std::env::var_os("HORIZON_TEST_RESOURCES").is_some()
    }

    /// The chunks at x < 0 are snowy plains, the others taiga (`spawning::split_biomes` with these two biomes).
    fn split_snow_taiga(h: &mut Herd) {
        let level = *h.world.resource::<Level>();
        let biomes = &level.mw.0.biomes;
        let (snow, taiga) = (biomes.index["minecraft:snowy_plains"], biomes.index["minecraft:taiga"]);
        // SAFETY: the level was just built and no system runs: as in `split_biomes`.
        let blocks = unsafe { &mut *level.blocks.0 };
        let keys: Vec<(i32, i32)> = (&blocks.chunks).into_iter().map(|(&k, _)| k).collect();
        for (cx, cz) in keys {
            let c = std::sync::Arc::make_mut(blocks.chunks.get_mut(&(cx, cz)).unwrap());
            let biome = if cx < 0 { snow } else { taiga };
            for qx in 0..4 {
                for qz in 0..4 {
                    for qy in 0..96 {
                        c.set_biome_cell(cx * 4 + qx, qy, cz * 4 + qz, biome);
                    }
                }
            }
        }
    }

    /// A fox born at `at` and finalized alone or with the `group` of the pack; its variant.
    fn fox_at(h: &mut Herd, fox: &Species, at: [f64; 3], seed: u64, group: Option<crate::spawn_finalize::Group>) -> (Entity, Option<crate::spawn_finalize::Group>, Option<Variant>) {
        let mw = h.world.resource::<Level>().mw.0;
        let special = myriade_engine_lib::mobs::spawning::LocalDifficulty::at(mw.world, at).special();
        let e = born(&mut h.world, fox, at, seed, f64::MAX);
        let out = finalize_in(&mut h.world, mw, e, SpawnReason::Natural, special, group, &mut LegacyRandom::new(seed as i64));
        let v = h.world.get::<Variant>(e).copied();
        (e, out.group, v)
    }

    #[test]
    fn a_fox_takes_the_variant_of_its_biome_and_its_group_keeps_the_first() {
        if !have() {
            return;
        }
        let mut h = Herd::with_spawn_world_kind_awake(48, true, Kind::Plains);
        split_snow_taiga(&mut h);
        let fox = *species_table().0.iter().find(|s| s.name == "minecraft:fox").expect("a fox");
        let (_, _, taiga) = fox_at(&mut h, &fox, [20.5, 1.0, 0.5], 1, None);
        assert_eq!(taiga, Some(Variant(0)), "red in taiga");
        let (_, _, snow) = fox_at(&mut h, &fox, [-20.5, 1.0, 0.5], 2, None);
        assert_eq!(snow, Some(Variant(SNOW)), "snow in snowy plains");
        let (_, group, first) = fox_at(&mut h, &fox, [-20.5, 1.0, 0.5], 3, None);
        let (_, _, second) = fox_at(&mut h, &fox, [20.5, 1.0, 0.5], 4, group);
        assert_eq!(first, Some(Variant(SNOW)));
        assert_eq!(second, Some(Variant(SNOW)), "the group's variant, not the taiga's");
    }

    /// A natural spawn runs before the entities' run (`ServerChunkCache.tick` before `EntityTickList.forEach`): not born in it, even in the run.
    #[test]
    fn a_natural_spawn_is_not_born_in_the_run() {
        if !have() {
            return;
        }
        let mut h = Herd::with_spawn_world_kind_awake(48, true, Kind::Plains);
        let fox = *species_table().0.iter().find(|s| s.name == "minecraft:fox").expect("a fox");
        h.world.resource_mut::<crate::brain::InCowTick>().0 = true;
        let e = crate::spawning::born(&mut h.world, &fox, [20.5, 1.0, 0.5], 1, f64::MAX);
        assert!(h.world.get::<crate::brain::BornThisTick>(e).is_none(), "a natural spawn marked as born in the run");
        assert!(h.world.resource::<crate::brain::InCowTick>().0, "the run flag is not restored");
    }
}
