//! The Serenitea Pot ("teapot"): what the furnishing-set planner needs from the program.
//!
//! - `furnishing_data.json` (made by `scripts/gen_furnishing_data.py`): the sets, what each needs, who likes it,
//!   and how every blueprint is got and what it costs.
//! - What the game has said about the account: the furnishings in the bag (the items with a `furniture` part)
//!   and the characters the account has.
//! - What the user marked by hand, stored per account in `home.json`: the sets and blueprints learned, and the
//!   gifts already got.  This is the fallback for what the traffic does not say yet; see `Decoded`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::player_data::Roster;
use crate::upgrade_store;
use crate::APP_ID;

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

/// What the user marked, for one account.  Keys are the normalised names of the data file.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Marks {
    #[serde(default)]
    pub learned_sets: BTreeSet<String>,
    #[serde(default)]
    pub learned_blueprints: BTreeSet<String>,
    /// `"<set key>|<character>"`.
    #[serde(default)]
    pub claimed: BTreeSet<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    by_profile: BTreeMap<u32, Marks>,
}

fn file_path() -> Option<PathBuf> {
    Some(crate::storage_dir(APP_ID)?.join("home.json"))
}

fn store() -> &'static Mutex<File> {
    static STORE: OnceLock<Mutex<File>> = OnceLock::new();
    STORE.get_or_init(|| {
        let file = file_path()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Mutex::new(file)
    })
}

fn save(file: &File) {
    let Some(path) = file_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let temp = path.with_extension("json.tmp");
    if let Ok(bytes) = serde_json::to_vec(file)
        && std::fs::write(&temp, bytes).is_ok()
    {
        let _ = std::fs::rename(&temp, &path);
    }
}

/// Marks (or unmarks) one thing.  `kind` is "set", "blueprint" or "claimed".
pub fn mark(uid: u32, kind: &str, key: &str, on: bool) {
    let Ok(mut file) = store().lock() else {
        return;
    };
    let marks = file.by_profile.entry(uid).or_default();
    let list = match kind {
        "set" => &mut marks.learned_sets,
        "blueprint" => &mut marks.learned_blueprints,
        "claimed" => &mut marks.claimed,
        _ => return,
    };
    if on {
        list.insert(key.to_owned());
    } else {
        list.remove(key);
    }
    save(&file);
}

/// What of the teapot the program reads from the game's traffic.  The bag is; the rest waits for its
/// messages to be found (see the probe: `docs/home-discovery.md`).
#[derive(Clone, Debug, Serialize)]
pub struct Decoded {
    pub bag: bool,
    pub blueprints: bool,
    pub sets: bool,
    pub placed: bool,
    pub gifts: bool,
}

#[derive(Serialize)]
pub struct HomeState {
    /// Furnishings in the bag: item id -> how many.  Placed furnishings are not in the bag.
    pub owned: BTreeMap<u32, u32>,
    /// English names of the characters of the account.
    pub characters: Vec<String>,
    pub marks: Marks,
    pub decoded: Decoded,
}

pub fn snapshot(roster: &Roster, uid: u32) -> HomeState {
    let mut owned: BTreeMap<u32, u32> = BTreeMap::new();
    for item in &roster.items {
        if item.has_furniture() {
            *owned.entry(item.item_id).or_default() += item.furniture().count;
        }
    }
    let data = upgrade_store::data();
    let mut characters: Vec<String> = roster
        .characters
        .iter()
        .filter(|c| c.avatar_type == 1)
        .filter_map(|c| data.avatars.get(&c.avatar_id))
        .map(|avatar| avatar.name.en.clone())
        .filter(|name| !name.is_empty())
        .collect();
    characters.sort();
    characters.dedup();
    let marks = store()
        .lock()
        .ok()
        .and_then(|file| file.by_profile.get(&uid).cloned())
        .unwrap_or_default();
    HomeState {
        owned,
        characters,
        marks,
        decoded: Decoded {
            bag: true,
            blueprints: false,
            sets: false,
            placed: false,
            gifts: false,
        },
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
    fn marks_are_kept_per_kind() {
        let mut marks = Marks::default();
        marks.learned_sets.insert("a".into());
        let text = serde_json::to_string(&marks).unwrap();
        let back: Marks = serde_json::from_str(&text).unwrap();
        assert!(back.learned_sets.contains("a"));
        assert!(back.claimed.is_empty());
    }
}
