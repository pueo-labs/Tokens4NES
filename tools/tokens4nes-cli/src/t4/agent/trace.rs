//! The trace: a 16-byte header and 8 bytes per event (docs/agent-kit.md, section 3.13).

use super::layout::*;
use std::fmt::Write;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trace {
    pub machine: u8,
    pub agents: u16,
    pub seed: u16,
    pub epoch: u16,
    pub events: Vec<Event>,
    /// Tick of the newest event, so the next one can store the gap.
    last_tick: u64,
}

/// Something from outside the kit, with the tick it happened on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Begin { agent: u8, goal: u8 },
    Text(String),
    Pad(u8),
    Cue { number: u8, value: i16 },
}

impl Trace {
    pub fn new(machine: u8, agents: u16, seed: u16) -> Self {
        Self {
            machine,
            agents,
            seed,
            ..Self::default()
        }
    }

    pub fn push(&mut self, tick: u64, who: u8, kind: u8, a: u8, b: u8, value: i16) {
        let mut gap = tick - self.last_tick;
        while gap > u64::from(u16::MAX) {
            self.events.push(Event {
                kind: event::INPUT,
                who,
                ticks: u16::MAX,
                ..Event::default()
            });
            gap -= u64::from(u16::MAX);
        }
        self.last_tick = tick;
        self.events.push(Event {
            kind,
            who,
            ticks: gap as u16,
            a,
            b,
            value,
        });
    }

    /// Raw bytes, seven to an event.
    pub fn data(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(7) {
            let mut raw = [0; Event::SIZE];
            raw[0] = event::DATA;
            raw[1..=part.len()].copy_from_slice(part);
            self.events.push(Event::decode(&raw).expect("event width"));
        }
    }

    /// The seven raw bytes of a data event.
    pub fn raw(event: &Event) -> [u8; 7] {
        event.encode()[1..].try_into().expect("event width")
    }

    /// Ticks since power on, for each event. Data events share the tick of the event before.
    pub fn times(&self) -> Vec<u64> {
        let mut tick = 0;
        let step = |event: &Event| {
            tick += if event.kind == event::DATA {
                0
            } else {
                u64::from(event.ticks)
            };
            tick
        };
        self.events.iter().map(step).collect()
    }

    /// The `length` bytes stored in the data events after position `at`.
    pub fn bytes_after(&self, at: usize, length: usize) -> Vec<u8> {
        let data = self.events[at + 1..]
            .iter()
            .take_while(|event| event.kind == event::DATA);
        let mut bytes: Vec<u8> = data.flat_map(Self::raw).collect();
        bytes.truncate(length);
        bytes
    }

    /// Every outside input with its tick, which is all a replay needs besides the answers.
    pub fn inputs(&self) -> Vec<(u64, Input)> {
        let events = self.events.iter().zip(self.times()).enumerate();
        let read = |(at, (event, tick)): (usize, (&Event, u64))| {
            let input = match (event.kind, event.a) {
                (event::BEGIN, goal) => Input::Begin {
                    agent: event.who >> 4,
                    goal,
                },
                (event::INPUT, input::TEXT) => {
                    let bytes = self.bytes_after(at, event.b.into());
                    Input::Text(String::from_utf8_lossy(&bytes).into_owned())
                }
                (event::INPUT, input::PAD) => Input::Pad(event.b),
                (event::INPUT, input::CUE) => Input::Cue {
                    number: event.b,
                    value: event.value,
                },
                _ => return None,
            };
            Some((tick, input))
        };
        events.filter_map(read).collect()
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let body: Vec<u8> = self.events.iter().flat_map(Event::encode).collect();
        let head = TraceHead {
            magic: MAGIC,
            version: limit::TRACE_VERSION,
            machine: self.machine,
            agents: self.agents,
            seed: self.seed,
            epoch: self.epoch,
            count: self.events.len() as u16,
            crc: crc16(&body),
        };
        [&head.encode()[..], &body].concat()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let (head, body) = bytes
            .split_at_checked(TraceHead::SIZE)
            .ok_or("the trace header is cut short")?;
        let head = TraceHead::decode(head).expect("header width");
        if head.magic != MAGIC || head.version != limit::TRACE_VERSION {
            return Err("this is not a version 1 agent trace".into());
        }
        if body.len() != usize::from(head.count) * Event::SIZE {
            return Err(format!(
                "the header promises {} events, and {} bytes follow",
                head.count,
                body.len()
            ));
        }
        if crc16(body) != head.crc {
            return Err("the trace is damaged: its checksum does not match".into());
        }
        let events: Vec<Event> = body.chunks(Event::SIZE).filter_map(Event::decode).collect();
        let (machine, agents, seed, epoch) = (head.machine, head.agents, head.seed, head.epoch);
        let mut trace = Self {
            machine,
            agents,
            seed,
            epoch,
            events,
            last_tick: 0,
        };
        trace.last_tick = trace.times().last().copied().unwrap_or(0);
        Ok(trace)
    }

    /// What a machine still has when its ring holds only `room` events.
    pub fn newest(&self, room: usize) -> &[Event] {
        &self.events[self.events.len().saturating_sub(room)..]
    }
}

/// One event in words, for reports and for comments in recorded runs.
pub fn describe(event: &Event) -> String {
    if event.kind == event::DATA {
        let raw = Trace::raw(event);
        let text: String = raw
            .iter()
            .map(|b| {
                if (32..127).contains(b) {
                    *b as char
                } else {
                    '.'
                }
            })
            .collect();
        return format!("DATA {raw:02x?} {text}");
    }
    let (agent, step) = (event.who >> 4, event.who & 15);
    let mut line = format!(
        "{} agent {agent} step {step}",
        name_of(event::ALL, event.kind)
    );
    let a = match event.kind {
        event::INPUT => name_of(input::ALL, event.a),
        event::CHECK => name_of(refusal::ALL, event.a),
        event::CONSENT => name_of(consent::ALL, event.a),
        event::PROPOSAL => name_of(proposal::ALL, event.a),
        event::RESULT => name_of(result::ALL, event.a),
        event::END => name_of(stop::ALL, event.a),
        event::POST => name_of(post::ALL, event.a),
        event::STALE => name_of(dropped::ALL, event.a),
        _ => "",
    };
    let _ = match a {
        "" => write!(line, " a {}", event.a),
        name => write!(line, " {name}"),
    };
    let _ = write!(
        line,
        " b {} value {} after {}",
        event.b, event.value, event.ticks
    );
    line
}

/// The first place two traces part, with up to five events before it.
pub fn difference(wanted: &[Event], found: &[Event]) -> Option<String> {
    let length = wanted.len().max(found.len());
    let at = (0..length).find(|at| wanted.get(*at) != found.get(*at))?;
    let show = |event: Option<&Event>| event.map_or("nothing more".into(), describe);
    let mut report = format!("first difference at event {at}\n");
    for (before, event) in wanted
        .iter()
        .enumerate()
        .take(at)
        .skip(at.saturating_sub(5))
    {
        let _ = writeln!(report, "  {before:4}  same    {}", describe(event));
    }
    let _ = writeln!(report, "  {at:4}  wanted  {}", show(wanted.get(at)));
    let _ = write!(report, "  {at:4}  found   {}", show(found.get(at)));
    Some(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Trace {
        let mut trace = Trace {
            machine: 3,
            agents: 7,
            seed: 9,
            epoch: 41,
            ..Trace::default()
        };
        trace.push(0, 0, event::BEGIN, 1, 8, 900);
        trace.push(0, 0, event::INPUT, input::TEXT, 9, 0);
        trace.data(b"NOTE THIS");
        trace.push(70_000, 1, event::END, stop::DONE, 1, 0);
        trace
    }

    #[test]
    fn a_trace_survives_bytes_and_long_waits() {
        let trace = sample();
        assert_eq!(Trace::from_bytes(&trace.to_bytes()).unwrap(), trace);
        assert_eq!(trace.times().last(), Some(&70_000));
        assert_eq!(trace.inputs()[1], (0, Input::Text("NOTE THIS".into())));
        assert_eq!(trace.newest(2).len(), 2);
    }

    #[test]
    fn one_wrong_bit_anywhere_in_the_events_is_reported() {
        let bytes = sample().to_bytes();
        for bit in TraceHead::SIZE * 8..bytes.len() * 8 {
            let mut hurt = bytes.clone();
            hurt[bit / 8] ^= 1 << (bit % 8);
            assert!(Trace::from_bytes(&hurt).is_err(), "bit {bit}");
        }
        assert!(Trace::from_bytes(&bytes[..bytes.len() - 1]).is_err());
        assert!(Trace::from_bytes(&bytes[..9]).is_err());
    }

    #[test]
    fn the_first_difference_comes_with_five_events_before_it() {
        let mut long = Trace::default();
        (0..9).for_each(|at| long.push(at, 1, event::CARD, 1, 1, 0));
        let mut other = long.clone();
        assert!(difference(&long.events, &other.events).is_none());
        other.events[7].value = 5;
        let report = difference(&long.events, &other.events).unwrap();
        assert!(report.starts_with("first difference at event 7"));
        assert_eq!(report.matches("same").count(), 5);
        assert!(
            difference(&long.events, &long.events[..8])
                .unwrap()
                .contains("nothing more")
        );
    }
}
