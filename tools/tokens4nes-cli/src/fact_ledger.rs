//! Typed Fact Ledger on Battery Gallery Slots & State Card Compiler (#150).
//!
//! Parity tier: `synthetic-fixture` (exact 6502-vs-Rust storage, resolution,
//! card compilation, power-cut recovery, and write-protection verification on
//! SXROM and EWROM; does not execute `src/model/forward.inc`).
//!
//! Mirrors `src/save/ledger.inc` bit-for-bit on gallery kind 5 (`FACT_LEDGER`):
//! - Typed fact records with key, scope, type (`U8`, `U16_LE`, `MASK8`, `TEXT_ASCII`),
//!   flags (`CLEARED`, `SHARED_SNAPSHOT`, `WITHHELD`, `SESSION_ONLY`), provenance
//!   (`PLAYER_ACTION`, `GAME_RULE`, `SHARE_COPY`), and bounded value (`<= 26` B).
//! - Deterministic `FL_CARD_V1` state card compiler (`<= 8` entries, `<= 128` B,
//!   ascending-key order, CRC-16/CCITT-FALSE seal, withheld-fact exclusion).
//! - Fail-closed stale-card drift, corruption, cross-scope leakage, mutation
//!   directive, and factual-slot abstention guards.
//! - Portable JSON scenario runner (`test/memory/fact-ledger-scenarios.json`)
//!   designed to be shared with Tokens4SNES.
//! - Dual-mapper 6502 cartridge verification (`examples/fact_ledger/rom_sxrom.s`
//!   and `rom_mmc5.s`) with switchable `BANK01` residency, `< 128` B fixed-bank
//!   trampoline measurement, exact 6502 cycle timing, and every-store power-cut
//!   recovery sweeps on both SXROM (MMC1B) and EWROM (MMC5).

use crate::nes_emu::{CYCLES_PER_FRAME, capture_bank3_store_snapshots, run_ledger_trace};
use crate::nes2::sha256_hex;
use crate::run_directory::RunDirectory;
use crate::save::{self, FACT_LEDGER, Gallery, SAV_BYTES, Slot, crc16};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::Path;
use std::process::Command;

pub const FL_HDR_LEN: usize = 6;
pub const FL_MAX_VAL: usize = 26;
pub const FL_MAX_PAYLOAD: usize = FL_HDR_LEN + FL_MAX_VAL;

pub const FL_FLAG_CLEARED: u8 = 0x01;
pub const FL_FLAG_SHARED: u8 = 0x02;
pub const FL_FLAG_WITHHELD: u8 = 0x04;
pub const FL_FLAG_SESSION: u8 = 0x08;
pub const FL_FLAG_RESERVED_MASK: u8 = 0xF0;

pub const FL_CARD_VER: u8 = 1;
pub const FL_CARD_HDR: usize = 10;
pub const FL_CARD_MAX_ENTRIES: usize = 8;
pub const FL_CARD_MAX_BYTES: usize = 128;
pub const FL_CARD_MAX_PAYLOAD: usize = FL_CARD_MAX_BYTES - FL_CARD_HDR;

pub const FL_SESS_SLOTS: usize = 4;
pub const FL_MAX_TRAMPOLINE_BYTES: usize = 128;

const H_CYCLE_MARK_ADDR: u16 = 0x05F0;
const H_MODE_OFFSET: usize = 0x0F00; // $6F00 in PRG-RAM bank 0

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FactType {
    U8 = 1,
    U16Le = 2,
    Mask8 = 3,
    TextAscii = 4,
}

impl FactType {
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            1 => Some(Self::U8),
            2 => Some(Self::U16Le),
            3 => Some(Self::Mask8),
            4 => Some(Self::TextAscii),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::U16Le => "u16",
            Self::Mask8 => "mask8",
            Self::TextAscii => "text",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "u8" => Some(Self::U8),
            "u16" | "u16_le" => Some(Self::U16Le),
            "mask8" => Some(Self::Mask8),
            "text" | "text_ascii" => Some(Self::TextAscii),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FactSource {
    PlayerAction = 1,
    GameRule = 2,
    ShareCopy = 3,
}

impl FactSource {
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            1 => Some(Self::PlayerAction),
            2 => Some(Self::GameRule),
            3 => Some(Self::ShareCopy),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::PlayerAction => "player",
            Self::GameRule => "game",
            Self::ShareCopy => "share",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s {
            "player" | "player_action" => Some(Self::PlayerAction),
            "game" | "game_rule" => Some(Self::GameRule),
            "share" | "share_copy" => Some(Self::ShareCopy),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LedgerError {
    Malformed,
    Overflow,
    WriteFail,
    NotFound,
    CardOverflow,
    StaleCard,
    SlotOverflow,
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Malformed => "malformed or untyped fact record",
            Self::Overflow => "fact value exceeds 26-byte payload cap",
            Self::WriteFail => "battery slot write verification failed",
            Self::NotFound => "fact not found or cleared",
            Self::CardOverflow => "compiled state card exceeds 8-entry or 128-byte cap",
            Self::StaleCard => "state card is stale or from another scope",
            Self::SlotOverflow => "ledger slot capacity reached",
        };
        f.write_str(s)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FactRecord {
    pub key: u8,
    pub scope: u8,
    pub fact_type: FactType,
    pub flags: u8,
    pub source: FactSource,
    pub value: Vec<u8>,
}

impl FactRecord {
    pub fn text(key: u8, scope: u8, source: FactSource, text: &str) -> Self {
        Self {
            key,
            scope,
            fact_type: FactType::TextAscii,
            flags: 0,
            source,
            value: text.as_bytes().to_vec(),
        }
    }

    pub fn u8_fact(key: u8, scope: u8, source: FactSource, value: u8) -> Self {
        Self {
            key,
            scope,
            fact_type: FactType::U8,
            flags: 0,
            source,
            value: vec![value],
        }
    }

    pub fn mask8(key: u8, scope: u8, source: FactSource, mask: u8) -> Self {
        Self {
            key,
            scope,
            fact_type: FactType::Mask8,
            flags: 0,
            source,
            value: vec![mask],
        }
    }

    #[cfg(test)]
    pub fn u16_fact(key: u8, scope: u8, source: FactSource, value: u16) -> Self {
        Self {
            key,
            scope,
            fact_type: FactType::U16Le,
            flags: 0,
            source,
            value: value.to_le_bytes().to_vec(),
        }
    }

    pub fn with_flags(mut self, flags: u8) -> Self {
        self.flags = flags;
        self
    }

    pub fn validate(&self) -> Result<(), LedgerError> {
        if self.key == 0 {
            return Err(LedgerError::Malformed);
        }
        if (self.flags & FL_FLAG_RESERVED_MASK) != 0 {
            return Err(LedgerError::Malformed);
        }
        if self.value.len() > FL_MAX_VAL || FL_HDR_LEN + self.value.len() > FACT_LEDGER.max_len {
            return Err(LedgerError::Overflow);
        }
        if (self.flags & FL_FLAG_CLEARED) != 0 {
            if (self.flags & (FL_FLAG_SHARED | FL_FLAG_WITHHELD)) != 0 || !self.value.is_empty() {
                return Err(LedgerError::Malformed);
            }
            return Ok(());
        }
        match self.fact_type {
            FactType::U8 | FactType::Mask8 => {
                if self.value.len() != 1 {
                    return Err(LedgerError::Malformed);
                }
            }
            FactType::U16Le => {
                if self.value.len() != 2 {
                    return Err(LedgerError::Malformed);
                }
            }
            FactType::TextAscii => {
                if self.value.is_empty() || !self.value.iter().all(|&b| (0x20..=0x7E).contains(&b))
                {
                    return Err(LedgerError::Malformed);
                }
            }
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>, LedgerError> {
        self.validate()?;
        let mut out = Vec::with_capacity(FL_HDR_LEN + self.value.len());
        out.push(self.key);
        out.push(self.scope);
        out.push(self.fact_type as u8);
        out.push(self.flags);
        out.push(self.source as u8);
        out.push(self.value.len() as u8);
        out.extend_from_slice(&self.value);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, LedgerError> {
        if bytes.len() < FL_HDR_LEN || bytes.len() > FL_MAX_PAYLOAD {
            return Err(LedgerError::Malformed);
        }
        let fact_type = FactType::from_byte(bytes[2]).ok_or(LedgerError::Malformed)?;
        let source = FactSource::from_byte(bytes[4]).ok_or(LedgerError::Malformed)?;
        let vlen = usize::from(bytes[5]);
        if FL_HDR_LEN + vlen != bytes.len() {
            return Err(LedgerError::Malformed);
        }
        let rec = Self {
            key: bytes[0],
            scope: bytes[1],
            fact_type,
            flags: bytes[3],
            source,
            value: bytes[FL_HDR_LEN..].to_vec(),
        };
        rec.validate()?;
        Ok(rec)
    }

    pub fn value_display(&self) -> String {
        if (self.flags & FL_FLAG_CLEARED) != 0 {
            return "<CLEARED>".into();
        }
        match self.fact_type {
            FactType::U8 => format!("{}", self.value[0]),
            FactType::U16Le => format!("{}", u16::from_le_bytes([self.value[0], self.value[1]])),
            FactType::Mask8 => format!("0x{:02X}", self.value[0]),
            FactType::TextAscii => String::from_utf8_lossy(&self.value).into_owned(),
        }
    }

    pub fn format_line(&self) -> String {
        format!(
            "S{} K{} {}={} SRC={} FLAGS=0x{:02X}",
            self.scope,
            self.key,
            self.fact_type.name(),
            self.value_display(),
            self.source.name(),
            self.flags
        )
    }

    pub fn to_json(&self) -> Value {
        let mut flag_names = Vec::new();
        if (self.flags & FL_FLAG_CLEARED) != 0 {
            flag_names.push("cleared");
        }
        if (self.flags & FL_FLAG_SHARED) != 0 {
            flag_names.push("shared");
        }
        if (self.flags & FL_FLAG_WITHHELD) != 0 {
            flag_names.push("withheld");
        }
        if (self.flags & FL_FLAG_SESSION) != 0 {
            flag_names.push("session");
        }
        let text = if self.fact_type == FactType::TextAscii && (self.flags & FL_FLAG_CLEARED) == 0 {
            Some(String::from_utf8_lossy(&self.value).into_owned())
        } else {
            None
        };
        json!({
            "key": self.key,
            "scope": self.scope,
            "type": self.fact_type.name(),
            "flags": self.flags,
            "flag_names": flag_names,
            "source": self.source.name(),
            "value_bytes": self.value,
            "text": text,
        })
    }

    pub fn from_json(v: &Value) -> Result<Self, String> {
        let u8_field = |k: &str| {
            v[k].as_u64()
                .filter(|&n| n < 256)
                .map(|n| n as u8)
                .ok_or_else(|| format!("fact field {k}"))
        };
        let key = u8_field("key")?;
        let scope = u8_field("scope")?;
        let fact_type = v["type"]
            .as_str()
            .and_then(FactType::from_name)
            .ok_or("fact field type")?;
        let flags = u8_field("flags")?;
        let source = v["source"]
            .as_str()
            .and_then(FactSource::from_name)
            .ok_or("fact field source")?;
        let value: Vec<u8> = v["value_bytes"]
            .as_array()
            .ok_or("fact field value_bytes")?
            .iter()
            .map(|x| {
                x.as_u64()
                    .filter(|&n| n < 256)
                    .map(|n| n as u8)
                    .ok_or_else(|| "fact value_bytes element".to_string())
            })
            .collect::<Result<_, _>>()?;
        let rec = Self {
            key,
            scope,
            fact_type,
            flags,
            source,
            value,
        };
        rec.validate().map_err(|e| e.to_string())?;
        Ok(rec)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardEntry {
    pub key: u8,
    pub fact_type: FactType,
    pub flags: u8,
    pub source: FactSource,
    pub value: Vec<u8>,
}

impl CardEntry {
    pub fn value_display(&self) -> String {
        match self.fact_type {
            FactType::U8 => format!("{}", self.value[0]),
            FactType::U16Le => format!("{}", u16::from_le_bytes([self.value[0], self.value[1]])),
            FactType::Mask8 => format!("0x{:02X}", self.value[0]),
            FactType::TextAscii => String::from_utf8_lossy(&self.value).into_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateCard {
    pub scope: u8,
    pub ledger_seq: u8,
    pub revision: u8,
    pub entries: Vec<CardEntry>,
    pub crc16: u16,
    pub bytes: Vec<u8>,
}

impl StateCard {
    /// Canonical compact prompt view that the model reads instead of raw chat history.
    pub fn prompt_text(&self) -> String {
        let mut out = format!("CARD S{} R{}", self.scope, self.revision);
        for e in &self.entries {
            out.push_str(&format!(" K{}={}", e.key, e.value_display()));
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, LedgerError> {
        if bytes.len() < FL_CARD_HDR || bytes.len() > FL_CARD_MAX_BYTES {
            return Err(LedgerError::Malformed);
        }
        if &bytes[0..2] != b"FC" || bytes[2] != FL_CARD_VER {
            return Err(LedgerError::Malformed);
        }
        let scope = bytes[3];
        let ledger_seq = bytes[4];
        let revision = bytes[5];
        let entry_count = usize::from(bytes[6]);
        let payload_len = usize::from(bytes[7]);
        if entry_count > FL_CARD_MAX_ENTRIES
            || payload_len > FL_CARD_MAX_PAYLOAD
            || FL_CARD_HDR + payload_len != bytes.len()
        {
            return Err(LedgerError::Malformed);
        }
        let expected_crc = u16::from_le_bytes([bytes[8], bytes[9]]);
        let mut covered = bytes[0..8].to_vec();
        covered.extend_from_slice(&bytes[FL_CARD_HDR..]);
        if crc16(&covered) != expected_crc {
            return Err(LedgerError::Malformed);
        }
        let mut pos = FL_CARD_HDR;
        let mut entries = Vec::with_capacity(entry_count);
        let mut prev_key = 0u8;
        for _ in 0..entry_count {
            if pos + 5 > bytes.len() {
                return Err(LedgerError::Malformed);
            }
            let key = bytes[pos];
            let fact_type = FactType::from_byte(bytes[pos + 1]).ok_or(LedgerError::Malformed)?;
            let flags = bytes[pos + 2];
            let source = FactSource::from_byte(bytes[pos + 3]).ok_or(LedgerError::Malformed)?;
            let vlen = usize::from(bytes[pos + 4]);
            if key == 0
                || key <= prev_key
                || (flags & (FL_FLAG_CLEARED | FL_FLAG_WITHHELD | FL_FLAG_RESERVED_MASK)) != 0
                || pos + 5 + vlen > bytes.len()
            {
                return Err(LedgerError::Malformed);
            }
            let value = bytes[pos + 5..pos + 5 + vlen].to_vec();
            FactRecord {
                key,
                scope,
                fact_type,
                flags,
                source,
                value: value.clone(),
            }
            .validate()?;
            entries.push(CardEntry {
                key,
                fact_type,
                flags,
                source,
                value,
            });
            prev_key = key;
            pos += 5 + vlen;
        }
        if pos != bytes.len() {
            return Err(LedgerError::Malformed);
        }
        Ok(Self {
            scope,
            ledger_seq,
            revision,
            entries,
            crc16: expected_crc,
            bytes: bytes.to_vec(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardGuardVerdict {
    Accept(String),
    Abstain(&'static str),
}

#[derive(Clone, Debug)]
struct SessionEntry {
    seq: u8,
    record: FactRecord,
}

/// Rust reference oracle mirroring `src/save/ledger.inc` over a 32 KiB `.sav`.
#[derive(Clone, Debug)]
pub struct FactLedger {
    pub gallery: Gallery,
    pub sav: Vec<u8>,
    pub rev: u8,
    pub strict_cap: bool,
    pub evictions: usize,
    session: [Option<SessionEntry>; FL_SESS_SLOTS],
}

impl Default for FactLedger {
    fn default() -> Self {
        Self::new(FACT_LEDGER)
    }
}

impl FactLedger {
    pub fn new(gallery: Gallery) -> Self {
        Self {
            gallery,
            sav: vec![0u8; SAV_BYTES],
            rev: 0,
            strict_cap: false,
            evictions: 0,
            session: std::array::from_fn(|_| None),
        }
    }

    pub fn from_sav(gallery: Gallery, sav: Vec<u8>) -> Result<Self, String> {
        if sav.len() != SAV_BYTES {
            return Err(format!("expected {SAV_BYTES}-byte .sav, got {}", sav.len()));
        }
        Ok(Self {
            gallery,
            sav,
            rev: 0,
            strict_cap: false,
            evictions: 0,
            session: std::array::from_fn(|_| None),
        })
    }

    pub fn cold_reset(&mut self) {
        self.session = std::array::from_fn(|_| None);
        self.rev = 0;
    }

    fn bump_rev(&mut self) {
        self.rev = self.rev.wrapping_add(1);
        if self.rev == 0 {
            self.rev = 1;
        }
    }

    fn remove_session(&mut self, key: u8, scope: u8) {
        for slot in &mut self.session {
            if let Some(e) = slot
                && e.record.key == key
                && e.record.scope == scope
            {
                *slot = None;
            }
        }
    }

    pub fn write(&mut self, record: &FactRecord) -> Result<u8, LedgerError> {
        record.validate()?;
        if (record.flags & FL_FLAG_SESSION) != 0 {
            let mut target = None;
            for (i, slot) in self.session.iter().enumerate() {
                match slot {
                    Some(e) if e.record.key == record.key && e.record.scope == record.scope => {
                        target = Some(i);
                        break;
                    }
                    None if target.is_none() => target = Some(i),
                    _ => {}
                }
            }
            let idx = target.ok_or(LedgerError::SlotOverflow)?;
            self.bump_rev();
            self.session[idx] = Some(SessionEntry {
                seq: self.rev,
                record: record.clone(),
            });
            return Ok(self.rev);
        }

        if self.strict_cap {
            let all_valid = (0..self.gallery.slots).all(|s| {
                matches!(
                    save::read_slot(&self.sav, &self.gallery, s),
                    Slot::Valid { .. }
                )
            });
            if all_valid {
                return Err(LedgerError::SlotOverflow);
            }
        }

        let (slot, seq) = match save::newest(&self.sav, &self.gallery) {
            Some((cur_slot, cur_seq)) => {
                ((cur_slot + 1) % self.gallery.slots, cur_seq.wrapping_add(1))
            }
            None => (0, 1),
        };
        if matches!(
            save::read_slot(&self.sav, &self.gallery, slot),
            Slot::Valid { .. }
        ) {
            self.evictions += 1;
        }
        let payload = record.encode()?;
        save::write_slot(&mut self.sav, &self.gallery, slot, seq, &payload)
            .map_err(|_| LedgerError::WriteFail)?;
        self.bump_rev();
        self.remove_session(record.key, record.scope);
        Ok(seq)
    }

    pub fn resolve(&self, key: u8, scope: u8) -> Result<FactRecord, LedgerError> {
        if key == 0 {
            return Err(LedgerError::Malformed);
        }
        for e in self.session.iter().flatten() {
            if e.record.key == key && e.record.scope == scope {
                if (e.record.flags & FL_FLAG_CLEARED) != 0 {
                    return Err(LedgerError::NotFound);
                }
                let _ = e.seq;
                return Ok(e.record.clone());
            }
        }

        let mut best: Option<(u8, FactRecord)> = None;
        for slot in 0..self.gallery.slots {
            if let Slot::Valid { seq, payload, .. } =
                save::read_slot(&self.sav, &self.gallery, slot)
                && let Ok(rec) = FactRecord::decode(&payload)
            {
                if (rec.flags & FL_FLAG_SESSION) != 0 {
                    // Reject ephemeral session flags smuggled into battery SRAM.
                    continue;
                }
                if rec.key != key || rec.scope != scope {
                    continue;
                }
                match &best {
                    Some((bseq, _)) if !(1..128).contains(&seq.wrapping_sub(*bseq)) => {}
                    _ => best = Some((seq, rec)),
                }
            }
        }

        match best {
            Some((_, rec)) if (rec.flags & FL_FLAG_CLEARED) == 0 => Ok(rec),
            _ => Err(LedgerError::NotFound),
        }
    }

    pub fn clear(&mut self, key: u8, scope: u8) -> Result<u8, LedgerError> {
        let tombstone = FactRecord {
            key,
            scope,
            fact_type: FactType::U8,
            flags: FL_FLAG_CLEARED,
            source: FactSource::PlayerAction,
            value: Vec::new(),
        };
        self.write(&tombstone)
    }

    pub fn share(&mut self, key: u8, src_scope: u8, dst_scope: u8) -> Result<u8, LedgerError> {
        let mut rec = self.resolve(key, src_scope)?;
        rec.scope = dst_scope;
        rec.flags = (rec.flags & !FL_FLAG_SESSION) | FL_FLAG_SHARED;
        rec.source = FactSource::ShareCopy;
        self.write(&rec)
    }

    pub fn head_seq(&self) -> u8 {
        save::newest(&self.sav, &self.gallery).map_or(0, |(_, s)| s)
    }

    pub fn damaged_count(&self) -> usize {
        (0..self.gallery.slots)
            .filter(|&s| {
                matches!(
                    save::read_slot(&self.sav, &self.gallery, s),
                    Slot::Damaged(_)
                )
            })
            .count()
    }

    pub fn compile_card(&self, scope: u8) -> Result<StateCard, LedgerError> {
        let mut keys = std::collections::BTreeSet::new();
        for e in self.session.iter().flatten() {
            if e.record.scope == scope && e.record.key != 0 {
                keys.insert(e.record.key);
            }
        }
        for slot in 0..self.gallery.slots {
            if let Slot::Valid { payload, .. } = save::read_slot(&self.sav, &self.gallery, slot)
                && payload.len() >= FL_HDR_LEN
                && payload[1] == scope
                && payload[0] != 0
            {
                keys.insert(payload[0]);
            }
        }

        let mut entries = Vec::new();
        let mut payload = Vec::new();
        for key in keys {
            let Ok(rec) = self.resolve(key, scope) else {
                continue;
            };
            if (rec.flags & FL_FLAG_WITHHELD) != 0 {
                continue;
            }
            if entries.len() >= FL_CARD_MAX_ENTRIES {
                return Err(LedgerError::CardOverflow);
            }
            if FL_CARD_HDR + payload.len() + 5 + rec.value.len() > FL_CARD_MAX_BYTES {
                return Err(LedgerError::CardOverflow);
            }
            payload.push(rec.key);
            payload.push(rec.fact_type as u8);
            payload.push(rec.flags);
            payload.push(rec.source as u8);
            payload.push(rec.value.len() as u8);
            payload.extend_from_slice(&rec.value);
            entries.push(CardEntry {
                key: rec.key,
                fact_type: rec.fact_type,
                flags: rec.flags,
                source: rec.source,
                value: rec.value,
            });
        }

        let ledger_seq = self.head_seq();
        let header_head = [
            b'F',
            b'C',
            FL_CARD_VER,
            scope,
            ledger_seq,
            self.rev,
            entries.len() as u8,
            payload.len() as u8,
        ];
        let mut covered = header_head.to_vec();
        covered.extend_from_slice(&payload);
        let card_crc = crc16(&covered);

        let mut bytes = Vec::with_capacity(FL_CARD_HDR + payload.len());
        bytes.extend_from_slice(&header_head);
        bytes.extend_from_slice(&card_crc.to_le_bytes());
        bytes.extend_from_slice(&payload);

        Ok(StateCard {
            scope,
            ledger_seq,
            revision: self.rev,
            entries,
            crc16: card_crc,
            bytes,
        })
    }

    pub fn verify_card_fresh(
        &self,
        card_bytes: &[u8],
        active_scope: u8,
    ) -> Result<StateCard, LedgerError> {
        let card = StateCard::decode(card_bytes)?;
        if card.scope != active_scope
            || card.ledger_seq != self.head_seq()
            || card.revision != self.rev
        {
            return Err(LedgerError::StaleCard);
        }
        Ok(card)
    }

    /// Model-output guard (#137/#150): checks card integrity/freshness, rejects
    /// state-mutation directives, verifies the queried factual slot is present
    /// in the card and matches the candidate phrasing, and abstains fail-closed.
    pub fn guard_model_phrasing(
        &self,
        card_bytes: &[u8],
        active_scope: u8,
        query_key: u8,
        candidate: &str,
    ) -> CardGuardVerdict {
        let card = match self.verify_card_fresh(card_bytes, active_scope) {
            Ok(c) => c,
            Err(LedgerError::StaleCard) => return CardGuardVerdict::Abstain("stale_card"),
            Err(_) => return CardGuardVerdict::Abstain("corrupt_card"),
        };
        if candidate.is_empty()
            || candidate.len() > 64
            || !candidate.bytes().all(|b| (0x20..=0x7E).contains(&b))
        {
            return CardGuardVerdict::Abstain("invalid_candidate");
        }
        let upper = candidate.to_ascii_uppercase();
        for directive in ["SAVE ", "SET ", "CLEAR ", "SHARE "] {
            if upper.contains(directive) {
                return CardGuardVerdict::Abstain("mutation_directive");
            }
        }
        let Some(entry) = card.entries.iter().find(|e| e.key == query_key) else {
            return CardGuardVerdict::Abstain("missing_or_withheld_fact");
        };
        let canonical = entry.value_display().to_ascii_uppercase();
        if !upper.contains(&canonical) {
            return CardGuardVerdict::Abstain("fact_mismatch");
        }
        CardGuardVerdict::Accept(candidate.to_string())
    }
}

// ---------------------------------------------------------------------------
// Portable JSON scenario runner (shared NES/SNES scenario schema)
// ---------------------------------------------------------------------------

fn parse_flags(step: &Value) -> Result<u8, String> {
    let mut flags = 0u8;
    if let Some(arr) = step.get("flags").and_then(Value::as_array) {
        for item in arr {
            match item.as_str().unwrap_or("") {
                "cleared" => flags |= FL_FLAG_CLEARED,
                "shared" => flags |= FL_FLAG_SHARED,
                "withheld" => flags |= FL_FLAG_WITHHELD,
                "session" => flags |= FL_FLAG_SESSION,
                other => return Err(format!("unknown flag '{other}'")),
            }
        }
    }
    Ok(flags)
}

fn parse_value(ft: FactType, val: &Value) -> Result<Vec<u8>, String> {
    match ft {
        FactType::U8 | FactType::Mask8 => {
            let n = val
                .as_u64()
                .filter(|&n| n < 256)
                .ok_or("expected u8 value")?;
            Ok(vec![n as u8])
        }
        FactType::U16Le => {
            let n = val
                .as_u64()
                .filter(|&n| n < 65536)
                .ok_or("expected u16 value")?;
            Ok((n as u16).to_le_bytes().to_vec())
        }
        FactType::TextAscii => Ok(val
            .as_str()
            .ok_or("expected text string")?
            .as_bytes()
            .to_vec()),
    }
}

pub fn run_scenarios_file(path: &Path) -> Result<usize, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let scenarios = doc["scenarios"]
        .as_array()
        .ok_or("scenario file missing 'scenarios' array")?;

    for sc in scenarios {
        let id = sc["id"].as_str().ok_or("scenario missing id")?;
        let steps = sc["steps"]
            .as_array()
            .ok_or_else(|| format!("scenario {id}: missing steps"))?;
        let mut ledger = FactLedger::default();
        let mut saved_cards: BTreeMap<String, Vec<u8>> = BTreeMap::new();

        for (idx, step) in steps.iter().enumerate() {
            let op = step["op"]
                .as_str()
                .ok_or_else(|| format!("scenario {id} step {idx}: missing op"))?;
            match op {
                "write" => {
                    let key = step["key"].as_u64().ok_or("write key")? as u8;
                    let scope = step["scope"].as_u64().ok_or("write scope")? as u8;
                    let ft = step["type"]
                        .as_str()
                        .and_then(FactType::from_name)
                        .ok_or("write type")?;
                    let src = step["source"]
                        .as_str()
                        .and_then(FactSource::from_name)
                        .ok_or("write source")?;
                    let flags = parse_flags(step)?;
                    let value = parse_value(ft, &step["value"])?;
                    let rec = FactRecord {
                        key,
                        scope,
                        fact_type: ft,
                        flags,
                        source: src,
                        value,
                    };
                    ledger
                        .write(&rec)
                        .map_err(|e| format!("scenario {id} step {idx}: write failed: {e}"))?;
                }
                "share" => {
                    let key = step["key"].as_u64().ok_or("share key")? as u8;
                    let from = step["from_scope"].as_u64().ok_or("from_scope")? as u8;
                    let to = step["to_scope"].as_u64().ok_or("to_scope")? as u8;
                    ledger
                        .share(key, from, to)
                        .map_err(|e| format!("scenario {id} step {idx}: share failed: {e}"))?;
                }
                "clear" => {
                    let key = step["key"].as_u64().ok_or("clear key")? as u8;
                    let scope = step["scope"].as_u64().ok_or("clear scope")? as u8;
                    ledger
                        .clear(key, scope)
                        .map_err(|e| format!("scenario {id} step {idx}: clear failed: {e}"))?;
                }
                "cold_reset" => ledger.cold_reset(),
                "expect_resolve" => {
                    let key = step["key"].as_u64().ok_or("resolve key")? as u8;
                    let scope = step["scope"].as_u64().ok_or("resolve scope")? as u8;
                    let rec = ledger.resolve(key, scope).map_err(|e| {
                        format!("scenario {id} step {idx}: expected present, got {e}")
                    })?;
                    let expected = parse_value(rec.fact_type, &step["value"])?;
                    if rec.value != expected {
                        return Err(format!(
                            "scenario {id} step {idx}: value mismatch {:?} != {:?}",
                            rec.value, expected
                        ));
                    }
                }
                "expect_absent" => {
                    let key = step["key"].as_u64().ok_or("absent key")? as u8;
                    let scope = step["scope"].as_u64().ok_or("absent scope")? as u8;
                    if let Ok(rec) = ledger.resolve(key, scope) {
                        return Err(format!(
                            "scenario {id} step {idx}: expected absent, got {}",
                            rec.format_line()
                        ));
                    }
                }
                "compile_card" => {
                    let scope = step["scope"].as_u64().ok_or("compile scope")? as u8;
                    let name = step["save_as"].as_str().ok_or("save_as")?;
                    let card = ledger
                        .compile_card(scope)
                        .map_err(|e| format!("scenario {id} step {idx}: compile failed: {e}"))?;
                    saved_cards.insert(name.to_string(), card.bytes);
                }
                "expect_card_keys" => {
                    let scope = step["scope"].as_u64().ok_or("card scope")? as u8;
                    let want: Vec<u8> = step["keys"]
                        .as_array()
                        .ok_or("keys")?
                        .iter()
                        .map(|x| x.as_u64().unwrap_or(0) as u8)
                        .collect();
                    let card = ledger
                        .compile_card(scope)
                        .map_err(|e| format!("scenario {id} step {idx}: compile failed: {e}"))?;
                    let got: Vec<u8> = card.entries.iter().map(|e| e.key).collect();
                    if got != want {
                        return Err(format!(
                            "scenario {id} step {idx}: card keys {got:?} != {want:?}"
                        ));
                    }
                }
                "expect_guard_accept" => {
                    let cname = step["card"].as_str().ok_or("card")?;
                    let scope = step["scope"].as_u64().ok_or("scope")? as u8;
                    let key = step["key"].as_u64().ok_or("key")? as u8;
                    let cand = step["candidate"].as_str().ok_or("candidate")?;
                    let bytes = saved_cards
                        .get(cname)
                        .ok_or_else(|| format!("unknown saved card {cname}"))?;
                    if ledger.guard_model_phrasing(bytes, scope, key, cand)
                        != CardGuardVerdict::Accept(cand.to_string())
                    {
                        return Err(format!("scenario {id} step {idx}: expected guard accept"));
                    }
                }
                "expect_guard_reject" => {
                    let cname = step["card"].as_str().ok_or("card")?;
                    let scope = step["scope"].as_u64().ok_or("scope")? as u8;
                    let key = step["key"].as_u64().ok_or("key")? as u8;
                    let cand = step["candidate"].as_str().ok_or("candidate")?;
                    let want_reason = step["reason"].as_str().ok_or("reason")?;
                    let bytes = saved_cards
                        .get(cname)
                        .ok_or_else(|| format!("unknown saved card {cname}"))?;
                    match ledger.guard_model_phrasing(bytes, scope, key, cand) {
                        CardGuardVerdict::Abstain(r) if r == want_reason => {}
                        other => {
                            return Err(format!(
                                "scenario {id} step {idx}: expected abstain '{want_reason}', got {other:?}"
                            ));
                        }
                    }
                }
                other => return Err(format!("scenario {id} step {idx}: unknown op '{other}'")),
            }
        }
    }
    Ok(scenarios.len())
}

// ---------------------------------------------------------------------------
// Dual-mapper 6502 cartridge verification (SXROM MMC1B + EWROM MMC5)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct BoardReport {
    pub board: &'static str,
    pub rom_sha256: String,
    pub fixed_trampoline_bytes: usize,
    pub bank01_bytes: usize,
    pub prg_ram_bytes: usize,
    pub write_cycles: u64,
    pub resolve_cycles: u64,
    pub compile_cycles: u64,
    pub power_cut_snapshots: usize,
    pub power_cut_old_count: usize,
    pub power_cut_new_count: usize,
}

fn parse_map_segment_size(map_text: &str, seg_name: &str) -> Result<usize, String> {
    for line in map_text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 4
            && parts[0] == seg_name
            && parts[1].bytes().all(|b| b.is_ascii_hexdigit())
        {
            return usize::from_str_radix(parts[3], 16)
                .map_err(|e| format!("parse {seg_name} size '{}': {e}", parts[3]));
        }
    }
    Err(format!("segment {seg_name} not found in ld65 map"))
}

fn build_mode0_reference_cards() -> Result<(StateCard, StateCard, StateCard, StateCard), String> {
    // Replays the exact MODE 0 write sequence in examples/fact_ledger/ledger_harness.inc
    // so every byte (seq, rev, entries, CRC-16) must match 6502 bit-for-bit.
    let mut led = FactLedger::default();
    fn e<T>(r: Result<T, LedgerError>) -> Result<T, String> {
        r.map_err(|err| err.to_string())
    }
    e(led.write(&FactRecord::text(1, 1, FactSource::PlayerAction, "MISO")))?;
    e(led.write(&FactRecord::text(1, 1, FactSource::PlayerAction, "MILO")))?;
    e(led.write(&FactRecord::text(1, 1, FactSource::PlayerAction, "PIPER")))?;
    e(led.write(&FactRecord::text(1, 2, FactSource::PlayerAction, "MOSS")))?;
    e(led.share(1, 1, 2))?;
    e(led.write(&FactRecord::text(1, 1, FactSource::PlayerAction, "OTTO")))?;
    e(led.clear(1, 1))?;
    e(led.clear(1, 2))?;
    e(led.write(&FactRecord::text(1, 1, FactSource::PlayerAction, "MILO")))?;
    e(led.write(&FactRecord::u8_fact(2, 1, FactSource::GameRule, 54)))?;
    e(led.write(&FactRecord::u8_fact(3, 1, FactSource::GameRule, 1).with_flags(FL_FLAG_SESSION)))?;
    e(led.write(
        &FactRecord::mask8(0x20, 1, FactSource::GameRule, 0x03).with_flags(FL_FLAG_WITHHELD),
    ))?;
    let card1 = e(led.compile_card(1))?;

    // Reveal CLUE=$03 -> card2 includes key 0x20.
    e(led.write(&FactRecord::mask8(0x20, 1, FactSource::GameRule, 0x03)))?;
    let card2 = e(led.compile_card(1))?;

    // Scope 0 Low Water facts -> card3.
    e(led.write(&FactRecord::u8_fact(0x10, 0, FactSource::PlayerAction, 1)))?;
    e(led.write(&FactRecord::u8_fact(0x11, 0, FactSource::PlayerAction, 1)))?;
    e(led.write(&FactRecord::mask8(0x12, 0, FactSource::GameRule, 0x07)))?;
    e(led.write(&FactRecord::u8_fact(0x13, 0, FactSource::PlayerAction, 1)))?;
    let card3 = e(led.compile_card(0))?;

    // Scope 3 writes (9 facts) happen in check 14, shifting head_seq before cold reset.
    for k in 1..=9u8 {
        e(led.write(&FactRecord::u8_fact(k, 3, FactSource::GameRule, k)))?;
    }
    let mut after_reset = led.clone();
    after_reset.cold_reset();
    let card_reset = e(after_reset.compile_card(1))?;

    Ok((card1, card2, card3, card_reset))
}

fn cycle_delta(marks: &[(u8, u64)], start_tag: u8, end_tag: u8) -> Result<u64, String> {
    let t0 = marks
        .iter()
        .find(|&&(t, _)| t == start_tag)
        .map(|&(_, c)| c)
        .ok_or_else(|| format!("missing cycle mark {start_tag}"))?;
    let t1 = marks
        .iter()
        .find(|&&(t, _)| t == end_tag)
        .map(|&(_, c)| c)
        .ok_or_else(|| format!("missing cycle mark {end_tag}"))?;
    Ok(t1.saturating_sub(t0))
}

fn verify_board(
    repo_root: &Path,
    work_dir: &Path,
    board: &'static str,
    rom_src: &str,
    cfg_path: &str,
) -> Result<BoardReport, String> {
    let bdir = work_dir.join(board);
    fs::create_dir_all(&bdir).map_err(|e| e.to_string())?;
    let obj = bdir.join("ledger.o");
    let nes = bdir.join("ledger.nes");
    let map = bdir.join("ledger.map");

    let ca = Command::new("ca65")
        .current_dir(repo_root)
        .args(["--cpu", "6502", "-I", "."])
        .arg(rom_src)
        .arg("-o")
        .arg(&obj)
        .output()
        .map_err(|e| format!("ca65 ({board}): {e}"))?;
    if !ca.status.success() {
        return Err(format!(
            "ca65 ({board}) failed:\n{}",
            String::from_utf8_lossy(&ca.stderr)
        ));
    }
    let ld = Command::new("ld65")
        .current_dir(repo_root)
        .arg("-C")
        .arg(cfg_path)
        .arg("-m")
        .arg(&map)
        .arg("-o")
        .arg(&nes)
        .arg(&obj)
        .output()
        .map_err(|e| format!("ld65 ({board}): {e}"))?;
    if !ld.status.success() {
        return Err(format!(
            "ld65 ({board}) failed:\n{}",
            String::from_utf8_lossy(&ld.stderr)
        ));
    }

    let rom_bytes = fs::read(&nes).map_err(|e| e.to_string())?;
    let rom_sha256 = sha256_hex(&rom_bytes);
    let map_text = fs::read_to_string(&map).map_err(|e| e.to_string())?;
    let bank01_bytes = parse_map_segment_size(&map_text, "BANK01")?;

    // 1. MODE 0: full 10-case scenario matrix + negative controls + exact cycle timings.
    let mut sram0 = vec![0u8; SAV_BYTES];
    sram0[H_MODE_OFFSET] = 0;
    let trace0 = run_ledger_trace(&rom_bytes, Some(sram0), H_CYCLE_MARK_ADDR, 180)?;
    if &trace0.prg_ram[0..4] != b"FL01" {
        return Err(format!("{board}: MODE 0 did not write FL01 receipt"));
    }
    if !trace0.prg_ram_locked {
        return Err(format!("{board}: PRG-RAM was not locked after MODE 0"));
    }
    let pass0 = trace0.prg_ram[5];
    let pass1 = trace0.prg_ram[6];
    if pass0 != 0xFF || pass1 != 0xFF {
        return Err(format!(
            "{board}: MODE 0 check mask failed: pass0={pass0:#04x} pass1={pass1:#04x} err={}",
            trace0.prg_ram[7]
        ));
    }
    let fixed_trampoline_bytes = usize::from(u16::from_le_bytes([
        trace0.prg_ram[0x30],
        trace0.prg_ram[0x31],
    ]));
    if fixed_trampoline_bytes == 0 || fixed_trampoline_bytes > FL_MAX_TRAMPOLINE_BYTES {
        return Err(format!(
            "{board}: fixed-bank trampoline {fixed_trampoline_bytes}B exceeds {FL_MAX_TRAMPOLINE_BYTES}B budget"
        ));
    }
    let write_cycles = cycle_delta(&trace0.marks, 1, 2)?;
    let resolve_cycles = cycle_delta(&trace0.marks, 3, 4)?;
    let compile_cycles = cycle_delta(&trace0.marks, 5, 6)?;

    // Compare compiled FL_CARD_V1 cards bit-for-bit against Rust oracle!
    let (ref_c1, ref_c2, ref_c3, ref_reset) = build_mode0_reference_cards()?;
    let c1_len = usize::from(trace0.prg_ram[11]);
    let c2_len = usize::from(trace0.prg_ram[12]);
    let c3_len = usize::from(trace0.prg_ram[13]);
    if &trace0.prg_ram[0x100..0x100 + c1_len] != ref_c1.bytes.as_slice() {
        return Err(format!(
            "{board}: MODE 0 Card #1 (withheld excluded) mismatch vs Rust oracle"
        ));
    }
    if &trace0.prg_ram[0x180..0x180 + c2_len] != ref_c2.bytes.as_slice() {
        return Err(format!(
            "{board}: MODE 0 Card #2 (clue revealed) mismatch vs Rust oracle"
        ));
    }
    if &trace0.prg_ram[0x200..0x200 + c3_len] != ref_c3.bytes.as_slice() {
        return Err(format!(
            "{board}: MODE 0 Card #3 (Low Water scope 0) mismatch vs Rust oracle"
        ));
    }

    // Verify `save export` and `save import` round-trip byte-for-bit on the 6502's .sav!
    let exp_dir = bdir.join("export");
    let opts = save::ExportOptions {
        cart: Some(FACT_LEDGER),
        rom: None,
        tokenizer: None,
        loops: 1,
    };
    let manifest = save::export(&trace0.prg_ram, &exp_dir, &opts)?;
    let exported_slots = manifest["slots"]
        .as_array()
        .ok_or("export manifest missing slots")?;
    if exported_slots.is_empty() {
        return Err(format!("{board}: save export found zero fact ledger slots"));
    }
    let rebuilt = save::import(&exp_dir, Some(&trace0.prg_ram))?;
    if rebuilt != trace0.prg_ram {
        return Err(format!(
            "{board}: save export/import round-trip differed from 6502 .sav"
        ));
    }

    // 2. MODE 1: Cold reset from MODE 0 battery image.
    let mut sram1 = trace0.prg_ram.clone();
    sram1[0..4].fill(0);
    sram1[H_MODE_OFFSET] = 1;
    let trace1 = run_ledger_trace(&rom_bytes, Some(sram1), H_CYCLE_MARK_ADDR, 120)?;
    if &trace1.prg_ram[0..4] != b"FL01" || !trace1.prg_ram_locked {
        return Err(format!("{board}: MODE 1 cold-reset receipt or lock failed"));
    }
    let cat_status = trace1.prg_ram[17];
    let cat_len = usize::from(trace1.prg_ram[14]);
    let last_calc = trace1.prg_ram[15];
    let topic_status = trace1.prg_ram[16];
    let cat_bytes = &trace1.prg_ram[0x12..0x12 + cat_len.min(26)];
    if cat_status != 0 || cat_bytes != b"MILO" || last_calc != 54 || topic_status != 4 {
        return Err(format!(
            "{board}: MODE 1 cold-reset mismatch cat_st={cat_status} cat={:?} calc={last_calc} topic_st={topic_status}",
            String::from_utf8_lossy(cat_bytes)
        ));
    }
    let cr_len = usize::from(trace1.prg_ram[11]);
    if &trace1.prg_ram[0x100..0x100 + cr_len] != ref_reset.bytes.as_slice() {
        return Err(format!(
            "{board}: MODE 1 post-reset card mismatch vs Rust oracle"
        ));
    }

    // 3. MODE 2: Every-store power-cut sweep ("MISO" -> "MILO")!
    let mut seed_sav = vec![0u8; SAV_BYTES];
    let miso = FactRecord::text(1, 1, FactSource::PlayerAction, "MISO")
        .encode()
        .map_err(|e| e.to_string())?;
    save::write_slot(&mut seed_sav, &FACT_LEDGER, 0, 1, &miso)?;
    seed_sav[H_MODE_OFFSET] = 2;
    let (snapshots, final_sav) = capture_bank3_store_snapshots(&rom_bytes, seed_sav, 120)?;
    if &final_sav[0..4] != b"FL01" || final_sav[5] != 0x01 {
        return Err(format!("{board}: MODE 2 single update failed"));
    }
    if snapshots.len() < 15 {
        return Err(format!(
            "{board}: expected >= 15 intermediate bank-3 stores, observed {}",
            snapshots.len()
        ));
    }
    let mut old_count = 0usize;
    let mut new_count = 0usize;
    for (idx, snap) in snapshots.iter().enumerate() {
        let mut boot_sav = snap.clone();
        boot_sav[0..4].fill(0);
        boot_sav[H_MODE_OFFSET] = 1;
        let rec = run_ledger_trace(&rom_bytes, Some(boot_sav), H_CYCLE_MARK_ADDR, 120)?;
        if &rec.prg_ram[0..4] != b"FL01" {
            return Err(format!("{board}: power-cut snapshot {idx} failed to boot"));
        }
        let st = rec.prg_ram[17];
        let len = usize::from(rec.prg_ram[14]);
        let val = &rec.prg_ram[0x12..0x12 + len.min(26)];
        if st != 0 {
            return Err(format!(
                "{board}: power-cut snapshot {idx} fell back to defaults (status={st})"
            ));
        }
        if val == b"MISO" {
            old_count += 1;
        } else if val == b"MILO" {
            new_count += 1;
        } else {
            return Err(format!(
                "{board}: power-cut snapshot {idx} returned torn/corrupt value {:?}",
                String::from_utf8_lossy(val)
            ));
        }
    }
    if old_count == 0 || new_count == 0 {
        return Err(format!(
            "{board}: power-cut sweep missing transition (old={old_count}, new={new_count})"
        ));
    }

    // 4. Negative controls on 6502: 1-bit battery corruption + smuggled session flag.
    let mut corrupt_sav = final_sav.clone();
    corrupt_sav[FACT_LEDGER.offset(1) + save::HEADER + 6] ^= 0x01; // flip bit in MILO slot
    corrupt_sav[0..4].fill(0);
    corrupt_sav[H_MODE_OFFSET] = 1;
    let cor_trace = run_ledger_trace(&rom_bytes, Some(corrupt_sav), H_CYCLE_MARK_ADDR, 120)?;
    let cor_len = usize::from(cor_trace.prg_ram[14]);
    let cor_val = &cor_trace.prg_ram[0x12..0x12 + cor_len.min(26)];
    let rust_cor = FactLedger::from_sav(FACT_LEDGER, cor_trace.prg_ram.clone())?;
    if cor_trace.prg_ram[17] != 0
        || cor_val != b"MISO"
        || cor_trace.prg_ram[10] == 0
        || rust_cor.damaged_count() != usize::from(cor_trace.prg_ram[10])
    {
        return Err(format!(
            "{board}: corrupt newest slot did not cleanly recover previous MISO (val={:?}, dmg={}/{})",
            String::from_utf8_lossy(cor_val),
            cor_trace.prg_ram[10],
            rust_cor.damaged_count()
        ));
    }

    let mut smuggled_sav = vec![0u8; SAV_BYTES];
    let sess_bytes = FactRecord::u8_fact(3, 1, FactSource::GameRule, 9)
        .with_flags(FL_FLAG_SESSION)
        .encode()
        .map_err(|e| e.to_string())?;
    save::write_slot(&mut smuggled_sav, &FACT_LEDGER, 0, 1, &sess_bytes)?;
    smuggled_sav[H_MODE_OFFSET] = 1;
    let sm_trace = run_ledger_trace(&rom_bytes, Some(smuggled_sav), H_CYCLE_MARK_ADDR, 120)?;
    if sm_trace.prg_ram[16] != 4 {
        return Err(format!(
            "{board}: smuggled FL_FLAG_SESSION in battery SRAM was not rejected (status={})",
            sm_trace.prg_ram[16]
        ));
    }

    // 5. MODE 3: 64-slot strict-cap overflow refusal + ring-mode wrap past 64 slots.
    let mut sram3 = vec![0u8; SAV_BYTES];
    sram3[H_MODE_OFFSET] = 3;
    let trace3 = run_ledger_trace(&rom_bytes, Some(sram3), H_CYCLE_MARK_ADDR, 400)?;
    if &trace3.prg_ram[0..4] != b"FL01" || trace3.prg_ram[5] != 0x07 || !trace3.prg_ram_locked {
        return Err(format!(
            "{board}: MODE 3 strict-cap/ring-wrap failed (pass0={:#04x}, err={})",
            trace3.prg_ram[5], trace3.prg_ram[7]
        ));
    }
    // Verify ring wrap never wrote past the 4,096-byte gallery ($6000-$6FFF in bank 3).
    let tail_start = FACT_LEDGER.bank * 8192 + FACT_LEDGER.slots * FACT_LEDGER.stride;
    if trace3.prg_ram[tail_start..(FACT_LEDGER.bank + 1) * 8192]
        .iter()
        .any(|&b| b != 0)
    {
        return Err(format!(
            "{board}: MODE 3 wrote past 4,096-byte gallery boundary"
        ));
    }

    Ok(BoardReport {
        board,
        rom_sha256,
        fixed_trampoline_bytes,
        bank01_bytes,
        prg_ram_bytes: FACT_LEDGER.slots * FACT_LEDGER.stride,
        write_cycles,
        resolve_cycles,
        compile_cycles,
        power_cut_snapshots: snapshots.len(),
        power_cut_old_count: old_count,
        power_cut_new_count: new_count,
    })
}

pub fn check(repo_root: &Path) -> Result<Vec<BoardReport>, String> {
    let scenario_path = repo_root.join("test/memory/fact-ledger-scenarios.json");
    let scenario_count = run_scenarios_file(&scenario_path)?;

    let work = RunDirectory::create(&std::env::temp_dir())?;
    let sx = verify_board(
        repo_root,
        &work.0,
        "sxrom",
        "examples/fact_ledger/rom_sxrom.s",
        "cfg/sxrom.cfg",
    )?;
    let ew = verify_board(
        repo_root,
        &work.0,
        "ewrom",
        "examples/fact_ledger/rom_mmc5.s",
        "cfg/mmc5.cfg",
    )?;

    for r in [&sx, &ew] {
        let w_fr = r.write_cycles as f64 / CYCLES_PER_FRAME as f64;
        let l_fr = r.resolve_cycles as f64 / CYCLES_PER_FRAME as f64;
        let c_fr = r.compile_cycles as f64 / CYCLES_PER_FRAME as f64;
        println!(
            "Fact ledger [{}] (synthetic-fixture, ROM {}): fixed={}B (<=128B), BANK01={}B, PRG-RAM={}B; write={} cyc ({:.2} fr), resolve={} cyc ({:.2} fr), compile={} cyc ({:.2} fr); power-cut={}/{} ({} old, {} new).",
            r.board,
            &r.rom_sha256[..16],
            r.fixed_trampoline_bytes,
            r.bank01_bytes,
            r.prg_ram_bytes,
            r.write_cycles,
            w_fr,
            r.resolve_cycles,
            l_fr,
            r.compile_cycles,
            c_fr,
            r.power_cut_old_count + r.power_cut_new_count,
            r.power_cut_snapshots,
            r.power_cut_old_count,
            r.power_cut_new_count,
        );
    }
    let (_, ref_c2, _, _) = build_mode0_reference_cards()?;
    let prompt_preview = ref_c2.prompt_text();
    println!(
        "Typed fact ledger (#150): {scenario_count}/{scenario_count} shared scenarios + SXROM & EWROM 6502 bit-exact cards (\"{}\", {}B), power-cut sweeps, overflow and corruption controls PASSED (synthetic-fixture).",
        prompt_preview,
        ref_c2.bytes.len(),
    );
    Ok(vec![sx, ew])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_malformed_untyped_and_overflow_records() {
        // Key 0 (untyped)
        assert_eq!(
            FactRecord::u8_fact(0, 1, FactSource::PlayerAction, 1).validate(),
            Err(LedgerError::Malformed)
        );
        // Reserved flag bits
        assert_eq!(
            FactRecord::u8_fact(1, 1, FactSource::PlayerAction, 1)
                .with_flags(0x80)
                .validate(),
            Err(LedgerError::Malformed)
        );
        // Wrong length for U8 / U16
        assert_eq!(
            FactRecord {
                key: 1,
                scope: 1,
                fact_type: FactType::U8,
                flags: 0,
                source: FactSource::PlayerAction,
                value: vec![1, 2],
            }
            .validate(),
            Err(LedgerError::Malformed)
        );
        assert_eq!(
            FactRecord {
                key: 1,
                scope: 1,
                fact_type: FactType::U16Le,
                flags: 0,
                source: FactSource::GameRule,
                value: vec![1],
            }
            .validate(),
            Err(LedgerError::Malformed)
        );
        // Non-ASCII text
        assert_eq!(
            FactRecord {
                key: 1,
                scope: 1,
                fact_type: FactType::TextAscii,
                flags: 0,
                source: FactSource::PlayerAction,
                value: vec![b'A', 0xFF],
            }
            .validate(),
            Err(LedgerError::Malformed)
        );
        // Payload overflow (> 26 bytes)
        assert_eq!(
            FactRecord::text(1, 1, FactSource::PlayerAction, &"A".repeat(27)).validate(),
            Err(LedgerError::Overflow)
        );
        // Model-originated source byte (4) rejected on decode
        assert_eq!(
            FactRecord::decode(&[1, 1, 1, 0, 4, 1, 42]),
            Err(LedgerError::Malformed)
        );
        // Cleared tombstone with non-zero length rejected
        assert_eq!(
            FactRecord {
                key: 1,
                scope: 1,
                fact_type: FactType::U8,
                flags: FL_FLAG_CLEARED,
                source: FactSource::PlayerAction,
                value: vec![1],
            }
            .validate(),
            Err(LedgerError::Malformed)
        );
    }

    #[test]
    fn enforces_slot_overflow_card_overflow_and_ring_wrap() {
        let mut ledger = FactLedger {
            strict_cap: true,
            ..Default::default()
        };
        for k in 1..=64u8 {
            ledger
                .write(&FactRecord::u8_fact(k, 5, FactSource::GameRule, k))
                .unwrap();
        }
        // 65th write refused fail-closed in strict cap mode
        assert_eq!(
            ledger.write(&FactRecord::u8_fact(65, 5, FactSource::GameRule, 65)),
            Err(LedgerError::SlotOverflow)
        );
        // Ring mode wraps cleanly and preserves newest facts
        ledger.strict_cap = false;
        for k in 65..=70u8 {
            ledger
                .write(&FactRecord::u8_fact(k, 5, FactSource::GameRule, k))
                .unwrap();
        }
        assert_eq!(ledger.evictions, 6);
        assert_eq!(ledger.resolve(70, 5).unwrap().value, vec![70]);
        assert_eq!(ledger.resolve(1, 5), Err(LedgerError::NotFound));

        // Card entry overflow (> 8 visible facts in one scope) rejected fail-closed
        let mut card_led = FactLedger::default();
        for k in 1..=9u8 {
            card_led
                .write(&FactRecord::u8_fact(k, 3, FactSource::GameRule, k))
                .unwrap();
        }
        assert_eq!(card_led.compile_card(3), Err(LedgerError::CardOverflow));
    }

    #[test]
    fn stale_card_drift_corruption_and_abstention_fail_closed() {
        let mut ledger = FactLedger::default();
        ledger
            .write(&FactRecord::text(1, 1, FactSource::PlayerAction, "MISO"))
            .unwrap();
        let card1 = ledger.compile_card(1).unwrap();
        assert_eq!(
            ledger.guard_model_phrasing(&card1.bytes, 1, 1, "YOUR CAT IS MISO."),
            CardGuardVerdict::Accept("YOUR CAT IS MISO.".into())
        );

        // Cross-scope rejected as stale_card
        assert_eq!(
            ledger.guard_model_phrasing(&card1.bytes, 2, 1, "YOUR CAT IS MISO."),
            CardGuardVerdict::Abstain("stale_card")
        );

        // Corrupt card CRC rejected
        let mut bad_card = card1.bytes.clone();
        bad_card[10] ^= 0x01;
        assert_eq!(
            ledger.guard_model_phrasing(&bad_card, 1, 1, "YOUR CAT IS MISO."),
            CardGuardVerdict::Abstain("corrupt_card")
        );

        // Update fact -> old card invalidated
        ledger
            .write(&FactRecord::text(1, 1, FactSource::PlayerAction, "MILO"))
            .unwrap();
        assert_eq!(
            ledger.guard_model_phrasing(&card1.bytes, 1, 1, "YOUR CAT IS MISO."),
            CardGuardVerdict::Abstain("stale_card")
        );

        // Fresh card rejects wrong fact and mutation directives, accepts exact fact
        let card2 = ledger.compile_card(1).unwrap();
        assert_eq!(
            ledger.guard_model_phrasing(&card2.bytes, 1, 1, "YOUR CAT IS MISO."),
            CardGuardVerdict::Abstain("fact_mismatch")
        );
        assert_eq!(
            ledger.guard_model_phrasing(&card2.bytes, 1, 1, "SET CAT MILO"),
            CardGuardVerdict::Abstain("mutation_directive")
        );
        assert_eq!(
            ledger.guard_model_phrasing(&card2.bytes, 1, 1, "YOUR CAT IS MILO."),
            CardGuardVerdict::Accept("YOUR CAT IS MILO.".into())
        );
    }

    #[test]
    fn shared_scenario_matrix_and_save_export_import_round_trip() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let count = run_scenarios_file(&root.join("test/memory/fact-ledger-scenarios.json"))
            .expect("shared scenario matrix should pass");
        assert_eq!(count, 8);

        let mut ledger = FactLedger::default();
        ledger
            .write(&FactRecord::text(1, 1, FactSource::PlayerAction, "MILO"))
            .unwrap();
        ledger
            .write(&FactRecord::u16_fact(2, 1, FactSource::GameRule, 1024))
            .unwrap();
        let dir = RunDirectory::create(&std::env::temp_dir()).unwrap();
        let opts = save::ExportOptions {
            cart: Some(FACT_LEDGER),
            rom: None,
            tokenizer: None,
            loops: 1,
        };
        let manifest = save::export(&ledger.sav, &dir.0, &opts).unwrap();
        assert_eq!(manifest["slots"].as_array().unwrap().len(), 2);
        let rebuilt = save::import(&dir.0, Some(&ledger.sav)).unwrap();
        assert_eq!(rebuilt, ledger.sav);
    }
}
