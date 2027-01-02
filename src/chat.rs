//! What was said in co-op.  The game forgets a world's chat on leaving it; this keeps it, one
//! session at a time: from someone else being in the world until the own account is alone again.
//! Messages to friends are not kept (the game keeps those itself).
//!
//! Like `coop`, the messages are recognised by their make-up, and only `std`, `serde` and
//! `serde_json` are needed, besides what reads messages in `players`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::coop::Event;
use crate::players::{Value, body, fields, is_uid, number, parts};

/// A session with nothing heard for this long is over: the game or Aaru was closed.
const IDLE_SECS: i64 = 600;
/// The message telling that the last one left comes just after the world is empty.
const LATE_SECS: i64 = 60;
/// The notice saying why the own account is no longer in a world.  Its one number is too little
/// to tell it apart by, so unlike the rest it is known by its command id, which a game update
/// may change.
const CMD_QUIT: u16 = 2718;
/// The notice that the host removed someone, by UID (6) from the host's world (9).  It is also
/// sent for each guest when the host ends co-op.
const CMD_REMOVED: u16 = 20215;
/// The chat's own notice of the leaving follows within this.
const REMOVED_SECS: i64 = 10;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Said {
    Text(String),
    /// The game's number of a sticker.
    Sticker(u32),
    Joined,
    Left,
    /// Someone there reached this Adventure Rank.
    Rank(u32),
    /// Someone else was removed by the host.
    Removed,
    /// The own account was removed by the host.
    Kicked,
    /// The host ended co-op.
    Closed,
    /// The own account left of its own accord.
    Quit,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    /// Seconds, as the game told.
    pub at: i64,
    pub uid: u32,
    /// 0 is the world's chat; a challenge such as Stygian Onslaught has one of its own.
    #[serde(default)]
    pub channel: u32,
    pub said: Said,
    /// Whom the message @mentions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mention: Option<u32>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub id: u64,
    pub own: Option<u32>,
    pub start: i64,
    /// When something was last heard from this world.
    pub last: i64,
    pub ended: bool,
    /// Everyone who was there, by UID, with the name if the game told it.
    pub members: BTreeMap<u32, String>,
    /// The Adventure Rank of each as last told, to notice a new one.
    pub ranks: BTreeMap<u32, u32>,
    pub lines: Vec<Line>,
}

impl Session {
    /// Whether anyone said anything.
    fn rank(&mut self, uid: u32, ar: u32, now: i64) {
        if ar != 0 && self.ranks.insert(uid, ar).is_some_and(|old| ar > old) {
            self.lines.push(Line { at: now, uid, channel: 0, said: Said::Rank(ar), mention: None });
        }
    }

    fn spoken(&self) -> bool {
        self.lines.iter().any(|line| matches!(line.said, Said::Text(_) | Said::Sticker(_)))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Log {
    pub sessions: Vec<Session>,
    /// Who the host was just told to have removed, and when.
    #[serde(skip)]
    pub(crate) removed: BTreeMap<u32, i64>,
    /// When the own account last left a world.
    #[serde(skip)]
    gone: Option<i64>,
}

/// Why the own account left a world, if the message says.  The game's 1, no one else being
/// left, is not told apart from others leaving.
pub fn parse_quit(command_id: u16, message: &[u8]) -> Option<Said> {
    if command_id != CMD_QUIT {
        return None;
    }
    match body(message)?.as_slice() {
        [(1, Value::Number(2))] => Some(Said::Kicked),
        [(1, Value::Number(3))] => Some(Said::Quit),
        [(1, Value::Number(4))] => Some(Said::Closed),
        _ => None,
    }
}

/// Who the host removed, if the message says.
pub fn parse_removed(command_id: u16, message: &[u8]) -> Option<u32> {
    if command_id != CMD_REMOVED {
        return None;
    }
    let body = body(message)?;
    let (uid, host) = (number(&body, 6), number(&body, 9));
    (body.len() == 2 && is_uid(uid) && is_uid(host)).then_some(uid)
}

/// A message in a world's chat.  One to a friend names who it is to, which makes it another shape.
pub fn parse(message: &[u8]) -> Option<Line> {
    let body = body(message)?;
    if body.iter().any(|(field, value)| !matches!((field, value), (2, Value::Bytes(_)) | (4, Value::Number(_)))) {
        return None;
    }
    let mut chats = parts(&body, 2);
    let chat = fields(chats.next()?)?;
    if chats.next().is_some() || chat.iter().any(|(field, _)| !matches!(field, 5 | 11 | 12 | 15 | 1490 | 1629 | 1822)) {
        return None;
    }
    let uid = number(&chat, 11);
    let at = i64::from(number(&chat, 15));
    if !is_uid(uid) || at < 1_500_000_000 {
        return None;
    }
    let mut what = chat.iter().filter(|(field, _)| matches!(field, 1490 | 1629 | 1822));
    let said = match what.next()? {
        (1822, Value::Bytes(text)) => Said::Text(String::from_utf8(text.to_vec()).ok()?),
        (1490, Value::Number(id)) => Said::Sticker(u32::try_from(*id).ok()?),
        (1629, Value::Bytes(notice)) => match number(&fields(notice)?, 12) {
            1 => Said::Joined,
            2 => Said::Left,
            _ => return None,
        },
        _ => return None,
    };
    if what.next().is_some() {
        return None;
    }
    let mention = Some(number(&chat, 5)).filter(|uid| is_uid(*uid));
    let line = Line { at, uid, channel: number(&body, 4), said, mention };
    (!line.side_notice()).then_some(line)
}

impl Line {
    /// Someone joining or leaving another channel than the world's, which is not them entering it.
    fn side_notice(&self) -> bool {
        self.channel != 0 && matches!(self.said, Said::Joined | Said::Left)
    }
}

impl Log {
    /// Ends the session that is going on.  One where nothing was said is not kept.
    fn close(&mut self) -> bool {
        let Some(session) = self.sessions.last_mut().filter(|s| !s.ended) else {
            return false;
        };
        session.ended = true;
        if !session.spoken() {
            self.sessions.pop();
        }
        true
    }

    /// The session going on, begun now if there is none.
    fn open(&mut self, own: Option<u32>, now: i64) -> &mut Session {
        if self.sessions.last().is_none_or(|s| s.ended) {
            let id = self.sessions.iter().map(|s| s.id).max().unwrap_or(0) + 1;
            self.sessions.push(Session { id, own, start: now, last: now, ..Session::default() });
        }
        let last = self.sessions.len() - 1;
        &mut self.sessions[last]
    }

    /// Takes in who is in the world, or that the world still answers.  Says whether to save.
    pub fn world(&mut self, event: &Event, own: Option<u32>, now: i64) -> bool {
        let idle = self.sessions.last().is_some_and(|s| !s.ended && (now - s.last > IDLE_SECS || (own.is_some() && s.own.is_some() && s.own != own)));
        let closed = idle && self.close();
        match event {
            Event::World(entries) if entries.iter().any(|e| Some(e.player.uid) != own) && entries.len() > 1 => {
                let session = self.open(own, now);
                session.last = now;
                for entry in entries {
                    let name = session.members.entry(entry.player.uid).or_default();
                    if !entry.player.name.is_empty() {
                        name.clone_from(&entry.player.name);
                    }
                    session.rank(entry.player.uid, entry.player.ar, now);
                }
                true
            }
            Event::World(_) => self.close() || closed,
            // News of someone there; it neither begins nor ends a session.
            Event::Update(entries) => match self.sessions.last_mut().filter(|s| !s.ended) {
                Some(session) => {
                    session.last = now;
                    for entry in entries {
                        session.rank(entry.player.uid, entry.player.ar, now);
                    }
                    true
                }
                None => closed,
            },
            Event::Pings(pings) if pings.len() > 1 => {
                // Pings come all the time; once a minute is enough to remember.
                match self.sessions.last_mut().filter(|s| !s.ended && now - s.last >= 60) {
                    Some(session) => {
                        session.last = now;
                        true
                    }
                    None => closed,
                }
            }
            _ => closed,
        }
    }

    /// Ends the session with why the own account left.  Says whether to save.
    pub fn quit(&mut self, said: Said, own: Option<u32>, now: i64) -> bool {
        self.gone = Some(now);
        // The world may already have been told to be empty.
        let Some(session) = self.sessions.last_mut().filter(|s| now - s.last <= if s.ended { LATE_SECS } else { IDLE_SECS }) else {
            return false;
        };
        if own.is_some() && session.own.is_some() && session.own != own {
            return false;
        }
        if session.lines.last().is_some_and(|l| matches!(l.said, Said::Kicked | Said::Closed | Said::Quit)) {
            return false;
        }
        let uid = own.or(session.own).unwrap_or(0);
        session.lines.push(Line { at: now, uid, channel: 0, said, mention: None });
        session.last = now;
        self.close();
        true
    }

    /// Takes in a message.  Says whether to save.
    pub fn say(&mut self, mut line: Line, own: Option<u32>, now: i64) -> bool {
        // Someone leaving just after being removed was kicked, unless co-op itself was ended.
        if line.said == Said::Left
            && self.removed.remove(&line.uid).is_some_and(|at| now - at <= REMOVED_SECS)
            && self.gone.is_none_or(|at| now - at > REMOVED_SECS)
        {
            line.said = Said::Removed;
        }
        if self.sessions.last().is_some_and(|s| !s.ended && now - s.last > IDLE_SECS) {
            self.close();
        }
        let open = self.sessions.last().is_some_and(|s| !s.ended);
        if !open && line.said == Said::Left {
            // It belongs to the session just ended, if any; it does not begin one.
            return match self.sessions.last_mut().filter(|s| now - s.last <= LATE_SECS) {
                Some(session) if !session.lines.contains(&line) => {
                    session.lines.push(line);
                    true
                }
                _ => false,
            };
        }
        let session = self.open(own, now);
        session.last = now;
        if session.lines.contains(&line) {
            return false;
        }
        session.members.entry(line.uid).or_default();
        session.lines.push(line);
        true
    }
}

fn state() -> &'static Mutex<Option<(PathBuf, Log)>> {
    static STATE: OnceLock<Mutex<Option<(PathBuf, Log)>>> = OnceLock::new();
    STATE.get_or_init(Default::default)
}

fn with_log<T>(path: &Path, use_it: impl FnOnce(&mut Log) -> T) -> T {
    let mut state = state().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if state.as_ref().is_none_or(|(at, _)| at != path) {
        let log = std::fs::read(path).ok().and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default();
        *state = Some((path.to_owned(), log));
    }
    use_it(&mut state.as_mut().expect("just loaded").1)
}

fn save(path: &Path, log: &Log) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = path.with_extension("tmp");
    std::fs::write(&part, serde_json::to_vec(log)?)?;
    std::fs::rename(part, path)
}

pub fn record_world(path: &Path, event: &Event, own: Option<u32>, now: i64) -> std::io::Result<()> {
    with_log(path, |log| if log.world(event, own, now) { save(path, log) } else { Ok(()) })
}

pub fn record_quit(path: &Path, said: Said, own: Option<u32>, now: i64) -> std::io::Result<()> {
    with_log(path, |log| if log.quit(said, own, now) { save(path, log) } else { Ok(()) })
}

pub fn record_removed(path: &Path, uid: u32, now: i64) {
    with_log(path, |log| log.removed.insert(uid, now));
}

pub fn record_line(path: &Path, line: Line, own: Option<u32>, now: i64) -> std::io::Result<()> {
    with_log(path, |log| if log.say(line, own, now) { save(path, log) } else { Ok(()) })
}

/// The sessions of an account where something was said, the latest first.
pub fn sessions(path: &Path, own: Option<u32>, now: i64) -> Vec<Session> {
    with_log(path, |log| {
        // The own name is not always told within a session, so any session may supply it.
        let names: BTreeMap<u32, &String> =
            log.sessions.iter().flat_map(|s| &s.members).filter(|(_, n)| !n.is_empty()).map(|(uid, n)| (*uid, n)).collect();
        log.sessions
            .iter()
            .rev()
            .filter(|s| s.spoken() && (own.is_none() || s.own.is_none() || s.own == own))
            .map(|s| {
                let mut s = Session { ended: s.ended || now - s.last > IDLE_SECS, ..s.clone() };
                // Lines are kept as they arrived, which need not be the order they were said in.
                s.lines.sort_by_key(|line| line.at);
                // Earlier versions kept these.
                s.lines.retain(|line| !line.side_notice());
                for (uid, name) in &mut s.members {
                    if let Some(known) = names.get(uid).filter(|_| name.is_empty()) {
                        name.clone_from(known);
                    }
                }
                s
            })
            .collect()
    })
}

pub fn remove(path: &Path, ids: &[u64]) -> std::io::Result<()> {
    with_log(path, |log| {
        log.sessions.retain(|s| !ids.contains(&s.id));
        save(path, log)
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

    const AT: u64 = 1_798_891_224;

    fn message(chat: &[u8], channel: Option<u64>) -> Vec<u8> {
        let mut out = [num(3, 17), num(6, AT * 1000), msg(2, chat)].concat();
        if let Some(channel) = channel {
            out.extend(num(4, channel));
        }
        out
    }

    fn chat(uid: u64, at: u64, what: Vec<u8>) -> Vec<u8> {
        [num(11, uid), num(15, at), what].concat()
    }

    #[test]
    fn world_chat_is_read_and_private_chat_is_not() {
        let line = parse(&message(&chat(771_174_171, AT, msg(1822, b"asd")), Some(11))).unwrap();
        assert_eq!((line.uid, line.channel, line.said), (771_174_171, 11, Said::Text("asd".into())));
        let sticker = parse(&message(&chat(771_174_171, AT, num(1490, 7005)), None)).unwrap();
        assert_eq!(sticker.said, Said::Sticker(7005));
        let left = parse(&message(&chat(771_174_171, AT, msg(1629, &num(12, 2))), None)).unwrap();
        assert_eq!(left.said, Said::Left);
        // To a friend: the same, naming who it is to.
        let private = [num(6, 710_274_827), chat(771_174_171, AT, msg(1822, b"hi"))].concat();
        assert!(parse(&message(&private, None)).is_none());
    }

    #[test]
    fn a_mention_is_read_with_whom_it_names() {
        let said = [num(5, 771_174_171), chat(710_274_827, AT, msg(1822, b"@AAA asd"))].concat();
        let line = parse(&message(&said, None)).unwrap();
        assert_eq!((line.uid, line.mention, line.said), (710_274_827, Some(771_174_171), Said::Text("@AAA asd".into())));
    }

    #[test]
    fn a_kick_ends_the_session() {
        assert_eq!(parse_quit(CMD_QUIT, &num(1, 2)), Some(Said::Kicked));
        assert_eq!(parse_quit(CMD_QUIT, &num(1, 1)), None);
        assert_eq!(parse_quit(1, &num(1, 2)), None);
        let session = Session { id: 1, last: 10, ..Session::default() };
        let mut log = Log { sessions: vec![session], ..Log::default() };
        assert!(log.quit(Said::Kicked, Some(771_174_171), 12));
        assert!(!log.quit(Said::Closed, Some(771_174_171), 13));
    }

    #[test]
    fn a_removed_guest_is_told_from_one_who_left() {
        let mut log = Log::default();
        let left = |at| Line { at, uid: 710_274_827, channel: 0, said: Said::Left, mention: None };
        log.open(None, 1);
        log.removed.insert(710_274_827, 5);
        log.say(left(6), None, 6);
        log.say(left(40), None, 40);
        // The guests leaving as the host ends co-op were not kicked.
        log.gone = Some(50);
        log.removed.insert(710_274_827, 50);
        log.say(left(51), None, 51);
        let said: Vec<&Said> = log.sessions[0].lines.iter().map(|l| &l.said).collect();
        assert_eq!(said, [&Said::Removed, &Said::Left, &Said::Left]);
    }

    #[test]
    fn a_new_rank_is_noted_once() {
        let mut session = Session::default();
        session.rank(710_274_827, 30, 1);
        session.rank(710_274_827, 31, 2);
        session.rank(710_274_827, 31, 3);
        assert_eq!(session.lines.len(), 1);
        assert_eq!((session.lines[0].at, &session.lines[0].said), (2, &Said::Rank(31)));
    }

    #[test]
    fn sessions_end_when_alone_and_silent_ones_are_dropped() {
        let (own, other) = (Some(771_174_171), 710_274_827);
        let mut log = Log::default();
        let line = |at, said| Line { at, uid: other, channel: 0, said, mention: None };
        assert!(log.say(line(1, Said::Joined), own, 100));
        assert!(log.say(line(2, Said::Text("a".into())), own, 101));
        assert!(!log.say(line(2, Said::Text("a".into())), own, 101));
        assert!(log.world(&Event::World(Vec::new()), own, 110));
        assert!(log.say(line(3, Said::Left), own, 111));
        assert_eq!((log.sessions.len(), log.sessions[0].lines.len()), (1, 3));
        // Nothing but coming and going is not kept.
        assert!(log.say(line(4, Said::Joined), own, 500));
        log.world(&Event::World(Vec::new()), own, 510);
        assert_eq!(log.sessions.len(), 1);
        // A session left open by closing the game does not go on.
        log.say(line(5, Said::Text("b".into())), own, 1000);
        log.say(line(6, Said::Text("c".into())), own, 5000);
        assert_eq!(log.sessions.len(), 3);
    }

    #[test]
    fn joining_another_channel_is_not_entering_the_world() {
        let notice = chat(771_174_171, AT, msg(1629, &num(12, 1)));
        assert!(parse(&message(&notice, None)).is_some());
        assert!(parse(&message(&notice, Some(12))).is_none());
    }
}
