//! Those met in co-op: who was in a world with the own account, the characters they brought, and
//! what their profiles told when opened.  Nothing is asked of the server; this only keeps what the
//! game itself was sent.
//!
//! The messages are recognised by their make-up, not by command ids.
//!
//! Like `players`, this only needs `std`, `serde` and `serde_json`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::players::{Entry, Fields, Picture, Player, Shown, Value, body, entry, fields, is_uid, number, packed, parts, text};

/// Without a ping for this long, no one counts as being in the world any more.
const PING_SECS: i64 = 10;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Weapon {
    pub id: u32,
    pub level: u32,
    pub ascension: u32,
    pub refine: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Artifact {
    pub id: u32,
    /// 0 to 20.
    pub level: u32,
    /// The main stat and the substat rolls, which only a profile tells.
    pub main: u32,
    pub rolls: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Talent {
    pub skill: u32,
    pub level: u32,
    pub extra: u32,
}

/// A character as last seen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Character {
    pub avatar: u32,
    pub level: u32,
    pub depot: u32,
    pub constellation: u32,
    /// The game's fight properties.
    pub stats: BTreeMap<u32, f32>,
    pub weapon: Option<Weapon>,
    pub artifacts: Vec<Artifact>,
    pub talents: Vec<Talent>,
    /// Told by the character in a world, not by a profile.
    pub obtained: Option<i64>,
    /// Told by a profile, not by the character in a world.
    pub friendship: Option<u32>,
    /// Whether the stats are those of the profile rather than of the world.
    pub from_profile: bool,
    pub seen_at: i64,
}

/// What an opened profile tells.  What the player has not done is left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub at: i64,
    pub achievements: u32,
    /// Floor and chamber of the Abyss.
    pub abyss: Option<[u32; 2]>,
    pub abyss_stars: Option<u32>,
    pub theater_act: Option<u32>,
    pub stella: Option<u32>,
    pub arcana: Option<u32>,
    /// Difficulty and seconds of Stygian Onslaught.
    pub stygian: Option<[u32; 2]>,
    pub max_friendships: u32,
    pub details_shown: bool,
    /// Constellations can be left visible while the rest of the details are hidden.
    pub constellations_shown: bool,
    pub birthday: Option<[u32; 2]>,
    pub showcase: Vec<Shown>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Visitor {
    pub player: Player,
    pub first_seen: i64,
    pub last_seen: i64,
    /// How often the player turned up in the same world.
    pub visits: u32,
    pub requested_at: Option<i64>,
    pub profile: Option<Profile>,
    pub characters: BTreeMap<u32, Character>,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    /// Everyone in the world, the own account included.
    World(Vec<Entry>),
    /// Someone asking to join.
    Request(Entry),
    /// The ping of everyone in the world, in milliseconds.
    Pings(Vec<(u32, u32)>),
    /// Characters standing in the world: whose, and as which entity.
    Team(Vec<(u32, u32, Character)>),
    /// New values of some stats of an entity.
    Stats(u32, BTreeMap<u32, f32>),
    Profile { player: Box<Player>, profile: Box<Profile> },
    /// The characters shown on a profile.
    Details(u32, Vec<Character>),
}

fn world(body: &Fields) -> Option<Event> {
    if body.iter().any(|(field, _)| !matches!(field, 1 | 4 | 6 | 12)) {
        return None;
    }
    let entries: Vec<Entry> = parts(body, 4).map(entry).collect::<Option<_>>()?;
    let listed: BTreeSet<u32> = packed(body, 1).into_iter().collect();
    let told: BTreeSet<u32> = entries.iter().map(|e| e.player.uid).collect();
    (!entries.is_empty() && listed == told).then_some(Event::World(entries))
}

fn request(body: &Fields) -> Option<Event> {
    let [(1, Value::Bytes(inner)), (4, Value::Number(_))] = body.as_slice() else {
        return None;
    };
    entry(inner).map(Event::Request)
}

fn pings(body: &Fields) -> Option<Event> {
    if body.is_empty() || body.iter().any(|(field, _)| *field != 7) {
        return None;
    }
    let all: Vec<(u32, u32)> = parts(body, 7)
        .map(|bytes| {
            let list = fields(bytes)?;
            let plain = list.iter().all(|(f, v)| matches!(f, 5 | 12) && matches!(v, Value::Number(_)));
            let uid = number(&list, 12);
            (plain && is_uid(uid)).then(|| (uid, number(&list, 5)))
        })
        .collect::<Option<_>>()?;
    (all.len() == body.len()).then_some(Event::Pings(all))
}

/// The pairs of numbers in a repeated field: skill and level and the like.
fn pairs(list: &Fields, field: u64) -> Vec<(u32, u32)> {
    parts(list, field)
        .filter_map(fields)
        .map(|pair| (number(&pair, 1), number(&pair, 2)))
        .collect()
}

/// Fixed 32-bit numbers, by their ids.
fn stats(list: &Fields, field: u64) -> BTreeMap<u32, f32> {
    parts(list, field)
        .filter_map(fields)
        .filter_map(|pair| {
            let value = f32::from_bits(number(&pair, 2));
            (value.is_finite() && value != 0.0).then(|| (number(&pair, 1), value))
        })
        .collect()
}

/// The burst, skill and normal attack are told apart by how the game numbers what raises them.
fn talents(list: &Fields, levels: u64, extras: u64) -> Vec<Talent> {
    let extra = pairs(list, extras);
    let mut out: Vec<Talent> = pairs(list, levels)
        .into_iter()
        .map(|(skill, level)| Talent { skill, level, extra: 0 })
        .collect();
    // The raised groups are kept as entries without a level, to be matched with names later.
    out.extend(extra.into_iter().map(|(group, extra)| Talent { skill: group, level: 0, extra }));
    out
}

/// A character standing in a world.  `entity` is what surrounds it: level and stats.
fn team_member(entity: &Fields, avatar: &Fields) -> Option<(u32, u32, Character)> {
    let uid = number(avatar, 1);
    let id = number(avatar, 2);
    let guid = avatar.iter().any(|(f, v)| *f == 3 && matches!(v, Value::Number(n) if *n > u64::from(u32::MAX)));
    let depot = number(avatar, 6);
    if !is_uid(uid) || !(10_000_000..10_001_000).contains(&id) || !guid || depot == 0 {
        return None;
    }
    let stats = stats(entity, 6);
    if stats.is_empty() {
        return None;
    }
    let level = parts(entity, 5)
        .filter_map(fields)
        .find(|p| number(p, 1) == 4001)
        .and_then(|p| parts(&p, 2).next().and_then(fields))
        .map_or(0, |value| number(&value, 2));
    let weapon = parts(avatar, 8).next().and_then(fields).map(|w| Weapon {
        id: number(&w, 3),
        level: number(&w, 5),
        ascension: number(&w, 6),
        refine: pairs(&w, 8).first().map_or(1, |(_, rank)| rank + 1),
    });
    let artifacts = parts(avatar, 9)
        .filter_map(fields)
        .map(|a| Artifact { id: number(&a, 1), level: number(&a, 3).saturating_sub(1), ..Artifact::default() })
        .collect();
    let obtained = number(avatar, 18);
    Some((
        uid,
        number(entity, 2),
        Character {
            avatar: id,
            level,
            depot,
            constellation: u32::try_from(packed(avatar, 7).len()).unwrap_or(0),
            stats,
            weapon,
            artifacts,
            talents: talents(avatar, 13, 14),
            obtained: (obtained > 1_500_000_000).then_some(i64::from(obtained)),
            ..Character::default()
        },
    ))
}

/// Looks for characters of a world anywhere near the top of a message.
fn team(list: &Fields, depth: u32, out: &mut Vec<(u32, u32, Character)>) {
    if number(list, 1) == 1
        && let Some(avatar) = parts(list, 10).next().and_then(fields)
        && let Some(found) = team_member(list, &avatar)
    {
        out.push(found);
        return;
    }
    if depth == 0 {
        return;
    }
    for (_, value) in list {
        if let Value::Bytes(bytes) = value
            && bytes.len() > 100
            && let Some(inner) = fields(bytes)
        {
            team(&inner, depth - 1, out);
        }
    }
}

/// A change of stats only names the entity, so it only counts if that is a known character.
fn changes(body: &Fields) -> Option<Event> {
    let entity = number(body, 10);
    if entity == 0 || body.len() < 2 || body.iter().any(|(field, _)| !matches!(field, 6 | 10)) {
        return None;
    }
    // Zero counts here: a character who has fallen has no HP left.
    let values: BTreeMap<u32, f32> = parts(body, 6)
        .map(|bytes| {
            let pair = fields(bytes)?;
            let value = f32::from_bits(number(&pair, 2));
            (pair.iter().all(|(f, _)| matches!(f, 1 | 2)) && value.is_finite()).then(|| (number(&pair, 1), value))
        })
        .collect::<Option<_>>()?;
    (values.len() + 1 == body.len()).then_some(Event::Stats(entity, values))
}

/// A character as a profile shows it.
fn detail(bytes: &[u8]) -> Option<Character> {
    let list = fields(bytes)?;
    let id = number(&list, 1);
    let depot = number(&list, 5);
    let stats = stats(&list, 4);
    if !(10_000_000..10_001_000).contains(&id) || depot == 0 || stats.is_empty() {
        return None;
    }
    // Properties come with their value one level further in.
    let prop = |wanted: u32| {
        parts(&list, 2)
            .filter_map(fields)
            .find(|p| number(p, 1) == wanted)
            .and_then(|p| parts(&p, 2).next().and_then(fields))
            .map_or(0, |value| number(&value, 2))
    };
    let mut weapon = None;
    let mut artifacts = Vec::new();
    for equip in parts(&list, 10).filter_map(fields) {
        let item = number(&equip, 1);
        if let Some(a) = parts(&equip, 2).next().and_then(fields) {
            artifacts.push(Artifact {
                id: item,
                level: number(&a, 1).saturating_sub(1),
                main: number(&a, 4),
                rolls: packed(&a, 5),
            });
        } else if let Some(w) = parts(&equip, 3).next().and_then(fields) {
            weapon = Some(Weapon {
                id: item,
                level: number(&w, 1),
                ascension: number(&w, 3),
                refine: pairs(&w, 4).first().map_or(1, |(_, rank)| rank + 1),
            });
        }
    }
    Some(Character {
        avatar: id,
        level: prop(4001),
        depot,
        constellation: u32::try_from(packed(&list, 3).len()).unwrap_or(0),
        stats,
        weapon,
        artifacts,
        talents: talents(&list, 8, 9),
        friendship: parts(&list, 11).next().and_then(fields).map(|f| number(&f, 2)),
        from_profile: true,
        ..Character::default()
    })
}

fn details(body: &Fields) -> Option<Event> {
    let uid = number(body, 6);
    if !is_uid(uid) || body.len() < 2 || body.iter().any(|(field, _)| !matches!(field, 6 | 10)) {
        return None;
    }
    let characters: Vec<Character> = parts(body, 10).map(detail).collect::<Option<_>>()?;
    (characters.len() + 1 == body.len()).then_some(Event::Details(uid, characters))
}

fn profile(body: &Fields) -> Option<Event> {
    // A search by UID among friends adds a number of its own (7) next to the profile.
    let ([(6, Value::Bytes(bytes))] | [(6, Value::Bytes(bytes)), (7, Value::Number(_))]) = body.as_slice() else {
        return None;
    };
    let list = fields(bytes)?;
    let some = |field: u64| list.iter().any(|(f, _)| *f == field).then(|| number(&list, field));
    let player = Player {
        uid: number(&list, 1),
        name: text(&list, 2),
        ar: number(&list, 3),
        signature: text(&list, 5),
        wl: number(&list, 7),
        namecard: number(&list, 14),
        picture: parts(&list, 25).next().and_then(fields).map_or_else(Picture::default, |p| Picture {
            avatar: number(&p, 1),
            costume: number(&p, 2),
            id: number(&p, 3),
        }),
        ..Player::default()
    };
    if !is_uid(player.uid) || player.name.is_empty() || !(1..=60).contains(&player.ar) || player.namecard <= 200_000 {
        return None;
    }
    let birthday = parts(&list, 6).next().and_then(fields).map(|b| [number(&b, 1), number(&b, 2)]);
    let showcase = parts(&list, 22)
        .filter_map(fields)
        .map(|c| Shown { avatar: number(&c, 1), level: number(&c, 2), constellation: number(&c, 4) })
        .collect();
    let showcase: Vec<Shown> = showcase;
    let details_shown = number(&list, 21) == 1;
    // Field 11 goes by the few profiles seen; a constellation in the showcase settles it anyway.
    let constellations_shown = details_shown || number(&list, 11) == 1 || showcase.iter().any(|c| c.constellation > 0);
    let profile = Profile {
        at: 0,
        achievements: number(&list, 18),
        abyss: some(19).map(|floor| [floor, number(&list, 20)]),
        abyss_stars: some(35),
        theater_act: some(27),
        stella: some(32),
        arcana: some(33),
        stygian: some(37).map(|difficulty| [difficulty, number(&list, 38)]),
        max_friendships: number(&list, 34),
        details_shown,
        constellations_shown,
        birthday: birthday.filter(|[m, d]| (1..=12).contains(m) && (1..=31).contains(d)),
        showcase,
    };
    Some(Event::Profile { player: Box::new(player), profile: Box::new(profile) })
}

/// The player and what is told of them, if a message is an opened profile.
pub fn parse_profile(message: &[u8]) -> Option<(Player, Profile)> {
    match profile(&body(message)?)? {
        Event::Profile { player, profile } => Some((*player, *profile)),
        _ => None,
    }
}

/// What a message from the server tells about co-op, if anything.
pub fn parse(message: &[u8]) -> Option<Event> {
    let body = body(message)?;
    if let Some(event) = pings(&body)
        .or_else(|| world(&body))
        .or_else(|| request(&body))
        .or_else(|| profile(&body))
        .or_else(|| details(&body))
        .or_else(|| changes(&body))
    {
        return Some(event);
    }
    let mut found = Vec::new();
    team(&fields(message)?, 3, &mut found);
    (!found.is_empty()).then_some(Event::Team(found))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub visitors: BTreeMap<u32, Visitor>,
}

/// What only matters while the game runs.
#[derive(Clone, Debug, Default)]
pub struct Live {
    /// Who the last list of the world named.
    listed: BTreeSet<u32>,
    pings: BTreeMap<u32, u32>,
    pinged_at: i64,
    /// Whose character each entity of the world is.
    entities: BTreeMap<u32, (u32, u32)>,
}

impl Live {
    /// The ping of everyone in the world now.
    pub fn pings(&self, now: i64) -> BTreeMap<u32, u32> {
        if now - self.pinged_at <= PING_SECS { self.pings.clone() } else { BTreeMap::new() }
    }
}

/// Adds what is newly known of a character to what was known.  Says whether anything differs.
fn merge(known: &mut BTreeMap<u32, Character>, mut new: Character, now: i64) -> bool {
    let Some(old) = known.get(&new.avatar) else {
        new.seen_at = now;
        known.insert(new.avatar, new);
        return true;
    };
    new.obtained = new.obtained.or(old.obtained);
    new.friendship = new.friendship.or(old.friendship);
    for artifact in &mut new.artifacts {
        if artifact.main == 0
            && let Some(same) = old.artifacts.iter().find(|a| a.id == artifact.id && a.level == artifact.level)
        {
            artifact.main = same.main;
            artifact.rolls.clone_from(&same.rolls);
        }
    }
    new.seen_at = old.seen_at;
    let changed = new != *old;
    new.seen_at = now;
    known.insert(new.avatar, new);
    changed
}

/// Takes over what a list or a request says of a player, keeping what only a profile said.
fn seen(visitor: &mut Visitor, player: Player, now: i64) {
    visitor.player = player;
    if visitor.first_seen == 0 {
        visitor.first_seen = now;
    }
    visitor.last_seen = now;
}

impl Book {
    /// Takes in an event.  Says whether the book needs writing down.
    pub fn apply(&mut self, live: &mut Live, event: Event, own: Option<u32>, now: i64) -> bool {
        let others = |uid: u32| Some(uid) != own;
        match event {
            Event::Pings(pings) => {
                for (uid, _) in &pings {
                    if let Some(visitor) = self.visitors.get_mut(uid) {
                        visitor.last_seen = now;
                    }
                }
                live.pings = pings.into_iter().collect();
                live.pinged_at = now;
                false
            }
            Event::World(entries) => {
                let listed: BTreeSet<u32> = entries.iter().map(|e| e.player.uid).collect();
                for gone in live.listed.difference(&listed) {
                    if let Some(visitor) = self.visitors.get_mut(gone) {
                        visitor.last_seen = now;
                    }
                }
                for Entry { player, .. } in entries.into_iter().filter(|e| others(e.player.uid)) {
                    let uid = player.uid;
                    let visitor = self.visitors.entry(uid).or_default();
                    seen(visitor, player, now);
                    if !live.listed.contains(&uid) {
                        visitor.visits += 1;
                    }
                }
                live.listed = listed;
                true
            }
            Event::Request(Entry { player, .. }) => {
                if !others(player.uid) {
                    return false;
                }
                let visitor = self.visitors.entry(player.uid).or_default();
                seen(visitor, player, now);
                visitor.requested_at = Some(now);
                true
            }
            Event::Team(members) => {
                let mut changed = false;
                for (uid, entity, character) in members.into_iter().filter(|(uid, ..)| others(*uid)) {
                    live.entities.insert(entity, (uid, character.avatar));
                    let visitor = self.visitors.entry(uid).or_default();
                    if visitor.first_seen == 0 {
                        visitor.player.uid = uid;
                        visitor.first_seen = now;
                    }
                    visitor.last_seen = now;
                    changed |= merge(&mut visitor.characters, character, now);
                }
                changed
            }
            // Written down with whatever comes next: these arrive too often for more.
            Event::Stats(entity, values) => {
                if let Some((uid, avatar)) = live.entities.get(&entity)
                    && let Some(visitor) = self.visitors.get_mut(uid)
                    && let Some(character) = visitor.characters.get_mut(avatar)
                {
                    character.stats.extend(values);
                    character.seen_at = now;
                }
                false
            }
            // Profiles and their characters are only kept for those met in co-op.
            Event::Profile { player, mut profile } => {
                let Some(visitor) = self.visitors.get_mut(&player.uid) else {
                    return false;
                };
                profile.at = now;
                visitor.player.name = player.name;
                visitor.player.signature = player.signature;
                visitor.player.ar = player.ar;
                visitor.player.wl = player.wl;
                visitor.player.namecard = player.namecard;
                visitor.profile = Some(*profile);
                true
            }
            Event::Details(uid, characters) => {
                let Some(visitor) = self.visitors.get_mut(&uid) else {
                    return false;
                };
                let mut changed = false;
                for character in characters {
                    changed |= merge(&mut visitor.characters, character, now);
                }
                changed
            }
        }
    }
}

struct State {
    book: Book,
    live: Live,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with_state<R>(path: &Path, f: impl FnOnce(&mut State) -> R) -> R {
    let mut guard = STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let state = guard.get_or_insert_with(|| {
        let book = match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                // Kept aside rather than written over.
                let _ = std::fs::rename(path, path.with_extension("bad"));
                Book::default()
            }),
            Err(_) => Book::default(),
        };
        State { book, live: Live::default() }
    });
    f(state)
}

fn save(path: &Path, book: &Book) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = path.with_extension("tmp");
    std::fs::write(&part, serde_json::to_vec(book)?)?;
    std::fs::rename(part, path)
}

pub fn record(path: &Path, event: Event, own: Option<u32>, now: i64) -> std::io::Result<()> {
    with_state(path, |state| {
        if state.book.apply(&mut state.live, event, own, now) { save(path, &state.book) } else { Ok(()) }
    })
}

/// Everyone met, those in the world first and then the latest, with the pings of those there.
pub fn listing(path: &Path, now: i64) -> (Vec<Visitor>, BTreeMap<u32, u32>) {
    with_state(path, |state| {
        let pings = state.live.pings(now);
        let mut all: Vec<Visitor> = state.book.visitors.values().cloned().collect();
        all.sort_by_key(|v| (!pings.contains_key(&v.player.uid), std::cmp::Reverse(v.last_seen), v.player.uid));
        (all, pings)
    })
}

/// The pings, and current and maximum HP by player and character, of those in the world.
pub fn live(path: &Path, now: i64) -> (BTreeMap<u32, u32>, BTreeMap<String, [f32; 2]>) {
    with_state(path, |state| {
        let pings = state.live.pings(now);
        let health = state
            .live
            .entities
            .values()
            .filter(|(uid, _)| pings.contains_key(uid))
            .filter_map(|(uid, avatar)| {
                let stats = &state.book.visitors.get(uid)?.characters.get(avatar)?.stats;
                let current = stats.get(&1010).copied().unwrap_or(0.0);
                Some((format!("{uid}:{avatar}"), [current, *stats.get(&2000)?]))
            })
            .collect();
        (pings, health)
    })
}

/// Forgets those named.  One who is still in the world is taken down again.
pub fn remove(path: &Path, uids: &[u32]) -> std::io::Result<()> {
    with_state(path, |state| {
        state.book.visitors.retain(|uid, _| !uids.contains(uid));
        save(path, &state.book)
    })
}

pub fn clear(path: &Path) -> std::io::Result<()> {
    with_state(path, |state| {
        state.book.visitors.clear();
        save(path, &state.book)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(out: &mut Vec<u8>, mut value: u64) {
        while value >= 0x80 {
            out.push(value as u8 | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }

    fn num(field: u64, value: u64) -> Vec<u8> {
        let mut out = Vec::new();
        put(&mut out, field << 3);
        put(&mut out, value);
        out
    }

    fn msg(field: u64, inner: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        put(&mut out, field << 3 | 2);
        put(&mut out, inner.len() as u64);
        out.extend_from_slice(inner);
        out
    }

    fn player(uid: u64, name: &str) -> Vec<u8> {
        [num(1, uid), msg(2, name.as_bytes()), num(3, 55), num(7, 8)].concat()
    }

    fn world_of(players: &[(u64, &str)]) -> Vec<u8> {
        let mut uids = Vec::new();
        players.iter().for_each(|(uid, _)| put(&mut uids, *uid));
        let entries: Vec<u8> = players.iter().flat_map(|(uid, name)| msg(4, &player(*uid, name))).collect();
        [msg(1, &uids), entries].concat()
    }

    #[test]
    fn visits_are_counted_and_the_own_account_left_out() {
        let (mut book, mut live) = (Book::default(), Live::default());
        let together = world_of(&[(771_174_171, "me"), (710_274_827, "alt")]);
        let alone = world_of(&[(771_174_171, "me")]);
        for (at, message) in [&together, &together, &alone, &together].into_iter().enumerate() {
            book.apply(&mut live, parse(message).unwrap(), Some(771_174_171), at as i64);
        }
        assert_eq!(book.visitors.len(), 1);
        assert_eq!(book.visitors[&710_274_827].visits, 2);
    }

    #[test]
    fn pings_lapse() {
        let message = msg(7, &[num(5, 37), num(12, 771_174_171)].concat());
        let (mut book, mut live) = (Book::default(), Live::default());
        book.apply(&mut live, parse(&message).unwrap(), None, 100);
        assert_eq!(live.pings(105).get(&771_174_171), Some(&37));
        assert!(live.pings(100 + PING_SECS + 1).is_empty());
    }

    #[test]
    fn a_profile_with_hidden_details_adds_no_characters() {
        let (mut book, mut live) = (Book::default(), Live::default());
        book.apply(&mut live, parse(&world_of(&[(710_274_827, "alt")])).unwrap(), None, 1);
        let shown = msg(22, &[num(1, 10_000_030), num(2, 90)].concat());
        let detail = [num(1, 710_274_827), msg(2, b"alt"), num(3, 55), num(14, 210_005), num(18, 12), shown].concat();
        book.apply(&mut live, parse(&msg(6, &detail)).unwrap(), None, 2);
        let visitor = &book.visitors[&710_274_827];
        let profile = visitor.profile.as_ref().unwrap();
        assert!(!profile.details_shown && !profile.constellations_shown && profile.abyss.is_none());
        assert_eq!(profile.showcase.len(), 1);
        assert!(visitor.characters.is_empty());
    }

    #[test]
    fn stat_changes_reach_the_character_they_name() {
        let (mut book, mut live) = (Book::default(), Live::default());
        book.apply(&mut live, parse(&world_of(&[(710_274_827, "alt")])).unwrap(), None, 1);
        let character = Character { avatar: 10_000_032, stats: BTreeMap::from([(1010, 500.0)]), ..Character::default() };
        book.apply(&mut live, Event::Team(vec![(710_274_827, 134_219_434, character)]), None, 2);
        let mut value = Vec::new();
        put(&mut value, 2 << 3 | 5);
        value.extend_from_slice(&250.0f32.to_le_bytes());
        let change = [msg(6, &[num(1, 1010), value].concat()), num(10, 134_219_434)].concat();
        assert!(!book.apply(&mut live, parse(&change).unwrap(), None, 3));
        assert_eq!(book.visitors[&710_274_827].characters[&10_000_032].stats[&1010], 250.0);
    }
}
