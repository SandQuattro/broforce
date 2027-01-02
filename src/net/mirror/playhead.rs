//! When the client shows what.

use std::collections::VecDeque;

const TICK: f64 = 1.0 / 60.0;
/// Seconds of arrivals that count.
const WINDOW: f64 = 2.0;
/// A tick must have come before the one after it is on its way.
const AHEAD: f64 = 1.25 * TICK;
/// Who is later than this is not waited for.
const LONGEST_WAIT: f64 = 0.15;
/// The share of the packets that may come too late.
const LATE: f64 = 0.05;
/// Seconds per second of a correction nobody sees.
const SLIDE: f64 = 0.05;
/// A difference that is not made up for, but jumped over.
const JUMP: f64 = 0.25;

/// The time of the host that the client shows: late enough for most of the packets.
#[derive(Default)]
pub struct Playhead {
    /// When a packet came, and how far the clock of the host was ahead in it.
    arrivals: VecDeque<(f64, f64)>,
    /// The time of the host at 0 here.
    start: Option<f64>,
    asked_at: f64,
    time: f64,
}

impl Playhead {
    /// A packet of the time `sent` of the host has come.
    pub fn note(&mut self, now: f64, sent: f64) {
        self.arrivals.push_back((now, sent - now));
        while self
            .arrivals
            .front()
            .is_some_and(|(at, _)| now - at > WINDOW)
        {
            self.arrivals.pop_front();
        }
    }

    fn wanted(&self) -> Option<f64> {
        let mut leads: Vec<f64> = self.arrivals.iter().map(|(_, lead)| *lead).collect();
        leads.sort_by(f64::total_cmp);
        let late = leads.get((leads.len() as f64 * LATE) as usize)?;
        Some(late.max(leads.last()? - LONGEST_WAIT) - AHEAD)
    }

    /// The time of the host to show now. It never runs back.
    pub fn at(&mut self, now: f64) -> f64 {
        if let Some(wanted) = self.wanted() {
            let step = SLIDE * (now - self.asked_at).max(0.0);
            self.start = Some(match self.start {
                Some(start) if (wanted - start).abs() < JUMP => {
                    wanted.clamp(start - step, start + step)
                }
                _ => wanted,
            });
        }
        self.asked_at = now;
        if let Some(start) = self.start {
            self.time = self.time.max(now + start);
        }
        self.time
    }

    /// The host is another one.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The delays behind the host, whose clock is 100 s ahead, while the packets of
    /// `seconds` come `way(tick)` seconds after they have been sent.
    fn delays(playhead: &mut Playhead, from: f64, seconds: f64, way: fn(usize) -> f64) -> Vec<f64> {
        let ticks = (seconds / TICK) as usize;
        let mut packets: Vec<(f64, f64)> = (0..ticks)
            .map(|tick| (tick as f64 * TICK, way(tick)))
            .map(|(sent, way)| (from + sent + way, from + sent + 100.0))
            .collect();
        packets.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut packets = packets.into_iter().peekable();
        (0..ticks)
            .map(|tick| {
                let now = from + tick as f64 * TICK;
                while let Some((at, sent)) = packets.next_if(|(at, _)| *at <= now) {
                    playhead.note(at, sent);
                }
                now + 100.0 - playhead.at(now)
            })
            .collect()
    }

    #[test]
    fn a_steady_line_costs_the_way_and_a_tick() {
        let delays = delays(&mut Playhead::default(), 0.0, 1.0, |_| 0.03);
        let last = delays.last().unwrap();
        assert!((last - 0.03 - AHEAD).abs() < 1e-6, "{last}");
    }

    #[test]
    fn an_uneven_line_waits_for_most_of_the_packets() {
        let way = |tick: usize| 0.03 + [0.0, 0.01, 0.04, 0.02][tick % 4];
        let delays = delays(&mut Playhead::default(), 0.0, 6.0, way);
        let last = delays.last().unwrap();
        assert!((last - 0.07 - AHEAD).abs() < 2e-3, "{last}");
    }

    #[test]
    fn time_slides_to_a_new_delay_and_never_runs_back() {
        let mut playhead = Playhead::default();
        delays(&mut playhead, 0.0, 3.0, |_| 0.03);
        let slower = delays(&mut playhead, 3.0, 6.0, |_| 0.13);
        assert!(
            slower
                .windows(2)
                .all(|pair| (pair[1] - pair[0]).abs() <= TICK * SLIDE + 1e-9)
        );
        assert!((slower.last().unwrap() - 0.13 - AHEAD).abs() < 1e-3);
        let faster = delays(&mut playhead, 9.0, 6.0, |_| 0.03);
        assert!((faster.last().unwrap() - 0.03 - AHEAD).abs() < 1e-3);
    }
}
