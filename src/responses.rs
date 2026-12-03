//! Custom serde (de)serializers used by generated `*Params` and
//! `*Response` structs.
//!
//! The VoIP.ms API frequently returns numbers, booleans, dates, and
//! decimals as JSON strings (and occasionally as JSON numbers for the
//! same field across different methods). These helpers normalize both
//! forms -- and treat empty / `"0000-00-00"` / `"0000-00-00 00:00:00"`
//! placeholders as `None` -- into Rust types.
//!
//! A few `bool` params also need a serializer: VoIP.ms rejects the
//! `true`/`false` a bare `bool` would emit, expecting `1`/`0` or
//! `yes`/`no`. The `serialize_*_flag_*` helpers supply that wire form.
//!
//! Some endpoints also emit `-1` as a sentinel for "not configured" in
//! fields that are otherwise unsigned identifiers. For optional unsigned
//! fields, `-1` and `"-1"` are normalized to `None`.
//!
//! These are wired up by `xtask` into `src/generated.rs`. Hand-written
//! call sites can also reference them via the `crate::responses::*`
//! module path.
//!
//! [`GetRecordingFileResponse::audio_in`] reads one field of a raw envelope
//! through the same readers, borrowing the recording's base64 instead of
//! copying it.

use crate::generated::GetRecordingFileResponse;
use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::fmt::temporal::Pieces;
use jiff::tz::{AmbiguousOffset, Offset, TimeZone};
use rust_decimal::Decimal;
use serde::de::value::{BorrowedStrDeserializer, MapAccessDeserializer};
use serde::de::{Error as DeError, IntoDeserializer, MapAccess, SeqAccess, Unexpected, Visitor};
use serde::{Deserialize, Deserializer, Serializer};
use serde_json::Value;
use std::borrow::Cow;
use std::convert::Infallible;
use std::marker::PhantomData;
use std::str::FromStr;

use crate::types::{Reported, Routing, TransactionDate, WallClock};

/// Deserialize a wire value (string, number, or bool) into its string form.
///
/// VoIP.ms returns enum-typed fields inconsistently as a JSON string (`"1"`,
/// `"yes"`) or a bare number / bool (`1`, `true`); generated enum
/// `Deserialize` impls route through this so `from_wire` always gets a string.
pub(crate) fn deserialize_enum_wire_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    match Value::deserialize(deserializer)? {
        Value::String(s) => Ok(s),
        Value::Number(n) => Ok(n.to_string()),
        Value::Bool(b) => Ok(b.to_string()),
        other => Err(D::Error::custom(format!(
            "expected string, number, or bool, got {other}"
        ))),
    }
}

pub(crate) fn deserialize_opt_string_from_string_number_or_bool<'de, D>(
    deserializer: D,
) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            if s.trim().is_empty() {
                Ok(None)
            } else {
                Ok(Some(s))
            }
        }
        Some(Value::Number(n)) => Ok(Some(n.to_string())),
        Some(Value::Bool(b)) => Ok(Some(b.to_string())),
        Some(other) => Err(D::Error::custom(format!(
            "expected string, number, or bool, got {other}"
        ))),
    }
}

/// [`deserialize_opt_string_from_string_number_or_bool`]'s reading, borrowing a
/// string the deserializer lends (a `&Value`'s) instead of copying it. A number
/// renders through [`serde_json::Number`], so its text matches that function's.
pub(crate) fn deserialize_opt_text<'de, D>(
    deserializer: D,
) -> Result<Option<Cow<'de, str>>, D::Error>
where
    D: Deserializer<'de>,
{
    struct OptText;

    impl<'de> Visitor<'de> for OptText {
        type Value = Option<Cow<'de, str>>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a string, number, or bool")
        }

        fn visit_unit<E: DeError>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_none<E: DeError>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
            d.deserialize_any(self)
        }

        fn visit_borrowed_str<E: DeError>(self, s: &'de str) -> Result<Self::Value, E> {
            Ok((!s.trim().is_empty()).then_some(Cow::Borrowed(s)))
        }

        fn visit_str<E: DeError>(self, s: &str) -> Result<Self::Value, E> {
            self.visit_string(s.to_owned())
        }

        fn visit_string<E: DeError>(self, s: String) -> Result<Self::Value, E> {
            Ok((!s.trim().is_empty()).then_some(Cow::Owned(s)))
        }

        fn visit_u64<E: DeError>(self, n: u64) -> Result<Self::Value, E> {
            Ok(Some(Cow::Owned(serde_json::Number::from(n).to_string())))
        }

        fn visit_i64<E: DeError>(self, n: i64) -> Result<Self::Value, E> {
            Ok(Some(Cow::Owned(serde_json::Number::from(n).to_string())))
        }

        fn visit_u128<E: DeError>(self, n: u128) -> Result<Self::Value, E> {
            Ok(Some(Cow::Owned(n.to_string())))
        }

        fn visit_i128<E: DeError>(self, n: i128) -> Result<Self::Value, E> {
            Ok(Some(Cow::Owned(n.to_string())))
        }

        // A non-finite float has no `Value::Number`; `Value` holds it as null.
        fn visit_f64<E: DeError>(self, n: f64) -> Result<Self::Value, E> {
            Ok(serde_json::Number::from_f64(n).map(|n| Cow::Owned(n.to_string())))
        }

        fn visit_bool<E: DeError>(self, b: bool) -> Result<Self::Value, E> {
            Ok(Some(Cow::Owned(b.to_string())))
        }

        // With serde_json's `arbitrary_precision` on (Cargo unifies it in from
        // any crate in the build), a `&Value` hands over a number it cannot
        // carry as a primitive as a single-entry map holding the number's text.
        // `Value` reads that map back into the number.
        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            match Value::deserialize(MapAccessDeserializer::new(map))? {
                Value::Number(n) => Ok(Some(Cow::Owned(n.to_string()))),
                _ => Err(A::Error::invalid_type(Unexpected::Map, &self)),
            }
        }
    }

    deserializer.deserialize_any(OptText)
}

/// Deserialize an optional caller-ID / phone-number override into its string
/// form, folding voip.ms's `-1` "not set" sentinel (and empty) to `None`.
///
/// These override fields (a sub-account's `callerid_number`, a forwarding's
/// `callerid_override`, `default_e911`, `sms_forward`) are phone-number
/// identifiers -- not integers -- so they must be `String` to survive a
/// formatted or non-NANP value; but voip.ms signals "unset" with `-1` (or an
/// empty string), which a real caller ID never is, so both collapse to `None`.
pub(crate) fn deserialize_opt_string_sentinel_none<'de, D>(
    deserializer: D,
) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    let s = match value {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(s)) => s,
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(other) => {
            return Err(D::Error::custom(format!(
                "expected string, number, or bool, got {other}"
            )));
        }
    };

    let trimmed = s.trim();
    if trimmed.is_empty() || trimmed == "-1" {
        Ok(None)
    } else {
        Ok(Some(s))
    }
}

pub(crate) fn deserialize_opt_decimal_from_string_or_number<'de, D>(
    deserializer: D,
) -> Result<Option<Decimal>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => Decimal::from_str(&n.to_string())
            .map(Some)
            .map_err(|e| D::Error::custom(format!("invalid decimal {n}: {e}"))),
        Some(Value::String(s)) => {
            if s.trim().is_empty() {
                return Ok(None);
            }
            Decimal::from_str(&s)
                .map(Some)
                .map_err(|e| D::Error::custom(format!("invalid decimal string {s}: {e}")))
        }
        Some(other) => Err(D::Error::custom(format!(
            "expected string or number, got {other}"
        ))),
    }
}

pub(crate) fn deserialize_opt_u64_from_string_or_number<'de, D>(
    deserializer: D,
) -> Result<Option<u64>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => {
            if n.as_i64() == Some(-1) {
                return Ok(None);
            }
            n.as_u64().map(Some).ok_or_else(|| {
                D::Error::custom(format!("number cannot be represented as u64: {n}"))
            })
        }
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() || trimmed == "-1" {
                return Ok(None);
            }
            trimmed
                .parse::<u64>()
                .map(Some)
                .map_err(|e| D::Error::custom(format!("invalid integer string {s}: {e}")))
        }
        Some(other) => Err(D::Error::custom(format!(
            "expected string or number, got {other}"
        ))),
    }
}

pub(crate) fn deserialize_opt_bool_from_string_number_or_yn<'de, D>(
    deserializer: D,
) -> Result<Option<bool>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(b)),
        Some(Value::Number(n)) => {
            n.as_u64().map(|v| v != 0).map(Some).ok_or_else(|| {
                D::Error::custom(format!("number cannot be represented as u64: {n}"))
            })
        }
        Some(Value::String(s)) => {
            let word = s.trim();
            if word.is_empty() {
                return Ok(None);
            }

            let spelled =
                |spellings: &[&str]| spellings.iter().any(|w| word.eq_ignore_ascii_case(w));
            if spelled(&["1", "Y", "YES", "TRUE", "T"]) {
                Ok(Some(true))
            } else if spelled(&["0", "N", "NO", "FALSE", "F"]) {
                Ok(Some(false))
            } else {
                Err(D::Error::custom(format!("invalid boolean-like string {s}")))
            }
        }
        Some(other) => Err(D::Error::custom(format!(
            "expected bool, string, or number, got {other}"
        ))),
    }
}

/// The wire spelling of a VoIP.ms timestamp.
pub(crate) const DATETIME_WIRE_FORMAT: &str = "%Y-%m-%d %H:%M:%S";

/// A VoIP.ms timestamp with the offset [`crate::attach_offset`] and
/// [`crate::attach_zone`] append (`2026-09-16 15:14:35-04:00`).
pub(crate) const OFFSET_DATETIME_WIRE_FORMAT: &str = "%Y-%m-%d %H:%M:%S%:z";

/// The wire spelling of a VoIP.ms calendar date.
const DATE_WIRE_FORMAT: &str = "%Y-%m-%d";

/// A `YYYY-MM-DD` calendar date. A month or day of one digit is accepted.
pub(crate) fn parse_wire_date(s: &str) -> Option<Date> {
    Date::strptime(DATE_WIRE_FORMAT, s).ok()
}

/// A `YYYY-MM-DD HH:MM:SS` wall clock. A component of one digit is accepted.
pub(crate) fn parse_wire_datetime(s: &str) -> Option<DateTime> {
    DateTime::strptime(DATETIME_WIRE_FORMAT, s).ok()
}

/// Write `at` in the wire spelling of a timestamp.
pub(crate) fn write_wire_datetime(f: &mut impl std::fmt::Write, at: DateTime) -> std::fmt::Result {
    write!(f, "{}", at.strftime(DATETIME_WIRE_FORMAT))
}

/// Write `at` in the wire spelling of a timestamp, as the wall clock at `offset`
/// with `offset` appended.
pub(crate) fn write_wire_offset_datetime(
    f: &mut impl std::fmt::Write,
    at: Timestamp,
    offset: Offset,
) -> std::fmt::Result {
    let at = at.to_zoned_datetime(TimeZone::fixed(offset));
    write!(f, "{}", at.strftime(OFFSET_DATETIME_WIRE_FORMAT))
}

/// Whether a trimmed wire value carries no date: absent, or the zero-date
/// placeholder.
///
/// The placeholder is recognized by its date rather than by an exact match,
/// because either precision reaches either kind of field -- a `Date` field can
/// receive `0000-00-00 00:00:00` and a `DateTime` field a bare
/// `0000-00-00`, and an exact comparison folds one spelling while failing the
/// whole envelope on the other.
fn is_blank_or_zero_date(trimmed: &str) -> bool {
    trimmed.is_empty() || trimmed.starts_with("0000-00-00")
}

/// Whether a trimmed wire value *is* the zero-date placeholder, rather than
/// merely starting with it.
///
/// [`is_blank_or_zero_date`] tests the prefix, which is right where the whole
/// value is one timestamp: the offset a record-listing value carries is
/// appended to the placeholder too. It is wrong where the value can be a range,
/// so `deserialize_opt_transaction_date` asks this instead.
fn is_zero_date(trimmed: &str) -> bool {
    trimmed.is_empty() || trimmed == "0000-00-00" || trimmed == "0000-00-00 00:00:00"
}

/// Whether a timestamp already names a UTC offset (`Z`, `-04:00`, `+0530`).
///
/// Both sides of the timestamp contract ask this question, and they have to
/// agree: [`crate::attach_offset`] and [`crate::attach_zone`] skip a value that
/// already names one, and the deserializer reads one that does as
/// [`WallClock::Zoned`] and one that does not as [`WallClock::Bare`]. Two
/// predicates would disagree at the edges -- a value the helpers rewrite and
/// the deserializer then reads as bare is corrupted and reported as
/// unreadable -- so this is the single answer, called from both.
///
/// The offset is looked for after the last `T` or space, so the date's own
/// hyphens cannot be mistaken for its sign. The digit count is deliberately
/// loose (`-4:00` as well as `-04:00`): being generous here is safe, since a
/// value this accepts and the parser rejects degrades, while one this refuses
/// fails the envelope.
pub(crate) fn names_offset(s: &str) -> bool {
    let s = s.trim();
    if s.ends_with('Z') || s.ends_with('z') {
        return true;
    }

    let Some(at) = s.rfind(['T', ' ']) else {
        return false;
    };

    s[at..].rsplit_once(['+', '-']).is_some_and(|(head, zone)| {
        !head.is_empty()
            && !zone.is_empty()
            && zone.chars().all(|c| c.is_ascii_digit() || c == ':')
            && zone.chars().filter(char::is_ascii_digit).count() <= 4
    })
}

/// A timestamp that names its offset, in the wire spelling with the offset
/// appended or as RFC 3339.
fn parse_offset_datetime(s: &str) -> Option<WallClock> {
    let (wall, offset) = match jiff::fmt::strtime::parse(OFFSET_DATETIME_WIRE_FORMAT, s) {
        Ok(tm) => (tm.to_datetime().ok()?, tm.offset()?),
        Err(_) => {
            let pieces = Pieces::parse(s).ok()?;
            let wall = pieces.date().to_datetime(pieces.time()?);
            (wall, pieces.to_numeric_offset()?)
        }
    };

    let at = offset.to_timestamp(wall).ok()?;
    Some(WallClock::Zoned { at, offset })
}

/// Deserialize a timestamp that may or may not name its UTC offset into a
/// [`WallClock`], keeping the wire text when it does not parse.
///
/// A bare wall clock is accepted as [`WallClock::Bare`] rather than refused or
/// read as UTC. A value stays bare when the zone it was rendered in is not
/// known, or when its wall clock is ambiguous or nonexistent in that zone, so a
/// bare value is part of the contract rather than a break in it -- and typing
/// it `Bare` claims no zone, where reading it as UTC would invent one.
///
/// A wall clock followed by a zone name, the form [`crate::attach_zone`]
/// writes for one it could not resolve, is resolved in that zone again: `Bare`
/// when the zone still gives it no single offset, `Zoned` when it does, so the
/// name is never read and then ignored.
pub(crate) fn deserialize_opt_reported_wall_clock<'de, D>(
    deserializer: D,
) -> Result<Option<Reported<WallClock>>, D::Error>
where
    D: Deserializer<'de>,
{
    deserialize_opt_reported(deserializer, |s| match split_zone_name(s) {
        Some((wall, zone)) => zone_named(wall, &zone),
        None if names_offset(s) => parse_offset_datetime(s),
        None => parse_bare(s),
    })
}

/// Deserialize a record-listing timestamp, which [`crate::attach_offset`] must
/// have qualified, into a [`WallClock`].
///
/// A value that names an offset is [`WallClock::Zoned`]. A wall clock followed
/// by [`crate::SERVER_ZONE`]'s name is one `attach_offset` could not resolve
/// (the hour the zone repeats when clocks fall back), and is
/// [`WallClock::Bare`].
///
/// A `YYYY-MM-DD HH:MM:SS` wall clock with **neither** is refused: VoIP.ms
/// reports these shifted by the `timezone` sent, so an unqualified one is
/// neither the server's wall clock nor the caller's, and reading it as either
/// would give a wrong instant with nothing to show it. That is a broken
/// contract, not an odd value, so it fails the field rather than degrading.
/// Anything else that does not parse is an odd value, which `attach_offset`
/// leaves as it arrived, and degrades to [`Reported::Unreadable`] like any
/// other response date.
pub(crate) fn deserialize_opt_record_listing_timestamp<'de, D>(
    deserializer: D,
) -> Result<Option<Reported<WallClock>>, D::Error>
where
    D: Deserializer<'de>,
{
    let Some(text) = opt_wire_text(deserializer)? else {
        return Ok(None);
    };

    if is_blank_or_zero_date(&text) {
        return Ok(None);
    }

    let parsed = match split_zone_name(&text) {
        Some((wall, zone)) if zone.iana_name() == crate::SERVER_ZONE.iana_name() => {
            zone_named(wall, &crate::SERVER_ZONE)
        }

        Some(_) => None,
        None if names_offset(&text) => parse_offset_datetime(&text),
        None if parse_bare(&text).is_some() => {
            return Err(D::Error::custom(format!(
                "record-listing timestamp {text} names no offset; qualify the envelope with \
                 attach_offset for the timezone the request carried"
            )));
        }

        None => None,
    };

    Ok(Some(match parsed {
        Some(at) => Reported::Parsed(at),
        None => Reported::Unreadable(text),
    }))
}

/// A `YYYY-MM-DD HH:MM:SS` wall clock.
fn parse_bare(s: &str) -> Option<WallClock> {
    parse_wire_datetime(s).map(WallClock::Bare)
}

/// A `<wall clock> <IANA zone name>` value split into its two parts, or `None`
/// when the text after the last space is not a zone name.
///
/// [`crate::SERVER_ZONE`]'s name answers the compiled-in zone without a
/// database lookup, so the hour that zone repeats, which the qualification
/// helpers write in this form, reads back on a system with no time zone
/// database. Only a word that starts with a letter is looked up: every IANA
/// name does and no time or offset does, and a lookup that misses takes the
/// database's write lock.
fn split_zone_name(s: &str) -> Option<(&str, TimeZone)> {
    let (wall, zone) = s.rsplit_once(' ')?;
    if Some(zone) == crate::SERVER_ZONE.iana_name() {
        return Some((wall, crate::SERVER_ZONE.clone()));
    }

    if !zone.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }

    Some((wall, TimeZone::get(zone).ok()?))
}

/// A `<wall clock> <IANA zone name>` value as the instant it names in that
/// zone, or as [`WallClock::Bare`] when the zone gives that wall clock no
/// single offset -- the one case the qualification helpers write this form
/// for. `None` when the wall clock does not parse.
fn zone_named(wall: &str, zone: &TimeZone) -> Option<WallClock> {
    let local = parse_wire_datetime(wall)?;
    Some(match resolve_in(zone, local) {
        Some((at, offset)) => WallClock::Zoned { at, offset },
        None => WallClock::Bare(local),
    })
}

/// `local` as an instant in `zone`, with the offset in force then, or
/// `None` when `zone` repeats or skips that wall clock or is at an offset with
/// a seconds part there (a zone's pre-standard local mean time, which the wire
/// spelling cannot carry, since it stops at minutes).
pub(crate) fn resolve_in(zone: &TimeZone, local: DateTime) -> Option<(Timestamp, Offset)> {
    let at = zone.to_ambiguous_timestamp(local);
    let AmbiguousOffset::Unambiguous { offset } = at.offset() else {
        return None;
    };

    if offset.seconds() % 60 != 0 {
        return None;
    }

    Some((at.unambiguous().ok()?, offset))
}

pub(crate) fn deserialize_opt_routing<'de, D>(deserializer: D) -> Result<Option<Routing>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            Routing::from_str(trimmed)
                .map(Some)
                .map_err(|e| D::Error::custom(format!("invalid routing string {s}: {e}")))
        }
        Some(other) => Err(D::Error::custom(format!(
            "expected routing string, got {other}"
        ))),
    }
}

/// Deserialize an optional response date, keeping the wire text when it does
/// not parse.
///
/// `parse` is the strict reading; whatever it rejects is kept verbatim in
/// [`Reported::Unreadable`] rather than failing the deserialization. A `*Response` is one value
/// built from one envelope, so erroring on a single field discards every record
/// beside it -- the break this crate has already paid for twice. Keeping the
/// text rather than answering `None` leaves the value salvageable and leaves
/// "unreadable" distinguishable from "absent", which is what the live drift
/// harness reads.
fn deserialize_opt_reported<'de, T, D>(
    deserializer: D,
    parse: fn(&str) -> Option<T>,
) -> Result<Option<Reported<T>>, D::Error>
where
    D: Deserializer<'de>,
{
    let Some(text) = opt_wire_text(deserializer)? else {
        return Ok(None);
    };

    if is_blank_or_zero_date(&text) {
        return Ok(None);
    }

    Ok(Some(match parse(&text) {
        Some(value) => Reported::Parsed(value),
        None => Reported::Unreadable(text),
    }))
}

/// Deserialize a response field's calendar date, keeping the wire text when it
/// does not parse. See [`deserialize_opt_reported`].
pub(crate) fn deserialize_opt_reported_date<'de, D>(
    deserializer: D,
) -> Result<Option<Reported<Date>>, D::Error>
where
    D: Deserializer<'de>,
{
    deserialize_opt_reported(deserializer, parse_wire_date)
}

/// Deserialize a response field's timestamp, keeping the wire text when it does
/// not parse. See [`deserialize_opt_reported`].
pub(crate) fn deserialize_opt_reported_datetime<'de, D>(
    deserializer: D,
) -> Result<Option<Reported<DateTime>>, D::Error>
where
    D: Deserializer<'de>,
{
    deserialize_opt_reported(deserializer, parse_wire_datetime)
}

/// Deserialize a recording slot that may hold text instead of a recording
/// number. A number or a string of digits is [`Reported::Parsed`], `0`
/// included, though it too means no recording; blank, `-1` and `none` in any
/// letter case mean no recording and read as `None`; any other text is kept in
/// [`Reported::Unreadable`] rather than failing the response.
pub(crate) fn deserialize_opt_reported_recording<'de, D>(
    deserializer: D,
) -> Result<Option<Reported<u64>>, D::Error>
where
    D: Deserializer<'de>,
{
    let Some(text) = opt_wire_text(deserializer)? else {
        return Ok(None);
    };

    if text == "-1" || text.eq_ignore_ascii_case("none") {
        return Ok(None);
    }

    Ok(Some(match text.parse::<u64>() {
        Ok(recording) => Reported::Parsed(recording),
        Err(_) => Reported::Unreadable(text),
    }))
}

/// The trimmed wire text of an optional scalar field, or `None` when the field
/// is absent or blank.
///
/// A number or a bool renders to its text rather than being rejected: VoIP.ms
/// sends the same field as a string on one method and a bare scalar on another,
/// so the spelling is not a contract. A list or an object is rejected, because
/// that is a shape, and no scalar type can stand in for one.
fn opt_wire_text<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let text = match Option::<Value>::deserialize(deserializer)? {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(s)) => s,
        Some(v @ (Value::Number(_) | Value::Bool(_))) => v.to_string(),
        Some(other) => {
            return Err(D::Error::custom(format!(
                "expected string, number, or bool, got {other}"
            )));
        }
    };

    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    Ok(Some(trimmed.to_string()))
}

/// Deserialize an optional field into a type that parses infallibly from the
/// wire text.
///
/// Every type reaching this carries a catch-all variant, so it holds whatever
/// arrived: failing instead would cost the record, the envelope, and every row
/// beside it over one odd value, which is what these types exist to prevent.
/// Placeholder folding is *not* done here -- it is a date's contract, not every
/// caller's, and folding a `0000-00-00 to ...` range would discard the fact
/// that a range was reported at all.
pub(crate) fn deserialize_opt_from_wire_text<'de, T, D>(
    deserializer: D,
) -> Result<Option<T>, D::Error>
where
    T: FromStr<Err = Infallible>,
    D: Deserializer<'de>,
{
    let Some(text) = opt_wire_text(deserializer)? else {
        return Ok(None);
    };

    let Ok(parsed) = text.parse::<T>();
    Ok(Some(parsed))
}

/// Deserialize a transaction-history row's `date` into a [`TransactionDate`]:
/// a timestamp or a bare date when the row names a point in time, a pair of
/// dates when it names a window, the value verbatim when it is none of those,
/// and `None` for absent / empty / the placeholder.
pub(crate) fn deserialize_opt_transaction_date<'de, D>(
    deserializer: D,
) -> Result<Option<TransactionDate>, D::Error>
where
    D: Deserializer<'de>,
{
    let Some(text) = opt_wire_text(deserializer)? else {
        return Ok(None);
    };

    // The placeholder is the whole value, not a prefix of it: this is the one
    // field that can report a range, and `0000-00-00 to 2026-08-31` says a
    // window was reported even though its start is the zero date. Folding on
    // the prefix would make that indistinguishable from an absent field, which
    // is the information `TransactionDate` exists to keep.
    if is_zero_date(&text) {
        return Ok(None);
    }

    let Ok(date) = text.parse::<TransactionDate>();
    Ok(Some(date))
}

/// Deserialize an optional value via the target type's own `Deserialize`,
/// mapping JSON null and a blank string to `None`, so a type with no blank
/// spelling of its own still reads an empty field as absent. Unlike
/// [`deserialize_opt_from_wire_text`], a value `T` rejects fails the field.
pub(crate) fn deserialize_opt_via<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(v) => T::deserialize(v).map(Some).map_err(D::Error::custom),
    }
}

/// The rows a list field's wire value holds. VoIP.ms's `print_r`-derived
/// output collapses a one-element list to the element itself (e.g.
/// `getVoicemailMessageFile`'s `message` comes back as an object, not a
/// one-element array), so an array is its rows, null or a blank string is no
/// rows, and any other value is the one row, which the row type may still
/// refuse.
pub(crate) enum ListRows<'a> {
    Empty,
    Seq(&'a [Value]),
    Single(&'a Value),
}

impl<'a> ListRows<'a> {
    pub(crate) fn of(value: &'a Value) -> Self {
        match value {
            Value::Null => Self::Empty,
            Value::String(s) if s.trim().is_empty() => Self::Empty,
            Value::Array(items) => Self::Seq(items),
            one => Self::Single(one),
        }
    }

    pub(crate) fn as_slice(&self) -> &'a [Value] {
        match *self {
            Self::Empty => &[],
            Self::Seq(items) => items,
            Self::Single(one) => std::slice::from_ref(one),
        }
    }
}

/// Deserialize a list field into its rows as [`ListRows`] reads them: an
/// absent field is no rows too, so an omitted or empty collection is not
/// distinguished from a present-but-empty one.
///
/// The rows are read through `deserializer` itself rather than a buffered
/// [`Value`], so a path-tracking wrapper such as `serde_path_to_error` reports
/// a failing row's index and field (`cdr[0].seconds`, or `cdr.seconds` for a
/// row sent bare), not just the list field.
pub(crate) fn deserialize_vec_from_single_or_seq<'de, T, D>(
    deserializer: D,
) -> Result<Vec<T>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    struct Rows<T>(PhantomData<T>);

    fn one<'de, T, D>(row: D) -> Result<Vec<T>, D::Error>
    where
        T: Deserialize<'de>,
        D: Deserializer<'de>,
    {
        T::deserialize(row).map(|row| vec![row])
    }

    impl<'de, T: Deserialize<'de>> Visitor<'de> for Rows<T> {
        type Value = Vec<T>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a list, a single row, null, or an empty string")
        }

        fn visit_unit<E: DeError>(self) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }

        fn visit_none<E: DeError>(self) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }

        fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
            d.deserialize_any(self)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut rows = Vec::new();
            while let Some(row) = seq.next_element()? {
                rows.push(row);
            }

            Ok(rows)
        }

        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
            one(MapAccessDeserializer::new(map))
        }

        fn visit_borrowed_str<E: DeError>(self, s: &'de str) -> Result<Self::Value, E> {
            if s.trim().is_empty() {
                return Ok(Vec::new());
            }

            one(BorrowedStrDeserializer::new(s))
        }

        fn visit_str<E: DeError>(self, s: &str) -> Result<Self::Value, E> {
            if s.trim().is_empty() {
                return Ok(Vec::new());
            }

            one(s.into_deserializer())
        }

        fn visit_string<E: DeError>(self, s: String) -> Result<Self::Value, E> {
            if s.trim().is_empty() {
                return Ok(Vec::new());
            }

            one(s.into_deserializer())
        }

        fn visit_u64<E: DeError>(self, n: u64) -> Result<Self::Value, E> {
            one(n.into_deserializer())
        }

        fn visit_i64<E: DeError>(self, n: i64) -> Result<Self::Value, E> {
            one(n.into_deserializer())
        }

        fn visit_u128<E: DeError>(self, n: u128) -> Result<Self::Value, E> {
            one(n.into_deserializer())
        }

        fn visit_i128<E: DeError>(self, n: i128) -> Result<Self::Value, E> {
            one(n.into_deserializer())
        }

        fn visit_f64<E: DeError>(self, n: f64) -> Result<Self::Value, E> {
            one(n.into_deserializer())
        }

        fn visit_bool<E: DeError>(self, b: bool) -> Result<Self::Value, E> {
            one(b.into_deserializer())
        }
    }

    deserializer.deserialize_any(Rows(PhantomData))
}

/// Deserialize a map whose keys are data, not schema, tolerating absence.
///
/// VoIP.ms returns such a catalog (`getLNPListStatus`'s `code => description`
/// `list_status`, `getLocations`' `id => name` `locations`) as a JSON object --
/// unless its keys are exactly `0` to `n - 1`, which PHP's `json_encode` writes
/// as a JSON array. So an array is the map keyed by position: `getLocations`
/// sends `["Reachable by everyone"]` while the built-in location `0` is the
/// only one, and `{"0": ..., "1713": ...}` once another exists. A numeric key
/// type reads the key text as a number. Absent, `null`, and an empty string all
/// yield an empty map -- the same absent-is-empty convention the list helper
/// follows. Any other value is an error.
///
/// Like the list helper, it reads through `deserializer` itself, so a
/// path-tracking wrapper reports a failing entry as `locations.1713`, or
/// `locations[1]` for the array form.
pub(crate) fn deserialize_map<'de, K, V, D>(
    deserializer: D,
) -> Result<std::collections::HashMap<K, V>, D::Error>
where
    K: Deserialize<'de> + std::cmp::Eq + std::hash::Hash,
    V: Deserialize<'de>,
    D: Deserializer<'de>,
{
    struct Entries<K, V>(PhantomData<(K, V)>);

    impl<'de, K, V> Visitor<'de> for Entries<K, V>
    where
        K: Deserialize<'de> + std::cmp::Eq + std::hash::Hash,
        V: Deserialize<'de>,
    {
        type Value = std::collections::HashMap<K, V>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("an object, an array, null, or an empty string")
        }

        fn visit_unit<E: DeError>(self) -> Result<Self::Value, E> {
            Ok(Self::Value::new())
        }

        fn visit_none<E: DeError>(self) -> Result<Self::Value, E> {
            Ok(Self::Value::new())
        }

        fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
            d.deserialize_any(self)
        }

        fn visit_str<E: DeError>(self, s: &str) -> Result<Self::Value, E> {
            if s.trim().is_empty() {
                return Ok(Self::Value::new());
            }

            Err(E::invalid_type(Unexpected::Str(s), &self))
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut entries = Self::Value::new();
            while let Some((key, value)) = map.next_entry()? {
                entries.insert(key, value);
            }

            Ok(entries)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut entries = Self::Value::new();
            let mut position = 0;
            while let Some(value) = seq.next_element()? {
                entries.insert(K::deserialize(PositionKey(position, PhantomData))?, value);
                position += 1;
            }

            Ok(entries)
        }
    }

    deserializer.deserialize_any(Entries(PhantomData))
}

/// A list position read as a map key, as serde_json reads an object's key: its
/// decimal text for a string key type, the number for a numeric one.
struct PositionKey<E>(u64, PhantomData<E>);

macro_rules! position_key_as_number {
    ($($method:ident)*) => {$(
        fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
            visitor.visit_u64(self.0)
        }
    )*};
}

impl<'de, E: DeError> Deserializer<'de> for PositionKey<E> {
    type Error = E;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, E> {
        visitor.visit_string(self.0.to_string())
    }

    position_key_as_number! {
        deserialize_u8 deserialize_u16 deserialize_u32 deserialize_u64 deserialize_u128
        deserialize_i8 deserialize_i16 deserialize_i32 deserialize_i64 deserialize_i128
    }

    serde::forward_to_deserialize_any! {
        bool f32 f64 char str string bytes byte_buf option unit unit_struct
        newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}

/// `skip_serializing_if` predicate for true-only flag params (`test`): a
/// `false` value is equivalent to absent and is left off the wire.
pub(crate) fn is_false(b: &bool) -> bool {
    !*b
}

/// Serialize an optional `1`/`0` flag param: `Some(true)` → `"1"`,
/// `Some(false)` → `"0"`. `None` would be skipped before reaching here, so it
/// serializes nothing.
pub(crate) fn serialize_opt_flag_01<S>(v: &Option<bool>, s: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match v {
        Some(b) => serialize_flag_01(b, s),
        None => s.serialize_none(),
    }
}

/// Serialize an optional `yes`/`no` flag param: `Some(true)` → `"yes"`,
/// `Some(false)` → `"no"`. `None` would be skipped before reaching here.
pub(crate) fn serialize_opt_flag_yes_no<S>(v: &Option<bool>, s: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match v {
        Some(true) => s.serialize_str("yes"),
        Some(false) => s.serialize_str("no"),
        None => s.serialize_none(),
    }
}

/// Serialize a `1`/`0` flag param: `true` → `"1"`, `false` → `"0"`.
pub(crate) fn serialize_flag_01<S>(v: &bool, s: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    s.serialize_str(if *v { "1" } else { "0" })
}

/// Serialize an optional named-zone param as its IANA name (`America/New_York`),
/// the form the voicemail and `getTimezones` methods expect. `None` would be
/// skipped before reaching here.
pub(crate) fn serialize_opt_tz<S>(v: &Option<TimeZone>, s: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match v {
        Some(tz) => match tz.iana_name() {
            Some(name) => s.serialize_str(name),
            None => Err(serde::ser::Error::custom(
                "a named-zone param needs a zone with an IANA name, not a fixed offset",
            )),
        },
        None => s.serialize_none(),
    }
}

/// A `getRecordingFile` row as [`crate::GetRecordingFileResponseRecording`]
/// reads it, with `data` borrowed. The fields and their order (a row may arrive
/// as a JSON array) are that struct's, and each field's reader accepts and
/// refuses the same values as that struct's, so the two accept and refuse the
/// same rows.
#[derive(Deserialize)]
struct RecordingFileRow<'a> {
    #[serde(
        rename = "value",
        default,
        deserialize_with = "deserialize_opt_u64_from_string_or_number"
    )]
    _value: Option<u64>,
    #[serde(borrow, default, deserialize_with = "deserialize_opt_text")]
    data: Option<Cow<'a, str>>,
}

impl GetRecordingFileResponse {
    /// The first non-blank `data` among `envelope`'s `recordings`, borrowed
    /// from `envelope` rather than copied out of it, as [`Self`] reads it: a
    /// single recording or a list of them, with a blank or missing `data`
    /// skipped. `Ok(None)` when no recording carries audio.
    ///
    /// `envelope` is the value [`Client::get_recording_file_raw`] returns: an
    /// object with a string `status`, which this does not read. For such an
    /// envelope, every recording is read before one is chosen, so this is an
    /// error exactly when deserializing `envelope` into [`Self`] is:
    /// `recordings` that is neither a recording nor a list of them, or any
    /// recording whose `value` or `data` that type refuses, even one after the
    /// recording with audio. A `data` VoIP.ms reports as a number or a bool is
    /// that value's JSON text, owned since there is no string to borrow.
    ///
    /// [`Client::get_recording_file_raw`]: crate::Client::get_recording_file_raw
    pub fn audio_in(envelope: &Value) -> serde_json::Result<Option<Cow<'_, str>>> {
        envelope
            .get("recordings")
            .map_or(&[][..], |v| ListRows::of(v).as_slice())
            .iter()
            .try_fold(None, |audio, row| {
                Ok(audio.or(RecordingFileRow::deserialize(row)?.data))
            })
    }
}

/// An RFC 3339 timestamp at the offset it names, built without the readers
/// under test.
#[cfg(test)]
pub(crate) fn at_offset(rfc3339: &str) -> WallClock {
    let at: Timestamp = rfc3339.parse().unwrap();
    let offset = Pieces::parse(rfc3339).unwrap().to_numeric_offset().unwrap();
    WallClock::Zoned { at, offset }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generated::GetRecordingFileResponseRecording;
    use crate::types::{Seconds, TimezoneName, WaitTime};
    use serde::Deserialize;
    use serde_json::json;
    use std::collections::HashMap;

    // The (de)serializers here are `deserialize_with` callbacks generic over
    // `D: Deserializer`, and `serde_json::Value` is a `Deserializer`, so each
    // is driven by passing a `json!(..)` value straight in -- the same wire
    // shapes the generated code routes through them.

    #[test]
    fn enum_wire_string_coerces_scalars_and_rejects_composites() {
        let call = deserialize_enum_wire_string::<serde_json::Value>;
        assert_eq!(call(json!("yes")).unwrap(), "yes");
        assert_eq!(call(json!(1)).unwrap(), "1");
        assert_eq!(call(json!(true)).unwrap(), "true");
        assert!(call(json!([1, 2])).is_err());
        assert!(call(json!({"a": 1})).is_err());
    }

    #[test]
    fn opt_string_folds_empty_and_coerces_scalars() {
        let call = deserialize_opt_string_from_string_number_or_bool::<serde_json::Value>;
        assert_eq!(call(json!(null)).unwrap(), None);
        assert_eq!(call(json!("   ")).unwrap(), None);
        assert_eq!(call(json!("hi")).unwrap(), Some("hi".to_string()));
        assert_eq!(call(json!(42)).unwrap(), Some("42".to_string()));
        assert_eq!(call(json!(false)).unwrap(), Some("false".to_string()));
        assert!(call(json!(["x"])).is_err());
    }

    #[test]
    fn opt_string_sentinel_none_maps_minus_one_and_scalars() {
        let call = deserialize_opt_string_sentinel_none::<serde_json::Value>;
        assert_eq!(call(json!(null)).unwrap(), None);
        assert_eq!(call(json!("")).unwrap(), None);
        assert_eq!(call(json!("-1")).unwrap(), None);
        assert_eq!(call(json!(-1)).unwrap(), None);
        assert_eq!(
            call(json!("5551234567")).unwrap(),
            Some("5551234567".to_string())
        );
        assert_eq!(call(json!(1000)).unwrap(), Some("1000".to_string()));
        assert_eq!(call(json!(true)).unwrap(), Some("true".to_string()));
        assert!(call(json!({})).is_err());
    }

    #[test]
    fn opt_decimal_from_string_or_number() {
        let call = deserialize_opt_decimal_from_string_or_number::<serde_json::Value>;
        assert_eq!(call(json!(null)).unwrap(), None);
        assert_eq!(call(json!("")).unwrap(), None);
        assert_eq!(
            call(json!("3.50")).unwrap(),
            Some(Decimal::from_str("3.50").unwrap())
        );
        assert_eq!(
            call(json!(2)).unwrap(),
            Some(Decimal::from_str("2").unwrap())
        );
        assert!(call(json!("not-a-number")).is_err());
        assert!(call(json!(true)).is_err());
    }

    #[test]
    fn opt_u64_folds_minus_one_and_rejects_bad_input() {
        let call = deserialize_opt_u64_from_string_or_number::<serde_json::Value>;
        assert_eq!(call(json!(null)).unwrap(), None);
        assert_eq!(call(json!("")).unwrap(), None);
        assert_eq!(call(json!("-1")).unwrap(), None);
        assert_eq!(call(json!(-1)).unwrap(), None);
        assert_eq!(call(json!(7)).unwrap(), Some(7));
        assert_eq!(call(json!("42")).unwrap(), Some(42));
        // A negative other than -1 cannot be a u64.
        assert!(call(json!(-2)).is_err());
        assert!(call(json!("abc")).is_err());
        assert!(call(json!(true)).is_err());
    }

    #[test]
    fn opt_bool_accepts_all_documented_forms() {
        let call = deserialize_opt_bool_from_string_number_or_yn::<serde_json::Value>;
        assert_eq!(call(json!(null)).unwrap(), None);
        assert_eq!(call(json!("")).unwrap(), None);
        for t in [
            json!(true),
            json!(1),
            json!("1"),
            json!("y"),
            json!("YES"),
            json!("true"),
            json!("t"),
        ] {
            assert_eq!(call(t.clone()).unwrap(), Some(true), "{t}");
        }

        for f in [
            json!(false),
            json!(0),
            json!("0"),
            json!("n"),
            json!("NO"),
            json!("false"),
            json!("f"),
        ] {
            assert_eq!(call(f.clone()).unwrap(), Some(false), "{f}");
        }

        assert!(call(json!("maybe")).is_err());
        assert!(call(json!(-1)).is_err());
        assert!(call(json!([1])).is_err());
    }

    #[test]
    fn opt_reported_date_folds_placeholders_and_keeps_what_it_cannot_read() {
        let call = deserialize_opt_reported_date::<serde_json::Value>;
        assert_eq!(call(json!(null)).unwrap(), None);
        assert_eq!(call(json!("")).unwrap(), None);
        assert_eq!(call(json!("0000-00-00")).unwrap(), None);
        assert_eq!(
            call(json!("2024-03-15")).unwrap(),
            Some(Reported::Parsed(jiff::civil::date(2024, 3, 15)))
        );
        // Unreadable keeps the value instead of erroring, so one odd date
        // costs its own field and not the records beside it.
        assert_eq!(
            call(json!("15/03/2024")).unwrap(),
            Some(Reported::Unreadable("15/03/2024".to_string()))
        );
        assert_eq!(
            call(json!(20240315)).unwrap(),
            Some(Reported::Unreadable("20240315".to_string()))
        );
    }

    #[test]
    fn opt_reported_datetime_folds_placeholders_and_keeps_what_it_cannot_read() {
        let call = deserialize_opt_reported_datetime::<serde_json::Value>;
        assert_eq!(call(json!(null)).unwrap(), None);
        assert_eq!(call(json!("")).unwrap(), None);
        assert_eq!(call(json!("0000-00-00 00:00:00")).unwrap(), None);
        assert_eq!(
            call(json!("2024-03-15 08:30:00")).unwrap(),
            Some(Reported::Parsed(
                jiff::civil::date(2024, 3, 15).at(8, 30, 0, 0)
            ))
        );
        // A date where a timestamp was documented is exactly the drift this
        // wrapper exists for: it is kept, not guessed at and not discarded.
        assert_eq!(
            call(json!("2024-03-15")).unwrap(),
            Some(Reported::Unreadable("2024-03-15".to_string()))
        );
        assert_eq!(
            call(json!(0)).unwrap(),
            Some(Reported::Unreadable("0".to_string()))
        );
    }

    #[test]
    fn opt_reported_recording_reads_numbers_folds_no_recording_and_keeps_text() {
        let call = deserialize_opt_reported_recording::<serde_json::Value>;
        for absent in [
            json!(null),
            json!(""),
            json!(" "),
            json!("-1"),
            json!(-1),
            json!("none"),
            json!("NONE"),
            json!("None"),
        ] {
            assert_eq!(call(absent.clone()).unwrap(), None, "{absent}");
        }

        assert_eq!(call(json!("0")).unwrap(), Some(Reported::Parsed(0)));
        assert_eq!(call(json!(0)).unwrap(), Some(Reported::Parsed(0)));
        assert_eq!(call(json!("12345")).unwrap(), Some(Reported::Parsed(12345)));
        assert_eq!(call(json!(12345)).unwrap(), Some(Reported::Parsed(12345)));
        assert_eq!(
            call(json!("welcome-agent")).unwrap(),
            Some(Reported::Unreadable("welcome-agent".to_string()))
        );
        assert!(call(json!([1])).is_err());
    }

    #[test]
    fn record_listing_timestamp_requires_the_attach_offset_step() {
        let call = deserialize_opt_record_listing_timestamp::<serde_json::Value>;
        assert_eq!(call(json!(null)).unwrap(), None);
        assert_eq!(call(json!("")).unwrap(), None);
        assert_eq!(call(json!("0000-00-00 00:00:00")).unwrap(), None);
        assert_eq!(
            call(json!("2026-09-23 12:28:34-04:00")).unwrap(),
            Some(Reported::Parsed(at_offset("2026-09-23T12:28:34-04:00")))
        );
        // The repeated fall-back hour, as `attach_offset` writes it.
        assert_eq!(
            call(json!("2026-11-01 01:30:00 America/Toronto")).unwrap(),
            Some(Reported::Parsed(WallClock::Bare(
                jiff::civil::date(2026, 11, 1).at(1, 30, 0, 0)
            )))
        );
        // A value never qualified is shifted by the number sent, so it names
        // neither the server's clock nor the caller's: refused, not guessed.
        let err = call(json!("2026-09-23 17:28:34")).unwrap_err().to_string();
        assert!(err.contains("attach_offset"), "{err}");
        // Qualified but unreadable text degrades rather than failing.
        assert_eq!(
            call(json!("2026-02-30 00:00:00-04:00")).unwrap(),
            Some(Reported::Unreadable(
                "2026-02-30 00:00:00-04:00".to_string()
            ))
        );
        assert_eq!(
            call(json!("2026-02-30 00:00:00 America/Toronto")).unwrap(),
            Some(Reported::Unreadable(
                "2026-02-30 00:00:00 America/Toronto".to_string()
            ))
        );
        // Text that is not a wall clock is what `attach_offset` leaves as it
        // arrived. It is an odd value, not an unqualified one, so it costs its
        // own field rather than every row beside it.
        for odd in [
            "2026-02-30 00:00:00",
            "2026-09-23",
            "2026-09-23 17:28",
            "2026-09-23T17:28:34",
            "soon",
        ] {
            assert_eq!(
                call(json!(odd)).unwrap(),
                Some(Reported::Unreadable(odd.to_string())),
                "{odd}"
            );
        }

        // A zone name other than the server's is not one `attach_offset`
        // writes.
        assert_eq!(
            call(json!("2026-11-01 01:30:00 Europe/Berlin")).unwrap(),
            Some(Reported::Unreadable(
                "2026-11-01 01:30:00 Europe/Berlin".to_string()
            ))
        );
    }

    /// Both helpers write an unresolvable wall clock one way, and a named-zone
    /// field reads it as the same `Bare` value as the plain spelling. A zone
    /// name that does fix the instant is not dropped: the value is resolved in
    /// it.
    #[test]
    fn opt_reported_wall_clock_reads_the_zone_named_form() {
        let call = deserialize_opt_reported_wall_clock::<serde_json::Value>;
        let wall = Some(Reported::Parsed(WallClock::Bare(
            jiff::civil::date(2026, 11, 1).at(1, 30, 0, 0),
        )));
        let zoned = |rfc3339: &str| Some(Reported::Parsed(at_offset(rfc3339)));
        assert_eq!(
            call(json!("2026-11-01 01:30:00 America/Toronto")).unwrap(),
            wall
        );
        assert_eq!(
            call(json!("2026-11-01 01:30:00 Pacific/Honolulu")).unwrap(),
            zoned("2026-11-01T01:30:00-10:00")
        );
        assert_eq!(
            call(json!("2026-11-01 01:30:00 UTC")).unwrap(),
            zoned("2026-11-01T01:30:00+00:00")
        );
        assert_eq!(call(json!("2026-11-01 01:30:00")).unwrap(), wall);
    }

    #[test]
    fn opt_reported_wall_clock_reads_a_bare_and_a_qualified_value() {
        let call = deserialize_opt_reported_wall_clock::<serde_json::Value>;
        let wall = jiff::civil::date(2026, 9, 22).at(18, 47, 40, 0);
        assert_eq!(call(json!(null)).unwrap(), None);
        assert_eq!(call(json!("")).unwrap(), None);
        assert_eq!(call(json!("0000-00-00 00:00:00")).unwrap(), None);
        // A bare wall clock is part of this field's contract, unlike the
        // record-listing timestamps, so it reads rather than failing.
        assert_eq!(
            call(json!("2026-09-22 18:47:40")).unwrap(),
            Some(Reported::Parsed(WallClock::Bare(wall)))
        );
        assert_eq!(
            call(json!("2026-09-22 18:47:40-04:00")).unwrap(),
            Some(Reported::Parsed(at_offset("2026-09-22T18:47:40-04:00")))
        );
        assert_eq!(
            call(json!("2026-09-22T22:47:40Z")).unwrap(),
            Some(Reported::Parsed(at_offset("2026-09-22T22:47:40+00:00")))
        );
        // Neither form parses: the text is kept, as for every response date.
        assert_eq!(
            call(json!("2026-09-22")).unwrap(),
            Some(Reported::Unreadable("2026-09-22".to_string()))
        );
        assert_eq!(
            call(json!("2026-02-30 00:00:00-04:00")).unwrap(),
            Some(Reported::Unreadable(
                "2026-02-30 00:00:00-04:00".to_string()
            ))
        );
        assert!(call(json!(["2026-09-22 18:47:40"])).is_err());
    }

    /// The server zone's name must not need the database, which a system
    /// without one cannot answer. jiff's `==` tells a compiled-in zone from one
    /// the database returns, so getting `SERVER_ZONE` back shows no lookup ran.
    #[test]
    fn the_server_zone_name_reads_without_a_database_lookup() {
        let looked_up = TimeZone::get("America/Toronto").unwrap();
        assert_ne!(looked_up, crate::SERVER_ZONE);

        let (wall, zone) = split_zone_name("2026-11-01 01:30:00 America/Toronto").unwrap();
        assert_eq!(wall, "2026-11-01 01:30:00");
        assert_eq!(zone, crate::SERVER_ZONE);
    }

    /// The offset check reads the time portion, so the date's own hyphens
    /// never look like one and a zone-less value cannot slip through.
    #[test]
    fn names_offset_reads_the_time_not_the_date() {
        assert!(names_offset("2024-03-15 08:30:00-04:00"));
        assert!(names_offset("2024-03-15 08:30:00+0530"));
        assert!(names_offset("2024-03-15T08:30:00Z"));
        // Unpadded and short forms count: `attach_offset` must skip exactly
        // what this accepts, and suffixing one of these would corrupt it.
        assert!(names_offset("2024-03-15 19:14:35-4:00"));
        assert!(names_offset("2024-03-15 19:14:35-05"));
        assert!(!names_offset("2024-03-15 08:30:00"));
        assert!(!names_offset("2024-03-15"));
        assert!(!names_offset("2024-03-15 08:30:00-oops"));
    }

    #[test]
    fn opt_transaction_date_reads_a_timestamp_a_date_a_span_and_anything_else() {
        let call = deserialize_opt_transaction_date::<serde_json::Value>;
        assert_eq!(call(json!(null)).unwrap(), None);
        assert_eq!(call(json!("")).unwrap(), None);
        assert_eq!(call(json!("0000-00-00 00:00:00")).unwrap(), None);
        assert_eq!(call(json!("0000-00-00")).unwrap(), None);
        // The placeholder is the whole value here, so a window whose start is
        // the zero date still reports as a window rather than as absence.
        assert_eq!(
            call(json!("0000-00-00 to 2026-08-31")).unwrap(),
            Some(TransactionDate::Unrecognized(
                "0000-00-00 to 2026-08-31".to_string()
            ))
        );
        // A date with no time of day stays a date rather than gaining a midnight.
        assert_eq!(
            call(json!("2010-10-29")).unwrap(),
            Some(TransactionDate::On(jiff::civil::date(2010, 10, 29)))
        );
        assert_eq!(
            call(json!("2016-06-03 00:03:46")).unwrap(),
            Some(TransactionDate::At(
                jiff::civil::date(2016, 6, 3).at(0, 3, 46, 0)
            ))
        );
        assert_eq!(
            call(json!("2026-08-01 to 2026-08-31")).unwrap(),
            Some(TransactionDate::Period {
                from: jiff::civil::date(2026, 8, 1),
                to: jiff::civil::date(2026, 8, 31),
            })
        );
        // No form parses, so the value survives instead of failing the record
        // it belongs to -- and every record beside it.
        assert_eq!(
            call(json!("whenever")).unwrap(),
            Some(TransactionDate::Unrecognized("whenever".to_string()))
        );
        // Nor does a shape that is not a string: the sibling fields of this
        // struct all accept a bare number, so this one cannot be the single
        // field that fails the envelope over one.
        assert_eq!(
            call(json!(0)).unwrap(),
            Some(TransactionDate::Unrecognized("0".to_string()))
        );
        assert_eq!(
            call(json!(true)).unwrap(),
            Some(TransactionDate::Unrecognized("true".to_string()))
        );
    }

    /// Both zero-date spellings reach both kinds of field, so each deserializer
    /// folds the one its own format cannot parse as well as its own.
    #[test]
    fn every_date_deserializer_folds_both_zero_date_spellings() {
        let date = deserialize_opt_reported_date::<serde_json::Value>;
        assert_eq!(date(json!("0000-00-00")).unwrap(), None);
        assert_eq!(date(json!("0000-00-00 00:00:00")).unwrap(), None);

        let datetime = deserialize_opt_reported_datetime::<serde_json::Value>;
        assert_eq!(datetime(json!("0000-00-00 00:00:00")).unwrap(), None);
        assert_eq!(datetime(json!("0000-00-00")).unwrap(), None);

        let wall_clock = deserialize_opt_reported_wall_clock::<serde_json::Value>;
        assert_eq!(wall_clock(json!("0000-00-00")).unwrap(), None);
        assert_eq!(wall_clock(json!("0000-00-00 00:00:00")).unwrap(), None);
        assert_eq!(
            wall_clock(json!("0000-00-00 00:00:00-04:00")).unwrap(),
            None
        );
    }

    /// The zone reader tolerates a scalar spelling and rejects a shape, which
    /// is the rule the date readers follow.
    #[test]
    fn opt_timezone_name_tolerates_a_scalar_and_rejects_a_shape() {
        let call = deserialize_opt_from_wire_text::<TimezoneName, serde_json::Value>;
        assert_eq!(call(json!(null)).unwrap(), None);
        assert_eq!(call(json!("  ")).unwrap(), None);
        assert_eq!(
            call(json!("America/New_York")).unwrap(),
            Some(TimezoneName::Known(
                jiff::tz::TimeZone::get("America/New_York").unwrap()
            ))
        );
        // A legacy name the IANA database dropped survives verbatim.
        assert_eq!(
            call(json!("US/Pacific-New")).unwrap(),
            Some(TimezoneName::Unrecognized("US/Pacific-New".to_string()))
        );
        assert_eq!(
            call(json!(5)).unwrap(),
            Some(TimezoneName::Unrecognized("5".to_string()))
        );
        // A JSON object is a shape, and no zone name can stand in for one.
        assert!(call(json!({"a": 1})).is_err());
        assert!(call(json!(["America/New_York"])).is_err());
    }

    #[test]
    fn opt_routing_folds_empty_and_rejects_non_string() {
        let call = deserialize_opt_routing::<serde_json::Value>;
        assert_eq!(call(json!(null)).unwrap(), None);
        assert_eq!(call(json!("")).unwrap(), None);
        assert_eq!(
            call(json!("fwd:15555")).unwrap(),
            Some(Routing::Forward("15555".into()))
        );
        // A routing string missing its `:` separator is a parse error.
        assert!(call(json!("nocolon")).is_err());
        assert!(call(json!(5)).is_err());
    }

    #[test]
    fn opt_seconds_and_wait_time_via_helper() {
        let sec = deserialize_opt_via::<Seconds, serde_json::Value>;
        assert_eq!(sec(json!(null)).unwrap(), None);
        assert_eq!(sec(json!("  ")).unwrap(), None);
        assert_eq!(sec(json!(30)).unwrap(), Some(Seconds::Value(30)));
        assert_eq!(sec(json!("none")).unwrap(), Some(Seconds::Unlimited));
        assert!(sec(json!("garbage")).is_err());

        let wt = deserialize_opt_via::<WaitTime, serde_json::Value>;
        assert_eq!(wt(json!("unlimited")).unwrap(), Some(WaitTime::Unlimited));
        assert_eq!(wt(json!("45")).unwrap(), Some(WaitTime::Value(45)));
    }

    // The list and map helpers take a real `Deserializer`, so they are driven
    // through a wrapper struct field, matching generated usage.

    #[derive(Deserialize)]
    struct VecWrap {
        #[serde(default, deserialize_with = "deserialize_vec_from_single_or_seq")]
        items: Vec<u64>,
    }

    #[test]
    fn vec_from_single_or_seq_coerces_all_shapes() {
        let empty: VecWrap = serde_json::from_value(json!({})).unwrap();
        assert_eq!(empty.items, Vec::<u64>::new());
        let null: VecWrap = serde_json::from_value(json!({"items": null})).unwrap();
        assert_eq!(null.items, Vec::<u64>::new());
        let blank: VecWrap = serde_json::from_value(json!({"items": ""})).unwrap();
        assert_eq!(blank.items, Vec::<u64>::new());
        let spaces: VecWrap = serde_json::from_str(r#"{"items": "  "}"#).unwrap();
        assert_eq!(spaces.items, Vec::<u64>::new());
        let no_rows: VecWrap = serde_json::from_value(json!({"items": []})).unwrap();
        assert_eq!(no_rows.items, Vec::<u64>::new());
        let one: VecWrap = serde_json::from_value(json!({"items": 7})).unwrap();
        assert_eq!(one.items, vec![7]);
        let one_text: VecWrap = serde_json::from_str(r#"{"items": 7}"#).unwrap();
        assert_eq!(one_text.items, vec![7]);
        let many: VecWrap = serde_json::from_value(json!({"items": [1, 2, 3]})).unwrap();
        assert_eq!(many.items, vec![1, 2, 3]);
        assert!(serde_json::from_value::<VecWrap>(json!({"items": "x"})).is_err());
    }

    #[test]
    fn a_failing_row_reports_the_path_into_the_row() {
        use crate::generated::GetCDRResponse;

        let cases = [
            (
                json!({"status": "success", "cdr": [{"seconds": "x"}]}),
                "cdr[0].seconds",
            ),
            (
                json!({"status": "success", "cdr": [{"seconds": "1"}, {"seconds": "x"}]}),
                "cdr[1].seconds",
            ),
            (
                json!({"status": "success", "cdr": {"seconds": "x"}}),
                "cdr.seconds",
            ),
        ];

        for (raw, path) in cases {
            let from_value =
                serde_path_to_error::deserialize::<_, GetCDRResponse>(&raw).unwrap_err();
            assert_eq!(from_value.path().to_string(), path, "from a Value: {raw}");

            let text = raw.to_string();
            let mut from_text = serde_json::Deserializer::from_str(&text);
            let from_text =
                serde_path_to_error::deserialize::<_, GetCDRResponse>(&mut from_text).unwrap_err();
            assert_eq!(from_text.path().to_string(), path, "from text: {raw}");
        }
    }

    #[test]
    fn audio_in_agrees_with_the_typed_response() {
        const AUDIO: &str = "UklGRiQAAABXQVZFZm10IBAAAAAB";
        let cases: Vec<(Value, Result<Option<&str>, ()>)> = vec![
            (
                json!({"status": "success", "recordings": {"value": "7567", "data": AUDIO}}),
                Ok(Some(AUDIO)),
            ),
            (
                json!({"status": "success", "recordings": [
                    {"value": 1, "data": "  "},
                    {"value": 2},
                    {"value": 3, "data": AUDIO},
                ]}),
                Ok(Some(AUDIO)),
            ),
            (
                json!({"status": "success", "recordings": [{"data": "first"}, {"data": "second"}]}),
                Ok(Some("first")),
            ),
            (
                json!({"status": "success", "recordings": [{"value": 1, "data": ""}, {"value": 2}]}),
                Ok(None),
            ),
            (json!({"status": "success"}), Ok(None)),
            (json!({"status": "success", "recordings": null}), Ok(None)),
            (json!({"status": "success", "recordings": " "}), Ok(None)),
            (json!({"status": "success", "recordings": "abc"}), Err(())),
            (json!({"status": "success", "recordings": 42}), Err(())),
            (
                json!({"status": "success", "recordings": [{"data": AUDIO}, "abc"]}),
                Err(()),
            ),
            (
                json!({"status": "success", "recordings": {"value": "n/a", "data": AUDIO}}),
                Err(()),
            ),
            (
                json!({"status": "success", "recordings": {"data": [AUDIO]}}),
                Err(()),
            ),
            (
                json!({"status": "success", "recordings": {"data": null}}),
                Ok(None),
            ),
            (
                json!({"status": "success", "recordings": {"data": true}}),
                Ok(Some("true")),
            ),
            (
                json!({"status": "success", "recordings": {"data": -3}}),
                Ok(Some("-3")),
            ),
            (
                json!({"status": "success", "recordings": {"data": 7}}),
                Ok(Some("7")),
            ),
            (
                json!({"status": "success", "recordings": {"data": 1.0}}),
                Ok(Some("1.0")),
            ),
            (
                json!({"status": "success", "recordings": [[7567, AUDIO]]}),
                Ok(Some(AUDIO)),
            ),
        ];

        for (envelope, expected) in cases {
            // Destructured without `..`, so a field codegen adds to the row
            // fails this build until `RecordingFileRow` reads it too.
            let typed =
                serde_json::from_value::<GetRecordingFileResponse>(envelope.clone()).map(|r| {
                    r.recordings
                        .into_iter()
                        .find_map(|GetRecordingFileResponseRecording { value: _, data }| data)
                });
            let read = GetRecordingFileResponse::audio_in(&envelope);
            assert_eq!(
                typed.as_ref().map(Option::as_deref).map_err(|_| ()),
                expected,
                "typed: {envelope}"
            );
            assert_eq!(
                read.as_ref().map(Option::as_deref).map_err(|_| ()),
                expected,
                "audio_in: {envelope}"
            );
        }
    }

    // Parsed from text, since `json!` writes every number in its canonical
    // form. With serde_json's `arbitrary_precision` on, these keep their
    // original text and reach `deserialize_opt_text` as a map or a 128-bit
    // integer; CI runs the library tests that way too.
    #[test]
    fn audio_in_reads_a_number_as_the_typed_response_does() {
        for number in ["1.50", "1e3", "-0", "18446744073709551616"] {
            let text = format!(r#"{{"status": "success", "recordings": {{"data": {number}}}}}"#);
            let envelope: Value = serde_json::from_str(&text).unwrap();
            let typed = serde_json::from_value::<GetRecordingFileResponse>(envelope.clone())
                .unwrap()
                .recordings
                .into_iter()
                .find_map(|r| r.data);
            let read = GetRecordingFileResponse::audio_in(&envelope).unwrap();
            assert!(typed.is_some(), "typed: {number}");
            assert_eq!(read.as_deref(), typed.as_deref(), "audio_in: {number}");
        }
    }

    #[test]
    fn audio_in_borrows_string_data() {
        let envelope = json!({"status": "success", "recordings": {"data": "UklGR"}});
        assert!(matches!(
            GetRecordingFileResponse::audio_in(&envelope),
            Ok(Some(Cow::Borrowed("UklGR")))
        ));
    }

    #[derive(Deserialize)]
    struct MapWrap {
        #[serde(default, deserialize_with = "deserialize_map")]
        entries: HashMap<String, String>,
    }

    #[derive(Debug, Deserialize)]
    struct IdMapWrap {
        #[serde(default, deserialize_with = "deserialize_map")]
        entries: HashMap<u64, String>,
    }

    #[test]
    fn map_tolerates_absence_and_rejects_a_scalar() {
        let empty: MapWrap = serde_json::from_value(json!({})).unwrap();
        assert!(empty.entries.is_empty());
        let null: MapWrap = serde_json::from_value(json!({"entries": null})).unwrap();
        assert!(null.entries.is_empty());
        let blank: MapWrap = serde_json::from_value(json!({"entries": ""})).unwrap();
        assert!(blank.entries.is_empty());
        let full: MapWrap =
            serde_json::from_value(json!({"entries": {"1": "New", "2": "Old"}})).unwrap();
        assert_eq!(full.entries.get("1").map(String::as_str), Some("New"));
        assert!(serde_json::from_value::<MapWrap>(json!({"entries": 5})).is_err());
    }

    #[test]
    fn an_array_is_the_map_keyed_by_position() {
        let listed: IdMapWrap =
            serde_json::from_value(json!({"entries": ["Reachable by everyone", "Office"]}))
                .unwrap();
        assert_eq!(
            listed.entries,
            HashMap::from([
                (0, "Reachable by everyone".to_string()),
                (1, "Office".to_string()),
            ])
        );

        let keyed: IdMapWrap = serde_json::from_value(
            json!({"entries": {"0": "Reachable by everyone", "1713": "Office"}}),
        )
        .unwrap();
        assert_eq!(
            keyed.entries,
            HashMap::from([
                (0, "Reachable by everyone".to_string()),
                (1713, "Office".to_string()),
            ])
        );

        assert!(serde_json::from_value::<IdMapWrap>(json!({"entries": {"x": "Office"}})).is_err());

        let by_name: MapWrap = serde_json::from_value(json!({"entries": ["New", "Old"]})).unwrap();
        assert_eq!(by_name.entries.get("1").map(String::as_str), Some("Old"));
    }

    #[test]
    fn a_failing_entry_reports_the_path_into_the_map() {
        let cases = [
            (
                json!({"entries": {"0": "Office", "1713": 5}}),
                "entries.1713",
            ),
            (json!({"entries": ["Office", 5]}), "entries[1]"),
        ];

        for (raw, path) in cases {
            let from_value = serde_path_to_error::deserialize::<_, IdMapWrap>(&raw).unwrap_err();
            assert_eq!(from_value.path().to_string(), path, "from a Value: {raw}");

            let text = raw.to_string();
            let mut from_text = serde_json::Deserializer::from_str(&text);
            let from_text =
                serde_path_to_error::deserialize::<_, IdMapWrap>(&mut from_text).unwrap_err();
            assert_eq!(from_text.path().to_string(), path, "from text: {raw}");
        }
    }

    #[derive(serde::Serialize)]
    struct FlagWrap {
        #[serde(serialize_with = "serialize_opt_flag_01")]
        a: Option<bool>,
        #[serde(serialize_with = "serialize_opt_flag_yes_no")]
        b: Option<bool>,
        #[serde(serialize_with = "serialize_flag_01")]
        c: bool,
    }

    #[test]
    fn flag_serializers_emit_wire_forms_including_none() {
        let some = FlagWrap {
            a: Some(true),
            b: Some(false),
            c: true,
        };
        assert_eq!(
            serde_json::to_value(&some).unwrap(),
            json!({"a": "1", "b": "no", "c": "1"})
        );
        let none = FlagWrap {
            a: None,
            b: None,
            c: false,
        };
        assert_eq!(
            serde_json::to_value(&none).unwrap(),
            json!({"a": null, "b": null, "c": "0"})
        );
    }

    /// A named-zone param carries an IANA name, and a fixed offset has none to
    /// send.
    #[test]
    fn tz_serializer_sends_the_iana_name_and_refuses_a_zone_without_one() {
        #[derive(serde::Serialize)]
        struct TzWrap {
            #[serde(serialize_with = "serialize_opt_tz")]
            timezone: Option<TimeZone>,
        }

        let named = TzWrap {
            timezone: Some(TimeZone::get("America/New_York").unwrap()),
        };
        assert_eq!(
            serde_json::to_value(&named).unwrap(),
            json!({"timezone": "America/New_York"})
        );
        let fixed = TzWrap {
            timezone: Some(TimeZone::fixed(jiff::tz::Offset::constant(-4))),
        };
        assert!(serde_json::to_value(&fixed).is_err());
    }

    #[test]
    fn is_false_predicate() {
        assert!(is_false(&false));
        assert!(!is_false(&true));
    }
}
