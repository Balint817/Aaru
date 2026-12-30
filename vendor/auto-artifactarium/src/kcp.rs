use std::collections::BTreeSet;
use std::time::{Duration, Instant, SystemTime};

use kcp::{get_conv, Kcp, KCP_OVERHEAD};
use tracing::{error, info, instrument, span, trace, warn, Level};

use crate::bytes_as_hex;

pub(crate) struct KcpSniffer {
    conv_id: u32,
    kcp: Kcp<Vec<u8>>,
    time_start: SystemTime,
    /// Segments of another conversation seen since this was last read.
    mismatches: u32,
    /// Whether it was looked at where in the conversation the first segment is.
    primed: bool,
    /// The number of the segment KCP is waiting for, and those that came after it.
    next_sn: u32,
    pending: BTreeSet<u32>,
    /// Since when segments have been waiting behind a missing one.
    blocked_since: Option<Instant>,
    gap_wait: Duration,
    /// Segments were given up on: what follows may begin in the middle of a message.
    gap: bool,
}

impl KcpSniffer {
    #[instrument(skip(segment))]
    pub fn try_new(segment: &[u8]) -> Option<Self> {
        validate_kcp_segment(segment).map(Self::new).or_else(|| {
            error!("could not create new kcp instance");
            None
        })
    }

    #[instrument]
    fn new(conv_id: u32) -> Self {
        info!("new connection, created new kcp instance");

        KcpSniffer {
            conv_id,
            kcp: new_kcp(conv_id),
            time_start: SystemTime::now(),
            mismatches: 0,
            primed: false,
            next_sn: 0,
            pending: BTreeSet::new(),
            blocked_since: None,
            gap_wait: GAP_WAIT,
            gap: false,
        }
    }

    pub fn conv_id(&self) -> u32 {
        self.conv_id
    }

    /// Returns how many segments of another conversation arrived since the
    /// last call.
    pub fn take_mismatches(&mut self) -> u32 {
        std::mem::take(&mut self.mismatches)
    }

    /// Whether segments were given up on since the last call.
    pub fn take_gap(&mut self) -> bool {
        std::mem::take(&mut self.gap)
    }

    #[instrument(skip_all, fields(conv_id = self.conv_id, len = segments.len()))]
    pub fn receive_segments(&mut self, segments: &[u8]) -> Vec<Vec<u8>> {
        let Some(conv_id) = validate_kcp_segment(segments) else {
            return Vec::new();
        };

        trace!("message data: {}", bytes_as_hex(segments));

        if conv_id != self.conv_id {
            self.mismatches += 1;
            warn!(
                expected = self.conv_id,
                "packet did not belong to conversation"
            );
            return Vec::new();
        }

        // game uses special format which adds 4 bytes at index 4,
        // reprocess to discard bytes 4..8 of every segment
        let segments = reformat_kcp_segments(segments);

        // Joined in the middle of a conversation (the program was started while the game
        // was running): the first segment is not number 0, and KCP would wait for the
        // ones before it for good.  So it is told they came.
        // (A packet of only acknowledgements has no number to go by: the next is looked at.)
        if !self.primed
            && let Some(sn) = first_push_sn(&segments)
        {
            self.primed = true;
            if sn > RESYNC_FROM {
                info!(sn, "joined in the middle of a conversation, skipping to the first segment seen");
                self.skip(0, sn);
                // Nothing real waits yet: what the last made up one completes goes too.
                self.discard_ready();
                self.next_sn = sn;
            }
        }

        match self.kcp.input(&segments) {
            Ok(size) => trace!(size, "input successful"),
            Err(e) => warn!("could not input to kcp: {e}"),
        }

        self.follow(&segments);
        self.give_up_on_lost();

        let mut recv = Vec::new();
        while let Ok(size) = self.kcp.peeksize() {
            let span = span!(Level::TRACE, "receiving", size);
            let _enter = span.enter();

            let mut bytes = vec![0; size];

            match self.kcp.recv(&mut bytes) {
                Ok(_size) => {
                    recv.push(bytes);
                }
                Err(e) => {
                    warn!(%e, "could not receive kcp bytes");
                }
            }
        }

        if let Err(e) = self.kcp.update(self.clock()) {
            warn!(%e, "could not update kcp state");
        }

        recv
    }

    /// Keeps count of where KCP is (it does not say).
    fn follow(&mut self, segments: &[u8]) {
        for sn in push_sns(segments) {
            if sn >= self.next_sn && sn - self.next_sn < u32::from(RECEIVE_WINDOW) {
                self.pending.insert(sn);
            }
        }
        let mut advanced = false;
        while self.pending.remove(&self.next_sn) {
            self.next_sn += 1;
            advanced = true;
        }
        if self.pending.is_empty() {
            self.blocked_since = None;
        } else if advanced || self.blocked_since.is_none() {
            self.blocked_since = Some(Instant::now());
        }
    }

    /// A segment that the game got but the capture dropped is never sent again, and KCP
    /// would wait for it for good: after a while it is given up on.
    fn give_up_on_lost(&mut self) {
        if !self.blocked_since.is_some_and(|since| since.elapsed() >= self.gap_wait) {
            return;
        }
        let Some(&first) = self.pending.first() else {
            return;
        };
        warn!(
            from = self.next_sn,
            count = first - self.next_sn,
            "a part of the connection was missed by the capture, going on without it"
        );
        // What the made up segments complete is not a message: it is told apart by the
        // caller, which is why the gap is noted.
        self.gap = true;
        self.skip(self.next_sn, first);
        self.next_sn = first;
        self.blocked_since = None;
        self.follow(&[]);
    }

    /// Tells KCP that the segments from number `from` up to `to` came (one byte each).
    /// Messages of only those are thrown away.
    fn skip(&mut self, from: u32, to: u32) {
        for sn in from..to {
            let mut bytes = Vec::with_capacity(25);
            bytes.extend_from_slice(&self.conv_id.to_le_bytes());
            bytes.push(81); // push
            bytes.push(0); // no more fragments
            bytes.extend_from_slice(&1024u16.to_le_bytes());
            bytes.extend_from_slice(&0u32.to_le_bytes());
            bytes.extend_from_slice(&sn.to_le_bytes());
            bytes.extend_from_slice(&0u32.to_le_bytes());
            bytes.extend_from_slice(&1u32.to_le_bytes());
            bytes.push(0);
            if let Err(e) = self.kcp.input(&bytes) {
                warn!("could not skip segments: {e}");
                return;
            }
            // The last one lets through what was waiting, which is kept.
            if sn + 1 < to {
                self.discard_ready();
            }
        }
    }

    fn discard_ready(&mut self) {
        while let Ok(size) = self.kcp.peeksize() {
            let mut sink = vec![0; size.max(1)];
            if self.kcp.recv(&mut sink).is_err() {
                break;
            }
        }
    }

    #[inline]
    fn clock(&self) -> u32 {
        SystemTime::now()
            .duration_since(self.time_start)
            .expect("time went backwards")
            .as_millis() as u32
    }
}

#[inline]
fn new_kcp(conv_id: u32) -> Kcp<Vec<u8>> {
    let mut kcp = Kcp::new(conv_id, Vec::new());
    kcp.set_wndsize(1024, RECEIVE_WINDOW);
    kcp
}

/// How many segments beyond the one waited for are kept.
const RECEIVE_WINDOW: u16 = 4096;

/// How long a missing segment is waited for (the game sends one again within a second).
const GAP_WAIT: Duration = Duration::from_secs(3);

/// A conversation that is joined with a segment numbered more than this is joined
/// in the middle (an early one can come out of order).
const RESYNC_FROM: u32 = 64;

/// The numbers of the push segments in segments as they are after
/// `reformat_kcp_segments` (conversation 4 bytes, then cmd, frg, wnd 2, ts 4, sn 4,
/// una 4, len 4, then the data).
fn push_sns(data: &[u8]) -> Vec<u32> {
    let number = |at: usize| u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]);
    let mut out = Vec::new();
    let mut i = 0;
    while i + KCP_OVERHEAD as usize <= data.len() {
        if data[i + 4] == 81 {
            out.push(number(i + 12));
        }
        i += 24 + number(i + 20) as usize;
    }
    out
}

fn first_push_sn(data: &[u8]) -> Option<u32> {
    push_sns(data).into_iter().min()
}

fn validate_kcp_segment(payload: &[u8]) -> Option<u32> {
    if payload.len() <= KCP_OVERHEAD {
        warn!(
            len = payload.len(),
            data = bytes_as_hex(payload),
            "kcp header was too short"
        );
        return None;
    }
    Some(get_conv(payload))
}

// reformat to skip bytes 4..8
fn reformat_kcp_segments(data: &[u8]) -> Vec<u8> {
    let span = span!(Level::TRACE, "split");
    let _enter = span.enter();

    let mut reformatted_bytes = Vec::new();

    trace!("before split: {}", bytes_as_hex(data));

    let mut i = 0;
    while i < data.len() {
        let conv_id = &data[i..i + 4];

        let _ = &data[i + 4..i + 8]; // skip

        let remaining_header = &data[i + 8..i + 28];
        let content_len = u32::from_le_bytes(data[i + 24..i + 28].try_into().unwrap()) as usize;
        let content = &data[i + 28 + 4..i + 28 + 4 + content_len];

        for b in conv_id.iter().chain(remaining_header).chain(content) {
            reformatted_bytes.push(*b);
        }

        i += 28 + 4 + content_len;
    }

    trace!(" after split: {}", bytes_as_hex(&reformatted_bytes));

    reformatted_bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A push segment as the game sends it: conversation, 4 bytes more, cmd, frg, wnd,
    /// ts, sn, una, len, 4 bytes more, the data.
    fn segment(conv: u32, sn: u32, frg: u8, data: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&conv.to_le_bytes());
        bytes.extend_from_slice(&[0; 4]);
        bytes.push(81);
        bytes.push(frg);
        bytes.extend_from_slice(&256u16.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&sn.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&[0; 4]);
        bytes.extend_from_slice(data);
        bytes
    }

    #[test]
    fn a_lost_segment_is_given_up_on() {
        let first = segment(7, 0, 0, b"one");
        let mut kcp = KcpSniffer::try_new(&first).unwrap();
        assert_eq!(kcp.receive_segments(&first), vec![b"one".to_vec()]);
        // Numbers 1 and 2 never come.
        let fourth = segment(7, 3, 0, b"four");
        assert!(kcp.receive_segments(&fourth).is_empty());
        assert!(!kcp.take_gap());
        kcp.gap_wait = Duration::ZERO;
        let fifth = segment(7, 4, 0, b"five");
        let got = kcp.receive_segments(&fifth);
        assert!(kcp.take_gap());
        // A byte made up for the last missing one comes first; the rest is as sent.
        assert_eq!(got, vec![vec![0], b"four".to_vec(), b"five".to_vec()]);
        let sixth = segment(7, 5, 0, b"six");
        assert_eq!(kcp.receive_segments(&sixth), vec![b"six".to_vec()]);
        assert!(!kcp.take_gap());
    }

    #[test]
    fn a_missing_first_segment_is_given_up_on() {
        let second = segment(7, 1, 0, b"two");
        let mut kcp = KcpSniffer::try_new(&second).unwrap();
        assert!(kcp.receive_segments(&second).is_empty());
        kcp.gap_wait = Duration::ZERO;
        let third = segment(7, 2, 0, b"three");
        assert_eq!(kcp.receive_segments(&third), vec![vec![0], b"two".to_vec(), b"three".to_vec()]);
    }

    #[test]
    fn a_conversation_joined_in_the_middle_is_followed() {
        let first = segment(7, 40_000, 0, b"hello");
        let mut kcp = KcpSniffer::try_new(&first).unwrap();
        assert_eq!(kcp.receive_segments(&first), vec![b"hello".to_vec()]);
        let next = segment(7, 40_001, 0, b"world");
        assert_eq!(kcp.receive_segments(&next), vec![b"world".to_vec()]);
    }

    #[test]
    fn a_new_conversation_is_not_skipped_into() {
        let first = segment(7, 0, 0, b"one");
        let mut kcp = KcpSniffer::try_new(&first).unwrap();
        assert_eq!(kcp.receive_segments(&first), vec![b"one".to_vec()]);
        // Out of order at the start: the later one waits for the earlier.
        let third = segment(7, 2, 0, b"three");
        assert!(kcp.receive_segments(&third).is_empty());
        let second = segment(7, 1, 0, b"two");
        assert_eq!(kcp.receive_segments(&second), vec![b"two".to_vec(), b"three".to_vec()]);
    }

    #[test]
    fn a_packet_of_only_acknowledgements_does_not_stop_the_joining() {
        // The first thing seen in a direction is an acknowledgement (cmd 82), then data.
        let mut ack = segment(7, 39_990, 0, b"");
        ack[8] = 82;
        let mut kcp = KcpSniffer::try_new(&ack).unwrap();
        assert!(kcp.receive_segments(&ack).is_empty());
        let data = segment(7, 40_000, 0, b"hello");
        assert_eq!(kcp.receive_segments(&data), vec![b"hello".to_vec()]);
    }
}
