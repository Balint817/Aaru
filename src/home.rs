//! The Serenitea Pot ("teapot"): what the furnishing-set planner needs from the program.
//!
//! - `furnishing_data.json` (made by `scripts/gen_furnishing_data.py` from the game's tables): the sets, what
//!   each needs, who likes it, and what the blueprints cost at the Realm Depot.
//! - What the game has said about the account: the furnishings in the bag, the characters, and what
//!   `home_decode` reads of blueprints, gifts and placed furnishings.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde::Serialize;

use crate::home_decode::{Catalog, Coins, HomeKnown, Pot, RATES, bounty_rate};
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

/// Goes up with every change the page needs from the program.  The page may be read from disk
/// (and so be newer than the program): it then says that the program has to be built again.
/// The same number is `HOME_BUILD` in `ui/app.js`.
pub const PAGE_BUILD: u32 = 1;

#[derive(Serialize)]
pub struct HomeState {
    pub build: u32,
    /// Furnishing id -> how many the account has, in the bag or placed.
    pub owned: BTreeMap<u32, u32>,
    /// Ids of the characters of the account.
    pub characters: BTreeSet<u32>,
    /// Ids of the characters in the character planner.
    pub planned: BTreeSet<u32>,
    pub learned_furnishings: BTreeSet<u32>,
    pub learned_sets: BTreeSet<u32>,
    /// Ids of the gift events claimed.
    pub claimed: BTreeSet<u32>,
    pub decoded: Decoded,
    pub coins: Option<Coins>,
    pub jar: Option<PotView>,
    pub bounty: Option<PotView>,
    /// The currency an hour as chosen by hand, if it was.
    pub rate_setting: Option<u32>,
    pub trust_ten: bool,
    pub crafts: Vec<CraftView>,
}

/// Trust Rank 10 takes this long off every craft (`HomeworldLevelExcelConfigData`).
const TRUST_TEN_REDUCTION: u32 = 4 * 3600;

#[derive(Clone, Debug, Serialize)]
pub struct CraftView {
    pub make_id: u32,
    pub furnishing: u32,
    pub name: String,
    pub started: i64,
    pub ready_at: i64,
    /// Sped up by a friend.
    pub boosted: bool,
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
                furnishing,
                name,
                started: craft.started,
                ready_at: craft.started
                    + i64::from(
                        craft
                            .seconds
                            .unwrap_or_else(|| seconds.saturating_sub(reduction))
                            .saturating_sub(craft.speedup),
                    ),
                boosted: craft.speedup > 0,
            })
        })
        .collect();
    out.sort_by_key(|craft| craft.ready_at);
    out
}

/// The jar or the bounty as last known, with what is needed to count on from there.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct PotView {
    pub amount: u32,
    pub max: u32,
    pub next: Option<i64>,
    /// An hour, when known.
    pub rate: Option<u32>,
}

impl PotView {
    fn new(pot: Pot, rate: Option<u32>) -> Self {
        PotView { amount: pot.amount, max: pot.max, next: pot.next, rate }
    }

    /// What it holds now, as far as can be told.
    pub fn now(self, now: i64) -> u32 {
        let pot = Pot { amount: self.amount, max: self.max, next: self.next };
        pot.at(self.rate.unwrap_or(0), now).amount
    }
}

/// What HoYoLAB says of the jar.
#[derive(Clone, Copy, Debug)]
pub struct JarNote {
    pub current: u32,
    pub max: u32,
    pub recovery_secs: i64,
    pub fetched_at: i64,
}

/// The jar and the bounty.  The game tells both exactly; HoYoLAB tells the jar, and is used when it
/// is the newer of the two.  `chosen` is the currency an hour as set by hand.
pub fn pots(
    known: &HomeKnown,
    note: Option<JarNote>,
    chosen: Option<u32>,
) -> (Option<PotView>, Option<PotView>) {
    let mut rate = chosen.or(known.jar_rate);
    let note = note.filter(|note| note.max > 0);
    // The rate at which the missing currency takes the hours HoYoLAB says it does.
    let hours = note.map_or(0, |note| u64::try_from(note.recovery_secs).unwrap_or(0).div_ceil(3600));
    if let Some(note) = note
        && chosen.is_none()
        && hours > 0
    {
        let missing = note.max.saturating_sub(note.current);
        let fits = |rate: &u32| u64::from(missing.div_ceil(*rate)) == hours;
        if !rate.as_ref().is_some_and(fits) {
            rate = RATES.iter().rev().copied().find(fits).or(rate);
        }
    }

    let game_jar = known.pots.map(|pots| PotView::new(pots.jar, rate));
    let note_is_newer = note.filter(|note| known.pots.is_none_or(|pots| note.fetched_at > pots.at));
    let jar = match note_is_newer {
        Some(note) => {
            // The hour at which it grows stays the same, so the game's is used when there is one.
            let next = (hours > 0).then(|| {
                match known.pots.and_then(|pots| pots.jar.next) {
                    Some(tick) => note.fetched_at + (tick - note.fetched_at - 1).rem_euclid(3600) + 1,
                    None => note.fetched_at + (note.recovery_secs - 1) % 3600 + 1,
                }
            });
            Some(PotView { amount: note.current.min(note.max), max: note.max, next, rate })
        }
        None => game_jar,
    };
    let bounty = known.pots.map(|pots| PotView::new(pots.bounty, rate.map(bounty_rate)));
    (jar, bounty)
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
        build: PAGE_BUILD,
        owned,
        characters: roster
            .characters
            .iter()
            .filter(|c| c.avatar_type == 1)
            .map(|c| c.avatar_id)
            .collect(),
        planned: BTreeSet::new(),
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
        bounty: None,
        rate_setting: None,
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

    #[test]
    fn the_jar_of_hoyolab_steps_hourly() {
        let note = JarNote { current: 30, max: 2400, recovery_secs: 78 * 3600 + 100, fetched_at: 50_000 };
        let (jar, bounty) = pots(&HomeKnown::default(), Some(note), None);
        let jar = jar.unwrap();
        assert_eq!(jar.rate, Some(30));
        assert_eq!(jar.next, Some(50_100));
        assert_eq!(jar.now(50_099), 30);
        assert_eq!(jar.now(50_100), 60);
        assert!(bounty.is_none());
    }
}
