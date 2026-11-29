//! Réserve de nourriture (`Villager.foodLevel` + points de l'inventaire) : ce qui permet de se reproduire (`canBreed`, 12) et ce
//! qui est digéré. Les points de l'inventaire viennent de `food_inventory::points`, lus dans les données.
use crate::behaviours::food_inventory::{self as inv, Stock};
use crate::nbt::{accept, Field};
use bevy_ecs::prelude::*;
use crate::cow::Level;
use myriade_engine_lib::items::Items;
use horizon_core::nbt::{Compound, Tag};
use std::borrow::Cow;

pub use crate::rules::food_stock::{EXCESS, WANT};
use crate::rules::food_stock as rule;

/// Points de nourriture mangés et non encore digérés.
#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet")]
pub struct Food(pub i32);

/// `Villager.addAdditionalSaveData` writes `FoodLevel` as a byte; `readAdditionalSaveData` reads it with `getByteOr`, so an int or a
/// long keeps its low 8 bits (`(byte)(value & 255)`).
pub const FIELDS: &[Field] = &[Field { key: Cow::Borrowed("FoodLevel"), write: write_food, read: read_food, accepts: accept::any, owner: None }];

fn write_food(w: &World, e: Entity, c: &mut Compound) {
    // A villager always saves its `FoodLevel`; the store has no component at 0.
    let level = match w.get::<Food>(e) {
        Some(f) => f.0,
        None if w.get::<crate::cow::TypeName>(e).is_some_and(|n| n.0 == "minecraft:villager") => 0,
        None => return,
    };
    c.insert("FoodLevel".into(), Tag::Byte(level as i8));
}

fn read_food(w: &mut World, e: Entity, t: &Tag) -> bool {
    if !w.get::<crate::cow::TypeName>(e).is_some_and(|n| n.0 == "minecraft:villager") {
        return false;
    }
    let v = match t {
        Tag::Byte(v) => i64::from(*v),
        Tag::Short(v) => i64::from(*v),
        Tag::Int(v) => i64::from(*v),
        Tag::Long(v) => *v,
        _ => return false,
    };
    w.entity_mut(e).insert(Food(i32::from((v & 255) as u8 as i8)));
    true
}

/// Le registre d'objets du monde (la donnée `VILLAGER_FOOD`).
pub fn items(w: &World) -> &'static Items {
    w.resource::<Level>().mw.0.items.expect("item data")
}
pub fn level(w: &World, e: Entity, items: &Items) -> i32 {
    rule::total(w.get::<Food>(e).map_or(0, |f| f.0), w.get::<Stock>(e).map_or(0, |s| inv::points(items, s)))
}
pub fn can_breed(w: &World, e: Entity, items: &Items) -> bool {
    rule::can_breed(level(w, e, items))
}
/// `Villager.wantsMoreFood` / `hasExcessFood` (jar): they count the inventory's points only, not `foodLevel`.
fn stock_points(w: &World, e: Entity, items: &Items) -> i32 {
    w.get::<Stock>(e).map_or(0, |s| inv::points(items, s))
}
pub fn wants_more(w: &World, e: Entity, items: &Items) -> bool {
    rule::wants_more(stock_points(w, e, items))
}
pub fn has_excess(w: &World, e: Entity, items: &Items) -> bool {
    rule::has_excess(stock_points(w, e, items))
}
/// `eatAndDigest` : digère une part de la réserve.
pub fn digest(w: &mut World, e: Entity) {
    if let Some(mut f) = w.get_mut::<Food>(e) {
        f.0 = rule::digested(f.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cow::{spawn_species, Herd, SpeciesTable};

    /// `wantsMoreFood` and `hasExcessFood` (jar) read the inventory alone: 8 points of bread with `foodLevel` 12 want more, 24 eaten
    /// points without bread are no excess.
    #[test]
    fn the_want_and_the_excess_count_the_inventory_not_the_eaten_food() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        let mut h = Herd::with_slab_awake(60, true, false);
        let sp = *h.world.resource::<SpeciesTable>().0.iter().find(|s| s.name == "minecraft:villager").unwrap();
        let e = spawn_species(&mut h.world, &sp, 0.5, 0.5, 1);
        let items = items(&h.world).clone();
        h.world.entity_mut(e).insert((Food(12), Stock(vec![("minecraft:bread".to_string(), 2)])));
        assert!(wants_more(&h.world, e, &items));
        h.world.entity_mut(e).insert(Food(24));
        h.world.entity_mut(e).remove::<Stock>();
        assert!(!has_excess(&h.world, e, &items));
        assert!(wants_more(&h.world, e, &items));
    }
}
