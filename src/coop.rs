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
    /// The game's own number of this very character, which a change of equipment names.
    pub guid: u64,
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    /// When the mark lapses; none stays until taken off.
    pub until: Option<i64>,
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
    /// Set by hand to keep track of someone.
    pub mark: Option<Mark>,
    pub profile: Option<Profile>,
    pub characters: BTreeMap<u32, Character>,
}

#[derive(Debug, PartialEq)]
pub enum Event {
    /// Everyone in the world, the own account included.
    World(Vec<Entry>),
    /// New details of some of those in the world, such as a rank just reached.
    Update(Vec<Entry>),
    /// Someone asking to join.
    Request(Entry),
    /// The ping of everyone in the world, in milliseconds.
    Pings(Vec<(u32, u32)>),
    /// Characters standing in the world: whose, and as which entity.
    Team(Vec<(u32, u32, Character)>),
    /// Everyone's characters taking part, all of them at once.
    Party(Vec<(u32, u32, Character)>),
    /// Characters picked for a challenge (Stygian Onslaught or a domain), whose they are.  They are told
    /// with their stats but without their gear, and need never appear in the world.
    Lineup(Vec<(u32, Character)>),
    /// New values of some stats of an entity.
    Stats(u32, BTreeMap<u32, f32>),
    /// Something put on or taken off a character, named by the character's guid.
    Equip { guid: u64, gear: Gear },
    Profile { player: Box<Player>, profile: Box<Profile> },
    /// The characters shown on a profile.
    Details(u32, Vec<Character>),
}

/// What one slot of a character now holds.
#[derive(Debug, PartialEq)]
pub enum Gear {
    Weapon(Option<Weapon>),
    /// Flower, plume, sands, goblet and circlet are 1 to 5.
    Artifact(u32, Option<Artifact>),
}

/// The slot an artifact goes in, which its id tells.
fn slot(id: u32) -> u32 {
    match id / 10 % 10 {
        4 => 1,
        2 => 2,
        5 => 3,
        1 => 4,
        3 => 5,
        _ => 0,
    }
}

fn weapon(w: &Fields) -> Weapon {
    Weapon {
        id: number(w, 3),
        level: number(w, 5),
        ascension: number(w, 6),
        refine: pairs(w, 8).first().map_or(1, |(_, rank)| rank + 1),
    }
}

fn artifact(a: &Fields) -> Artifact {
    Artifact { id: number(a, 1), level: number(a, 3).saturating_sub(1), ..Artifact::default() }
}

/// A change of equipment: whose (14), which slot (15), and what is in it now (10 an
/// artifact, 13 a weapon), neither if the slot was emptied.
fn equip(body: &Fields) -> Option<Event> {
    if body.iter().any(|(field, _)| !matches!(field, 5 | 10 | 13 | 14 | 15)) {
        return None;
    }
    let guid = body.iter().find_map(|(f, v)| match v {
        Value::Number(n) if *f == 14 && *n > u64::from(u32::MAX) => Some(*n),
        _ => None,
    })?;
    let detail = |field| parts(body, field).next().and_then(fields);
    let filled = body.iter().any(|(field, _)| *field == 5);
    let gear = match number(body, 15) {
        6 => match detail(13) {
            Some(w) => Gear::Weapon(Some(weapon(&w))),
            None if !filled => Gear::Weapon(None),
            None => return None,
        },
        at @ 1..=5 => match detail(10) {
            Some(a) => Gear::Artifact(at, Some(artifact(&a))),
            None if !filled => Gear::Artifact(at, None),
            None => return None,
        },
        _ => return None,
    };
    Some(Event::Equip { guid, gear })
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
    // The number after the player is left out when it is zero.
    let ([(1, Value::Bytes(inner))] | [(1, Value::Bytes(inner)), (4, Value::Number(_))]) = body.as_slice() else {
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
    let guid = avatar.iter().find_map(|(f, v)| match v {
        Value::Number(n) if *f == 3 && *n > u64::from(u32::MAX) => Some(*n),
        _ => None,
    })?;
    let depot = number(avatar, 6);
    if !is_uid(uid) || !(10_000_000..10_001_000).contains(&id) || depot == 0 {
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
    let weapon = parts(avatar, 8).next().and_then(fields).map(|w| weapon(&w));
    let artifacts = parts(avatar, 9).filter_map(fields).map(|a| artifact(&a)).collect();
    let obtained = number(avatar, 18);
    Some((
        uid,
        number(entity, 2),
        Character {
            avatar: id,
            guid,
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

/// One pick of a lineup: its guid (1), which character (2) and everything about it (3).
fn picked(bytes: &[u8]) -> Option<Character> {
    let list = fields(bytes)?;
    let info = parts(&list, 3).next().and_then(fields)?;
    avatar(number(&list, 2), large(&list, 1)?, &info)
}

/// A number too large to be anything but a guid.
fn large(list: &Fields, field: u64) -> Option<u64> {
    list.iter().find_map(|(f, v)| match v {
        Value::Number(n) if *f == field && *n > u64::from(u32::MAX) => Some(*n),
        _ => None,
    })
}

/// A character as the game tells its own: id (1), guid (2), level (3), stats (7), depot (11)...
fn avatar(id: u32, guid: u64, info: &Fields) -> Option<Character> {
    let depot = number(info, 11);
    let stats = stats(info, 7);
    if !(10_000_000..10_001_000).contains(&id) || number(info, 1) != id || depot == 0 || stats.is_empty() {
        return None;
    }
    let level = parts(info, 3)
        .filter_map(fields)
        .find(|p| number(p, 1) == 4001)
        .and_then(|p| parts(&p, 2).next().and_then(fields))
        .map_or(0, |value| number(&value, 2));
    let obtained = number(info, 23);
    Some(Character {
        avatar: id,
        guid,
        level,
        depot,
        constellation: u32::try_from(packed(info, 6).len()).unwrap_or(0),
        stats,
        talents: talents(info, 15, 17),
        obtained: (obtained > 1_500_000_000).then_some(i64::from(obtained)),
        ..Character::default()
    })
}

/// The team screen of a domain in co-op: a slot each (13), with whose it is (5) and the
/// character in it (6), if any.
fn slots(body: &Fields) -> Option<Event> {
    if body.iter().any(|(field, _)| !matches!(field, 1 | 2 | 8 | 11 | 13)) {
        return None;
    }
    let mut found = Vec::new();
    for bytes in parts(body, 13) {
        let slot = fields(bytes)?;
        let uid = number(&slot, 5);
        if !is_uid(uid) {
            return None;
        }
        if let Some(info) = parts(&slot, 6).next().and_then(fields)
            && let Some(guid) = large(&info, 2)
            && let Some(character) = avatar(number(&info, 1), guid, &info)
        {
            found.push((uid, character));
        }
    }
    (!found.is_empty()).then_some(Event::Lineup(found))
}

/// The lineups of a challenge: for each player their UID (1) and their picks (2, each 1).
fn lineup(body: &Fields) -> Option<Event> {
    let mut found: Vec<(u32, Character)> = Vec::new();
    for (_, value) in body {
        let Value::Bytes(bytes) = value else { continue };
        if bytes.len() < 100 {
            continue;
        }
        let Some(player) = fields(bytes) else { continue };
        let uid = number(&player, 1);
        if !is_uid(uid) {
            continue;
        }
        for team in parts(&player, 2).filter_map(fields) {
            for pick in parts(&team, 1).filter_map(picked) {
                if !found.iter().any(|(of, c)| *of == uid && c.avatar == pick.avatar) {
                    found.push((uid, pick));
                }
            }
        }
    }
    (!found.is_empty()).then_some(Event::Lineup(found))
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
        .or_else(|| crate::players::parse_update(message).map(Event::Update))
        .or_else(|| request(&body))
        .or_else(|| profile(&body))
        .or_else(|| details(&body))
        .or_else(|| changes(&body))
        .or_else(|| equip(&body))
        .or_else(|| lineup(&body))
        .or_else(|| slots(&body))
    {
        return Some(event);
    }
    let mut found = Vec::new();
    team(&fields(message)?, 3, &mut found);
    // The list of the whole party holds its members (10) and at most a flag (13).
    let whole = body.iter().all(|(field, _)| matches!(field, 10 | 13));
    (!found.is_empty()).then(|| if whole { Event::Party(found) } else { Event::Team(found) })
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub visitors: BTreeMap<u32, Visitor>,
}

/// A character of someone's party, the own account's included.
#[derive(Clone, Debug, Default)]
pub struct Member {
    pub uid: u32,
    entity: u32,
    pub avatar: u32,
    stats: BTreeMap<u32, f32>,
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
    party: Vec<Member>,
    /// Goes up whenever something on screen is out of date, HP and energy aside.
    revision: u64,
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
    if new.guid == 0 {
        new.guid = old.guid;
    }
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
    /// Marks someone, for `minutes` or for good, or takes the mark off.
    pub fn mark(&mut self, uid: u32, on: bool, minutes: Option<u32>, now: i64) {
        if let Some(visitor) = self.visitors.get_mut(&uid) {
            visitor.mark = on.then(|| Mark { until: minutes.map(|minutes| now + i64::from(minutes) * 60) });
        }
    }

    /// Takes off the marks whose time is up.
    fn lapse_marks(&mut self, now: i64) {
        for visitor in self.visitors.values_mut() {
            if visitor.mark.and_then(|mark| mark.until).is_some_and(|until| until <= now) {
                visitor.mark = None;
            }
        }
    }

    /// Takes in an event.  Says whether the book needs writing down.
    pub fn apply(&mut self, live: &mut Live, event: Event, own: Option<u32>, now: i64) -> bool {
        let others = |uid: u32| Some(uid) != own;
        match event {
            Event::Party(members) => {
                live.party = members
                    .iter()
                    .map(|(uid, entity, c)| Member {
                        uid: *uid,
                        entity: *entity,
                        avatar: c.avatar,
                        stats: c.stats.clone(),
                    })
                    .collect();
                self.apply(live, Event::Team(members), own, now)
            }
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
            Event::Update(entries) => {
                let mut changed = false;
                for Entry { player, .. } in entries.into_iter().filter(|e| others(e.player.uid)) {
                    if let Some(visitor) = self.visitors.get_mut(&player.uid) {
                        visitor.last_seen = now;
                        changed |= visitor.player.update(&player);
                    }
                }
                live.revision += u64::from(changed);
                changed
            }
            Event::Request(Entry { player, .. }) => {
                if !others(player.uid) {
                    return false;
                }
                let visitor = self.visitors.entry(player.uid).or_default();
                // Asking is not being there: when they were seen stays as it was.
                visitor.player = player;
                visitor.requested_at = Some(now);
                true
            }
            Event::Team(members) => {
                let mut changed = false;
                for (_, entity, character) in &members {
                    if let Some(member) = live.party.iter_mut().find(|m| m.entity == *entity && m.avatar == character.avatar) {
                        member.stats.clone_from(&character.stats);
                    }
                }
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
                live.revision += u64::from(changed);
                changed
            }
            Event::Lineup(picks) => {
                let mut changed = false;
                for (uid, mut character) in picks.into_iter().filter(|(uid, _)| others(*uid)) {
                    let Some(visitor) = self.visitors.get_mut(&uid) else { continue };
                    // What a lineup leaves out is kept from what was seen before.
                    if let Some(old) = visitor.characters.get(&character.avatar) {
                        character.weapon.clone_from(&old.weapon);
                        character.artifacts.clone_from(&old.artifacts);
                        if character.talents.is_empty() {
                            character.talents.clone_from(&old.talents);
                        }
                    }
                    changed |= merge(&mut visitor.characters, character, now);
                }
                live.revision += u64::from(changed);
                changed
            }
            // Written down with whatever comes next: these arrive too often for more.
            Event::Stats(entity, values) => {
                if let Some(member) = live.party.iter_mut().find(|m| m.entity == entity) {
                    member.stats.extend(values.iter().map(|(id, value)| (*id, *value)));
                }
                if let Some((uid, avatar)) = live.entities.get(&entity)
                    && let Some(visitor) = self.visitors.get_mut(uid)
                    && let Some(character) = visitor.characters.get_mut(avatar)
                {
                    // HP and energy are drawn on their own, many times a fight.
                    let shown = values.iter().any(|(id, value)| !(1000..1100).contains(id) && character.stats.get(id) != Some(value));
                    live.revision += u64::from(shown);
                    character.stats.extend(values);
                    character.seen_at = now;
                }
                false
            }
            Event::Equip { guid, gear } => {
                // A guid begins with the UID of whose it is.
                let uid = u32::try_from(guid >> 32).unwrap_or(0);
                let Some(character) = self
                    .visitors
                    .get_mut(&uid)
                    .filter(|_| others(uid))
                    .and_then(|v| v.characters.values_mut().find(|c| c.guid == guid))
                else {
                    return false;
                };
                let old = (character.weapon.clone(), character.artifacts.clone());
                match gear {
                    Gear::Weapon(weapon) => character.weapon = weapon,
                    Gear::Artifact(at, mut new) => {
                        if let Some(new) = &mut new
                            && let Some(same) = character.artifacts.iter().find(|a| a.id == new.id && a.level == new.level)
                        {
                            *new = same.clone();
                        }
                        character.artifacts.retain(|a| slot(a.id) != at);
                        character.artifacts.extend(new);
                        character.artifacts.sort_by_key(|a| slot(a.id));
                    }
                }
                character.seen_at = now;
                let changed = old != (character.weapon.clone(), character.artifacts.clone());
                live.revision += u64::from(changed);
                changed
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
        state.book.lapse_marks(now);
        let mut all: Vec<Visitor> = state.book.visitors.values().cloned().collect();
        all.sort_by_key(|v| {
            let latest = v.last_seen.max(v.requested_at.unwrap_or(0));
            (!pings.contains_key(&v.player.uid), std::cmp::Reverse(latest), v.player.uid)
        });
        (all, pings)
    })
}

/// Current and most energy; the most is none for one without a burst bar.
pub fn energy(stats: &BTreeMap<u32, f32>) -> (f32, f32) {
    let get = |id: u32| stats.get(&id).copied().unwrap_or(0.0);
    // The most energy is under 70 to 76 by element, what there is of it under 1000 to 1006.  A
    // gauge of a character's own, such as Mavuika's Fighting Spirit, is 77 and 1007.
    (0..8).find(|e| get(70 + e) > 0.0).map_or((0.0, 0.0), |e| (get(1000 + e), get(70 + e)))
}

impl Member {
    pub fn energy(&self) -> (f32, f32) {
        energy(&self.stats)
    }

    /// How much a burst takes: all of it, except for a gauge that names a smaller amount (78).
    pub fn ready_at(&self) -> f32 {
        let most = self.energy().1;
        let own_gauge = self.stats.get(&77).is_some_and(|value| *value == most);
        self.stats.get(&78).copied().filter(|need| own_gauge && *need > 0.0).unwrap_or(most)
    }
}

/// The names of those met, and everyone's characters taking part now.
pub fn party(path: &Path) -> (BTreeMap<u32, String>, Vec<Member>) {
    with_state(path, |state| {
        let names = state
            .live
            .party
            .iter()
            .filter_map(|m| Some((m.uid, state.book.visitors.get(&m.uid)?.player.name.clone())))
            .collect();
        (names, state.live.party.clone())
    })
}

/// Current and maximum HP, then current and maximum energy.
fn vitals(stats: &BTreeMap<u32, f32>) -> Option<[f32; 4]> {
    let get = |id: u32| stats.get(&id).copied().unwrap_or(0.0);
    let (energy, most) = energy(stats);
    Some([get(1010), *stats.get(&2000)?, energy, most])
}

/// What of those in the world changes all the time.
#[derive(Default)]
pub struct Now {
    pub pings: BTreeMap<u32, u32>,
    /// HP and energy by player and character.
    pub vitals: BTreeMap<String, [f32; 4]>,
    pub revision: u64,
}

pub fn live(path: &Path, now: i64) -> Now {
    with_state(path, |state| {
        let pings = state.live.pings(now);
        let vitals = state
            .live
            .entities
            .values()
            .filter(|(uid, _)| pings.contains_key(uid))
            .filter_map(|(uid, avatar)| {
                let stats = &state.book.visitors.get(uid)?.characters.get(avatar)?.stats;
                Some((format!("{uid}:{avatar}"), vitals(stats)?))
            })
            .collect();
        Now { pings, vitals, revision: state.live.revision }
    })
}

/// Forgets those named.  One who is still in the world is taken down again.
pub fn remove(path: &Path, uids: &[u32]) -> std::io::Result<()> {
    with_state(path, |state| {
        state.book.visitors.retain(|uid, _| !uids.contains(uid));
        save(path, &state.book)
    })
}

pub fn mark(path: &Path, uid: u32, on: bool, minutes: Option<u32>, now: i64) -> std::io::Result<()> {
    with_state(path, |state| {
        state.book.mark(uid, on, minutes, now);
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

    #[test]
    fn a_change_of_equipment_reaches_the_character_it_names() {
        let (mut book, mut live) = (Book::default(), Live::default());
        book.apply(&mut live, parse(&world_of(&[(710_274_827, "alt")])).unwrap(), None, 1);
        let guid = (710_274_827_u64 << 32) | 7;
        let flower = Artifact { id: 89_544, level: 20, ..Artifact::default() };
        let character = Character { avatar: 10_000_067, guid, artifacts: vec![flower], ..Character::default() };
        book.apply(&mut live, Event::Team(vec![(710_274_827, 1, character)]), None, 2);
        let circlet = [num(1, 75_533), num(3, 21)].concat();
        let put_on = [num(3, 75_533), num(5, 9 << 32), msg(10, &circlet), num(14, guid), num(15, 5)].concat();
        assert!(book.apply(&mut live, parse(&put_on).unwrap(), None, 3));
        let ids = |book: &Book| book.visitors[&710_274_827].characters[&10_000_067].artifacts.iter().map(|a| a.id).collect::<Vec<_>>();
        assert_eq!(ids(&book), [89_544, 75_533]);
        let taken_off = [num(14, guid), num(15, 1)].concat();
        assert!(book.apply(&mut live, parse(&taken_off).unwrap(), None, 4));
        assert_eq!(ids(&book), [75_533]);
    }

    #[test]
    fn a_gauge_of_its_own_counts_as_energy() {
        let stats = BTreeMap::from([(77, 200.0), (78, 100.0), (1007, 93.5)]);
        assert_eq!(energy(&stats), (93.5, 200.0));
        let member = Member { stats, ..Member::default() };
        assert_eq!(member.ready_at(), 100.0);
    }

    #[test]
    fn the_party_keeps_everyones_energy_the_own_included() {
        let (mut book, mut live) = (Book::default(), Live::default());
        let character = |avatar, energy| Character { avatar, stats: BTreeMap::from([(70, 60.0), (1000, energy)]), ..Character::default() };
        let party = vec![(771_174_171, 1, character(10_000_089, 10.0)), (710_274_827, 2, character(10_000_032, 0.0))];
        book.apply(&mut live, Event::Party(party), Some(771_174_171), 1);
        book.apply(&mut live, Event::Stats(2, BTreeMap::from([(1000, 30.0)])), Some(771_174_171), 2);
        let told: Vec<_> = live.party.iter().map(|m| (m.uid, m.energy())).collect();
        assert_eq!(told, [(771_174_171, (10.0, 60.0)), (710_274_827, (30.0, 60.0))]);
        assert!(!book.visitors.contains_key(&771_174_171));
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
    fn asking_to_join_is_not_a_visit() {
        let (mut book, mut live) = (Book::default(), Live::default());
        let asks = msg(1, &player(710_274_827, "alt"));
        book.apply(&mut live, parse(&asks).unwrap(), Some(771_174_171), 5);
        let visitor = &book.visitors[&710_274_827];
        assert_eq!((visitor.visits, visitor.first_seen, visitor.last_seen, visitor.requested_at), (0, 0, 0, Some(5)));
        let together = world_of(&[(771_174_171, "me"), (710_274_827, "alt")]);
        book.apply(&mut live, parse(&together).unwrap(), Some(771_174_171), 9);
        let visitor = &book.visitors[&710_274_827];
        assert_eq!((visitor.visits, visitor.first_seen, visitor.last_seen), (1, 9, 9));
    }

    #[test]
    fn marks_outlast_visits_and_lapse_when_temporary() {
        let (mut book, mut live) = (Book::default(), Live::default());
        let together = world_of(&[(771_174_171, "me"), (710_274_827, "alt")]);
        book.apply(&mut live, parse(&together).unwrap(), Some(771_174_171), 1);
        book.mark(710_274_827, true, Some(10), 100);
        book.apply(&mut live, parse(&together).unwrap(), Some(771_174_171), 101);
        book.lapse_marks(699);
        assert_eq!(book.visitors[&710_274_827].mark, Some(Mark { until: Some(700) }));
        book.lapse_marks(700);
        assert_eq!(book.visitors[&710_274_827].mark, None);
        book.mark(710_274_827, true, None, 100);
        book.lapse_marks(i64::MAX);
        assert_eq!(book.visitors[&710_274_827].mark, Some(Mark { until: None }));
        book.mark(710_274_827, false, None, 100);
        assert_eq!(book.visitors[&710_274_827].mark, None);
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
