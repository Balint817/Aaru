//! The Serenitea Pot ("teapot"): what the furnishing-set planner needs from the program.
//!
//! - `furnishing_data.json` (made by `scripts/gen_furnishing_data.py` from the game's tables): the sets, what
//!   each needs, who likes it, and what the blueprints cost at the Realm Depot.
//! - What the game has said about the account: the furnishings in the bag, the characters, and what
//!   `home_decode` reads of blueprints, gifts and placed furnishings.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde::Serialize;

use crate::home_decode::{Catalog, Coins, HomeKnown};
use crate::player_data::Roster;

static PACKED: &str = include_str!("data/furnishing_data.json");

/// The generated data, read once.  An empty one (before the script was run) is a valid one.
pub fn static_data() -> &'static serde_json::Value {
    static DATA: OnceLock<serde_json::Value> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(PACKED).unwrap_or_else(|e| {
            tracing::error!("unable to read the furnishing data: {e}");
            serde_json::json!({ "sets": [], "furnishings": [] })
        })
    })
}

pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| Catalog::from_data(static_data()))
}

/// Which of the lists were seen for this account.
#[derive(Clone, Debug, Serialize)]
pub struct Decoded {
    pub bag: bool,
    pub furnishings: bool,
    pub sets: bool,
    pub claimed: bool,
    pub placed: bool,
}

#[derive(Serialize)]
pub struct HomeState {
    /// Furnishing id -> how many the account has, in the bag or placed.
    pub owned: BTreeMap<u32, u32>,
    /// Ids of the characters of the account.
    pub characters: BTreeSet<u32>,
    pub learned_furnishings: BTreeSet<u32>,
    pub learned_sets: BTreeSet<u32>,
    /// Ids of the gift events claimed.
    pub claimed: BTreeSet<u32>,
    pub decoded: Decoded,
    pub coins: Option<Coins>,
    pub jar: Option<Jar>,
    pub trust_ten: bool,
    pub crafts: Vec<CraftView>,
}

/// Trust Rank 10 takes this long off every craft (`HomeworldLevelExcelConfigData`).
const TRUST_TEN_REDUCTION: u32 = 4 * 3600;

#[derive(Clone, Debug, Serialize)]
pub struct CraftView {
    pub make_id: u32,
    pub name: String,
    pub started: i64,
    pub ready_at: i64,
}

/// The tracked crafting queue, the one that is ready first at the top.
pub fn crafts(known: &HomeKnown, trust_ten: bool) -> Vec<CraftView> {
    let reduction = if trust_ten { TRUST_TEN_REDUCTION } else { 0 };
    let mut out: Vec<CraftView> = known
        .crafts
        .iter()
        .filter_map(|craft| {
            let (furnishing, seconds) = catalog().make(craft.make_id)?;
            let name = static_data()["furnishings"]
                .as_array()?
                .iter()
                .find(|f| f["id"].as_u64() == Some(furnishing.into()))
                .and_then(|f| f["name"].as_str())
                .map_or_else(|| furnishing.to_string(), str::to_owned);
            Some(CraftView {
                make_id: craft.make_id,
                name,
                started: craft.started,
                ready_at: craft.started + i64::from(seconds.saturating_sub(reduction)),
            })
        })
        .collect();
    out.sort_by_key(|craft| craft.ready_at);
    out
}

/// What waits in the jar, as HoYoLAB last said.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Jar {
    pub current: u32,
    pub max: u32,
    pub recovery_secs: i64,
    pub fetched_at: i64,
}

pub fn snapshot(roster: &Roster) -> HomeState {
    let home = &roster.home;
    let mut owned: BTreeMap<u32, u32> = BTreeMap::new();
    for item in &roster.items {
        if item.has_furniture() {
            *owned.entry(item.item_id).or_default() += item.furniture().count;
        }
    }
    let bag = !owned.is_empty();
    for (id, count) in &home.bought {
        *owned.entry(*id).or_default() += count;
    }
    // Whether the bag counts what is placed is not known, so the two are not added up.
    for (id, count) in &home.placed {
        let have = owned.entry(*id).or_default();
        *have = (*have).max(*count);
    }
    HomeState {
        owned,
        characters: roster
            .characters
            .iter()
            .filter(|c| c.avatar_type == 1)
            .map(|c| c.avatar_id)
            .collect(),
        learned_furnishings: home.learned_furnishings.clone(),
        learned_sets: home.learned_sets.clone(),
        claimed: home.claimed.clone(),
        decoded: Decoded {
            bag,
            furnishings: home.has_furnishings,
            sets: home.has_sets,
            claimed: home.has_claimed,
            placed: home.has_placed,
        },
        coins: home.coins,
        // Filled in by the caller, who knows the account and the settings.
        jar: None,
        trust_ten: false,
        crafts: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_data_is_valid() {
        let data = static_data();
        assert!(data["sets"].is_array());
        assert!(data["furnishings"].is_array());
    }
}
