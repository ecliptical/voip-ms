//! Hand-written domain types used in place of `String` in selected
//! generated request and response fields.
//!
//! Types here are wired into `src/generated.rs` by `xtask` through the
//! field-name override table in `xtask/src/field_overrides.rs`.

use jiff::civil::{Date, DateTime};
use jiff::tz::{AmbiguousOffset, Offset, TimeZone};
use jiff::{Timestamp, ZonedDateTime};
use rust_decimal::Decimal;
use serde::de::{Deserializer, Error as DeError, Visitor};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// A VoIP.ms routing target encoded on the wire as `tag:payload`.
///
/// VoIP.ms uses this `tag:payload` scheme across all routing-like fields
/// (`routing`, `failover_busy`, `routing_match`, the `fail_over_routing_*`
/// family, …). Documented tags are mapped to named variants; anything else
/// is preserved verbatim in [`Routing::Unknown`] so that VoIP.ms adding a
/// new tag does not break deserialization or round-tripping.
///
/// `none:` (no routing) is represented by [`Routing::None`].
///
/// # Wire format
///
/// * `account:100001_VoIP` → [`Routing::Account`]
/// * `fwd:15555` → [`Routing::Forward`]
/// * `vm:101` → [`Routing::Voicemail`]
/// * `sip:87149` → [`Routing::Sip`]
/// * `sys:hangup` → [`Routing::System`]
/// * `recording:289572` → [`Routing::Recording`]
/// * `grp:42` → [`Routing::Group`]
/// * `queue:7` → [`Routing::Queue`]
/// * `ivr:3` → [`Routing::Ivr`]
/// * `cb:2359` → [`Routing::Callback`]
/// * `tc:11` → [`Routing::TimeCondition`]
/// * `disa:1` → [`Routing::Disa`]
/// * `ch:12` → [`Routing::CallHunting`]
/// * `cfb:5` → [`Routing::Conference`]
/// * `did:5551234567` → [`Routing::Did`]
/// * `phone:5551234567` → [`Routing::Phone`]
/// * `none:` → [`Routing::None`]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Routing {
    /// No routing (wire: `none:`).
    None,
    /// Sub-account by name (wire: `account:NAME`).
    Account(String),
    /// Forwarding entry by id (wire: `fwd:ID`).
    Forward(String),
    /// Voicemail box (wire: `vm:MAILBOX`).
    Voicemail(String),
    /// SIP URI by id, from `getSIPURIs` (wire: `sip:ID`). voip.ms refuses a
    /// URI written out here (`invalid_sipuri`).
    Sip(String),
    /// System recording / system action (wire: `sys:ID`).
    System(String),
    /// Recording by id, from `getRecordings` (wire: `recording:ID`).
    Recording(String),
    /// Ring group by id (wire: `grp:ID`).
    Group(String),
    /// Queue by id (wire: `queue:ID`).
    Queue(String),
    /// IVR menu by id (wire: `ivr:ID`).
    Ivr(String),
    /// Callback entry by id (wire: `cb:ID`).
    Callback(String),
    /// Time condition by id (wire: `tc:ID`).
    TimeCondition(String),
    /// DISA entry by id (wire: `disa:ID`).
    Disa(String),
    /// Call hunting by id, from `getCallHuntings` (wire: `ch:ID`). The docs'
    /// routing list leaves it out; `setDIDRouting` takes it and answers
    /// `invalid_callhunting` to an id that names none.
    CallHunting(String),
    /// Conference by id, from `getConference` (wire: `cfb:ID`). The docs'
    /// routing list leaves it out; `setDIDRouting` takes it and answers
    /// `invalid_conference` to an id that names none.
    Conference(String),
    /// DID number (wire: `did:NUMBER`).
    Did(String),
    /// Outbound phone number (wire: `phone:NUMBER`).
    Phone(String),
    /// Any tag this crate doesn't recognize. The original wire form is
    /// preserved as `tag:value` so it round-trips unchanged.
    Unknown { tag: String, value: String },
}

impl Routing {
    /// The wire tag (the substring before the `:`).
    pub fn tag(&self) -> &str {
        match self {
            Routing::None => "none",
            Routing::Account(_) => "account",
            Routing::Forward(_) => "fwd",
            Routing::Voicemail(_) => "vm",
            Routing::Sip(_) => "sip",
            Routing::System(_) => "sys",
            Routing::Recording(_) => "recording",
            Routing::Group(_) => "grp",
            Routing::Queue(_) => "queue",
            Routing::Ivr(_) => "ivr",
            Routing::Callback(_) => "cb",
            Routing::TimeCondition(_) => "tc",
            Routing::Disa(_) => "disa",
            Routing::CallHunting(_) => "ch",
            Routing::Conference(_) => "cfb",
            Routing::Did(_) => "did",
            Routing::Phone(_) => "phone",
            Routing::Unknown { tag, .. } => tag,
        }
    }

    /// The wire payload (the substring after the `:`).
    pub fn value(&self) -> &str {
        match self {
            Routing::None => "",
            Routing::Account(v)
            | Routing::Forward(v)
            | Routing::Voicemail(v)
            | Routing::Sip(v)
            | Routing::System(v)
            | Routing::Recording(v)
            | Routing::Group(v)
            | Routing::Queue(v)
            | Routing::Ivr(v)
            | Routing::Callback(v)
            | Routing::TimeCondition(v)
            | Routing::Disa(v)
            | Routing::CallHunting(v)
            | Routing::Conference(v)
            | Routing::Did(v)
            | Routing::Phone(v) => v,
            Routing::Unknown { value, .. } => value,
        }
    }
}

/// The one place a [`Routing`]'s `tag:payload` text is written.
///
/// It is a separate type rather than [`Routing`]'s own `Display` so that
/// `Display` can be changed -- made friendlier for a log, say -- without
/// changing what every routing field sends. Being a `Display` itself is what
/// lets [`Serialize`] stream it through `collect_str` with no intermediate
/// `String`.
struct Wire<'a>(&'a Routing);

impl fmt::Display for Wire<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.0.tag(), self.0.value())
    }
}

impl Routing {
    /// The `tag:payload` string VoIP.ms carries, the inverse of
    /// [`Routing::from_str`].
    ///
    /// This is the wire form, stated once and separately from [`Display`]. The
    /// two render the same text today, and the separation is what lets that stop
    /// being true without the wire form following along.
    ///
    /// [`Display`]: std::fmt::Display
    /// [`Routing::from_str`]: std::str::FromStr::from_str
    pub fn to_wire(&self) -> String {
        Wire(self).to_string()
    }
}

/// Renders the wire form ([`Routing::to_wire`]), which is what a reader of a
/// routing field expects to see. Nothing on the wire depends on this impl.
impl fmt::Display for Routing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Wire(self).fmt(f)
    }
}

/// Parse a `tag:value` string into a [`Routing`].
///
/// An empty string is rejected; use [`Option::None`] in the surrounding
/// struct to represent an absent value.
impl FromStr for Routing {
    type Err = RoutingParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (tag, value) = s.split_once(':').ok_or(RoutingParseError::MissingColon)?;

        Ok(match tag {
            "none" => Routing::None,
            "account" => Routing::Account(value.into()),
            "fwd" => Routing::Forward(value.into()),
            "vm" => Routing::Voicemail(value.into()),
            "sip" => Routing::Sip(value.into()),
            "sys" => Routing::System(value.into()),
            "recording" => Routing::Recording(value.into()),
            "grp" => Routing::Group(value.into()),
            "queue" => Routing::Queue(value.into()),
            "ivr" => Routing::Ivr(value.into()),
            "cb" => Routing::Callback(value.into()),
            "tc" => Routing::TimeCondition(value.into()),
            "disa" => Routing::Disa(value.into()),
            "ch" => Routing::CallHunting(value.into()),
            "cfb" => Routing::Conference(value.into()),
            "did" => Routing::Did(value.into()),
            "phone" => Routing::Phone(value.into()),
            other => Routing::Unknown {
                tag: other.to_string(),
                value: value.to_string(),
            },
        })
    }
}

/// Error from parsing a [`Routing`] from a string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoutingParseError {
    /// The input contained no `:` separator.
    MissingColon,
}

impl fmt::Display for RoutingParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RoutingParseError::MissingColon => {
                f.write_str("routing string is missing required `:` separator")
            }
        }
    }
}

impl std::error::Error for RoutingParseError {}

impl Serialize for Routing {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.collect_str(&Wire(self))
    }
}

impl<'de> Deserialize<'de> for Routing {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct RoutingVisitor;

        impl<'de> Visitor<'de> for RoutingVisitor {
            type Value = Routing;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a VoIP.ms routing string of the form `tag:value`")
            }

            fn visit_str<E>(self, v: &str) -> Result<Routing, E>
            where
                E: DeError,
            {
                Routing::from_str(v).map_err(E::custom)
            }

            fn visit_string<E>(self, v: String) -> Result<Routing, E>
            where
                E: DeError,
            {
                Routing::from_str(&v).map_err(E::custom)
            }
        }

        deserializer.deserialize_str(RoutingVisitor)
    }
}

/// A duration in seconds, or an "unbounded" sentinel.
///
/// Several VoIP.ms queue/announcement fields take a number of seconds *or* a
/// word meaning no limit (`none` / `unlimited`), so a bare `u64` can't hold the
/// sentinel. [`Seconds`] serializes the sentinel as `none`; [`WaitTime`] as
/// `unlimited` (the word `maximum_wait_time` documents). Both deserialize
/// tolerantly: a number, a numeric string, or either sentinel word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seconds {
    /// A concrete number of seconds.
    Value(u64),
    /// No limit (wire: `none`).
    Unlimited,
}

/// A wait time in seconds, or unlimited.
///
/// Like [`Seconds`] but serializes the unbounded case as `unlimited`, the word
/// `maximum_wait_time` documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitTime {
    /// A concrete number of seconds.
    Value(u64),
    /// No limit (wire: `unlimited`).
    Unlimited,
}

/// A conference member cap, or unlimited.
///
/// `getConference` reports `max_members` as a count or the word `Unlimited`
/// when the conference has no cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaxMembers {
    /// A concrete member cap.
    Value(u64),
    /// No cap (wire: `Unlimited`).
    Unlimited,
}

macro_rules! impl_seconds {
    ($name:ident, $unlimited_wire:literal, $expecting:literal) => {
        impl $name {
            /// The count, or `None` for the unbounded sentinel.
            pub fn as_u64(&self) -> Option<u64> {
                match self {
                    $name::Value(v) => Some(*v),
                    $name::Unlimited => None,
                }
            }
        }

        impl From<u64> for $name {
            fn from(v: u64) -> Self {
                $name::Value(v)
            }
        }

        impl Serialize for $name {
            fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
            where
                S: Serializer,
            {
                match self {
                    $name::Value(v) => serializer.serialize_str(&v.to_string()),
                    $name::Unlimited => serializer.serialize_str($unlimited_wire),
                }
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                struct SecondsVisitor;

                impl<'de> Visitor<'de> for SecondsVisitor {
                    type Value = $name;

                    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                        f.write_str($expecting)
                    }

                    fn visit_u64<E>(self, v: u64) -> Result<$name, E>
                    where
                        E: DeError,
                    {
                        Ok($name::Value(v))
                    }

                    fn visit_str<E>(self, v: &str) -> Result<$name, E>
                    where
                        E: DeError,
                    {
                        let t = v.trim();
                        match t.to_ascii_lowercase().as_str() {
                            "none" | "unlimited" => Ok($name::Unlimited),
                            _ => t
                                .parse::<u64>()
                                .map($name::Value)
                                .map_err(|_| E::custom(format!("invalid seconds value {v}"))),
                        }
                    }
                }

                deserializer.deserialize_any(SecondsVisitor)
            }
        }
    };
}

impl_seconds!(Seconds, "none", "a number of seconds or `none`");
impl_seconds!(WaitTime, "unlimited", "a number of seconds or `unlimited`");
impl_seconds!(MaxMembers, "Unlimited", "a member count or `Unlimited`");

/// The number of hours the record-listing `timezone` parameter carries.
///
/// The `getCDR`, `getResellerCDR`, `getSMS`, `getMMS`, `getResellerSMS`, and
/// `getResellerMMS` methods take a `timezone` parameter that VoIP.ms documents
/// as "adjust the times of the records according to Timezone (Numeric: -12 to
/// 13)". It is distinct from the `getTimezones` / voicemail `timezone`, which is
/// a named zone (`America/New_York`).
///
/// **It is not a UTC offset during daylight saving time.** VoIP.ms records its
/// timestamps as wall clocks in [`SERVER_ZONE`], and a request carrying `n`
/// reports each one shifted by `n + 5` hours, as if that zone were always
/// UTC-05:00; the `date_from` / `date_to` days are matched on the shifted
/// value. During DST that is the wall clock at UTC+`n+1`. Measured against the
/// live API on 2026-09-23 with `n` of `-12`, `-5`, `-4`, `0`, `5.5` and `13`.
///
/// Outside DST the same fixed shift gives UTC+`n`. That is inferred from the
/// September readings, not measured: every record on the account measured was
/// made during DST, and a read made in winter could apply a different base.
///
/// Callers hold a [`TimeZone`] on those methods' `timezone` field, and the
/// crate sends [`TimezoneOffset::for_query`] of it and the query's dates, the
/// number whose shifted days are that zone's days. The reported timestamps are
/// qualified by undoing the shift and resolving each one in [`SERVER_ZONE`], so
/// they name their instant whatever was sent.
///
/// Wraps a [`Decimal`] constrained to `-12..=13`. [`TimezoneOffset::new`]
/// rejects out-of-range values so a nonsensical number never reaches the wire.
///
/// # Wire format
///
/// Serializes as a bare number (`-5`, `5.5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TimezoneOffset(Decimal);

impl TimezoneOffset {
    /// The inclusive range of numbers VoIP.ms accepts, in hours.
    const MIN: i64 = -12;
    const MAX: i64 = 13;

    /// Zero, sent as `0`. Outside DST it reports UTC wall clocks; during DST,
    /// UTC+01:00 ones.
    pub const UTC: Self = Self(Decimal::ZERO);

    /// The fixed offset VoIP.ms's shift assumes for [`SERVER_ZONE`], in hours.
    const SHIFT_BASE: i64 = 5;

    /// Construct an offset, rejecting a value outside `-12..=13` hours.
    pub fn new(hours: impl Into<Decimal>) -> Result<Self, TimezoneOffsetError> {
        let hours = hours.into();
        if hours < Decimal::from(Self::MIN) || hours > Decimal::from(Self::MAX) {
            return Err(TimezoneOffsetError::OutOfRange(hours));
        }

        Ok(Self(hours))
    }

    /// The UTC offset of `tz` at local noon on `date`, in hours.
    ///
    /// Noon sits clear of the midnight DST fold. A zone whose offset exceeds
    /// `-12..=13` (e.g. `Pacific/Kiritimati`, +14) returns
    /// [`TimezoneOffsetError::OutOfRange`]. This is the zone's offset, not the
    /// number to send; see [`TimezoneOffset::for_window`].
    pub fn at(tz: &TimeZone, date: Date) -> Result<Self, TimezoneOffsetError> {
        let noon = Self::noon_in(tz, date)?;
        Self::new(Decimal::from(tz.to_offset(noon).seconds()) / Decimal::from(3600))
    }

    /// The number to send so that a query starting on `date` reports `tz`'s
    /// days: `tz`'s UTC offset minus [`SERVER_ZONE`]'s, less five hours, both
    /// taken at local noon in `tz`.
    ///
    /// VoIP.ms applies one number to the whole range, so a range that crosses a
    /// DST change in either zone is out by an hour from that change on.
    ///
    /// The result must fall in `-12..=13`, or this returns
    /// [`TimezoneOffsetError::OutOfRange`] rather than a window an hour off.
    /// During Eastern DST a UTC-12 zone (`Etc/GMT+12`) needs `-13` and is
    /// refused, where `Pacific/Kiritimati` (+14) needs `13` and fits; outside
    /// DST it is the other way round.
    pub fn for_window(tz: &TimeZone, date: Date) -> Result<Self, TimezoneOffsetError> {
        let noon = Self::noon_in(tz, date)?;
        let server = SERVER_ZONE.to_offset(noon).seconds();
        let caller = tz.to_offset(noon).seconds();
        // A request carrying `n` reports `UTC + server + n + 5`; `n` is chosen
        // so that equals `UTC + caller`.
        let hours =
            Decimal::from(caller - server) / Decimal::from(3600) - Decimal::from(Self::SHIFT_BASE);
        Self::new(hours)
    }

    /// The number a record-listing request sends for `zone`'s days:
    /// [`TimezoneOffset::for_window`] of `zone`, or of UTC when `zone` is
    /// `None`, at `from`, or at `to` when there is no `from`.
    ///
    /// With neither date there is no window to match. A named `zone` is then
    /// [`TimezoneOffsetError::MissingQueryDate`], since the zone would be
    /// silently ignored, and no zone is [`TimezoneOffset::UTC`].
    pub fn for_query(
        zone: Option<&TimeZone>,
        from: Option<Date>,
        to: Option<Date>,
    ) -> Result<Self, TimezoneOffsetError> {
        match (zone, from.or(to)) {
            (zone, Some(day)) => Self::for_window(zone.unwrap_or(&TimeZone::UTC), day),
            (Some(_), None) => Err(TimezoneOffsetError::MissingQueryDate),
            (None, None) => Ok(Self::UTC),
        }
    }

    /// The instant of local noon on `date` in `tz`, the earlier one if `tz`
    /// repeats it.
    fn noon_in(tz: &TimeZone, date: Date) -> Result<Timestamp, TimezoneOffsetError> {
        let noon = tz.to_ambiguous_timestamp(date.at(12, 0, 0, 0));
        if let AmbiguousOffset::Gap { .. } = noon.offset() {
            return Err(TimezoneOffsetError::UnresolvableInstant);
        }

        noon.earlier()
            .map_err(|_| TimezoneOffsetError::UnresolvableInstant)
    }

    /// How far VoIP.ms moves a [`SERVER_ZONE`] wall clock for a request
    /// carrying this number: `n + 5` hours, in seconds.
    pub(crate) fn shift_seconds(&self) -> i64 {
        use rust_decimal::prelude::ToPrimitive;

        ((self.0 + Decimal::from(Self::SHIFT_BASE)) * Decimal::from(3600))
            .round()
            .to_i64()
            .expect("a number within -12..=13 hours shifts by a whole number of seconds")
    }

    /// The number, in hours.
    pub fn hours(&self) -> Decimal {
        self.0
    }
}

/// The zone VoIP.ms records its timestamps in: US/Canada Eastern, observing DST.
///
/// Measured against the live API with an independent reference instant for
/// each: an SMS, a call, a call recording (whose id embeds a Unix timestamp), a
/// DID order, a fax, an MMS and a SIP registration. Every one reported the
/// Eastern wall clock at UTC-04:00 in September. VoIP.ms documents its servers
/// as Eastern time following the US and Canadian DST rules.
///
/// The zone's rules are compiled in from jiff's bundled database rather than
/// looked up at run time, so the crate reads every timestamp the same way on a
/// system with no time zone database.
pub static SERVER_ZONE: TimeZone = jiff::tz::get!("America/Toronto");

/// Where a method's response timestamps get the named zone they are rendered
/// in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimestampZone {
    /// [`SERVER_ZONE`].
    Server,
    /// A zone the response does not name and the caller must supply, such as a
    /// voicemail box's own `timezone`.
    Supplied,
}

impl TimestampZone {
    /// The zone, or `None` when the caller has to supply it.
    pub fn zone(&self) -> Option<TimeZone> {
        match self {
            TimestampZone::Server => Some(SERVER_ZONE.clone()),
            TimestampZone::Supplied => None,
        }
    }
}

/// A method's response timestamps rendered in a named zone, and the paths that
/// reach them in the form [`attach_zone`](crate::attach_zone) takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneTimestamps {
    pub zone: TimestampZone,
    pub paths: &'static [&'static str],
}

impl fmt::Display for TimezoneOffset {
    /// Renders the number as the wire carries it (`-5`, `4.50`). It is not
    /// labeled as a UTC offset, since during DST it is not one.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Error from constructing a [`TimezoneOffset`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimezoneOffsetError {
    /// The number fell outside the `-12..=13` range VoIP.ms accepts. Returned
    /// by [`TimezoneOffset::new`], by [`TimezoneOffset::at`] for a zone whose
    /// offset exceeds that range (e.g. `Pacific/Kiritimati`, +14), and by
    /// [`TimezoneOffset::for_window`] and [`TimezoneOffset::for_query`] for a
    /// zone whose window needs a number outside it (e.g. a UTC-12 zone during
    /// Eastern DST).
    OutOfRange(Decimal),
    /// The chosen instant does not exist in the zone (a DST spring-forward
    /// gap), so no offset could be resolved.
    UnresolvableInstant,
    /// A `timezone` zone was given without a query date to resolve its window
    /// at: neither the start date (`date_from` / `from`) nor the end date
    /// (`date_to` / `to`).
    MissingQueryDate,
}

impl fmt::Display for TimezoneOffsetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TimezoneOffsetError::OutOfRange(v) => {
                write!(f, "timezone {v} is outside the range -12 to 13")
            }

            TimezoneOffsetError::UnresolvableInstant => {
                f.write_str("timezone offset could not be resolved at the given date")
            }

            TimezoneOffsetError::MissingQueryDate => f.write_str(
                "timezone requires a query date (date_from / from or date_to / to) to resolve \
                 its window",
            ),
        }
    }
}

impl std::error::Error for TimezoneOffsetError {}

impl Serialize for TimezoneOffset {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.collect_str(&self.0)
    }
}

/// A named time zone as VoIP.ms reports it: a [`TimeZone`] when the time zone
/// database recognizes the name, or the verbatim wire string when it does not.
///
/// VoIP.ms's `getTimezones` reference catalog still lists a handful of legacy
/// names the IANA database has since dropped (`Asia/Beijing`,
/// `US/Pacific-New`, `Factory`, ...), and a long-lived mailbox may carry one;
/// preserving them beats failing the whole response. Parsing never fails --
/// an unrecognized name lands in [`TimezoneName::Unrecognized`] and
/// round-trips unchanged.
///
/// The database is the system's where there is one, so which legacy names are
/// recognized depends on the system's copy. A name is recognized only in the
/// spelling the database gives it: the lookup ignores letter case, and a name
/// it matches in another case is kept as [`TimezoneName::Unrecognized`], so
/// [`TimezoneName::name`] always answers what VoIP.ms sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimezoneName {
    /// A zone the time zone database recognizes. Its IANA name is the one
    /// VoIP.ms sent.
    Known(TimeZone),
    /// A name it does not recognize, preserved verbatim.
    Unrecognized(String),
}

impl TimezoneName {
    /// The recognized zone, or `None` for a legacy name.
    pub fn tz(&self) -> Option<&TimeZone> {
        match self {
            TimezoneName::Known(tz) => Some(tz),
            TimezoneName::Unrecognized(_) => None,
        }
    }

    /// The zone name as VoIP.ms spells it. A [`TimezoneName::Known`] built by
    /// hand from a zone with no IANA name (a fixed offset) answers
    /// `Etc/Unknown`, jiff's name for a zone it cannot name.
    pub fn name(&self) -> &str {
        match self {
            TimezoneName::Known(tz) => tz.iana_name().unwrap_or("Etc/Unknown"),
            TimezoneName::Unrecognized(s) => s,
        }
    }
}

impl fmt::Display for TimezoneName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for TimezoneName {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match TimeZone::get(s) {
            Ok(tz) if tz.iana_name() == Some(s) => TimezoneName::Known(tz),
            _ => TimezoneName::Unrecognized(s.to_string()),
        })
    }
}

impl<'de> Deserialize<'de> for TimezoneName {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct NameVisitor;

        impl<'de> Visitor<'de> for NameVisitor {
            type Value = TimezoneName;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an IANA time zone name")
            }

            fn visit_str<E>(self, v: &str) -> Result<TimezoneName, E>
            where
                E: DeError,
            {
                let Ok(name) = TimezoneName::from_str(v);
                Ok(name)
            }
        }

        deserializer.deserialize_str(NameVisitor)
    }
}

/// What VoIP.ms reported for a field: the parsed value, or the text it sent
/// when that text does not parse.
///
/// Response dates wear this, and so do a `getQueues` row's
/// `agent_announcement` and `voice_announcement`, which can hold text where a
/// recording number is documented. A
/// `*Response` is one value built from one envelope, so a deserializer that
/// fails on a single field fails the whole read -- one unreadable value costs
/// every record beside it, and the caller gets an error instead of the rows
/// that were fine. That is the shape of the break this crate has paid for in
/// legacy zone names, in a transaction-history window and in a queue's
/// announcement.
///
/// [`Reported::Unreadable`] keeps the value instead of discarding it, which
/// answering `None` would do. The difference matters twice over: the caller can
/// still see and salvage what arrived, and "unreadable" stays distinguishable
/// from "absent", so the live drift harness can still tell that VoIP.ms sent
/// something this crate does not model.
///
/// Absence is the surrounding [`Option`], not a variant here: a field VoIP.ms
/// omits is `None`, and so is one carrying a blank or the field's own
/// placeholder (`0000-00-00` for a date, `none` or `-1` for a recording).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reported<T> {
    /// The value, as this crate reads it.
    Parsed(T),
    /// The text VoIP.ms sent, kept because it does not parse.
    Unreadable(String),
}

impl<T> Reported<T> {
    /// The value, or `None` when VoIP.ms sent something unreadable.
    pub fn value(&self) -> Option<&T> {
        match self {
            Reported::Parsed(v) => Some(v),
            Reported::Unreadable(_) => None,
        }
    }

    /// The value, consuming the wrapper.
    pub fn into_value(self) -> Option<T> {
        match self {
            Reported::Parsed(v) => Some(v),
            Reported::Unreadable(_) => None,
        }
    }

    /// The text VoIP.ms sent, when it could not be read.
    pub fn unreadable(&self) -> Option<&str> {
        match self {
            Reported::Parsed(_) => None,
            Reported::Unreadable(s) => Some(s),
        }
    }
}

impl<T: Copy> Reported<T> {
    /// The value, copied out of the wrapper.
    pub fn get(&self) -> Option<T> {
        self.value().copied()
    }
}

impl<T: fmt::Display> fmt::Display for Reported<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reported::Parsed(v) => v.fmt(f),
            Reported::Unreadable(s) => f.write_str(s),
        }
    }
}

/// A wall clock reported without an offset, rendered in a named zone the
/// response does not name.
///
/// [`WallClock::Zoned`] when that zone is known: the instant, carrying the
/// offset the zone was at then. [`WallClock::Bare`] when it is not, and also
/// when the wall clock is ambiguous in the zone (the repeated hour when clocks
/// fall back) or does not exist in it (the hour skipped when they spring
/// forward), since either offset would be a guess.
///
/// Two values are equal only when they report the same wall clock with the same
/// offset: `18:47:40-04:00` and `22:47:40+00:00` name one instant but report
/// different wall clocks.
///
/// [`Display`](std::fmt::Display) renders the wire spelling, with the offset
/// appended for a zoned value (`2026-09-22 18:47:40-04:00`). A named-zone field
/// reads either form back as the same value. The offset is written to the
/// minute, which is all the wire carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallClock {
    /// The instant, with the UTC offset in force in the zone at that moment.
    Zoned { at: Timestamp, offset: Offset },
    /// The wall clock in the zone it was rendered in, with no offset.
    Bare(DateTime),
}

impl WallClock {
    /// The wall clock in the value's zone: the zone a zoned value was resolved
    /// in, or the one a bare value was rendered in. For a record-listing
    /// timestamp that is [`SERVER_ZONE`] either way, not the shifted wall clock
    /// VoIP.ms reported.
    pub fn local(&self) -> DateTime {
        match self {
            WallClock::Zoned { at, offset } => offset.to_datetime(*at),
            WallClock::Bare(at) => *at,
        }
    }

    /// The instant, or `None` for a wall clock no offset was attached to.
    pub fn instant(&self) -> Option<Timestamp> {
        match self {
            WallClock::Zoned { at, .. } => Some(*at),
            WallClock::Bare(_) => None,
        }
    }

    /// The instant at its offset, or `None` for a wall clock no offset was
    /// attached to.
    ///
    /// Its time zone is that fixed offset, not the named zone, which the wire
    /// does not carry. Arithmetic across a DST change needs the named zone
    /// first, through [`ZonedDateTime::with_time_zone`].
    pub fn zoned(&self) -> Option<ZonedDateTime> {
        match self {
            WallClock::Zoned { at, offset } => Some(at.to_zoned_datetime(TimeZone::fixed(*offset))),
            WallClock::Bare(_) => None,
        }
    }
}

impl fmt::Display for WallClock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WallClock::Zoned { at, offset } => {
                crate::responses::write_wire_offset_datetime(f, *at, *offset)
            }
            WallClock::Bare(at) => crate::responses::write_wire_datetime(f, *at),
        }
    }
}

/// The `date` a `getTransactionHistory` row carries: when it posted, or the
/// window it summarizes.
///
/// Most rows name a point in time. The report also ends with a synthesized row
/// per usage-metered charge, totaling it over the range the call asked for, and
/// that row puts the range itself in the same field
/// (`2026-08-01 to 2026-08-31`), which no single [`jiff`] type holds. Such a
/// row has no transaction to name and reports `uniqueid` as the literal `n/a`.
/// Parsing never fails: a form no variant covers lands in
/// [`TransactionDate::Unrecognized`] and round-trips unchanged, so one
/// unreadable row cannot fail the whole response.
///
/// [`Display`](std::fmt::Display) renders every variant in the canonical wire
/// spelling, which is what VoIP.ms sends but not always the bytes that arrived:
/// parsing trims, accepts unpadded components it renders padded, and keeps
/// only the days of a window bounded by timestamps. Only
/// [`TransactionDate::Unrecognized`] holds the value as received, trimmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransactionDate {
    /// The instant the row posted (wire: `2016-06-03 00:03:46`).
    At(DateTime),
    /// The day the row posted, with no time of day (wire: `2010-10-29`). Kept
    /// distinct from [`TransactionDate::At`] rather than read as midnight,
    /// which would invent a time of day and render it back with one.
    On(Date),
    /// The window an aggregate row summarizes (wire: `<from> to <to>`).
    Period { from: Date, to: Date },
    /// A form no other variant covers, preserved verbatim.
    Unrecognized(String),
}

/// Separates the two dates of a [`TransactionDate::Period`] on the wire.
const PERIOD_SEPARATOR: &str = " to ";

/// One bound of a [`TransactionDate::Period`]. A bound may arrive as a bare
/// date or as a timestamp; only the day bounds the window, so a timestamp
/// contributes its date and the time of day is dropped.
fn period_bound(s: &str) -> Option<Date> {
    let trimmed = s.trim();
    crate::responses::parse_wire_date(trimmed)
        .or_else(|| crate::responses::parse_wire_datetime(trimmed).map(|at| at.date()))
}

impl TransactionDate {
    /// The instant, or `None` unless the row reported one to the second.
    pub fn at(&self) -> Option<DateTime> {
        match self {
            TransactionDate::At(at) => Some(*at),
            _ => None,
        }
    }

    /// The calendar day the row posted, whether it named a time of day or not.
    /// `None` for a span, which covers many days, and for an unrecognized
    /// value.
    pub fn date(&self) -> Option<Date> {
        match self {
            TransactionDate::At(at) => Some(at.date()),
            TransactionDate::On(on) => Some(*on),
            _ => None,
        }
    }

    /// The span as `(from, to)`, or `None` when the row names a point in time.
    pub fn period(&self) -> Option<(Date, Date)> {
        match self {
            TransactionDate::Period { from, to } => Some((*from, *to)),
            _ => None,
        }
    }
}

impl fmt::Display for TransactionDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransactionDate::At(at) => crate::responses::write_wire_datetime(f, *at),
            TransactionDate::On(on) => write!(f, "{on}"),
            TransactionDate::Period { from, to } => write!(f, "{from}{PERIOD_SEPARATOR}{to}"),
            TransactionDate::Unrecognized(s) => f.write_str(s),
        }
    }
}

impl FromStr for TransactionDate {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if let Some((from, to)) = s.split_once(PERIOD_SEPARATOR) {
            return Ok(match (period_bound(from), period_bound(to)) {
                // A window runs forward. A reversed pair is not one, so it is
                // left unread rather than handing a caller a negative width
                // with nothing to signal it.
                (Some(from), Some(to)) if from <= to => TransactionDate::Period { from, to },
                _ => TransactionDate::Unrecognized(s.to_string()),
            });
        }

        if let Some(at) = crate::responses::parse_wire_datetime(s) {
            return Ok(TransactionDate::At(at));
        }

        Ok(match crate::responses::parse_wire_date(s) {
            Some(on) => TransactionDate::On(on),
            None => TransactionDate::Unrecognized(s.to_string()),
        })
    }
}

impl<'de> Deserialize<'de> for TransactionDate {
    /// Reads the same wire forms the response field does: the text trimmed, and
    /// a bare number or bool taken as its text rather than rejected.
    ///
    /// One difference is inherent and not a disagreement: the field is
    /// `Option<TransactionDate>`, so absence -- an empty value or a zero-date
    /// placeholder -- is its `None`. A bare `TransactionDate` has no absent
    /// form, so it keeps those in [`TransactionDate::Unrecognized`] rather than
    /// inventing one.
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct DateVisitor;

        impl DateVisitor {
            fn parse<E: DeError>(text: &str) -> Result<TransactionDate, E> {
                let Ok(date) = text.trim().parse::<TransactionDate>();
                Ok(date)
            }
        }

        impl<'de> Visitor<'de> for DateVisitor {
            type Value = TransactionDate;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a transaction date: a timestamp, a date, or `<from> to <to>`")
            }

            fn visit_str<E: DeError>(self, v: &str) -> Result<TransactionDate, E> {
                Self::parse(v)
            }

            fn visit_i64<E: DeError>(self, v: i64) -> Result<TransactionDate, E> {
                Self::parse(&v.to_string())
            }

            fn visit_u64<E: DeError>(self, v: u64) -> Result<TransactionDate, E> {
                Self::parse(&v.to_string())
            }

            fn visit_f64<E: DeError>(self, v: f64) -> Result<TransactionDate, E> {
                Self::parse(&v.to_string())
            }

            fn visit_bool<E: DeError>(self, v: bool) -> Result<TransactionDate, E> {
                Self::parse(&v.to_string())
            }
        }

        deserializer.deserialize_any(DateVisitor)
    }
}

/// The three digits that name a new virtual DID, such as `001`.
///
/// A string, not a number, because the leading zeros are part of the value:
/// `orderDIDVirtual` answers `invalid_digits` ("Digits must be 3 numbers") to
/// `digits=1`, so `1` cannot stand for `001`. Parsing accepts exactly three
/// ASCII digits, so a value VoIP.ms would refuse never reaches the wire.
///
/// # Wire format
///
/// Serializes as the three digits verbatim (`001`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VirtualDidDigits([u8; 3]);

impl VirtualDidDigits {
    /// The digits as written, leading zeros included.
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).expect("parsing admits only ASCII digits")
    }
}

impl fmt::Display for VirtualDidDigits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for VirtualDidDigits {
    type Err = VirtualDidDigitsError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.as_bytes() {
            &[a, b, c] if [a, b, c].iter().all(u8::is_ascii_digit) => Ok(Self([a, b, c])),
            _ => Err(VirtualDidDigitsError(s.to_string())),
        }
    }
}

impl Serialize for VirtualDidDigits {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

/// Error from parsing [`VirtualDidDigits`]: the input, which is not exactly
/// three ASCII digits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualDidDigitsError(pub String);

impl fmt::Display for VirtualDidDigitsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "virtual DID digits must be exactly three digits 0-9, such as `001`; got {:?}",
            self.0
        )
    }
}

impl std::error::Error for VirtualDidDigitsError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::responses::at_offset;

    #[test]
    fn virtual_did_digits_keep_leading_zeros() {
        let digits: VirtualDidDigits = "001".parse().unwrap();
        assert_eq!(digits.as_str(), "001");
        assert_eq!(digits.to_string(), "001");
    }

    #[test]
    fn virtual_did_digits_refuse_anything_but_three_ascii_digits() {
        for bad in [
            "", "1", "01", "0001", "1a1", " 01", "01 ", "١٢٣", "-01", "+01",
        ] {
            assert_eq!(
                bad.parse::<VirtualDidDigits>(),
                Err(VirtualDidDigitsError(bad.to_string())),
                "{bad:?} must be refused",
            );
        }
    }

    #[test]
    fn parses_documented_tags() {
        assert_eq!(Routing::from_str("none:").unwrap(), Routing::None);
        assert_eq!(
            Routing::from_str("account:100001_VoIP").unwrap(),
            Routing::Account("100001_VoIP".into()),
        );
        assert_eq!(
            Routing::from_str("fwd:15555").unwrap(),
            Routing::Forward("15555".into()),
        );
        assert_eq!(
            Routing::from_str("vm:101").unwrap(),
            Routing::Voicemail("101".into()),
        );
        assert_eq!(
            Routing::from_str("cb:2359").unwrap(),
            Routing::Callback("2359".into()),
        );
        assert_eq!(
            Routing::from_str("sip:87149").unwrap(),
            Routing::Sip("87149".into()),
        );
        let recording = Routing::from_str("recording:289572").unwrap();
        assert_eq!(recording, Routing::Recording("289572".into()));
        assert_eq!(recording.to_wire(), "recording:289572");
    }

    #[test]
    fn parses_the_call_hunting_and_conference_tags() {
        for (wire, routing) in [
            ("ch:12", Routing::CallHunting("12".into())),
            ("cfb:5", Routing::Conference("5".into())),
        ] {
            assert_eq!(Routing::from_str(wire).unwrap(), routing);
            assert_eq!(routing.to_wire(), wire);
        }
    }

    #[test]
    fn preserves_unknown_tags() {
        let r = Routing::from_str("future:abc").unwrap();
        assert_eq!(
            r,
            Routing::Unknown {
                tag: "future".into(),
                value: "abc".into(),
            },
        );
        assert_eq!(r.to_string(), "future:abc");
    }

    #[test]
    fn sip_value_can_contain_colons() {
        // Split is on the FIRST colon so a value containing one survives.
        let r = Routing::from_str("sip:5552223333@sip.voip.ms:5060").unwrap();
        assert_eq!(r, Routing::Sip("5552223333@sip.voip.ms:5060".into()));
        assert_eq!(r.to_wire(), "sip:5552223333@sip.voip.ms:5060");
    }

    #[test]
    fn the_wire_form_is_what_serde_sends_and_from_str_accepts() {
        // `to_wire` is the contract, not `Display`: the two agree today, and
        // this is what has to keep holding if one of them changes.
        for r in [
            Routing::None,
            Routing::Account("100001_VoIP".into()),
            Routing::Sip("5552223333@sip.voip.ms:5060".into()),
            Routing::Unknown {
                tag: "future".into(),
                value: "abc".into(),
            },
        ] {
            let wire = r.to_wire();
            assert_eq!(
                Routing::from_str(&wire).unwrap(),
                r,
                "the wire form must parse back to the value that produced it"
            );
            assert_eq!(
                serde_json::to_string(&r).unwrap(),
                serde_json::to_string(&wire).unwrap(),
                "serde sends the wire form"
            );
            // They agree today. Changing `Display` is then a deliberate edit
            // here, not something a reader of the doc has to take on faith.
            assert_eq!(r.to_string(), wire, "Display renders the wire form today");
        }
    }

    #[test]
    fn rejects_missing_colon() {
        assert_eq!(
            Routing::from_str("nocolon"),
            Err(RoutingParseError::MissingColon),
        );
    }

    #[test]
    fn round_trips_through_serde() {
        let r = Routing::Forward("19998887777".into());
        let json = serde_json::to_string(&r).unwrap();
        assert_eq!(json, "\"fwd:19998887777\"");
        let back: Routing = serde_json::from_str(&json).unwrap();
        assert_eq!(back, r);
    }

    #[test]
    fn deserialize_none() {
        let r: Routing = serde_json::from_str("\"none:\"").unwrap();
        assert_eq!(r, Routing::None);
    }

    #[test]
    fn seconds_serializes_value_and_sentinel() {
        assert_eq!(
            serde_json::to_string(&Seconds::Value(30)).unwrap(),
            "\"30\""
        );
        assert_eq!(
            serde_json::to_string(&Seconds::Unlimited).unwrap(),
            "\"none\""
        );
        assert_eq!(
            serde_json::to_string(&WaitTime::Unlimited).unwrap(),
            "\"unlimited\""
        );
    }

    #[test]
    fn seconds_deserializes_number_string_and_sentinels() {
        // A bare number, a numeric string, and either sentinel word all parse.
        assert_eq!(
            serde_json::from_str::<Seconds>("45").unwrap(),
            Seconds::Value(45)
        );
        assert_eq!(
            serde_json::from_str::<Seconds>("\"45\"").unwrap(),
            Seconds::Value(45)
        );
        for s in ["\"none\"", "\"NONE\"", "\"unlimited\""] {
            assert_eq!(
                serde_json::from_str::<Seconds>(s).unwrap(),
                Seconds::Unlimited,
                "{s}"
            );
        }
        // WaitTime shares the tolerant parse.
        assert_eq!(
            serde_json::from_str::<WaitTime>("\"unlimited\"").unwrap(),
            WaitTime::Unlimited
        );
    }

    /// Reading the count is the common thing to do with one of these, and a
    /// caller should not have to match to do it.
    #[test]
    fn seconds_like_types_expose_their_count() {
        assert_eq!(Seconds::Value(30).as_u64(), Some(30));
        assert_eq!(Seconds::Unlimited.as_u64(), None);
        assert_eq!(WaitTime::Value(45).as_u64(), Some(45));
        assert_eq!(WaitTime::Unlimited.as_u64(), None);
        assert_eq!(MaxMembers::Value(40).as_u64(), Some(40));
        assert_eq!(MaxMembers::Unlimited.as_u64(), None);
    }

    #[test]
    fn max_members_handles_count_and_capital_unlimited() {
        // The wire sends a numeric string or the capitalized word `Unlimited`.
        assert_eq!(
            serde_json::from_str::<MaxMembers>("\"40\"").unwrap(),
            MaxMembers::Value(40)
        );
        assert_eq!(
            serde_json::from_str::<MaxMembers>("\"Unlimited\"").unwrap(),
            MaxMembers::Unlimited
        );
        // Serialize round-trips the exact wire form, capital `U` included.
        assert_eq!(
            serde_json::to_string(&MaxMembers::Unlimited).unwrap(),
            "\"Unlimited\""
        );
        assert_eq!(
            serde_json::to_string(&MaxMembers::Value(40)).unwrap(),
            "\"40\""
        );
    }

    #[test]
    fn timezone_offset_rejects_out_of_range() {
        assert!(TimezoneOffset::new(-12).is_ok());
        assert!(TimezoneOffset::new(13).is_ok());
        assert_eq!(
            TimezoneOffset::new(14),
            Err(TimezoneOffsetError::OutOfRange(Decimal::from(14)))
        );
        assert_eq!(
            TimezoneOffset::new(-13),
            Err(TimezoneOffsetError::OutOfRange(Decimal::from(-13)))
        );
    }

    #[test]
    fn timezone_offset_serializes_as_bare_number() {
        assert_eq!(
            serde_json::to_string(&TimezoneOffset::new(-5).unwrap()).unwrap(),
            "\"-5\""
        );
    }

    /// `Display` is the number, not a `UTC±HH:MM` label, which during DST would
    /// name a zone the timestamps are not in.
    #[test]
    fn timezone_offset_displays_the_number() {
        assert_eq!(TimezoneOffset::new(-5).unwrap().to_string(), "-5");
        assert_eq!(TimezoneOffset::new(13).unwrap().to_string(), "13");
        assert_eq!(TimezoneOffset::UTC.to_string(), "0");
        // `for_window` computes Kolkata in July as 5.5 + 4 - 5 = 4.50, and a
        // log line should show what went out, not a tidier spelling of it.
        let kolkata = TimezoneOffset::for_window(
            &jiff::tz::TimeZone::get("Asia/Kolkata").unwrap(),
            jiff::civil::date(2026, 7, 15),
        )
        .unwrap();
        assert_eq!(kolkata.to_string(), "4.50");
        assert_eq!(
            serde_json::to_value(kolkata).unwrap(),
            serde_json::json!(kolkata.to_string())
        );
    }

    #[test]
    fn timezone_offset_at_resolves_dst() {
        let jan = jiff::civil::date(2026, 1, 15);
        let jul = jiff::civil::date(2026, 7, 15);
        // America/New_York: EST (-5) in winter, EDT (-4) in summer.
        assert_eq!(
            TimezoneOffset::at(&jiff::tz::TimeZone::get("America/New_York").unwrap(), jan).unwrap(),
            TimezoneOffset::new(-5).unwrap()
        );
        assert_eq!(
            TimezoneOffset::at(&jiff::tz::TimeZone::get("America/New_York").unwrap(), jul).unwrap(),
            TimezoneOffset::new(-4).unwrap()
        );
        // Arizona does not observe DST: -7 year-round.
        assert_eq!(
            TimezoneOffset::at(&jiff::tz::TimeZone::get("America/Phoenix").unwrap(), jul).unwrap(),
            TimezoneOffset::new(-7).unwrap()
        );
        // UTC is 0.
        assert_eq!(
            TimezoneOffset::at(&jiff::tz::TimeZone::UTC, jan).unwrap(),
            TimezoneOffset::new(0).unwrap()
        );
    }

    #[test]
    fn timezone_name_parses_known_and_preserves_legacy() {
        let known: TimezoneName = "America/New_York".parse().unwrap();
        assert_eq!(
            known,
            TimezoneName::Known(jiff::tz::TimeZone::get("America/New_York").unwrap())
        );
        assert_eq!(
            known.tz(),
            Some(&jiff::tz::TimeZone::get("America/New_York").unwrap())
        );
        assert_eq!(known.name(), "America/New_York");

        // voip.ms's catalog still lists zone names the IANA database dropped;
        // they must survive verbatim instead of failing the parse.
        let legacy: TimezoneName = "Asia/Beijing".parse().unwrap();
        assert_eq!(legacy, TimezoneName::Unrecognized("Asia/Beijing".into()));
        assert_eq!(legacy.tz(), None);
        assert_eq!(legacy.name(), "Asia/Beijing");
        assert_eq!(legacy.to_string(), "Asia/Beijing");
    }

    /// The database finds a zone whatever the letter case, and would then
    /// report the name in its own case rather than as VoIP.ms sent it.
    #[test]
    fn timezone_name_keeps_a_name_in_another_case_verbatim() {
        assert!(TimeZone::get("america/new_york").is_ok());
        let name: TimezoneName = "america/new_york".parse().unwrap();
        assert_eq!(name, TimezoneName::Unrecognized("america/new_york".into()));
        assert_eq!(name.name(), "america/new_york");
    }

    /// Nothing writes a zone name -- only `getTimezones` and `getVoicemails`
    /// report one -- so the type reads and never serializes.
    #[test]
    fn timezone_name_deserializes_known_and_legacy() {
        for name in ["America/New_York", "US/Pacific-New"] {
            let back: TimezoneName = serde_json::from_str(&format!("\"{name}\"")).unwrap();
            assert_eq!(back, name.parse::<TimezoneName>().unwrap());
            assert_eq!(back.name(), name);
        }
    }

    /// Every form has to come back out as VoIP.ms spelled it. That round-trip
    /// is why `On` exists rather than a midnight `At`: reading a bare date as a
    /// timestamp would invent a time of day and render it back with one.
    #[test]
    fn transaction_date_round_trips_every_form() {
        for wire in [
            "2016-06-03 00:03:46",
            "2010-10-29",
            "2026-08-01 to 2026-08-31",
            "2026-08-07 to 2026-08-07",
            "whenever",
        ] {
            let Ok(parsed) = wire.parse::<TransactionDate>();
            assert_eq!(parsed.to_string(), wire);
        }
    }

    #[test]
    fn transaction_date_separates_a_point_in_time_from_a_span() {
        let day = jiff::civil::date(2016, 6, 3);
        let Ok(at) = "2016-06-03 00:03:46".parse::<TransactionDate>();
        assert_eq!(at.at(), Some(day.at(0, 3, 46, 0)));
        assert_eq!(at.date(), Some(day));
        assert_eq!(at.period(), None);

        // A date-only row has a day but no instant.
        let Ok(on) = "2010-10-29".parse::<TransactionDate>();
        assert_eq!(on.at(), None);
        assert_eq!(on.date(), Some(jiff::civil::date(2010, 10, 29)));
        assert_eq!(on.period(), None);

        let Ok(period) = "2026-08-01 to 2026-09-01".parse::<TransactionDate>();
        assert_eq!(
            period.period(),
            Some((jiff::civil::date(2026, 8, 1), jiff::civil::date(2026, 9, 1)))
        );
        assert_eq!(period.at(), None);
        assert_eq!(period.date(), None);
    }

    /// A half-parsed span is unrecognized rather than silently half-read: one
    /// side alone says nothing about what the row covers. A reversed one is
    /// not a window at all, so it keeps the value rather than reporting a
    /// negative width.
    #[test]
    fn transaction_date_keeps_a_malformed_span_verbatim() {
        for wire in [
            "2026-08-01 to never",
            "not-a-date to 2026-08-31",
            "2026-08-31 to 2026-08-01",
        ] {
            let Ok(parsed) = wire.parse::<TransactionDate>();
            assert_eq!(parsed, TransactionDate::Unrecognized(wire.to_string()));
        }
    }

    /// Only the day bounds a window, so a bound given to the second still
    /// reads as one rather than falling to `Unrecognized`, where `period()`
    /// would answer `None` and a caller aggregating by window would skip the
    /// row.
    #[test]
    fn transaction_date_reads_a_span_bounded_by_timestamps() {
        let Ok(parsed) = "2026-08-01 00:00:00 to 2026-08-31 23:59:59".parse::<TransactionDate>();
        assert_eq!(
            parsed.period(),
            Some((
                jiff::civil::date(2026, 8, 1),
                jiff::civil::date(2026, 8, 31)
            ))
        );
    }

    /// The type is response-only, so it carries `Deserialize` and no
    /// `Serialize` -- and a raw envelope has to be readable through it.
    #[test]
    fn transaction_date_deserializes_every_form() {
        for wire in [
            "2016-06-03 00:03:46",
            "2010-10-29",
            "2026-08-01 to 2026-08-31",
            "whenever",
        ] {
            let back: TransactionDate = serde_json::from_str(&format!("\"{wire}\"")).unwrap();
            assert_eq!(back, wire.parse::<TransactionDate>().unwrap());
            assert_eq!(back.to_string(), wire);
        }
    }

    /// The advertised use is reading one out of a raw envelope, which is
    /// exactly where the untidy forms show up -- so the impl has to read them
    /// the way the response field does, not just the canonical four.
    #[test]
    fn transaction_date_deserializes_the_untidy_forms_too() {
        let from = |v: serde_json::Value| serde_json::from_value::<TransactionDate>(v).unwrap();
        assert_eq!(
            from(serde_json::json!(" 2010-10-29 ")),
            TransactionDate::On(jiff::civil::date(2010, 10, 29))
        );
        assert_eq!(
            from(serde_json::json!(0)),
            TransactionDate::Unrecognized("0".to_string())
        );
        assert_eq!(
            from(serde_json::json!(true)),
            TransactionDate::Unrecognized("true".to_string())
        );
    }

    #[test]
    fn reported_reads_both_variants_through_every_accessor() {
        let day = jiff::civil::date(2026, 10, 8);
        let parsed = Reported::Parsed(day);
        assert_eq!(parsed.value(), Some(&day));
        assert_eq!(parsed.get(), Some(day));
        assert_eq!(parsed.unreadable(), None);
        assert_eq!(parsed.clone().into_value(), Some(day));
        assert_eq!(parsed.to_string(), "2026-10-08");

        let unreadable: Reported<Date> = Reported::Unreadable("08/10/2026".to_string());
        assert_eq!(unreadable.value(), None);
        assert_eq!(unreadable.get(), None);
        assert_eq!(unreadable.unreadable(), Some("08/10/2026"));
        assert_eq!(unreadable.clone().into_value(), None);
        // The arm the examples print through: a degraded date still renders as
        // what VoIP.ms sent rather than as nothing.
        assert_eq!(unreadable.to_string(), "08/10/2026");
    }

    /// `Display` has to write what the response field reads back as the same
    /// value, in both forms.
    #[test]
    fn wall_clock_display_round_trips_through_the_field() {
        #[derive(Deserialize)]
        struct Row {
            #[serde(
                default,
                deserialize_with = "crate::responses::deserialize_opt_reported_wall_clock"
            )]
            date: Option<Reported<WallClock>>,
        }

        let wall = jiff::civil::date(2026, 9, 22).at(18, 47, 40, 0);
        for (value, rendered) in [
            (WallClock::Bare(wall), "2026-09-22 18:47:40"),
            (
                at_offset("2026-09-22T18:47:40-04:00"),
                "2026-09-22 18:47:40-04:00",
            ),
            (
                at_offset("2026-09-22T18:47:40+05:30"),
                "2026-09-22 18:47:40+05:30",
            ),
        ] {
            assert_eq!(value.to_string(), rendered);
            let row: Row = serde_json::from_value(serde_json::json!({ "date": rendered })).unwrap();
            assert_eq!(row.date, Some(Reported::Parsed(value)));
        }
    }

    #[test]
    fn zoned_wall_clocks_are_equal_only_with_the_same_offset() {
        let at = |s: &str| at_offset(s);
        // The same instant, reported as two different wall clocks.
        assert_ne!(
            at("2026-09-22T18:47:40-04:00"),
            at("2026-09-22T22:47:40+00:00")
        );
        assert_eq!(
            at("2026-09-22T18:47:40-04:00"),
            at("2026-09-22T18:47:40-04:00")
        );
        assert_ne!(
            at("2026-09-22T18:47:40-04:00"),
            WallClock::Bare(jiff::civil::date(2026, 9, 22).at(18, 47, 40, 0))
        );
    }

    #[test]
    fn wall_clock_reports_its_local_time_either_way() {
        let wall = jiff::civil::date(2026, 9, 22).at(18, 47, 40, 0);
        let at = at_offset("2026-09-22T18:47:40-04:00");

        assert_eq!(at.local(), wall);
        assert_eq!(
            at.zoned().map(|z| z.to_string()),
            Some("2026-09-22T18:47:40-04:00[-04:00]".to_string())
        );
        assert_eq!(
            at.instant(),
            Some("2026-09-22T22:47:40Z".parse::<Timestamp>().unwrap())
        );
        assert_eq!(WallClock::Bare(wall).local(), wall);
        assert_eq!(WallClock::Bare(wall).zoned(), None);
        assert_eq!(WallClock::Bare(wall).instant(), None);
    }

    /// The number is the zone's offset minus Eastern's, less five, so it
    /// matches the zone's UTC offset outside Eastern DST and is one less during
    /// it.
    #[test]
    fn timezone_offset_for_window_compensates_for_eastern_dst() {
        let jan = jiff::civil::date(2026, 1, 15);
        let jul = jiff::civil::date(2026, 7, 15);
        let n = |tz: &TimeZone, date| TimezoneOffset::for_window(tz, date).map(|o| o.hours());
        let hours = |s: &str| Ok(Decimal::from_str_exact(s).unwrap());

        assert_eq!(n(&jiff::tz::TimeZone::UTC, jan), hours("0"));
        assert_eq!(n(&jiff::tz::TimeZone::UTC, jul), hours("-1"));
        // Eastern itself shifts by nothing all year.
        assert_eq!(n(&SERVER_ZONE, jan), hours("-5"));
        assert_eq!(n(&SERVER_ZONE, jul), hours("-5"));
        assert_eq!(
            n(&jiff::tz::TimeZone::get("America/Vancouver").unwrap(), jul),
            hours("-8")
        );
        // A zone with no DST of its own moves by one when Eastern does.
        assert_eq!(
            n(&jiff::tz::TimeZone::get("Asia/Kolkata").unwrap(), jan),
            hours("5.5")
        );
        assert_eq!(
            n(&jiff::tz::TimeZone::get("Asia/Kolkata").unwrap(), jul),
            hours("4.5")
        );
        // +14 fits only while Eastern is on DST.
        assert_eq!(
            n(&jiff::tz::TimeZone::get("Pacific/Kiritimati").unwrap(), jul),
            hours("13")
        );
        assert_eq!(
            n(&jiff::tz::TimeZone::get("Pacific/Kiritimati").unwrap(), jan),
            Err(TimezoneOffsetError::OutOfRange(Decimal::from(14)))
        );
        // UTC-12 is refused during Eastern DST, where its days need -13, rather
        // than sent as -12 and matched an hour off; outside DST it fits.
        assert_eq!(
            n(&jiff::tz::TimeZone::get("Etc/GMT+12").unwrap(), jul),
            Err(TimezoneOffsetError::OutOfRange(Decimal::from(-13)))
        );
        assert_eq!(
            n(&jiff::tz::TimeZone::get("Etc/GMT+12").unwrap(), jan),
            hours("-12")
        );
    }

    #[test]
    fn timezone_offset_for_query_resolves_at_the_start_date_then_the_end_date() {
        let jan = jiff::civil::date(2026, 1, 15);
        let jul = jiff::civil::date(2026, 7, 15);
        let vancouver = TimeZone::get("America/Vancouver").unwrap();
        let vancouver = Some(&vancouver);
        let hours = |n: i64| TimezoneOffset::new(Decimal::from(n));

        // No zone means UTC days, whose number is `0` in January and `-1` in
        // July, so the two orders show which date is used.
        assert_eq!(
            TimezoneOffset::for_query(None, Some(jan), Some(jul)),
            Ok(TimezoneOffset::UTC)
        );
        assert_eq!(
            TimezoneOffset::for_query(None, Some(jul), Some(jan)),
            hours(-1)
        );
        assert_eq!(TimezoneOffset::for_query(None, None, Some(jul)), hours(-1));
        assert_eq!(
            TimezoneOffset::for_query(vancouver, Some(jul), None),
            hours(-8)
        );
        assert_eq!(
            TimezoneOffset::for_query(None, None, None),
            Ok(TimezoneOffset::UTC)
        );
        assert_eq!(
            TimezoneOffset::for_query(vancouver, None, None),
            Err(TimezoneOffsetError::MissingQueryDate)
        );
        // January needs 14 and is refused; July's 13 would fit, so this also
        // shows `to` is not tried.
        assert_eq!(
            TimezoneOffset::for_query(
                Some(&jiff::tz::TimeZone::get("Pacific/Kiritimati").unwrap()),
                Some(jan),
                Some(jul)
            ),
            Err(TimezoneOffsetError::OutOfRange(Decimal::from(14)))
        );
    }

    #[test]
    fn timezone_offset_shift_is_the_number_plus_five_hours() {
        assert_eq!(TimezoneOffset::UTC.shift_seconds(), 5 * 3600);
        assert_eq!(TimezoneOffset::new(-5).unwrap().shift_seconds(), 0);
        assert_eq!(
            TimezoneOffset::new(Decimal::from_str_exact("5.5").unwrap())
                .unwrap()
                .shift_seconds(),
            10 * 3600 + 1800
        );
    }

    #[test]
    fn timezone_offset_at_handles_sub_hour_and_out_of_range() {
        let day = jiff::civil::date(2026, 1, 15);
        // India is UTC+5:30 -- a fractional offset survives.
        assert_eq!(
            TimezoneOffset::at(&jiff::tz::TimeZone::get("Asia/Kolkata").unwrap(), day).unwrap(),
            TimezoneOffset::new(Decimal::from_str_exact("5.5").unwrap()).unwrap()
        );
        // Kiritimati is UTC+14, outside voip.ms's -12..=13 range.
        assert_eq!(
            TimezoneOffset::at(&jiff::tz::TimeZone::get("Pacific/Kiritimati").unwrap(), day),
            Err(TimezoneOffsetError::OutOfRange(Decimal::from(14)))
        );
    }
}
