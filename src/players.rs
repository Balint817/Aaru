//! Other players: those the game has offered for co-op, those looked up by UID, and friends.
//! Of an opened profile only the birthday is kept.
//! Nothing is asked of the server; this only keeps what the game itself fetched.
//!
//! Like the teapot, the message is recognised by its make-up, not by command ids.
//!
//! This module only needs `std`, `serde` and `serde_json`, so that it can be tried on its own.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::coop::Profile;

/// The most players kept; past that, those listed longest ago are dropped.
const LIMIT: usize = 20_000;

/// A profile picture: newer ones have an id, older ones name a character and a costume.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    pub avatar: u32,
    pub costume: u32,
    pub id: u32,
}

/// A character a friend shows on their profile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shown {
    pub avatar: u32,
    pub level: u32,
    pub constellation: u32,
}

/// A player.  A number is 0 when the game did not tell it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Player {
    pub uid: u32,
    pub name: String,
    pub signature: String,
    pub ar: u32,
    pub wl: u32,
    /// 1: anyone may join, 2: joining has to be approved.
    pub join: u32,
    /// How many are in the player's world.
    pub in_world: u32,
    pub namecard: u32,
    pub picture: Picture,
    /// 1: iOS, 2: Android, 3: PC.
    pub platform: u32,
    /// How many the player has blocked, and whether the own account is among them.
    pub blocked: u32,
    pub blocks_you: bool,
    /// When the player was last in the co-op list, or found by UID.
    pub listed_at: Option<i64>,
    /// When the player's profile was last opened.
    pub viewed_at: Option<i64>,
    /// The rest is only told of friends.
    pub friend: bool,
    pub nickname: String,
    /// The names of the friend's console accounts, where the game tells them.
    pub psn: String,
    pub gamertag: String,
    /// The number of the Xbox account.
    pub xuid: String,
    pub showcase: Vec<Shown>,
    pub active_at: Option<i64>,
    /// Whether the friend was online, and when that was last told.
    pub online: bool,
    pub checked_at: Option<i64>,
    /// Month and day, known once their profile has been opened in the game.
    pub birthday: Option<[u32; 2]>,
}

/// An entry as it came, with the UIDs the player has blocked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub player: Player,
    pub blacklist: Vec<u32>,
}

/// The console accounts of a player, as far as the game told them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    pub psn: String,
    pub gamertag: String,
    pub xuid: String,
}

/// Someone left out of the listing.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hidden {
    pub name: String,
    /// `None` for good.
    pub until: Option<i64>,
}

#[derive(Clone, Copy)]
pub(crate) enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

pub(crate) type Fields<'a> = Vec<(u64, Value<'a>)>;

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

pub(crate) fn fields(bytes: &[u8]) -> Option<Fields<'_>> {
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
            // Fixed-size numbers, as their bits.
            wire @ (1 | 5) => {
                let length = if wire == 1 { 8 } else { 4 };
                let mut raw = [0; 8];
                raw[..length].copy_from_slice(bytes.get(at..at + length)?);
                at += length;
                Value::Number(u64::from_le_bytes(raw))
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

/// A number, which is 0 when it is left out.
pub(crate) fn number(list: &Fields, field: u64) -> u32 {
    list.iter()
        .find_map(|(f, v)| match v {
            Value::Number(n) if *f == field => u32::try_from(*n).ok(),
            _ => None,
        })
        .unwrap_or(0)
}

pub(crate) fn parts<'a>(list: &Fields<'a>, field: u64) -> impl Iterator<Item = &'a [u8]> {
    list.iter().filter_map(move |(f, v)| match v {
        Value::Bytes(b) if *f == field => Some(*b),
        _ => None,
    })
}

pub(crate) fn packed(list: &Fields, field: u64) -> Vec<u32> {
    let Some(bytes) = parts(list, field).next() else {
        return Vec::new();
    };
    let mut at = 0;
    let mut out = Vec::new();
    while at < bytes.len() {
        let Some(value) = varint(bytes, &mut at).and_then(|n| u32::try_from(n).ok()) else {
            return Vec::new();
        };
        out.push(value);
    }
    out
}

pub(crate) fn text(list: &Fields, field: u64) -> String {
    parts(list, field)
        .next()
        .and_then(|b| std::str::from_utf8(b).ok())
        .unwrap_or_default()
        .to_owned()
}

pub(crate) fn is_uid(uid: u32) -> bool {
    (100_000_000..2_000_000_000).contains(&uid)
}

pub(crate) fn entry(bytes: &[u8]) -> Option<Entry> {
    let list = fields(bytes)?;
    let picture = match parts(&list, 12).next() {
        Some(inner) => {
            let inner = fields(inner)?;
            Picture {
                avatar: number(&inner, 1),
                costume: number(&inner, 2),
                id: number(&inner, 3),
            }
        }
        None => Picture::default(),
    };
    let blacklist = packed(&list, 10);
    let player = Player {
        uid: number(&list, 1),
        name: text(&list, 2),
        signature: text(&list, 11),
        ar: number(&list, 3),
        wl: number(&list, 7),
        join: number(&list, 5),
        in_world: number(&list, 6),
        namecard: number(&list, 9),
        picture,
        platform: number(&list, 16),
        blocked: u32::try_from(blacklist.len()).unwrap_or(0),
        ..Player::default()
    };
    (is_uid(player.uid) && !player.name.is_empty() && (1..=60).contains(&player.ar) && player.wl <= 9)
        .then_some(Entry { player, blacklist })
}

/// The fields of a message without its header: sequence (3) and time in milliseconds (6).
pub(crate) fn body(message: &[u8]) -> Option<Fields<'_>> {
    let mut body = fields(message)?;
    body.retain(|(f, v)| {
        !matches!((f, v), (3, Value::Number(_)))
            && !matches!((f, v), (6, Value::Number(n)) if *n > u64::from(u32::MAX))
    });
    Some(body)
}

/// The players a message offers for co-op, if it is one that does.
pub fn parse(message: &[u8]) -> Option<Vec<Entry>> {
    let body = body(message)?;
    if body.len() < 5 || body.iter().any(|(field, _)| *field != 7) {
        return None;
    }
    let entries: Vec<Entry> = parts(&body, 7).map(entry).collect::<Option<_>>()?;
    (entries.len() == body.len()).then_some(entries)
}

/// News of players in the own world, sent at once when something of theirs changes, such as
/// their Adventure Rank: for each their details (2), name (9), scene (11), UID (12) and
/// place in the world (14).  It may name only some of those there.
pub fn parse_update(message: &[u8]) -> Option<Vec<Entry>> {
    let body = body(message)?;
    if body.is_empty() || body.iter().any(|(field, _)| *field != 4) {
        return None;
    }
    let entries: Vec<Entry> = parts(&body, 4)
        .map(|bytes| {
            let list = fields(bytes)?;
            if list.iter().any(|(field, _)| !matches!(field, 2 | 9 | 11 | 12 | 14)) {
                return None;
            }
            let told = entry(parts(&list, 2).next()?)?;
            (number(&list, 12) == told.player.uid).then_some(told)
        })
        .collect::<Option<_>>()?;
    (entries.len() == body.len()).then_some(entries)
}

impl Player {
    /// Takes what an update tells of a known player.  Says whether anything differs.
    pub(crate) fn update(&mut self, told: &Player) -> bool {
        let old = self.clone();
        self.name.clone_from(&told.name);
        self.signature.clone_from(&told.signature);
        self.ar = told.ar;
        self.wl = told.wl;
        if told.namecard != 0 {
            self.namecard = told.namecard;
        }
        if told.picture != Picture::default() {
            self.picture.clone_from(&told.picture);
        }
        *self != old
    }
}

/// The answer to a search by UID in the co-op screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Search {
    Found(Entry),
    /// The player is not online, or there is no such player.
    Missing(u32),
}

/// What the game answers when the searched player is not to be found.
const NOT_FOUND: u64 = 140;

pub fn parse_search(message: &[u8]) -> Option<Search> {
    let all = fields(message)?;
    // Here field 3 is also the result code, so it is told apart before the header is taken off.
    let not_found = all.iter().any(|(f, v)| *f == 3 && matches!(v, Value::Number(NOT_FOUND)));
    let body = body(message)?;
    let uid = number(&body, 14);
    let mut found = parts(&body, 9);
    let inner = found.next()?;
    if body.len() != 2 || found.next().is_some() || !is_uid(uid) {
        return None;
    }
    if inner.is_empty() {
        return not_found.then_some(Search::Missing(uid));
    }
    entry(inner).filter(|e| e.player.uid == uid).map(Search::Found)
}

fn friend(bytes: &[u8]) -> Option<Player> {
    let list = fields(bytes)?;
    let picture = match parts(&list, 24).next() {
        Some(inner) => {
            let inner = fields(inner)?;
            Picture { avatar: number(&inner, 1), costume: number(&inner, 2), id: number(&inner, 3) }
        }
        None => Picture::default(),
    };
    let showcase = parts(&list, 22)
        .map(|inner| {
            let inner = fields(inner)?;
            Some(Shown { avatar: number(&inner, 1), level: number(&inner, 2), constellation: number(&inner, 4) })
        })
        .collect::<Option<_>>()?;
    let active = number(&list, 12);
    let player = Player {
        uid: number(&list, 1),
        name: text(&list, 2),
        ar: number(&list, 3),
        wl: number(&list, 5),
        signature: text(&list, 6),
        namecard: number(&list, 13),
        nickname: text(&list, 17),
        psn: text(&list, 11),
        gamertag: text(&list, 31),
        xuid: text(&list, 32),
        picture,
        platform: number(&list, 27),
        showcase,
        active_at: Some(i64::from(active)),
        friend: true,
        // Left out of those who are offline.
        online: number(&list, 7) == 1,
        ..Player::default()
    };
    (is_uid(player.uid) && !player.name.is_empty() && (1..=60).contains(&player.ar) && player.wl <= 9 && active > 1_500_000_000)
        .then_some(player)
}

/// The friend list, if a message is one.
pub fn parse_friends(message: &[u8]) -> Option<Vec<Player>> {
    let body = body(message)?;
    if body.is_empty() || body.iter().any(|(field, _)| *field != 10) {
        return None;
    }
    let friends: Vec<Player> = parts(&body, 10).map(friend).collect::<Option<_>>()?;
    (friends.len() == body.len()).then_some(friends)
}

/// The player and console accounts an opened profile of Miliastra Wonderland tells of, if a
/// message is one.  It tells them of those who are not friends, too.
pub fn parse_account(message: &[u8]) -> Option<(u32, Account)> {
    let body = body(message)?;
    if body.iter().any(|(field, _)| !matches!(field, 7 | 11)) {
        return None;
    }
    let opened = fields(parts(&body, 11).next()?)?;
    let list = fields(parts(&opened, 1).next()?)?;
    let uid = number(&list, 1);
    (is_uid(uid)
        && !text(&list, 4).is_empty()
        && number(&list, 18) > 200_000
        && number(&list, 20) > 1_500_000_000)
        .then(|| (uid, Account { psn: text(&list, 12), gamertag: text(&list, 13), xuid: text(&list, 15) }))
}

/// Who is online, as the friends screen keeps asking.  Such a message says so little about
/// itself that it only counts if everyone in it is already known to be a friend.
pub fn parse_online(message: &[u8]) -> Option<Vec<(u32, bool)>> {
    let body = body(message)?;
    if body.iter().any(|(field, _)| !matches!(field, 2 | 11)) {
        return None;
    }
    let states: Vec<(u32, bool)> = parts(&body, 2)
        .map(|bytes| {
            let list = fields(bytes)?;
            let plain = list.iter().all(|(field, _)| matches!(field, 1 | 2 | 11));
            let (uid, online) = (number(&list, 1), number(&list, 2));
            (plain && is_uid(uid) && online <= 1).then_some((uid, online == 1))
        })
        .collect::<Option<_>>()?;
    (!states.is_empty()).then_some(states)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub players: BTreeMap<u32, Player>,
    pub hidden: BTreeMap<u32, Hidden>,
    /// The UIDs each player has blocked, where there are any.
    pub blacklists: BTreeMap<u32, Vec<u32>>,
    /// Kept apart, as neither list tells of them.
    pub birthdays: BTreeMap<u32, [u32; 2]>,
    /// Console accounts from opened profiles, kept apart likewise.
    pub accounts: BTreeMap<u32, Account>,
    /// What opened profiles told, of anyone.
    pub profiles: BTreeMap<u32, Profile>,
}

impl Book {
    /// Takes in a list.  `own` is the player's own UID, which is left out.
    pub fn apply(&mut self, entries: Vec<Entry>, own: Option<u32>, now: i64) {
        for Entry { mut player, blacklist } in entries {
            if Some(player.uid) == own {
                continue;
            }
            player.blocks_you = own.is_some_and(|own| blacklist.contains(&own));
            player.listed_at = Some(now);
            if let Some(old) = self.players.remove(&player.uid) {
                player.viewed_at = old.viewed_at;
                // What only the friend list tells is kept.
                if old.friend {
                    player.friend = true;
                    player.nickname = old.nickname;
                    player.psn = old.psn;
                    player.gamertag = old.gamertag;
                    player.xuid = old.xuid;
                    player.showcase = old.showcase;
                    player.active_at = old.active_at;
                    // Only those online are offered for co-op.
                    player.online = true;
                    player.checked_at = Some(now);
                }
            }
            if blacklist.is_empty() {
                self.blacklists.remove(&player.uid);
            } else {
                self.blacklists.insert(player.uid, blacklist);
            }
            self.players.insert(player.uid, player);
        }
        self.trim(LIMIT);
    }

    /// Takes in the whole friend list, which also tells who is online.
    pub fn apply_friends(&mut self, friends: Vec<Player>, now: i64) {
        for player in self.players.values_mut() {
            player.friend = false;
        }
        for mut player in friends {
            // What only the co-op list tells is kept.
            if let Some(old) = self.players.get(&player.uid) {
                player.join = old.join;
                player.in_world = old.in_world;
                player.blocked = old.blocked;
                player.blocks_you = old.blocks_you;
                player.listed_at = old.listed_at;
                player.viewed_at = old.viewed_at;
            }
            player.checked_at = Some(now);
            self.players.insert(player.uid, player);
        }
        // Someone no longer a friend, never listed nor looked at has nothing to stay for.
        self.players.retain(|_, player| player.friend || player.listed_at.is_some() || player.viewed_at.is_some());
        self.trim(LIMIT);
    }

    /// Takes in who is online.  Says whether the message was about friends at all.
    pub fn apply_online(&mut self, states: &[(u32, bool)], now: i64) -> bool {
        if !states.iter().all(|(uid, _)| self.players.get(uid).is_some_and(|p| p.friend)) {
            return false;
        }
        for (uid, online) in states {
            if let Some(player) = self.players.get_mut(uid) {
                player.online = *online;
                player.checked_at = Some(now);
            }
        }
        true
    }

    /// Takes in the answer to a search.  One who is not found leaves the list, unless a friend.
    pub fn apply_search(&mut self, search: Search, own: Option<u32>, now: i64) {
        match search {
            Search::Found(entry) => self.apply(vec![entry], own, now),
            Search::Missing(uid) => match self.players.get_mut(&uid) {
                Some(player) if player.friend || player.viewed_at.is_some() => {
                    player.online = false;
                    player.checked_at = Some(now);
                    player.listed_at = None;
                }
                _ => {
                    self.players.remove(&uid);
                    self.blacklists.remove(&uid);
                }
            },
        }
    }

    /// Takes in an opened profile.  Its player is listed, whether online or not.
    pub fn apply_profile(&mut self, told: Player, mut profile: Profile, own: Option<u32>, now: i64) {
        let uid = told.uid;
        if Some(uid) == own {
            return;
        }
        profile.at = now;
        if let Some(birthday) = profile.birthday {
            self.birthdays.insert(uid, birthday);
        }
        let player = self.players.entry(uid).or_insert_with(|| Player { uid, ..Player::default() });
        player.name = told.name;
        player.signature = told.signature;
        player.ar = told.ar;
        player.wl = told.wl;
        player.namecard = told.namecard;
        if told.picture != Picture::default() {
            player.picture = told.picture;
        }
        player.viewed_at = Some(now);
        self.profiles.insert(uid, profile);
        self.trim(LIMIT);
    }

    /// Adds what is known of a player from anywhere to what one list tells of them.
    pub fn complete(&self, player: &mut Player, profile: &mut Option<Profile>) {
        if let Some(known) = self.players.get(&player.uid) {
            if known.friend {
                player.friend = true;
                player.nickname.clone_from(&known.nickname);
                for (own, told) in [(&mut player.psn, &known.psn), (&mut player.gamertag, &known.gamertag), (&mut player.xuid, &known.xuid)] {
                    own.clone_from(told);
                }
            }
            if player.name.is_empty() {
                player.name.clone_from(&known.name);
                player.signature.clone_from(&known.signature);
                player.ar = known.ar;
                player.wl = known.wl;
            }
            if player.picture == Picture::default() {
                player.picture = known.picture;
            }
        }
        // What the friend list tells comes first.
        if let Some(account) = self.accounts.get(&player.uid) {
            for (own, told) in [(&mut player.psn, &account.psn), (&mut player.gamertag, &account.gamertag), (&mut player.xuid, &account.xuid)] {
                if own.is_empty() {
                    own.clone_from(told);
                }
            }
        }
        // Of two records of a profile the later counts.
        if let Some(kept) = self.profiles.get(&player.uid)
            && profile.as_ref().is_none_or(|own| own.at < kept.at)
        {
            *profile = Some(kept.clone());
        }
        player.birthday = profile.as_ref().and_then(|p| p.birthday).or_else(|| self.birthdays.get(&player.uid).copied());
    }

    /// Forgets players.  Those in `met` are in the co-op history, which still shows their
    /// accounts and profiles, so these stay.
    pub fn remove(&mut self, uids: &[u32], met: &BTreeSet<u32>) {
        for uid in uids {
            self.players.remove(uid);
            self.blacklists.remove(uid);
            if !met.contains(uid) {
                self.birthdays.remove(uid);
                self.accounts.remove(uid);
                self.profiles.remove(uid);
            }
        }
    }

    /// Whom a player has blocked, with the names of those known.
    pub fn blacklist(&self, uid: u32) -> Vec<(u32, Option<String>)> {
        self.blacklists
            .get(&uid)
            .into_iter()
            .flatten()
            .map(|uid| (*uid, self.players.get(uid).map(|p| p.name.clone())))
            .collect()
    }

    /// Leaves a player out of the listing for some minutes, or for good.
    pub fn hide(&mut self, uid: u32, minutes: Option<u32>, now: i64) {
        let name = self.players.get(&uid).map(|p| p.name.clone()).unwrap_or_default();
        let until = minutes.map(|minutes| now + i64::from(minutes) * 60);
        self.hidden.insert(uid, Hidden { name, until });
    }

    pub fn restore(&mut self, uid: u32) {
        self.hidden.remove(&uid);
    }

    /// Those to list and those left out, at a time.
    pub fn listing(&mut self, now: i64) -> (Vec<Player>, BTreeMap<u32, Hidden>) {
        self.hidden.retain(|_, hidden| hidden.until.is_none_or(|until| until > now));
        let players = self
            .players
            .values()
            .filter(|p| !self.hidden.contains_key(&p.uid))
            .cloned()
            .map(|mut p| {
                self.complete(&mut p, &mut None);
                p
            })
            .collect();
        (players, self.hidden.clone())
    }

    fn trim(&mut self, limit: usize) {
        let excess = self.players.len().saturating_sub(limit);
        if excess == 0 {
            return;
        }
        let mut old: Vec<(bool, Option<i64>, u32)> =
            self.players.values().map(|p| (p.friend, p.listed_at.max(p.viewed_at), p.uid)).collect();
        old.sort_unstable();
        for (_, _, uid) in old.into_iter().take(excess) {
            self.players.remove(&uid);
            self.blacklists.remove(&uid);
        }
    }
}

/// Reads a book as written down, also one from before only the co-op list was kept.
pub fn read(bytes: &[u8]) -> serde_json::Result<Book> {
    let mut book: Book = serde_json::from_slice(bytes)?;
    book.players.retain(|_, player| player.listed_at.is_some() || player.viewed_at.is_some() || player.friend);
    Ok(book)
}

/// The book is one for the program, shared by the capture and the page.
static BOOK: Mutex<Option<Book>> = Mutex::new(None);

fn with_book<R>(path: &Path, f: impl FnOnce(&mut Book) -> R) -> R {
    let mut guard = BOOK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let book = guard.get_or_insert_with(|| match std::fs::read(path) {
        Ok(bytes) => read(&bytes).unwrap_or_else(|_| {
            // Kept aside rather than written over.
            let _ = std::fs::rename(path, path.with_extension("bad"));
            Book::default()
        }),
        Err(_) => Book::default(),
    });
    f(book)
}

fn save(path: &Path, book: &Book) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = path.with_extension("tmp");
    std::fs::write(&part, serde_json::to_vec(book)?)?;
    std::fs::rename(part, path)
}

/// Changes the book and writes it down.
fn change(path: &Path, f: impl FnOnce(&mut Book)) -> std::io::Result<()> {
    with_book(path, |book| {
        f(book);
        save(path, book)
    })
}

/// Takes in an update: only those already in the book change.
pub fn record_update(path: &Path, entries: Vec<Entry>) -> std::io::Result<()> {
    change(path, |book| {
        for Entry { player, .. } in entries {
            if let Some(known) = book.players.get_mut(&player.uid) {
                known.update(&player);
            }
        }
    })
}

/// Takes in a list and writes the book down.
pub fn record(path: &Path, entries: Vec<Entry>, own: Option<u32>, now: i64) -> std::io::Result<()> {
    change(path, |book| book.apply(entries, own, now))
}

pub fn record_search(path: &Path, search: Search, own: Option<u32>, now: i64) -> std::io::Result<()> {
    change(path, |book| book.apply_search(search, own, now))
}

pub fn record_profile(path: &Path, player: Player, profile: Profile, own: Option<u32>, now: i64) -> std::io::Result<()> {
    change(path, |book| book.apply_profile(player, profile, own, now))
}

/// Gives `f` the book to read.
pub fn read_with<R>(path: &Path, f: impl FnOnce(&Book) -> R) -> R {
    with_book(path, |book| f(book))
}

pub fn remove(path: &Path, uids: &[u32], met: &BTreeSet<u32>) -> std::io::Result<()> {
    change(path, |book| book.remove(uids, met))
}

pub fn record_account(path: &Path, uid: u32, account: Account) -> std::io::Result<()> {
    change(path, |book| {
        if account == Account::default() {
            book.accounts.remove(&uid);
        } else {
            book.accounts.insert(uid, account);
        }
    })
}

pub fn record_friends(path: &Path, friends: Vec<Player>, now: i64) -> std::io::Result<()> {
    change(path, |book| book.apply_friends(friends, now))
}

pub fn record_online(path: &Path, states: &[(u32, bool)], now: i64) -> std::io::Result<()> {
    with_book(path, |book| if book.apply_online(states, now) { save(path, book) } else { Ok(()) })
}

pub fn blacklist(path: &Path, uid: u32) -> Vec<(u32, Option<String>)> {
    with_book(path, |book| book.blacklist(uid))
}

pub fn hide(path: &Path, uid: u32, minutes: Option<u32>, now: i64) -> std::io::Result<()> {
    change(path, |book| book.hide(uid, minutes, now))
}

pub fn restore(path: &Path, uid: u32) -> std::io::Result<()> {
    change(path, |book| book.restore(uid))
}

/// Forgets the players; who was left out stays left out.
pub fn clear(path: &Path, met: &BTreeSet<u32>) -> std::io::Result<()> {
    change(path, |book| {
        let mut all: BTreeSet<u32> = book.players.keys().copied().collect();
        all.extend(book.birthdays.keys().chain(book.accounts.keys()).chain(book.profiles.keys()));
        book.remove(&all.into_iter().collect::<Vec<_>>(), met);
    })
}

pub fn listing(path: &Path, now: i64) -> (Vec<Player>, BTreeMap<u32, Hidden>) {
    with_book(path, |book| book.listing(now))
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

    fn list() -> Vec<Entry> {
        let mut blocked = Vec::new();
        put(&mut blocked, 700_000_000);
        let message: Vec<u8> = [num(3, 5), num(6, 1_798_714_557_062)]
            .into_iter()
            .chain((0..6u64).map(|i| {
                let entry = [
                    num(1, 700_000_000 + i),
                    msg(2, b"name"),
                    num(3, 58),
                    num(5, 2),
                    num(7, 9),
                    num(9, 210_001),
                    msg(10, &blocked),
                    msg(11, b"hi"),
                    msg(12, &num(3, 8700)),
                    num(16, 3),
                ];
                msg(7, &entry.concat())
            }))
            .flatten()
            .collect();
        parse(&message).unwrap()
    }

    #[test]
    fn the_coop_list_is_kept_without_the_own_player() {
        let mut book = Book::default();
        book.apply(list(), Some(700_000_000), 10);
        assert_eq!(book.players.len(), 5);
        let player = &book.players[&700_000_001];
        assert_eq!((player.signature.as_str(), player.join, player.platform), ("hi", 2, 3));
        assert_eq!((player.namecard, player.picture.id, player.listed_at), (210_001, 8700, Some(10)));
        assert!(player.blocks_you && player.blocked == 1);
    }

    #[test]
    fn hidden_players_come_back_when_their_time_is_up() {
        let mut book = Book::default();
        book.apply(list(), None, 10);
        book.hide(700_000_001, Some(10), 100);
        book.hide(700_000_002, None, 100);
        // Being listed again does not undo it.
        book.apply(list(), None, 200);
        assert_eq!(book.listing(699).0.len(), 4);
        let (players, hidden) = book.listing(700);
        assert_eq!((players.len(), hidden.len()), (5, 1));
        book.restore(700_000_002);
        assert_eq!(book.listing(700).0.len(), 6);
    }

    #[test]
    fn an_earlier_book_keeps_only_those_listed() {
        let old = br#"{"players":{"1":{"uid":1,"listed_at":null,"profile":{}},"2":{"uid":2,"listed_at":5,"builds":[]}}}"#;
        assert_eq!(read(old).unwrap().players.keys().copied().collect::<Vec<_>>(), [2]);
    }

    fn head() -> Vec<u8> {
        [num(3, 5), num(6, 1_798_714_557_062)].concat()
    }

    fn friends() -> Vec<Player> {
        let one = |uid: u64| {
            let shown = [num(1, 10_000_052), num(2, 90), num(4, 3)].concat();
            let entry = [num(1, uid), msg(2, b"friend"), num(3, 60), num(5, 9), num(12, 1_798_702_342), msg(17, b"nick"), msg(11, b"psn"), msg(31, b"tag"), msg(32, b"123"), msg(22, &shown)];
            let online = if uid == 700_000_009 { num(7, 1) } else { Vec::new() };
            msg(10, &[entry.concat(), online].concat())
        };
        parse_friends(&[head(), one(700_000_001), one(700_000_009)].concat()).unwrap()
    }

    #[test]
    fn friends_and_the_coop_list_add_to_each_other() {
        let mut book = Book::default();
        book.apply(list(), None, 10);
        book.apply_friends(friends(), 15);
        let player = &book.players[&700_000_001];
        assert!(!player.online && player.checked_at == Some(15) && book.players[&700_000_009].online);
        assert_eq!(book.players.len(), 7);
        book.apply(list(), None, 20);
        let player = &book.players[&700_000_001];
        assert!(player.friend && player.online && player.join == 2);
        assert_eq!((player.nickname.as_str(), player.showcase[0].constellation), ("nick", 3));
        assert_eq!((player.psn.as_str(), player.gamertag.as_str()), ("psn", "tag"));
        assert_eq!(player.xuid, "123");

        let state = |uid, online| msg(2, &[num(1, uid), num(2, online)].concat());
        let states = parse_online(&[head(), state(700_000_001, 0), state(700_000_009, 1)].concat()).unwrap();
        assert!(book.apply_online(&states, 30));
        assert!(!book.players[&700_000_001].online && book.players[&700_000_009].online);
        assert!(!book.apply_online(&[(700_000_002, true)], 30));

        book.apply_friends(Vec::new(), 40);
        assert_eq!(book.players.len(), 6);
    }

    #[test]
    fn those_not_found_by_uid_leave_the_list() {
        let reply = |code: u64, inner: &[u8], uid| [head(), num(3, code), msg(9, inner), num(14, uid)].concat();
        let missing = parse_search(&reply(140, &[], 700_000_002)).unwrap();
        assert_eq!(missing, Search::Missing(700_000_002));
        // Other failures say nothing of whether the player is there.
        assert!(parse_search(&reply(7, &[], 700_000_002)).is_none());

        let found = [num(1, 700_000_042), msg(2, b"new"), num(3, 60), num(7, 9)].concat();
        let found = parse_search(&[head(), msg(9, &found), num(14, 700_000_042)].concat()).unwrap();

        let mut book = Book::default();
        book.apply(list(), None, 10);
        book.apply_friends(friends(), 10);
        assert_eq!(book.blacklist(700_000_002), [(700_000_000, Some("name".to_owned()))]);
        book.apply_search(missing, None, 20);
        book.apply_search(Search::Missing(700_000_001), None, 20);
        book.apply_search(found, None, 20);
        assert!(!book.players.contains_key(&700_000_002) && book.blacklist(700_000_002).is_empty());
        assert!(book.players[&700_000_001].friend);
        assert_eq!(book.players[&700_000_042].listed_at, Some(20));
    }

    #[test]
    fn an_opened_profile_is_kept_and_completes_both_lists() {
        let birthday = [num(1, 3), num(2, 26)].concat();
        let detail = [num(1, 700_000_100), msg(2, b"name"), num(3, 60), msg(6, &birthday), num(14, 210_001), num(18, 7)].concat();
        // A search by UID among friends puts a number of its own next to the profile.
        for message in [[head(), msg(6, &detail)].concat(), [head(), msg(6, &detail), num(7, 2)].concat()] {
            let (player, profile) = crate::coop::parse_profile(&message).unwrap();
            assert_eq!((player.uid, profile.achievements, profile.birthday), (700_000_100, 7, Some([3, 26])));
        }

        let (player, profile) = crate::coop::parse_profile(&[head(), msg(6, &detail), num(7, 2)].concat()).unwrap();
        let mut book = Book::default();
        book.accounts.insert(700_000_100, Account { psn: "psn".into(), ..Account::default() });
        book.apply_profile(player, profile, None, 10);
        let listed = book.listing(10).0;
        assert_eq!((listed[0].viewed_at, listed[0].birthday, listed[0].psn.as_str()), (Some(10), Some([3, 26]), "psn"));

        let mut visitor = Player { uid: 700_000_100, ..Player::default() };
        let mut known = None;
        book.complete(&mut visitor, &mut known);
        assert_eq!((visitor.name.as_str(), visitor.psn.as_str(), known.unwrap().achievements), ("name", "psn", 7));

        // What the co-op history still shows stays when the player is removed.
        book.remove(&[700_000_100], &BTreeSet::from([700_000_100]));
        assert!(book.players.is_empty() && book.accounts.len() == 1 && book.profiles.len() == 1);
        book.remove(&[700_000_100], &BTreeSet::new());
        assert!(book.accounts.is_empty() && book.profiles.is_empty() && book.birthdays.is_empty());
    }

    #[test]
    fn an_opened_miliastra_profile_tells_the_accounts() {
        let profile = [num(1, 700_000_001), msg(4, b"name"), msg(12, b"psn"), num(18, 210_160), num(20, 1_798_734_365)].concat();
        let message = [num(7, 3), msg(11, &msg(1, &profile))].concat();
        let (uid, account) = parse_account(&message).unwrap();
        assert_eq!((uid, account.psn.as_str(), account.gamertag.as_str()), (700_000_001, "psn", ""));
        assert!(crate::coop::parse_profile(&message).is_none() && parse_friends(&message).is_none());

        let mut book = Book::default();
        book.accounts.insert(uid, account);
        book.apply(list(), None, 10);
        assert_eq!(book.listing(10).0.iter().map(|p| p.psn.as_str()).collect::<String>(), "psn");
    }

    #[test]
    fn other_messages_are_not_taken() {
        assert!(parse(&[num(3, 1), num(6, 1_798_714_557_062)].concat()).is_none());
        assert!(parse(&msg(7, &[1, 2, 3])).is_none());
    }
}
