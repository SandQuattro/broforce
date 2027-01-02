//! Entries of a host that his clients repeat, over a line that loses and mixes up
//! the packets.
//!
//! An entry is a number with [`GROUPS`] groups of bytes. The [`Sender`] compares them
//! with those of the tick before, packs what has changed, and repeats what the clients
//! have not confirmed. The [`Receiver`] gives every change back at its time.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, VecDeque};
use std::hash::{DefaultHasher, Hasher};

use platformer_core::net::{WireReader, WireWriter};

pub const GROUPS: usize = 7;
/// An entry appears only together with all that its first group names.
pub const BASE: usize = 0;
/// Where it is: the only group that runs smoothly from one value to the next.
pub const PLACE: usize = 1;
/// What tells it from others at its place.
pub const FRAME: usize = 2;
/// The bytes of the first group that say what it is. The others may change.
const KIND: usize = 2;

/// The packets that one confirmation names.
const MEMORY: usize = 256;
/// The packets whose contents the sender remembers.
const SENT: usize = 4096;
/// Bit of a record whose groups have changed before the time of the packet.
const IS_LATE: u8 = 1 << 7;
const NEVER: u32 = u32::MAX;

/// The groups of one entry, used again and again.
#[derive(Default)]
pub struct Draft {
    bytes: WireWriter,
    ends: [usize; GROUPS],
}

impl Draft {
    /// Groups must come in their order.
    pub fn group(&mut self, group: usize, write: impl FnOnce(&mut WireWriter)) -> &mut Self {
        let start = self.bytes.as_slice().len();
        self.ends[group..].fill(start);
        write(&mut self.bytes);
        let end = self.bytes.as_slice().len();
        self.ends[group..].fill(end);
        self
    }

    pub fn clear(&mut self) -> &mut Self {
        *self = Self::default();
        self
    }

    /// Another entry that says the same of what it is and where may take its number.
    pub fn spot(&self) -> u64 {
        spot(self.present(), |group| self.get(group))
    }

    fn get(&self, group: usize) -> &[u8] {
        let start = group.checked_sub(1).map_or(0, |before| self.ends[before]);
        &self.bytes.as_slice()[start..self.ends[group]]
    }

    /// The groups that are not empty.
    fn present(&self) -> u8 {
        (0..GROUPS)
            .filter(|&group| !self.get(group).is_empty())
            .fold(0, |mask, group| mask | 1 << group)
    }
}

fn spot<'a>(present: u8, group: impl Fn(usize) -> &'a [u8]) -> u64 {
    let base = group(BASE);
    let mut hasher = DefaultHasher::new();
    hasher.write_u8(present);
    hasher.write(&base[..base.len().min(KIND)]);
    hasher.write(group(PLACE));
    hasher.write(group(FRAME));
    hasher.finish()
}

/// Who knows a value, and when it was sent last.
#[derive(Clone, Copy, Debug)]
struct Mark {
    /// Every change of anything has its own, so that a late receipt never means another
    /// one. 0 is nothing at all.
    version: u32,
    confirmed: u8,
    sent_at: u32,
    changed_at: f64,
}

impl Mark {
    fn known() -> Self {
        Self {
            version: 0,
            confirmed: u8::MAX,
            sent_at: NEVER,
            changed_at: 0.0,
        }
    }

    fn change(&mut self, now: f64, version: u32) {
        self.version = version;
        self.confirmed = 0;
        self.sent_at = NEVER;
        self.changed_at = now;
    }

    fn is_known_to(&self, peers: u8) -> bool {
        self.confirmed & peers == peers
    }

    fn is_due(&self, peers: u8, tick: u32, again: u32) -> bool {
        let waits = self.sent_at != NEVER && tick.wrapping_sub(self.sent_at) < again;
        !self.is_known_to(peers) && !waits
    }

    /// Somebody new knows nothing.
    fn forget(&mut self, peers: u8) {
        self.confirmed &= !peers;
        self.sent_at = NEVER;
    }
}

struct Entry {
    groups: [Vec<u8>; GROUPS],
    marks: [Mark; GROUPS],
    /// The lower, the sooner it is sent.
    rank: u8,
    /// It ends only after everybody has seen it.
    is_event: bool,
    was_sent: bool,
    state: State,
}

#[derive(Clone, Copy)]
enum State {
    Lives,
    /// An event that is over, but that somebody has not seen yet.
    Waits,
    Gone(Mark),
}

/// What a packet has carried: an entry, a group or [`GROUPS`] for the end, its version.
type Part = (u16, u8, u32);

struct Sent {
    parts: Vec<Part>,
    confirmed: u8,
}

#[derive(Default)]
pub struct Sender {
    entries: Vec<Option<Entry>>,
    free: BinaryHeap<Reverse<u16>>,
    peers: u8,
    tick: u32,
    /// The [`Mark::version`] of the last change.
    version: u32,
    now: f64,
    since: f64,
    /// The number of the first packet of `sent`.
    first: u32,
    sent: VecDeque<Sent>,
}

/// What every packet begins with.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Header {
    scene: u32,
    number: u32,
    /// The time of the host, and the seconds since his tick before.
    time: f64,
    since: f32,
}

impl Header {
    const LENGTH: usize = 20;

    fn write(&self, out: &mut WireWriter) {
        out.write_u32(self.scene);
        out.write_u32(self.number);
        out.write_f64(self.time);
        out.write_f32(self.since);
    }

    fn read(packet: &mut WireReader) -> Option<Self> {
        Some(Self {
            scene: packet.read_u32()?,
            number: packet.read_u32()?,
            time: packet.read_f64()?,
            since: packet.read_f32()?,
        })
    }
}

fn write_count(out: &mut WireWriter, mut value: usize) {
    while value > 0x7F {
        out.write_u8(value as u8 | 0x80);
        value >>= 7;
    }
    out.write_u8(value as u8);
}

fn read_count(from: &mut WireReader) -> Option<usize> {
    let mut value = 0;
    for shift in [0, 7, 14] {
        let byte = from.read_u8()?;
        value |= usize::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

impl Sender {
    /// Forgets the entries, for a new scene.
    pub fn clear(&mut self) {
        self.first = self.first.wrapping_add(self.sent.len() as u32);
        self.sent.clear();
        self.entries.clear();
        self.free.clear();
    }

    /// Somebody new listens with this bit.
    pub fn welcome(&mut self, peer: u8) {
        self.peers &= !peer;
    }

    /// Begins a tick. `peers` has a bit for everybody who listens.
    pub fn begin(&mut self, now: f64, peers: u8) {
        self.tick = self.tick.wrapping_add(1);
        (self.since, self.now) = (now - self.now, now);
        let new = peers & !self.peers;
        self.peers = peers;
        if new == 0 {
            return;
        }
        for entry in self.entries.iter_mut().flatten() {
            for (mark, bytes) in entry.marks.iter_mut().zip(&entry.groups) {
                if !bytes.is_empty() {
                    mark.forget(new);
                }
            }
        }
    }

    /// The number for a new entry.
    pub fn add(&mut self, rank: u8, is_event: bool) -> u16 {
        let entry = Entry {
            groups: Default::default(),
            marks: [Mark::known(); GROUPS],
            rank,
            is_event,
            was_sent: false,
            state: State::Lives,
        };
        if let Some(Reverse(id)) = self.free.pop() {
            self.entries[usize::from(id)] = Some(entry);
            return id;
        }
        self.entries.push(Some(entry));
        (self.entries.len() - 1) as u16
    }

    pub fn put(&mut self, id: u16, draft: &Draft) {
        let Some(entry) = &mut self.entries[usize::from(id)] else {
            return;
        };
        let present = draft.present();
        for group in 0..GROUPS {
            let bytes = draft.get(group);
            let old = &mut entry.groups[group];
            let is_same = match group {
                BASE => old.split_first() == Some((&present, bytes)),
                _ => old == bytes,
            };
            if is_same {
                continue;
            }
            old.clear();
            if group == BASE {
                old.push(present);
            }
            old.extend_from_slice(bytes);
            self.version += 1;
            entry.marks[group].change(self.now, self.version);
        }
    }

    /// [`Draft::spot`] of what the entry says.
    pub fn spot(&self, id: u16) -> Option<u64> {
        let entry = self.entries[usize::from(id)].as_ref()?;
        let (present, base) = entry.groups[BASE].split_first()?;
        Some(spot(*present, |group| match group {
            BASE => base,
            _ => &entry.groups[group],
        }))
    }

    pub fn remove(&mut self, id: u16) {
        let slot = &mut self.entries[usize::from(id)];
        let Some(entry) = slot else {
            return;
        };
        if entry.is_event && !entry.marks[BASE].is_known_to(self.peers) {
            entry.state = State::Waits;
        } else if self.peers == 0 || !entry.was_sent {
            *slot = None;
            self.free.push(Reverse(id));
        } else {
            self.version += 1;
            entry.end(self.now, self.version);
        }
    }

    /// The packets of this tick, none of them longer than `longest`, and all together
    /// not much longer than `budget`. What was sent `again` ticks ago and is not
    /// confirmed is sent once more.
    pub fn pack(&mut self, scene: u32, longest: usize, budget: usize, again: u32) -> Vec<Vec<u8>> {
        let (peers, tick) = (self.peers, self.tick);
        let mut due = vec![];
        for (id, slot) in self.entries.iter_mut().enumerate() {
            let Some(entry) = slot else { continue };
            if matches!(entry.state, State::Waits) && entry.marks[BASE].is_known_to(peers) {
                self.version += 1;
                entry.end(self.now, self.version);
            }
            if let State::Gone(mark) = &entry.state {
                if mark.is_known_to(peers) {
                    *slot = None;
                    self.free.push(Reverse(id as u16));
                } else if mark.is_due(peers, tick, again) {
                    due.push((entry.rank, mark.sent_at, id as u16, 0));
                }
                continue;
            }
            let is_due = |group: &usize| entry.marks[*group].is_due(peers, tick, again);
            let mask = (0..GROUPS)
                .filter(is_due)
                .fold(0, |mask, group| mask | 1 << group);
            if mask != 0 {
                // Those that wait longest come first.
                let last = entry.marks.iter().map(|mark| mark.sent_at);
                let last = last.filter(|&at| at != NEVER).max().unwrap_or(0);
                due.push((entry.rank, last, id as u16, mask));
            }
        }
        due.sort_unstable();

        let mut packets = vec![];
        let (mut packet, mut parts) = (WireWriter::new(), vec![]);
        let mut spent = 0;
        let mut record = WireWriter::new();
        for (_, _, id, mask) in due {
            if spent >= budget {
                break;
            }
            let entry = self.entries[usize::from(id)].as_mut().unwrap();
            record = WireWriter::with_capacity(record.as_slice().len());
            entry.write(id, mask, self.now, &mut record);
            let length = record.as_slice().len();
            debug_assert!(Header::LENGTH + length <= longest, "{length} bytes of {id}");
            if !parts.is_empty() && packet.as_slice().len() + length > longest {
                packets.push(std::mem::take(&mut packet).into_bytes());
                self.sent.push_back(Sent::of(std::mem::take(&mut parts)));
            }
            if parts.is_empty() {
                let header = Header {
                    scene,
                    number: self.first.wrapping_add(self.sent.len() as u32),
                    time: self.now,
                    since: self.since as f32,
                };
                header.write(&mut packet);
                spent += Header::LENGTH;
            }
            packet.write_raw(record.as_slice());
            spent += length;
            entry.note(id, mask, tick, &mut parts);
        }
        if !parts.is_empty() {
            packets.push(packet.into_bytes());
            self.sent.push_back(Sent::of(parts));
        }
        while self.sent.len() > SENT {
            self.sent.pop_front();
            self.first = self.first.wrapping_add(1);
        }
        packets
    }

    /// A client has got these packets.
    pub fn confirm(&mut self, peer: u8, receipt: &Receipt) {
        for back in 0..MEMORY {
            if receipt.mask[back / 64] >> (back % 64) & 1 == 0 {
                continue;
            }
            let number = receipt.last.wrapping_sub(back as u32);
            let index = number.wrapping_sub(self.first) as usize;
            let Some(sent) = self.sent.get_mut(index) else {
                continue;
            };
            if sent.confirmed & peer != 0 {
                continue;
            }
            sent.confirmed |= peer;
            for &(id, group, version) in &sent.parts {
                let entry = self.entries.get_mut(usize::from(id));
                let Some(entry) = entry.and_then(Option::as_mut) else {
                    continue;
                };
                let mark = match (&mut entry.state, usize::from(group)) {
                    (State::Gone(mark), GROUPS) => mark,
                    (_, GROUPS) => continue,
                    (_, group) => &mut entry.marks[group],
                };
                if mark.version == version {
                    mark.confirmed |= peer;
                }
            }
        }
    }
}

impl Sent {
    fn of(parts: Vec<Part>) -> Self {
        Self {
            parts,
            confirmed: 0,
        }
    }
}

impl Entry {
    fn end(&mut self, now: f64, version: u32) {
        let mut mark = Mark::known();
        mark.change(now, version);
        self.state = State::Gone(mark);
    }

    /// A record for the groups that have changed at the same time.
    fn write(&self, id: u16, mut mask: u8, now: f64, out: &mut WireWriter) {
        loop {
            let groups = (0..GROUPS).filter(|group| mask >> group & 1 == 1);
            let times = groups.clone().map(|group| self.marks[group].changed_at);
            let time = match &self.state {
                State::Gone(mark) => mark.changed_at,
                _ => times.fold(f64::MAX, f64::min),
            };
            let groups = groups.filter(|&group| self.marks[group].changed_at == time);
            let record = groups.clone().fold(0, |mask, group| mask | 1 << group);
            write_count(out, usize::from(id));
            let age = ((now - time) * 1000.0).round().min(f64::from(u16::MAX)) as u16;
            if age > 0 {
                out.write_u8(record | IS_LATE);
                out.write_u16(age);
            } else {
                out.write_u8(record);
            }
            for group in groups {
                write_count(out, self.groups[group].len());
                out.write_raw(&self.groups[group]);
            }
            mask &= !record;
            if mask == 0 {
                break;
            }
        }
    }

    fn note(&mut self, id: u16, mask: u8, tick: u32, parts: &mut Vec<Part>) {
        self.was_sent = true;
        if let State::Gone(mark) = &mut self.state {
            mark.sent_at = tick;
            parts.push((id, GROUPS as u8, mark.version));
            return;
        }
        for group in (0..GROUPS).filter(|group| mask >> group & 1 == 1) {
            self.marks[group].sent_at = tick;
            parts.push((id, group as u8, self.marks[group].version));
        }
    }
}

/// The packets that have arrived: the last one, and a bit for each of those before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Receipt {
    pub last: u32,
    pub mask: [u64; MEMORY / 64],
}

impl Receipt {
    /// Whether the packet is new.
    fn note(&mut self, number: u32) -> bool {
        if self.mask == [0; MEMORY / 64] {
            self.last = number;
        }
        let ahead = number.wrapping_sub(self.last) as i32;
        if ahead > 0 {
            let old = self.mask;
            let (words, bits) = (ahead as usize / 64, ahead as usize % 64);
            for (i, word) in self.mask.iter_mut().enumerate() {
                let get = |i: Option<usize>| i.and_then(|i| old.get(i)).copied().unwrap_or(0);
                let from = i.checked_sub(words);
                *word = get(from) << bits;
                if bits > 0 {
                    *word |= get(from.and_then(|i| i.checked_sub(1))) >> (64 - bits);
                }
            }
            self.last = number;
        }
        let back = self.last.wrapping_sub(number) as usize;
        if back >= MEMORY {
            return false;
        }
        let bit = 1 << (back % 64);
        let is_new = self.mask[back / 64] & bit == 0;
        self.mask[back / 64] |= bit;
        is_new
    }
}

#[derive(Debug)]
struct Change {
    /// Of its packet.
    number: u32,
    time: f64,
    /// Seconds since the tick before.
    since: f64,
    /// [`GROUPS`] is the end of the entry.
    group: usize,
    bytes: Vec<u8>,
}

/// An entry as a client knows it.
#[derive(Default)]
pub struct Replica {
    /// The packets that brought the present groups, or the end of all.
    numbers: [Option<u32>; GROUPS],
    queue: VecDeque<Change>,
    groups: [Vec<u8>; GROUPS],
    /// The groups that have arrived.
    has: u8,
    /// The time of the place.
    placed_at: f64,
    /// The groups that have changed since [`Replica::look`].
    changed: u8,
    /// Counts those that had this number.
    life: u32,
    /// The last one that was there when a run ended.
    seen: Option<u32>,
}

/// The way from the place of now to the next one.
pub struct Way<'a> {
    pub to: &'a [u8],
    pub share: f32,
}

impl Replica {
    pub fn group(&self, group: usize) -> &[u8] {
        let bytes = &self.groups[group];
        // The first byte of the base names the other groups.
        &bytes[usize::from(group == BASE && !bytes.is_empty())..]
    }

    /// Whether it can be shown.
    pub fn is_whole(&self) -> bool {
        let Some(&present) = self.groups[BASE].first() else {
            return false;
        };
        present & !self.has == 0
    }

    /// Tells it from another one that had the same number before.
    pub fn life(&self) -> u32 {
        self.life
    }

    /// The groups that have changed since the last time.
    pub fn look(&mut self) -> u8 {
        std::mem::take(&mut self.changed)
    }

    /// Who cannot be shown yet changes once more.
    pub fn put_off(&mut self, changed: u8) {
        self.changed |= changed;
    }

    fn insert(&mut self, change: Change) {
        let is_old = |last: &Option<u32>| {
            last.is_some_and(|last| change.number.wrapping_sub(last) as i32 <= 0)
        };
        let is_late = match self.numbers.get(change.group) {
            Some(last) => is_old(last),
            None => self.numbers.iter().any(is_old),
        };
        if is_late {
            return;
        }
        let later = self.queue.iter().rev().take_while(|c| c.time > change.time);
        let at = self.queue.len() - later.count();
        self.queue.insert(at, change);
    }

    /// Makes the changes up to this time. Whoever comes stays until the next run.
    fn run(&mut self, now: f64) {
        while let Some(change) = self.queue.front() {
            let is_end = change.group == GROUPS;
            let is_new = self.is_whole() && self.seen != Some(self.life);
            if change.time > now || is_end && is_new {
                break;
            }
            let change = self.queue.pop_front().unwrap();
            if is_end {
                self.groups.iter_mut().for_each(Vec::clear);
                self.numbers.fill(Some(change.number));
                self.changed |= std::mem::take(&mut self.has);
                self.life += 1;
                continue;
            }
            if change.group == PLACE {
                self.placed_at = change.time;
            }
            self.has |= 1 << change.group;
            self.changed |= 1 << change.group;
            self.numbers[change.group] = Some(change.number);
            self.groups[change.group] = change.bytes;
        }
        if self.is_whole() {
            self.seen = Some(self.life);
        }
    }

    /// The next place and the share of the way to it.
    pub fn way(&self, now: f64) -> Option<Way<'_>> {
        /// So many ticks may be lost on a way; who was longer at a place has rested there.
        const LOST: f64 = 5.5;
        let mut queue = self.queue.iter().take_while(|c| c.group != GROUPS);
        let next = queue.find(|change| change.group == PLACE)?;
        let whole = next.time - self.placed_at;
        let whole = if whole > LOST * next.since {
            next.since
        } else {
            whole
        };
        let share = 1.0 - (next.time - now) / whole.max(1e-6);
        (share > 0.0).then_some(Way {
            to: &next.bytes,
            share: share.min(1.0) as f32,
        })
    }
}

#[derive(Default)]
pub struct Receiver {
    entries: HashMap<u16, Replica>,
    scene: u32,
    receipt: Receipt,
}

impl Receiver {
    /// Forgets the entries, for a new scene.
    pub fn clear(&mut self, scene: u32) {
        self.entries.clear();
        self.scene = scene;
    }

    pub fn receipt(&self) -> Receipt {
        self.receipt
    }

    /// Takes a packet, and returns the time of the host at which it was sent.
    pub fn take(&mut self, packet: &[u8]) -> Option<f64> {
        let mut packet = WireReader::new(packet);
        let header = Header::read(&mut packet)?;
        if header.scene != self.scene || !self.receipt.note(header.number) {
            return None;
        }
        while packet.remaining() > 0 {
            let id = read_count(&mut packet)? as u16;
            let mask = packet.read_u8()?;
            let age = if mask & IS_LATE != 0 {
                packet.read_u16()?
            } else {
                0
            };
            let time = header.time - f64::from(age) / 1000.0;
            let since = f64::from(header.since);
            let entry = self.entries.entry(id).or_default();
            let mut insert = |group: usize, bytes: Vec<u8>| {
                entry.insert(Change {
                    number: header.number,
                    time,
                    since,
                    group,
                    bytes,
                });
            };
            let mask = mask & !IS_LATE;
            if mask == 0 {
                insert(GROUPS, vec![]);
            }
            for group in (0..GROUPS).filter(|group| mask >> group & 1 == 1) {
                let length = read_count(&mut packet)?;
                let bytes = (0..length)
                    .map(|_| packet.read_u8())
                    .collect::<Option<_>>()?;
                insert(group, bytes);
            }
        }
        Some(header.time)
    }

    /// Brings the entries to this time of the host.
    pub fn run(&mut self, now: f64) {
        self.entries.values_mut().for_each(|entry| entry.run(now));
    }

    /// One that is not whole is not there.
    pub fn entries(&mut self) -> impl Iterator<Item = (u16, &mut Replica)> {
        self.entries.iter_mut().map(|(&id, entry)| (id, entry))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    const LONGEST: usize = 300;
    const PEERS: [u8; 2] = [1, 2];
    const TICK: f64 = 1.0 / 60.0;

    /// Small random numbers.
    struct Dice(u32);

    impl Dice {
        fn below(&mut self, limit: u32) -> u32 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 8) % limit
        }
    }

    type Things = BTreeMap<u16, [Vec<u8>; GROUPS]>;

    /// A host with things that change, and his clients behind bad lines.
    struct Net {
        host: Sender,
        things: Things,
        /// What was there at every tick.
        past: Vec<Things>,
        clients: Vec<Receiver>,
        /// Packets on the way: the tick of the arrival, the client, the packet.
        way: Vec<(usize, usize, Vec<u8>)>,
        dice: Dice,
        loss: u32,
        delay: u32,
        budget: usize,
    }

    impl Net {
        fn new(clients: usize, loss: u32, delay: u32) -> Self {
            Self {
                host: Sender::default(),
                things: Things::new(),
                past: vec![],
                clients: (0..clients).map(|_| Receiver::default()).collect(),
                way: vec![],
                dice: Dice(1),
                loss,
                delay,
                budget: usize::MAX,
            }
        }

        fn now(&self) -> f64 {
            self.past.len() as f64 * TICK
        }

        fn change(&mut self) {
            if self.dice.below(3) == 0 && self.things.len() < 60 {
                let id = self.host.add(0, false);
                let mut groups: [Vec<u8>; GROUPS] = Default::default();
                groups[BASE] = vec![self.dice.below(200) as u8];
                groups[PLACE] = vec![0; 4];
                assert!(self.things.insert(id, groups).is_none(), "{id} is taken");
            }
            let ids: Vec<u16> = self.things.keys().copied().collect();
            for id in ids {
                if self.dice.below(50) == 0 {
                    self.things.remove(&id);
                    self.host.remove(id);
                    continue;
                }
                let group = self.dice.below(3 * GROUPS as u32) as usize;
                if (PLACE..GROUPS).contains(&group) {
                    let bytes = (0..self.dice.below(9)).map(|_| self.dice.0 as u8).collect();
                    self.things.get_mut(&id).unwrap()[group] = bytes;
                }
            }
        }

        fn step(&mut self, changes: bool) {
            let peers = PEERS[..self.clients.len()].iter().sum();
            self.host.begin(self.now(), peers);
            if changes {
                self.change();
            }
            for (&id, groups) in &self.things {
                let mut draft = Draft::default();
                for (group, bytes) in groups.iter().enumerate() {
                    draft.group(group, |out| out.write_raw(bytes));
                }
                self.host.put(id, &draft);
            }
            let tick = self.past.len();
            for packet in self.host.pack(0, LONGEST, self.budget, 6) {
                assert!(packet.len() <= LONGEST);
                for client in 0..self.clients.len() {
                    if self.dice.below(100) >= self.loss {
                        let at = tick + self.dice.below(self.delay + 1) as usize;
                        self.way.push((at, client, packet.clone()));
                    }
                }
            }
            let (here, way) = (self.way.drain(..)).partition(|(at, ..)| *at <= tick);
            self.way = way;
            let here: Vec<(usize, usize, Vec<u8>)> = here;
            for (_, client, packet) in here {
                self.clients[client].take(&packet);
            }
            for (client, peer) in self.clients.iter().zip(PEERS) {
                if self.dice.below(100) >= self.loss {
                    self.host.confirm(peer, &client.receipt());
                }
            }
            self.past.push(self.things.clone());
        }

        fn seen(&mut self, client: usize, now: f64) -> Things {
            let client = &mut self.clients[client];
            // Everybody who came and went stays for one of the runs.
            (0..99).for_each(|_| client.run(now));
            let whole = client.entries().filter(|(_, entry)| entry.is_whole());
            let groups = |entry: &Replica| std::array::from_fn(|g| entry.group(g).to_vec());
            whole.map(|(id, entry)| (id, groups(entry))).collect()
        }
    }

    #[test]
    fn every_tick_comes_back_as_it_was() {
        let mut net = Net::new(1, 0, 3);
        for tick in 0..600 {
            net.step(true);
            if let Some(shown) = usize::checked_sub(tick, 3) {
                let seen = net.seen(0, shown as f64 * TICK);
                assert_eq!(seen, net.past[shown], "tick {shown}");
            }
        }
        assert!(net.past.iter().any(|things| things.len() > 10));
    }

    #[test]
    fn what_is_lost_comes_later() {
        let mut net = Net::new(2, 30, 12);
        for _ in 0..600 {
            net.step(true);
        }
        for _ in 0..120 {
            net.step(false);
        }
        for client in 0..2 {
            assert_eq!(net.seen(client, net.now()), net.things);
        }
        let quiet = net.host.pack(0, LONGEST, usize::MAX, 6);
        assert!(quiet.is_empty(), "all is confirmed");
    }

    #[test]
    fn a_late_client_gets_everything() {
        let mut net = Net::new(1, 10, 3);
        for _ in 0..300 {
            net.step(true);
        }
        net.clients.push(Receiver::default());
        for _ in 0..60 {
            net.step(false);
        }
        assert_eq!(net.seen(1, net.now()), net.things);
    }

    #[test]
    fn a_narrow_line_takes_more_ticks() {
        let mut net = Net::new(1, 0, 0);
        net.budget = 400;
        for id in 0..200 {
            assert_eq!(net.host.add(0, false), id);
            let bytes: [Vec<u8>; GROUPS] = std::array::from_fn(|_| vec![id as u8; 4]);
            net.things.insert(id, bytes);
        }
        net.step(false);
        let first = net.seen(0, net.now()).len();
        assert!((5..30).contains(&first), "{first}");
        for _ in 0..40 {
            net.step(false);
        }
        assert_eq!(net.seen(0, net.now()), net.things);
    }

    /// One thing with a place on a line.
    fn walk(places: &[(f64, u8)]) -> Receiver {
        let (mut host, mut client) = (Sender::default(), Receiver::default());
        let id = host.add(0, false);
        for &(time, place) in places {
            host.begin(time, 1);
            let mut draft = Draft::default();
            draft.group(BASE, |out| out.write_u8(7));
            draft.group(PLACE, |out| out.write_u8(place));
            host.put(id, &draft);
            for packet in host.pack(0, LONGEST, usize::MAX, 6) {
                client.take(&packet);
            }
        }
        client
    }

    fn way(client: &mut Receiver, now: f64) -> (u8, Option<(u8, f32)>) {
        client.run(now);
        let (_, entry) = client.entries().next().unwrap();
        let way = entry.way(now).map(|way| (way.to[0], way.share));
        (entry.group(PLACE)[0], way)
    }

    #[test]
    fn a_place_runs_to_the_next_one() {
        let mut client = walk(&[
            (1.0, 10),
            (1.1, 20),
            (1.2, 20),
            (1.3, 20),
            (2.0, 20),
            (2.1, 30),
        ]);
        assert_eq!(way(&mut client, 1.0), (10, None));
        let (from, next) = way(&mut client, 1.05);
        let (to, share) = next.unwrap();
        assert_eq!((from, to), (10, 20));
        assert!((share - 0.5).abs() < 1e-3);
        // It rests until the tick before the next step.
        assert_eq!(way(&mut client, 1.6), (20, None));
        assert_eq!(way(&mut client, 1.99), (20, None));
        let (_, next) = way(&mut client, 2.075);
        assert!((next.unwrap().1 - 0.75).abs() < 1e-3);
        assert_eq!(way(&mut client, 2.1), (30, None));
    }

    #[test]
    fn an_event_ends_only_after_everybody_has_seen_it() {
        let (mut host, mut client) = (Sender::default(), Receiver::default());
        let mut draft = Draft::default();
        draft.group(BASE, |out| out.write_u8(7));
        for is_event in [true, false] {
            host.begin(1.0, 1);
            let id = host.add(0, is_event);
            host.put(id, &draft);
            let lost = host.pack(0, LONGEST, usize::MAX, 1);
            assert_eq!(lost.len(), 1);
            host.remove(id);
            let mut lives = 0;
            for tick in 1..6 {
                let now = 1.0 + f64::from(tick);
                host.begin(now, 1);
                for packet in host.pack(0, LONGEST, usize::MAX, 1) {
                    client.take(&packet);
                }
                client.run(now);
                let whole = client.entries().filter(|(_, entry)| entry.is_whole());
                lives += whole.count();
                host.confirm(1, &client.receipt());
            }
            assert_eq!(lives > 0, is_event);
            assert!(host.entries[usize::from(id)].is_none());
        }
    }

    #[test]
    fn nobody_comes_and_goes_unseen() {
        let (mut host, mut client) = (Sender::default(), Receiver::default());
        let mut draft = Draft::default();
        draft.group(BASE, |out| out.write_u8(7));
        host.begin(1.0, 1);
        let id = host.add(0, false);
        host.put(id, &draft);
        for time in [1.0, 2.0] {
            host.begin(time, 1);
            for packet in host.pack(0, LONGEST, usize::MAX, 9) {
                client.take(&packet);
            }
            if time == 1.0 {
                host.remove(id);
            }
        }
        let whole = [(); 3].map(|()| {
            client.run(9.0);
            client.entries().next().unwrap().1.is_whole()
        });
        assert_eq!(whole, [true, false, false]);
    }

    #[test]
    fn a_number_is_taken_again_by_something_else() {
        let (mut host, mut client) = (Sender::default(), Receiver::default());
        let mut lives = vec![];
        for (time, kind) in [(1.0, 7), (2.0, 8)] {
            host.begin(time, 1);
            let id = host.add(0, false);
            assert_eq!(id, 0);
            let mut draft = Draft::default();
            draft.group(BASE, |out| out.write_u8(kind));
            if kind == 7 {
                draft.group(3, |out| out.write_u8(1));
            }
            host.put(id, &draft);
            for part in 0..3 {
                host.begin(time + f64::from(part) * 0.1, 1);
                for packet in host.pack(0, LONGEST, usize::MAX, 9) {
                    client.take(&packet);
                }
                host.confirm(1, &client.receipt());
                if part == 0 {
                    client.run(time);
                    let (_, entry) = client.entries().next().unwrap();
                    assert!(entry.is_whole());
                    assert_eq!(entry.group(BASE), [kind]);
                    assert_eq!(entry.group(3).is_empty(), kind == 8);
                    lives.push(entry.life());
                    host.remove(id);
                }
            }
        }
        assert_ne!(lives[0], lives[1]);
    }

    #[test]
    fn a_late_receipt_does_not_speak_of_the_next_one() {
        let mut host = Sender::default();
        let say = |host: &mut Sender, time: f64, kind: u8| {
            host.begin(time, 3);
            let id = host.add(0, false);
            let mut draft = Draft::default();
            draft.group(BASE, |out| out.write_u8(kind));
            host.put(id, &draft);
            (id, host.pack(0, LONGEST, usize::MAX, 9).remove(0))
        };
        let end = |host: &mut Sender, time: f64, id: u16| {
            host.remove(id);
            host.begin(time, 3);
            host.pack(0, LONGEST, usize::MAX, 9).remove(0)
        };
        let receipt = |packets: &[&Vec<u8>]| {
            let mut client = Receiver::default();
            for packet in packets {
                client.take(packet);
            }
            client.receipt()
        };
        let (id, first) = say(&mut host, 1.0, 7);
        let first_end = end(&mut host, 2.0, id);
        for peer in PEERS {
            host.confirm(peer, &receipt(&[&first_end]));
        }
        host.pack(0, LONGEST, usize::MAX, 9);
        // The first one comes only now, and the second one gets lost.
        let (next, second) = say(&mut host, 3.0, 8);
        assert_eq!(next, id);
        for peer in PEERS {
            host.confirm(peer, &receipt(&[&first, &first_end]));
        }
        host.begin(9.0, 3);
        assert!(!host.pack(0, LONGEST, usize::MAX, 1).is_empty());
        // The same for the ends.
        host.confirm(1, &receipt(&[&second]));
        let second_end = end(&mut host, 10.0, id);
        host.confirm(1, &receipt(&[&second_end]));
        host.confirm(2, &receipt(&[&first_end]));
        assert!(host.entries[usize::from(id)].is_some());
    }

    #[test]
    fn a_receipt_names_the_last_packets() {
        let mut dice = Dice(5);
        let (mut receipt, mut got, mut number) = (Receipt::default(), vec![], 1000_u32);
        for _ in 0..2000 {
            number += dice.below(4);
            let late = number - dice.below(90).min(number);
            let is_new = !got.contains(&late);
            assert_eq!(receipt.note(late), is_new, "{late}");
            got.push(late);
            let last = *got.iter().max().unwrap();
            assert_eq!(receipt.last, last);
            for back in 0..MEMORY as u32 {
                let bit = receipt.mask[back as usize / 64] >> (back % 64) & 1 == 1;
                assert_eq!(bit, got.contains(&(last - back)), "{last} - {back}");
            }
        }
        assert!(receipt.note(receipt.last + 1000));
        assert_eq!(receipt.mask, [1, 0, 0, 0]);
    }
}
