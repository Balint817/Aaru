//! Reading the Serenitea Pot from the game's messages.
//!
//! Messages are recognised by their make-up, not by command ids (those change with every version): the
//! shape has to be exact, and every id in it has to be one the game tables know.  How each was found is in
//! `docs/home-discovery.md`.
//!
//! This module only needs `std`, `serde` and `serde_json`, so that it can be tried on its own.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const REALM_DEPOT: u64 = 1048;
/// The player property that holds the Realm Currency on hand.
const REALM_CURRENCY_PROP: u64 = 10042;
// The crafting queue is read from what the game client asks for, which is too plain to be told apart by
// its make-up: these ids are of the version the capture was made with, and need looking up again if the
// queue stops being tracked after a game update.
const CMD_CRAFT_START: u16 = 9652;
const CMD_CRAFT_TAKE: u16 = 29585;
const CMD_CRAFT_VIAL: u16 = 4726;
/// The server's crafting queue.  An empty one has nothing to be recognised by.
const CMD_CRAFT_QUEUE: u16 = 21392;
/// The answer to a cancel: `1: recipe, 3: what is left`, which may be nothing.
const CMD_CRAFT_CANCELLED: u16 = 24121;
/// The Realm Currency an hour brings, by adeptal energy.
pub const RATES: [u32; 10] = [4, 8, 12, 16, 20, 22, 24, 26, 28, 30];

/// The Realm Bounty (companion EXP) an hour brings at the adeptal energy that gives `rate` currency.
pub fn bounty_rate(rate: u32) -> u32 {
    match rate {
        0..=8 => 2,
        9..=16 => 3,
        17..=24 => 4,
        _ => 5,
    }
}

/// What the jar or the bounty holds.  It grows once an hour, in one step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pot {
    pub amount: u32,
    pub max: u32,
    /// When the next step comes (seconds since 1970); nothing when it is full.
    pub next: Option<i64>,
}

impl Pot {
    /// What it holds at `now`, and when the step after that comes.
    pub fn at(self, rate: u32, now: i64) -> Pot {
        let Some(next) = self.next.filter(|next| now >= *next) else {
            return self;
        };
        let steps = (now - next) / 3600 + 1;
        let gained = u32::try_from(steps).unwrap_or(u32::MAX).saturating_mul(rate);
        let amount = self.amount.saturating_add(gained).min(self.max);
        Pot {
            amount,
            max: self.max,
            next: (amount < self.max).then_some(next + steps * 3600),
        }
    }

    /// When it will be full, if it is not yet.
    pub fn full_at(self, rate: u32) -> Option<i64> {
        let steps = self.max.saturating_sub(self.amount).div_ceil(rate.max(1));
        let next = self.next.filter(|_| steps > 0)?;
        Some(next + i64::from(steps - 1) * 3600)
    }
}

/// The jar and the bounty, as the game last told.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pots {
    pub jar: Pot,
    pub bounty: Pot,
    pub at: i64,
}

/// Realm Currency on hand (not what waits in the jar), and when the game last said so.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Coins {
    pub count: u32,
    pub at: i64,
}

/// A furnishing that was put into the crafting queue.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Craft {
    pub make_id: u32,
    pub furnishing: u32,
    /// Seconds since 1970.
    pub started: i64,
    /// How long it takes, when the game said so.
    #[serde(default)]
    pub seconds: Option<u32>,
    /// Seconds a friend's help took off, on top of `seconds`.
    #[serde(default)]
    pub speedup: u32,
}

/// What is known of one account's teapot.  Kept in its profile.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HomeKnown {
    /// Furnishing ids whose blueprint is learned.
    pub learned_furnishings: BTreeSet<u32>,
    /// Set ids whose blueprint is learned.
    pub learned_sets: BTreeSet<u32>,
    /// Ids of the gift events already claimed (one per set and character).
    pub claimed: BTreeSet<u32>,
    /// Furnishing id -> how many stand in the teapot.
    pub placed: BTreeMap<u32, u32>,
    /// Furnishings bought as finished items since the last full item list.
    pub bought: BTreeMap<u32, u32>,
    /// Whether the full lists were seen at least once.
    pub has_furnishings: bool,
    pub has_sets: bool,
    pub has_claimed: bool,
    pub has_placed: bool,
    pub coins: Option<Coins>,
    /// What is in the crafting queue.
    pub crafts: Vec<Craft>,
    pub pots: Option<Pots>,
    /// The currency an hour, worked out from how the jar grew.
    pub jar_rate: Option<u32>,
}

/// The ids the game tables know, to tell the messages apart.
#[derive(Default)]
pub struct Catalog {
    furnishings: HashSet<u32>,
    craftable: HashSet<u32>,
    sets: HashSet<u32>,
    /// Gift event id -> the character who gives it.
    events: HashMap<u32, u32>,
    furnishing_blueprints: HashMap<u32, u32>,
    set_blueprints: HashMap<u32, u32>,
    /// Recipe id -> the furnishing it makes and the seconds it takes.
    makes: HashMap<u32, (u32, u32)>,
}

impl Catalog {
    /// From the contents of `furnishing_data.json`.
    pub fn from_data(data: &serde_json::Value) -> Self {
        let mut catalog = Self::default();
        let number = |value: &serde_json::Value| value.as_u64().and_then(|n| u32::try_from(n).ok());
        for set in data["sets"].as_array().into_iter().flatten() {
            let Some(id) = number(&set["id"]) else {
                continue;
            };
            catalog.sets.insert(id);
            if let Some(item) = number(&set["blueprint_item"]) {
                catalog.set_blueprints.insert(item, id);
            }
            for character in set["characters"].as_array().into_iter().flatten() {
                if let (Some(event), Some(avatar)) =
                    (number(&character["event"]), number(&character["id"]))
                {
                    catalog.events.insert(event, avatar);
                }
            }
        }
        for furnishing in data["furnishings"].as_array().into_iter().flatten() {
            let Some(id) = number(&furnishing["id"]) else {
                continue;
            };
            catalog.furnishings.insert(id);
            if furnishing["craftable"].as_bool() == Some(true) {
                catalog.craftable.insert(id);
            }
            if let Some(item) = number(&furnishing["blueprint_item"]) {
                catalog.furnishing_blueprints.insert(item, id);
            }
        }
        for make in data["makes"].as_array().into_iter().flatten() {
            if let (Some(id), Some(furnishing), Some(seconds)) =
                (number(&make[0]), number(&make[1]), number(&make[2]))
            {
                catalog.makes.insert(id, (furnishing, seconds));
            }
        }
        catalog
    }

    pub fn make(&self, id: u32) -> Option<(u32, u32)> {
        self.makes.get(&id).copied()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    LearnedFurnishings(Vec<u32>),
    LearnedSets(Vec<u32>),
    ClaimedList(Vec<u32>),
    Claimed(u32),
    /// Everything that stands in the teapot.
    Placed(Vec<(u32, u32)>),
    /// What stands in one area, as it was saved.
    Layout(BTreeMap<u32, u32>),
    Bought {
        item: u32,
        count: u32,
    },
    /// An item of the bag was used (which may be a blueprint).
    Used {
        guid: u64,
    },
    Coins(Coins),
    CraftStarted {
        make_id: u32,
        at: i64,
    },
    /// Taken from the queue, finished or with a vial.
    CraftTaken {
        make_ids: Vec<u32>,
    },
    /// The whole crafting queue, as the server has it.
    Queue(Vec<Craft>),
    Pots(Pots),
    /// The game says which blueprint item was used.
    Unlocked {
        item: u32,
    },
}

impl Event {
    /// A full list, as sent when logging in: it says which account's data this is.
    pub fn is_list(&self) -> bool {
        match self {
            Event::LearnedFurnishings(ids) => ids.len() > 1,
            Event::LearnedSets(_)
            | Event::ClaimedList(_)
            | Event::Placed(_)
            | Event::Queue(_)
            | Event::Pots(_) => true,
            _ => false,
        }
    }
}

#[derive(Clone, Copy)]
enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    Fixed(u64),
}

type Fields<'a> = Vec<(u64, Value<'a>)>;

fn varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *bytes.get(*at)?;
        *at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

fn fields(bytes: &[u8]) -> Option<Fields<'_>> {
    let mut at = 0;
    let mut out = Vec::new();
    while at < bytes.len() {
        let key = varint(bytes, &mut at)?;
        let value = match key & 7 {
            0 => Value::Number(varint(bytes, &mut at)?),
            2 => {
                let length = usize::try_from(varint(bytes, &mut at)?).ok()?;
                let end = at.checked_add(length)?;
                let part = bytes.get(at..end)?;
                at = end;
                Value::Bytes(part)
            }
            kind @ (1 | 5) => {
                let end = at.checked_add(if kind == 1 { 8 } else { 4 })?;
                let part = bytes.get(at..end)?;
                at = end;
                Value::Fixed(part.iter().rev().fold(0, |n, byte| n << 8 | u64::from(*byte)))
            }
            _ => return None,
        };
        if key >> 3 == 0 {
            return None;
        }
        out.push((key >> 3, value));
    }
    Some(out)
}

fn number(fields: &Fields, field: u64) -> Option<u64> {
    fields.iter().find_map(|(f, v)| match v {
        Value::Number(n) if *f == field => Some(*n),
        _ => None,
    })
}

fn fixed(fields: &Fields, field: u64) -> Option<u64> {
    fields.iter().find_map(|(f, v)| match v {
        Value::Fixed(n) if *f == field => Some(*n),
        _ => None,
    })
}

fn parts<'a>(list: &Fields<'a>, field: u64) -> impl Iterator<Item = &'a [u8]> {
    list.iter().filter_map(move |(f, v)| match v {
        Value::Bytes(b) if *f == field => Some(*b),
        _ => None,
    })
}

fn part<'a>(list: &Fields<'a>, field: u64) -> Option<Fields<'a>> {
    fields(parts(list, field).next()?)
}

fn small(value: u64) -> Option<u32> {
    u32::try_from(value).ok()
}

/// A packed list in which every number is one of `known`.
fn known_list(bytes: &[u8], known: impl Fn(u32) -> bool) -> Option<Vec<u32>> {
    let mut at = 0;
    let mut out = Vec::new();
    while at < bytes.len() {
        let id = small(varint(bytes, &mut at)?)?;
        if !known(id) {
            return None;
        }
        out.push(id);
    }
    (!out.is_empty()).then_some(out)
}

/// What a message says of the teapot, if it is one that does.
pub fn parse(command_id: u16, message: &[u8], catalog: &Catalog) -> Option<Event> {
    let all = fields(message)?;
    // The header's time, in milliseconds.
    // Some messages come without it, and are taken to be of now.
    let at = number(&all, 6)
        .filter(|ms| *ms >= 1000)
        .map(|ms| ms / 1000)
        .or_else(|| Some(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs()));
    let at = i64::try_from(at.unwrap_or(0)).unwrap_or(0);
    // Fields 3 and 6, when they are plain numbers, are the message's header (sequence and time).
    let body: Fields = all
        .into_iter()
        .filter(|(f, v)| !(matches!(f, 3 | 6) && matches!(v, Value::Number(_))))
        .collect();
    let only = |allowed: &[u64]| body.iter().all(|(f, _)| allowed.contains(f));
    let numbers: Vec<(u64, u64)> = body
        .iter()
        .filter_map(|(f, v)| match v {
            Value::Number(n) => Some((*f, *n)),
            _ => None,
        })
        .collect();
    let all_numbers = numbers.len() == body.len();

    if let Some(count) = realm_currency(&body, 0) {
        return Some(Event::Coins(Coins { count, at }));
    }
    if let Some(event) = craft(command_id, &body, at, catalog) {
        return Some(event);
    }
    if command_id == CMD_CRAFT_QUEUE {
        return queue(&body, 1, catalog).map(Event::Queue);
    }
    if command_id == CMD_CRAFT_CANCELLED
        && let Some(left) = queue(&body, 3, catalog)
    {
        return Some(Event::Queue(left));
    }
    // Other answers about crafting (to a start, for one) carry the whole queue too, and a
    // queue with something in it is known by its make-up.
    if let Some(found) = body.iter().find_map(|(field, _)| {
        queue(&body, *field, catalog).filter(|list| !list.is_empty())
    }) {
        return Some(Event::Queue(found));
    }
    if let Some(found) = pots(&body, at) {
        return Some(Event::Pots(found));
    }

    match body.as_slice() {
        // Claimed gifts, at login.
        [(7, Value::Bytes(list))]
            if known_list(list, |id| catalog.events.contains_key(&id)).is_some() =>
        {
            return known_list(list, |id| catalog.events.contains_key(&id)).map(Event::ClaimedList);
        }
        // Learned blueprints of furnishings, alone or with a flag beside them.
        [(7, Value::Bytes(list))] | [(7, Value::Bytes(list)), (8, Value::Number(_))] => {
            return known_list(list, |id| catalog.craftable.contains(&id))
                .map(Event::LearnedFurnishings);
        }
        // Learned blueprints of sets.
        [(1, Value::Bytes(list)), (5, Value::Number(1))] => {
            let ids = known_list(list, |id| catalog.sets.contains(&id))?;
            return (ids.len() >= 5).then_some(Event::LearnedSets(ids));
        }
        _ => {}
    }

    if all_numbers && body.len() == 2 {
        // A gift was claimed: who, and which.
        if only(&[2, 12]) {
            let avatar = small(number(&body, 2)?)?;
            let event = small(number(&body, 12)?)?;
            return (catalog.events.get(&event) == Some(&avatar)).then_some(Event::Claimed(event));
        }
        // An item was used.
        if only(&[4, 12]) {
            return Some(Event::Used {
                guid: number(&body, 4)?,
            });
        }
        // The answer to it: the item, and which one of the bag it was.
        if only(&[8, 13]) {
            let item = small(number(&body, 8)?)?;
            let blueprint = catalog.furnishing_blueprints.contains_key(&item)
                || catalog.set_blueprints.contains_key(&item);
            return (blueprint && number(&body, 13)? > u64::from(u32::MAX))
                .then_some(Event::Unlocked { item });
        }
    }

    // Everything that stands in the teapot, sent on the way in.
    if body.len() >= 3 && only(&[5]) {
        return placed(&body, catalog).map(Event::Placed);
    }

    // A purchase at the Realm Depot.
    if only(&[6, 11]) && number(&body, 11) == Some(REALM_DEPOT) {
        return purchase(&body);
    }

    // An area of the teapot, as it is saved.
    if only(&[2]) && body.len() == 1 {
        return layout(&body, catalog).map(Event::Layout);
    }
    None
}

/// The Realm Currency among the player's properties: an entry `{1: id, 2: {1: id, 4: amount}}`, at the
/// top of the message or one level down.  An amount of nothing is left out by the game.
fn realm_currency(list: &Fields, level: u32) -> Option<u32> {
    for (_, value) in list {
        let Value::Bytes(bytes) = value else {
            continue;
        };
        let Some(entry) = fields(bytes) else {
            continue;
        };
        if number(&entry, 1) == Some(REALM_CURRENCY_PROP)
            && let Some(inner) = part(&entry, 2)
            && number(&inner, 1) == Some(REALM_CURRENCY_PROP)
        {
            return small(number(&inner, 4).or_else(|| number(&inner, 2)).unwrap_or(0));
        }
        if level < 1
            && let Some(found) = realm_currency(&entry, level + 1)
        {
            return Some(found);
        }
    }
    None
}

fn craft(command_id: u16, body: &Fields, at: i64, catalog: &Catalog) -> Option<Event> {
    let known = |fields: &Fields, field| {
        small(number(fields, field)?).filter(|id| catalog.makes.contains_key(id))
    };
    match command_id {
        // Who helps (a character) and which recipe.
        CMD_CRAFT_START if body.len() == 2 && number(body, 1)? >= 10_000_000 => {
            Some(Event::CraftStarted { make_id: known(body, 11)?, at })
        }
        CMD_CRAFT_TAKE if body.len() <= 2 => {
            Some(Event::CraftTaken { make_ids: vec![known(body, 2)?] })
        }
        // One `5: {2: vials, 7: recipe, 14: place}` for each thing taken: a vial on one, or "claim all".
        CMD_CRAFT_VIAL if !body.is_empty() => {
            let make_ids = body
                .iter()
                .map(|(field, value)| match (field, value) {
                    (5, Value::Bytes(bytes)) => known(&fields(bytes)?, 7),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Event::CraftTaken { make_ids })
        }
        _ => None,
    }
}

/// The queue in the given field: `{13: [{2: seconds a friend took off, 4: crafter, 5: seconds,
/// 11: start, 12: recipe, 15: place in the queue}]}`, empty with nothing queued.
fn queue(body: &Fields, field: u64, catalog: &Catalog) -> Option<Vec<Craft>> {
    let slot = part(body, field)?;
    slot.iter()
        .map(|(field, value)| {
            let (13, Value::Bytes(bytes)) = (field, value) else {
                return None;
            };
            let entry = fields(bytes)?;
            let make_id = small(number(&entry, 12)?)?;
            Some(Craft {
                make_id,
                furnishing: catalog.make(make_id)?.0,
                started: i64::try_from(fixed(&entry, 11)?).ok()?,
                seconds: Some(small(number(&entry, 5)?)?),
                speedup: fixed(&entry, 2).and_then(small).unwrap_or(0),
            })
        })
        .collect()
}

/// `1: bounty, 11: jar`, each `{2: next step (all ones when full), 7: capacity, 11: amount}`.
fn pots(body: &Fields, at: i64) -> Option<Pots> {
    if body.len() != 2 {
        return None;
    }
    let pot = |field| {
        let entry = part(body, field)?;
        if entry.iter().any(|(f, _)| !matches!(f, 2 | 7 | 11)) {
            return None;
        }
        let next = fixed(&entry, 2)?;
        let max = small(number(&entry, 7)?).filter(|max| *max > 0)?;
        Some(Pot {
            amount: small(number(&entry, 11).unwrap_or(0))?,
            max,
            next: (next != u64::from(u32::MAX)).then_some(i64::try_from(next).ok()?),
        })
    };
    Some(Pots { bounty: pot(1)?, jar: pot(11)?, at })
}

fn placed(body: &Fields, catalog: &Catalog) -> Option<Vec<(u32, u32)>> {
    let mut out = Vec::with_capacity(body.len());
    for (_, value) in body {
        let Value::Bytes(bytes) = value else {
            return None;
        };
        let entry = fields(bytes)?;
        if entry.len() != 2 {
            return None;
        }
        let id = small(number(&entry, 1)?)?;
        let count = small(number(&entry, 2)?)?;
        if !catalog.furnishings.contains(&id) {
            return None;
        }
        out.push((id, count));
    }
    Some(out)
}

fn purchase(body: &Fields) -> Option<Event> {
    let shop = part(body, 6)?;
    // One thing bought; the list of the whole shop has many.
    if parts(&shop, 4).count() != 1 {
        return None;
    }
    let times = number(&shop, 9)?;
    let goods = part(&shop, 4)?;
    let got = part(&goods, 9)?;
    let item = small(number(&got, 1)?)?;
    let count = small(number(&got, 2)?.checked_mul(times)?)?;
    Some(Event::Bought { item, count })
}

fn layout(body: &Fields, catalog: &Catalog) -> Option<BTreeMap<u32, u32>> {
    let area = part(body, 2)?;
    number(&area, 14)?;
    let blocks = part(&area, 15)?;
    let mut out = BTreeMap::new();
    for bytes in parts(&blocks, 9) {
        let piece = fields(bytes)?;
        let id = small(number(&piece, 1)?)?;
        number(&piece, 8)?;
        if !catalog.furnishings.contains(&id) {
            return None;
        }
        *out.entry(id).or_insert(0) += 1;
    }
    (!out.is_empty()).then_some(out)
}

/// The rate that explains how the jar went from `old` to `new`.
fn grown(old: Pot, new: Pot) -> Option<u32> {
    let passed = new.next? - old.next?;
    if passed <= 0 || passed % 3600 != 0 {
        return None;
    }
    let gained = new.amount.checked_sub(old.amount)?;
    let steps = u32::try_from(passed / 3600).ok()?;
    let rate = gained / steps;
    (gained % steps == 0 && RATES.contains(&rate)).then_some(rate)
}

impl HomeKnown {
    /// Takes in what a message said.  `item_of` tells which item of the bag a guid is.
    /// Returns whether anything is new.
    pub fn apply(
        &mut self,
        event: &Event,
        catalog: &Catalog,
        item_of: impl Fn(u64) -> Option<u32>,
    ) -> bool {
        let before = self.clone();
        match event {
            Event::LearnedFurnishings(ids) => {
                self.learned_furnishings.extend(ids);
                self.has_furnishings |= ids.len() > 1;
            }
            Event::LearnedSets(ids) => {
                self.learned_sets.extend(ids);
                self.has_sets = true;
            }
            Event::ClaimedList(ids) => {
                self.claimed.extend(ids);
                self.has_claimed = true;
            }
            Event::Claimed(event) => {
                self.claimed.insert(*event);
            }
            Event::Placed(list) => {
                self.placed = list.iter().copied().collect();
                self.has_placed = true;
            }
            Event::Layout(area) => {
                // One area is told, not the whole teapot, so nothing is taken away.
                for (id, count) in area {
                    let placed = self.placed.entry(*id).or_insert(0);
                    *placed = (*placed).max(*count);
                }
            }
            Event::Bought { item, count } => {
                self.learn(*item, catalog);
                if catalog.furnishings.contains(item) {
                    *self.bought.entry(*item).or_insert(0) += count;
                }
            }
            Event::Used { guid } => {
                if let Some(item) = item_of(*guid) {
                    self.learn(item, catalog);
                }
            }
            Event::Unlocked { item } => self.learn(*item, catalog),
            Event::Coins(coins) => self.coins = Some(*coins),
            Event::CraftStarted { make_id, at } => {
                let craft = catalog.make(*make_id).map(|(furnishing, _)| Craft {
                    make_id: *make_id,
                    furnishing,
                    started: *at,
                    seconds: None,
                    speedup: 0,
                });
                // The same message again is not another craft.
                if let Some(craft) = craft.filter(|craft| !self.crafts.contains(craft)) {
                    self.crafts.push(craft);
                }
            }
            Event::Queue(list) => self.crafts.clone_from(list),
            Event::Pots(pots) => {
                if let Some(rate) = self.pots.and_then(|old| grown(old.jar, pots.jar)) {
                    // A claim in between can only make it look slower.
                    self.jar_rate = self.jar_rate.max(Some(rate));
                }
                self.pots = Some(*pots);
            }
            Event::CraftTaken { make_ids } => {
                for make_id in make_ids {
                    // The one that was started first is the one that is ready first.
                    let oldest = self
                        .crafts
                        .iter()
                        .enumerate()
                        .filter(|(_, craft)| craft.make_id == *make_id)
                        .min_by_key(|(_, craft)| craft.started)
                        .map(|(index, _)| index);
                    if let Some(index) = oldest {
                        self.crafts.remove(index);
                    }
                }
            }
        }
        *self != before
    }

    /// A blueprint item was bought or used.
    fn learn(&mut self, item: u32, catalog: &Catalog) {
        if let Some(set) = catalog.set_blueprints.get(&item) {
            self.learned_sets.insert(*set);
        }
        if let Some(furnishing) = catalog.furnishing_blueprints.get(&item) {
            self.learned_furnishings.insert(*furnishing);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number_field(field: u64, value: u64) -> Vec<u8> {
        let mut out = encode(field << 3);
        out.extend(encode(value));
        out
    }

    fn bytes_field(field: u64, value: &[u8]) -> Vec<u8> {
        let mut out = encode(field << 3 | 2);
        out.extend(encode(value.len() as u64));
        out.extend_from_slice(value);
        out
    }

    fn encode(mut value: u64) -> Vec<u8> {
        let mut out = Vec::new();
        while value >= 0x80 {
            out.push(value as u8 | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
        out
    }

    fn catalog() -> Catalog {
        Catalog::from_data(&serde_json::json!({
            "sets": [{"id": 103, "blueprint_item": 350103, "characters": [{"id": 10000097, "event": 9101}]}],
            "furnishings": [{"id": 361413, "craftable": true, "blueprint_item": 381413}, {"id": 360101, "craftable": false}],
            "makes": [[1332, 361413, 57600]],
        }))
    }

    fn with_header(mut body: Vec<u8>) -> Vec<u8> {
        let mut out = number_field(3, 5);
        out.extend(number_field(6, 1_798_631_550_825));
        out.append(&mut body);
        out
    }

    #[test]
    fn a_claim_is_read_only_from_the_right_character() {
        let claim =
            |avatar| with_header([number_field(2, avatar), number_field(12, 9101)].concat());
        assert_eq!(
            parse(0, &claim(10000097), &catalog()),
            Some(Event::Claimed(9101))
        );
        assert_eq!(parse(0, &claim(10000002), &catalog()), None);
    }

    #[test]
    fn a_blueprint_bought_is_learned() {
        let got = [number_field(1, 350103), number_field(2, 1)].concat();
        let goods = bytes_field(9, &got);
        let shop = [bytes_field(4, &goods), number_field(9, 1)].concat();
        let message = with_header([bytes_field(6, &shop), number_field(11, 1048)].concat());
        let event = parse(0, &message, &catalog()).unwrap();
        let mut known = HomeKnown::default();
        assert!(known.apply(&event, &catalog(), |_| None));
        assert!(known.learned_sets.contains(&103));
        assert!(!known.apply(&event, &catalog(), |_| None));
    }

    #[test]
    fn a_blueprint_used_from_the_bag_is_learned() {
        let message = with_header(
            [
                number_field(4, 3_312_167_843_966_913_094),
                number_field(12, 1),
            ]
            .concat(),
        );
        let event = parse(0, &message, &catalog()).unwrap();
        let mut known = HomeKnown::default();
        assert!(known.apply(&event, &catalog(), |_| Some(381413)));
        assert!(known.learned_furnishings.contains(&361413));
    }

    #[test]
    fn a_list_with_an_unknown_id_is_not_taken() {
        let message = with_header(bytes_field(7, &[encode(361413), encode(5)].concat()));
        assert_eq!(parse(0, &message, &catalog()), None);
    }

    #[test]
    fn the_queue_follows_what_is_started_and_taken() {
        let catalog = catalog();
        let start = with_header([number_field(1, 10000106), number_field(11, 1332)].concat());
        let event = parse(CMD_CRAFT_START, &start, &catalog).unwrap();
        let mut known = HomeKnown::default();
        assert!(known.apply(&event, &catalog, |_| None));
        assert!(!known.apply(&event, &catalog, |_| None));
        assert_eq!(known.crafts[0].started, 1_798_631_550);
        // Another command with the same make-up is not taken for it.
        assert_eq!(parse(1, &start, &catalog), None);
        let vial = [number_field(2, 1), number_field(7, 1332)].concat();
        let event = parse(CMD_CRAFT_VIAL, &with_header(bytes_field(5, &vial)), &catalog).unwrap();
        assert!(known.apply(&event, &catalog, |_| None));
        assert!(known.crafts.is_empty());
    }

    #[test]
    fn the_currency_on_hand_is_read_from_the_properties() {
        let value = [number_field(1, 10042), number_field(4, 73)].concat();
        let entry = [number_field(1, 10042), bytes_field(2, &value)].concat();
        let message = with_header(bytes_field(2, &entry));
        let expected = Coins { count: 73, at: 1_798_631_550 };
        assert_eq!(parse(0, &message, &catalog()), Some(Event::Coins(expected)));
    }

    fn fixed_field(field: u64, value: u32) -> Vec<u8> {
        let mut out = encode(field << 3 | 5);
        out.extend(value.to_le_bytes());
        out
    }

    fn pot_field(field: u64, next: u32, max: u64, amount: u64) -> Vec<u8> {
        let inner = [fixed_field(2, next), number_field(7, max), number_field(11, amount)].concat();
        bytes_field(field, &inner)
    }

    #[test]
    fn the_jar_grows_in_whole_hours() {
        let message = |next, amount| {
            with_header([pot_field(1, next, 500, 0), pot_field(11, next, 2400, amount)].concat())
        };
        let mut known = HomeKnown::default();
        let first = parse(0, &message(10_000, 0), &catalog()).unwrap();
        known.apply(&first, &catalog(), |_| None);
        let second = parse(0, &message(13_600, 30), &catalog()).unwrap();
        known.apply(&second, &catalog(), |_| None);
        assert_eq!(known.jar_rate, Some(30));
        let jar = known.pots.unwrap().jar;
        assert_eq!(jar.at(30, 13_599).amount, 30);
        assert_eq!(jar.at(30, 13_600).amount, 60);
        assert_eq!(jar.at(30, 17_199).amount, 60);
        assert_eq!(jar.full_at(30), Some(13_600 + 78 * 3600));
        assert_eq!(jar.at(30, 1_000_000).amount, 2400);
        assert_eq!(jar.at(30, 1_000_000).next, None);
    }

    #[test]
    fn the_queue_of_the_server_replaces_what_was_tracked() {
        let entry = [
            number_field(4, 10000106),
            number_field(5, 28800),
            fixed_field(11, 1_798_642_601),
            number_field(12, 1332),
        ]
        .concat();
        let message = with_header(bytes_field(1, &bytes_field(13, &entry)));
        let mut known = HomeKnown::default();
        let event = parse(CMD_CRAFT_QUEUE, &message, &catalog()).unwrap();
        assert!(known.apply(&event, &catalog(), |_| None));
        assert_eq!(known.crafts[0].seconds, Some(28800));
        let empty = with_header(bytes_field(1, &[]));
        let event = parse(CMD_CRAFT_QUEUE, &empty, &catalog()).unwrap();
        assert!(known.apply(&event, &catalog(), |_| None));
        assert!(known.crafts.is_empty());
    }

    #[test]
    fn claiming_all_takes_each_thing_once() {
        let one = |place: u64| bytes_field(5, &[number_field(7, 1332), number_field(14, place)].concat());
        let request = with_header([one(0), one(1)].concat());
        let event = parse(CMD_CRAFT_VIAL, &request, &catalog()).unwrap();
        assert_eq!(event, Event::CraftTaken { make_ids: vec![1332, 1332] });
        let craft = Craft { make_id: 1332, furnishing: 0, started: 0, seconds: None, speedup: 0 };
        let mut known = HomeKnown { crafts: vec![craft; 3], ..HomeKnown::default() };
        assert!(known.apply(&event, &catalog(), |_| None));
        assert_eq!(known.crafts.len(), 1);
    }

    #[test]
    fn the_answers_to_a_start_and_a_cancel_tell_the_queue() {
        let entry = [
            fixed_field(2, 14_400),
            number_field(5, 28800),
            fixed_field(11, 1_798_670_535),
            number_field(12, 1332),
        ]
        .concat();
        let slot = [bytes_field(13, &entry), bytes_field(13, &entry)].concat();
        let queued = |command, body: Vec<u8>| match parse(command, &with_header(body), &catalog()) {
            Some(Event::Queue(queue)) => queue,
            other => panic!("{other:?}"),
        };
        let started = queued(2877, bytes_field(10, &slot));
        assert_eq!(started.len(), 2);
        assert_eq!(started[0].speedup, 14_400);
        let cancelled = [number_field(1, 1332), bytes_field(3, &slot)].concat();
        assert_eq!(queued(CMD_CRAFT_CANCELLED, cancelled).len(), 2);
        let last = [number_field(1, 1332), bytes_field(3, &[])].concat();
        assert!(queued(CMD_CRAFT_CANCELLED, last).is_empty());
    }
}
