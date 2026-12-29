# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.26.0] - 2026-12-29

### Changed

- **Breaking**: dates, timestamps and time zones are [jiff](https://crates.io/crates/jiff)
  1.1 types; the crate no longer depends on chrono or chrono-tz, which are
  unmaintained (RUSTSEC-2026-0543, RUSTSEC-2026-0555). `voip_ms::jiff` is
  re-exported in place of `voip_ms::chrono` and `voip_ms::chrono_tz`. The wire
  forms and the offsets every timestamp reads with are unchanged.

  | Was | Is |
  |---|---|
  | `chrono::NaiveDate` | `jiff::civil::Date` |
  | `chrono::NaiveDateTime` | `jiff::civil::DateTime` |
  | `chrono_tz::Tz` (params' `timezone`, `TimezoneName::Known`) | `jiff::tz::TimeZone` |
  | `WallClock::Zoned(DateTime<FixedOffset>)` | `WallClock::Zoned { at: Timestamp, offset: Offset }` |
  | `WallClock::zoned() -> Option<DateTime<FixedOffset>>` | `WallClock::zoned() -> Option<ZonedDateTime>` at that fixed offset, and `WallClock::instant() -> Option<Timestamp>` |
  | `WallClock::local() -> NaiveDateTime` | `WallClock::local() -> jiff::civil::DateTime` |
  | `pub const SERVER_ZONE: Tz` | `pub static SERVER_ZONE: TimeZone` |
  | `TimestampZone::zone() -> Option<Tz>` | `TimestampZone::zone() -> Option<TimeZone>` |
  | `TimezoneName::tz() -> Option<Tz>` | `TimezoneName::tz() -> Option<&TimeZone>` |
  | `TimezoneOffset::at(Tz, NaiveDate)`, `for_window(Tz, NaiveDate)` | `at(&TimeZone, Date)`, `for_window(&TimeZone, Date)` |
  | `TimezoneOffset::for_query(Option<Tz>, ..)` | `for_query(Option<&TimeZone>, ..)` |
  | `attach_zone(body, Tz, paths)` | `attach_zone(body, &TimeZone, paths)` |
  | `get_voicemail_messages_in_zone(params, Tz)` | `get_voicemail_messages_in_zone(params, &TimeZone)` |

  A zone is now built with `TimeZone::get("America/Vancouver")` rather than
  named as a constant (`Tz::America__Vancouver`). `TimeZone` is `Clone` but not
  `Copy`.

- **Breaking**: time zones are looked up in the system's time zone database,
  so the rules follow the system's updates rather than the ones compiled into
  the crate. The new default feature `tzdb-bundle` keeps jiff's bundled copy as
  the fallback for a system with no database (a container image without
  `/usr/share/zoneinfo`). A caller that sets `default-features = false` loses
  it unless it lists it. `SERVER_ZONE`'s rules are compiled in either way, so
  every timestamp in the server zone, record-listing ones included, resolves
  and reads back on any system. A mailbox zone's timestamps need the zone from
  a database, as the caller's `TimeZone` does.
- `TimezoneName` parses a name as `Known` only when the database spells it
  the way VoIP.ms sent it. The database ignores letter case, so
  `america/new_york` is now `Unrecognized` rather than `Known` with a name
  VoIP.ms never sent. Which legacy names are recognized can differ between
  systems with the database.
- A named-zone param (`createVoicemail`, `setVoicemail`, `getTimezones`) given
  a `TimeZone` with no IANA name, such as `TimeZone::fixed(..)`, fails to
  serialize instead of sending a name VoIP.ms cannot read.
- `attach_zone` given a zone with no IANA name (one built from a POSIX rule)
  leaves a wall clock that zone repeats or skips exactly as it arrived, since
  it has no name to write after it. A wall clock the zone resolves still gets
  its offset.

- **Breaking**: `ApiStatus` has a new variant from the 2026-12-03 docs
  refresh, `AccountNotSupported` (`account_not_supported`, "This account
  cannot sign in to the customer portal. Please contact support."). The code
  used to arrive as `ApiStatus::Unknown`. A `match` on `ApiStatus` with no
  wildcard arm must add it.
- **Breaking**: `ApiStatus` has 24 more variants from the 2026-12-29 docs
  refresh. These codes used to arrive as `ApiStatus::Unknown`. A `match` on
  `ApiStatus` with no wildcard arm must add them.
  - Signup: `InvalidSignupEmail`, `InvalidSignupPassword`,
    `InvalidSignupPhone`, `SignupRateLimited`, `SignupStepNotReady`.
  - Email and activation: `EmailAlreadyInUse`, `EmailAlreadyVerified`,
    `EmailNotVerified`, `ExpiredActivationCode`, `ExpiredActivationLink`,
    `InvalidActivationCode`, `InvalidActivationLink`,
    `VerificationEmailFailed`.
  - Phone verification: `InvalidVerificationCode`,
    `InvalidVerificationSession`, `PhoneAlreadyInUse`, `PhoneIsDID`,
    `PhoneIsFAXNumber`, `SMSNotAvailable`, `VerificationNotEnabled`,
    `VerificationRateLimited`, `VerificationSendFailed`.
  - Account state: `AccountPending`, `BlockedAccount`.
- `ApiStatus::InvalidCountry.description()` is now "The country is not valid",
  the docs' new text. It no longer gives the expected country format.
- **Breaking**: `GetRegistrationStatusParams::new` is gone, because the docs
  no longer mark `account` as required. Build the struct directly instead:
  `GetRegistrationStatusParams { account: Some(..) }`. Leaving `account` out
  is accepted: observed on 2026-12-03, the call answers `success` with the
  same fields the main account gives, while an empty, unknown or foreign
  account answers `invalid_account`.
- The doc comments on `SetCallHuntingParams::members` and
  `SetRingGroupParams::members` give the limits the docs now state: up to 25
  call hunting members, and up to 16 SIP, IAX2 or SIP URI members plus up to
  9 call forwarding entries in a ring group.

## [0.25.0] - 2026-12-01

### Changed

- **Breaking**: `GetQueuesResponseQueue::agent_announcement` and
  `voice_announcement` are `Option<Reported<u64>>` (were `Option<u64>`). A
  number or a string of digits is `Reported::Parsed`; `Parsed(0)` also means
  no recording, the value `SetQueueParams` sends to clear the slot. An empty
  value, `-1` or `none` in any letter case is `None`; any other text is
  `Reported::Unreadable` with the text verbatim.
  `.as_ref().and_then(Reported::get)` gives the previous `Option<u64>`.
  `SetQueueParams` is unchanged, and `join_announcement` stays a `String`.

### Fixed

- `get_queues` no longer fails for an account where a queue's
  `agent_announcement` or `voice_announcement` holds text instead of a
  recording number, such as `none`. Every release from 0.20.1 through 0.24.0
  failed the whole response on such a queue.

## [0.24.0] - 2026-11-27

### Changed

- **Breaking**: `get_call_accounts` and `get_call_accounts_raw` take a
  `&GetCallAccountsParams`, whose `client` lists only that reseller client's
  sub-accounts. A call without a filter passes
  `&GetCallAccountsParams::default()`.
- **Breaking**: 23 more parameters the docs list and the WSDL omits are now
  fields, each confirmed against the live API. A struct literal without
  `..Default::default()` must add them.
  - `GetVoicemailsParams::client`, `GetVoicemailFoldersParams::mailbox`,
    `GetCallRecordingsParams::call_type` (the new `CallRecordingType`: `All`,
    `Incoming`, `Outgoing`) and `GetVoicemailMessageFileParams::format` (the
    new `VoicemailFileFormat`: `Mp3`, `Wav`, `Wav49`, `Gsm`).
  - `SetCallParkingParams::blf_lamps` (`u64`, 0 to 10) and
    `SetForwardingParams::attestation_a_enabled` (`bool`).
  - `SetFAXNumberInfoParams::fax_to_sip_enabled`,
    `fax_to_sip_enabled_account` and `note`.
  - `CreateVoicemailParams` and `SetVoicemailParams`: `client` and
    `transcription_delay`.
  - `CreateSubAccountParams`: `parking_lot`, `default_e911` and
    `call_pickup_behavior`. `SetSubAccountParams`: `parking_lot`,
    `enable_internal_cnam`, `internal_cnam` and `call_pickup_behavior`.
  - `E911ProvisionParams::email`, `E911UpdateParams::email` and
    `E911ValidateParams::email`, which voip.ms requires: without it each
    answers `missing_email`.
- **Breaking**: `OrderDIDVirtualParams::digits` is
  `virtual_did_digits: Option<VirtualDidDigits>` (was `digits: Option<u64>`),
  and `OrderDIDVirtualParams::new` takes a `VirtualDidDigits`. A virtual DID is
  named by three digits such as `001`, and a `u64` sent `1`, which
  `orderDIDVirtual` refuses with `invalid_digits` ("Digits must be 3 numbers"),
  so no virtual DID from `000` to `099` could be ordered. `VirtualDidDigits`
  parses from a string of exactly three ASCII digits (`"001".parse()`) and is
  sent verbatim; any other string is a `VirtualDidDigitsError` before a
  request is built. The field has its own name because `createVoicemail`'s
  `digits`, a mailbox number, stays `u64`: voip.ms drops a mailbox's leading
  zero itself.
- **Breaking**: `E911InfoResponse::info` is a `Vec<E911InfoResponseInfo>`
  (was `Option<E911InfoResponseInfo>`). voip.ms sends the DID's address as a
  list holding one record, so `e911_info` failed to read any DID that has an
  address, with "expected string, number, or bool, got {...}". A response
  shaped like the docs' sample, a single object, still reads, as a list of
  one.
- **Breaking**: `ApiStatus` gains two codes the docs leave out, which were
  `ApiStatus::Unknown`. An exhaustive `match` on `ApiStatus` must add them.
  - `E911Disable`, the code `e911Info` answers for a DID with no e911 record.
    The docs list it as `e911_disabled`.
  - `DIDE911AlreadyCanceled`, the code `e911Cancel` answers for a DID with no
    e911 record, whether it was canceled or never existed.

### Added

- `cargo xtask check-params` lists every parameter the docs list that the
  WSDL, after its corrections, does not declare, and every WSDL input the docs
  leave out. CI and the release workflow run it with `--deny`.

### Fixed

- The docs of three `SetSMSParams` fields, in rustdoc and
  `tools/param-docs.json`, name the `getDIDsInfo` field that holds the current
  value, as the other `setSMS` fields' docs do: `sms_dialing_mode`
  (`dialmode` on the wire, `sms_dialing_mode` on the typed response),
  `sms_forward_enabled` (`sms_forward_enabled`; the wire name is
  `sms_forward_enable`) and `webhook_enabled` (`webhook_enabled`; the wire name
  is `webhook_enable`). A caller writing back a DID's SMS settings now knows
  where to read each one.
- A row that fails to deserialize inside a list field (`cdr`, `sms`, and the
  rest of the 110 list fields on the typed responses) reports the path to the
  failing field through a path-tracking deserializer such as
  `serde_path_to_error`: `cdr[0].seconds`, or `cdr.seconds` for a single row
  VoIP.ms sends as a bare object. It used to report only `cdr`, because the
  list helper read the field into a buffered `serde_json::Value` first. The
  four map fields (`list_status`, `locations`, `media`, `speakers`) read the
  same way, so a failing entry reports `locations.1713`, or `locations[1]`
  when VoIP.ms sends the map as an array. What a list or map field accepts is
  unchanged.

## [0.23.0] - 2026-11-16

### Changed

- **Breaking**: `ApiStatus` has three new variants from the 2026-11-16 docs
  refresh, all tied to VoIP.ms's new AI Voice Agent routing option:
  `HandoffRateLimited` (`handoff_rate_limited`, "There is a limit of 5
  redirects per hour"), `InvalidAiAgent` (`invalid_ai_agent`) and
  `MissingAiAgent` (`missing_ai_agent`). These codes used to arrive as
  `ApiStatus::Unknown`. A `match` on `ApiStatus` with no wildcard arm must add
  them.
- **Breaking**: `Routing` has two new variants, `CallHunting` (`ch:ID`, a
  call hunting from `getCallHuntings`) and `Conference` (`cfb:ID`, a
  conference from `getConference`). The docs' routing list names neither, but
  `setDIDRouting` takes both, answering `invalid_callhunting` and
  `invalid_conference` to an id that names none. These values used to parse as
  `Routing::Unknown`. A `match` on `Routing` with no wildcard arm must add
  them.
- `ApiStatus::MissingUsername` and `ApiStatus::UsedFilter` carry the docs'
  reworded descriptions ("Username is required"; "You already have a Filter
  matching this CallerID Number and DID Number").
- The doc comments on `assign_did_vpri`, `get_clients`, `get_packages`,
  `SetCallParkingParams::failover` and
  `SetConferenceMemberParams::silence_threshold` no longer show a raw
  `&rsquo;` or run two bullet lines together.

## [0.22.0] - 2026-11-05

### Changed

- **Breaking**: `GetCallTranscriptionsResponseTranscription::speakers` is
  `HashMap<u64, String>` (was `Vec<String>`), mapping each speaker's number to
  the speaker's phone number. VoIP.ms numbers the speakers from 1, so they
  arrive as a JSON object, and `get_call_transcriptions` failed with
  "invalid type: map, expected a string" on any transcription that listed its
  speakers. A recognized phrase's `speaker` is the key into the map.

## [0.21.0] - 2026-10-30

### Changed

- **Breaking**: `getSubAccounts` with an `account` that matches no
  sub-account answers `no_subaccount`, which the docs' error-code table leaves
  out. It is a new empty-collection `ApiStatus::NoSubaccount`, so
  `get_sub_accounts` returns an empty `accounts` instead of
  `Error::Api(ApiStatus::Unknown("no_subaccount"))`.

## [0.20.1] - 2026-10-28

### Changed

- The `reseller_nextbilling` docs on `CreateSubAccountParams` and
  `SetSubAccountParams` say the date is required when `reseller_package` is set,
  even for a package with no fee, and must not be in the past. Confirmed live:
  `createSubAccount` and `setSubAccount` answer `invalid_resellernextbilling`
  without it or with a past date. The field stays optional, since it is needed
  only with a package.

## [0.20.0] - 2026-10-19

### Changed

- **Breaking**: `SetCallerIDFilteringParams::filter: Option<String>` is
  `filtering: Option<u64>`, the name and type `getCallerIDFiltering` and
  `delCallerIDFiltering` use for the same id. The wire key is still `filter`.
- **Breaking**: `GetFAXNumbersInfoResponseNumber::retry` and `attach_file` are
  `Option<bool>` (were `u64`), the type of the `url_callback_retry` and
  `email_attach_file` a fax number is set with. Confirmed live: each reads
  back `1` / `0` as set.
- **Breaking**: `getLNPList`'s `port_id` is optional, and
  `GetLNPListParams::new` is gone. The docs' `[Required]` came with the
  `getLNPDetails` text pasted onto it. Confirmed live: without a port id, and
  with one that matches no port, `getLNPList` answers `no_ports`, while
  `getLNPDetails` answers a call without one with `invalid_portingid`.
- **Breaking**: a response of `status: invalid` with one code nested under
  `error` reports that code as its status. The port-request methods answer
  every failure this way, so `Error::Api` carried `Unknown("invalid")` for a
  bad port id and for an empty list alike. Now `getLNPDetails` with an unknown
  id is `Error::Api(ApiStatus::InvalidPortingid)`, and `getLNPList` on an
  account with no port requests (`no_ports`, a new empty-collection
  `ApiStatus::NoPorts`) is an empty response from `get_lnp_list` instead of an
  error.

### Added

- **Breaking**: `Routing::Recording`, for the documented `recording:ID` header,
  which read as `Routing::Unknown`. Confirmed live: `setDIDRouting` stores
  `recording:` followed by a `getRecordings` id.
- **Breaking**: `SetFAXNumberInfoParams::max_attempts` and
  `GetFAXNumbersInfoResponseNumber::max_attempts` (`u64`), which neither the
  docs nor the WSDL list. Confirmed live: `getFaxNumbersInfo` reports it,
  `setFaxNumberInfo` stores the value sent, and a `setFaxNumberInfo` call
  without it sets it to 10, so a caller that read a fax number and writes it
  back unchanged needs to send it.

- `GetResellerSMSParams::new` and `GetResellerMMSParams::new` take the reseller
  `client`, which the docs mark required, and `tools/param-docs.json` marks it
  `required`. The marker was lost because the docs run the `client` row into
  the end of `to`'s description, which now ends at "Default value: Today".
  Confirmed live for `getResellerMMS`, which answers `invalid_client` without
  one.

### Fixed

- Parameter docs, in rustdoc and `tools/param-docs.json`: the fax-number
  setters' `did` (was the porting text), `assignDIDvPRI` / `removeDIDvPRI`'s
  `did`, `connectDID`'s `did`, `addLNPPort`'s `port_type` (lists five values)
  and `toll_free_type` (names `port_type`), every `monthly`,
  `mailFaxMessagePDF`'s `email` and `setTimeCondition`'s `routing_no_match`.
- The routing format on every routing field says what each header names and
  which method lists its records (`grp`, a ring group, from `getRingGroups`;
  `tc`, a time condition, from `getTimeConditions`; ...).
- `Routing::Sip` holds a SIP URI's id from `getSIPURIs`, not a URI. Confirmed
  live: `setDIDRouting` stores `sip:` followed by an id and answers
  `invalid_sipuri` to `sip:user@example.com`.
- `SetSMSParams` and the three fax-number setters name the field the matching
  read reports each value as where the names differ (`email_address` is
  `getDIDsInfo`'s `sms_email`; `url_callback` is `getFaxNumbersInfo`'s `url`).

## [0.19.0] - 2026-10-18

### Changed

- **Breaking**: a lookup's code has one type from the lookup to the method that
  takes it. The `get*` lookup filters are `Option<u64>`, matching the
  `value` the lookup reports and the field the code is sent in:
  `GetBalanceManagementParams::balance_management`,
  `GetCarriersParams::carrier`, `GetDeviceTypesParams::device_type`,
  `GetLockInternationalParams::lock_international`,
  `GetProtocolsParams::protocol`, `GetRoutesParams::route` and
  `GetVoicemailSetupsParams::voicemail_setup`. The wire form is unchanged.
- **Breaking**: a reseller client's `minute`, `monthly` and `setup` are
  `rust_decimal::Decimal` on every method: the seven `order*` params (were
  `String`), and `GetDIDsInternationalNationalResponseLocation::minute` /
  `setup` and `SearchTollFreeUSAResponseDID::setup` (were `u64`). Live,
  `getDIDsInternationalNational` reports fees such as `setup` `4.50` and
  `minute` `0.009000`, so `get_dids_international_national` failed for any
  country with a fee in cents.
- **Breaking**: `GetClientsParams::client` and `GetDIDsInfoParams::client` are
  `client_filter`, since they also take an e-mail address or a sub-account
  name and stay `String` where every other `client` is a `u64` id.
  `DelLocationParams::id` is `internal_extension_location: Option<u64>`, the
  name and type of the sub-account field that takes the same location id, and
  `DelLocationParams::new` takes it as a `u64`. The wire names are unchanged.

### Added

- **Breaking**: `GetSubAccountsResponseAccount` reads four fields voip.ms
  returns but does not document: `allow225` (`bool`, whether a call to *225
  reads the account balance), `dialing_mode` (`DialingMode`),
  `internal_extension_location` (`u64`, a location id from `getLocations`) and
  `transcription_start_delay` (`u64` seconds). The last three are the types
  `createSubAccount` / `setSubAccount` already write.
- **Breaking**: `CreateSubAccountParams` and `SetSubAccountParams` take
  `allow225: Option<bool>`, which the WSDL omits. Confirmed live: each method
  stores the value sent.
- **Breaking**: `SetDIDInfoParams` takes `inbound_dialing_mode`
  (`InboundDialingMode`: `Nanpa` / `E164`) and `transcription_redaction`,
  `transcription_summary`, `transcription_sentiment` (`bool`, sent as
  `yes` / `no`); `SetSMSParams` takes `sms_dialing_mode` (`SmsDialingMode`:
  `Unset` / `Nanpa` / `E164`, wire `dialmode`), `webhook_enabled` (wire
  `webhook_enable`) and `webhook`. The docs list them and the WSDL omits them;
  each was set live and read back. The transcription switches are stored only
  while `transcribe` is on.
- **Breaking**: `GetDIDsInfoResponseDID` reads the ten fields voip.ms returns
  but does not document: `sms_dialing_mode`, `inbound_dialing_mode`,
  `mms_available`, `record_calls`, `sms_sip_account`,
  `sms_sip_account_enabled`, `transcription_start_delay`,
  `voicemail_threshold`, `webhook` and `webhook_enabled`.
  `SearchTollFreeUSAResponseDID` reads `sms` and
  `GetVoicemailsResponseVoicemail` reads `client`.
- `ApiStatus::InvalidDialmode` and `ApiStatus::InvalidInboundDialingMode`, the
  codes `setSMS` and `setDIDInfo` answer for a mode outside the documented
  values.

### Fixed

- **Breaking**: `get_conference_members` and `get_phonebook_groups` returned
  an empty list on every call. voip.ms sends the lists under `member` and
  `phonebook_groups`, where the docs print `members` and `phonebooks`.
  `GetConferenceMembersResponse::members` keeps its name;
  `GetPhonebookGroupsResponse::phonebooks` is `phonebook_groups`, and its
  element type `GetPhonebookGroupsResponsePhonebook` is
  `GetPhonebookGroupsResponsePhonebookGroup`.
- **Breaking**: `get_locations` no longer fails on an account that has created
  a location. VoIP.ms sends `locations` as a list of names while the built-in
  location `0` is the only one and as an object keyed by location id once
  another exists, which the `Vec<String>` could not read.
  `GetLocationsResponse::locations` is a `HashMap<u64, String>` from each
  location's id to its name, read from either form; the id is the one
  `DelLocationParams::internal_extension_location` takes.
- A map-shaped response field (`GetLNPListStatusResponse::list_status`,
  `GetMediaMMSResponse::media`) reads a JSON array as the map keyed by
  position, which is how VoIP.ms sends a map whose keys are `0` to `n - 1`.
- `SetRecordingParams::recording` is documented as a recording id, not a
  phonebook entry.
- Seven param docs showed `[email protected]` where the docs give an example
  address (`setSIPURI`'s `uri` lost its whole example). The extractor decodes
  the saved page's Cloudflare email obfuscation, so they read
  `john.doe@mydomain.com`, `5552223333@sip.voip.ms` and so on.
- `SetSubAccountParams::default_e911`, `SetDIDInfoParams::inbound_dialing_mode`
  and `SetSMSParams::sms_dialing_mode` say what each wire value means.
- `SetCallHuntingParams::recording` is documented as taking `default` as well
  as a recording id, which is why it is a `String` where every other
  `recording` is a `u64`.

## [0.18.0] - 2026-10-16

### Changed

- **Breaking**: field names follow one scheme across every `*Params` and
  `*Response` struct, where voip.ms's wire names do not: every word is split,
  an on/off switch ends in `_enabled`, one concept has one spelling, and
  voip.ms's misspellings are corrected. The wire names are unchanged. A struct
  literal, field access or destructure naming an old field stops compiling:

  | Old | New |
  |---|---|
  | `ammount` | `amount` |
  | `announce_position_frecuency` | `announce_position_frequency` |
  | `attachid` | `attachment_id` |
  | `base64file` | `base64_file` |
  | `callbilling` | `call_billing` |
  | `callerid`, `callerid_e164`, `callerid_number`, `callerid_override`, `callerid_prefix`, `say_callerid` | `caller_id`, `caller_id_e164`, `caller_id_number`, `caller_id_override`, `caller_id_prefix`, `say_caller_id` |
  | `callhunting`, `callparking`, `callrecording`, `calltype` | `call_hunting`, `call_parking`, `call_recording`, `call_type` |
  | `cancelcomment` | `cancel_comment` |
  | `dialtime`, `internal_dialtime` | `dial_time`, `internal_dial_time` |
  | `email_enable`, `enable`, `sms_forward_enable`, `url_callback_enable` | `email_enabled`, `enabled`, `sms_forward_enabled`, `url_callback_enabled` |
  | `fail_over_routing_full`, `_join_empty`, `_join_unavail`, `_leave_empty`, `_leave_unavail`, `_timeout` | `failover_routing_full`, `_join_empty`, `_join_unavailable`, `_leave_empty`, `_leave_unavailable`, `_timeout` |
  | `failover_noanswer`, `noanswer`, `routing_nomatch` | `failover_no_answer`, `no_answer`, `routing_no_match` |
  | `firstname`, `lastname` | `first_name`, `last_name` |
  | `minute_puertorico` | `minute_puerto_rico` |
  | `musiconhold` | `music_on_hold` |
  | `perminute_minute`, `perminute_monthly`, `perminute_setup` | `per_minute_minute`, `per_minute_monthly`, `per_minute_setup` |
  | `portid`, `portout` | `port_id`, `port_out` |
  | `ratecenter`, `ratecenters` | `rate_center`, `rate_centers` |
  | `reseller_chargesetup`, `reseller_nextbilling` | `reseller_charge_setup`, `reseller_next_billing` |
  | `ring_inuse` | `ring_in_use` |
  | `sms_sipaccount`, `sms_sipaccount_enabled` | `sms_sip_account`, `sms_sip_account_enabled` |
  | `starthour`, `startminute`, `endhour`, `endminute`, `weekdaystart`, `weekdayend` | `start_hour`, `start_minute`, `end_hour`, `end_minute`, `weekday_start`, `weekday_end` |
  | `stationid`, `uniqueid` | `station_id`, `unique_id` |
  | `subaccount` | `sub_account` |
  | `tf_type`, `tfcarrier` | `toll_free_type`, `toll_free_carrier` |
  | `thankyou_for_your_patience` | `thank_you_for_your_patience` |
  | `timecondition` | `time_condition` |
  | `useragent` | `user_agent` |
  | `voicemailsetup`, `voicemailsetups` | `voicemail_setup`, `voicemail_setups` |
  | `zip` | `zip_code` |

- **Breaking**: `GetDIDvPRIParams::vpri` and `GetBackOrdersParams::id` are
  `Option<u64>` instead of `Option<String>`, like the vPRI and back order ids
  every other request takes and every response reports.
  `GetDIDvPRIParams::new` takes the id as `u64`.

### Fixed

- Re-extracting `tools/api-responses.json` and `tools/api-statuses.json` from
  the docs no longer undoes corrections. The response shapes of eight methods
  (`getTerminationRates`, `e911AddressTypes`, `getLNPListStatus`,
  `getReportEstimatedHoldTime`, `getVoicemailMessages`, and the `callerid` of
  `getCallerIDFiltering`, `getPhonebook` and `getFaxMessages`) and five
  status codes the docs omit (`no_emailtofax`, `no_folder`,
  `no_phonebook_group`, `no_transactions`, `no_vpri`) had been edited into the
  extracted files, so a refresh dropped them and typed responses went back to
  shapes voip.ms does not send. They are in
  `tools/api-response-overrides.json` now, the new `undocumented_statuses`
  section holding the status codes. Each extract records a digest of its
  output, and `cargo xtask gen` fails on a file edited after its extract. A
  patch carries a `sample` along with its type, so the corrected shapes keep
  values voip.ms sends (`John Doe <5551234567>`, not `5551234567`), and
  `getFaxNumbersInfo`'s `did` is patched to `string` again even though its
  Rust type comes from the field-name table; a patch without a sample, or
  one that sets the type the extract already has, fails `gen`. The
  generated code is unchanged except that the five undocumented `ApiStatus`
  variants follow the documented ones.
- The routing-string format (`header:record_id`, its headers, the `sys`
  options and examples) is documented on the first routing field of every
  request that takes one, and the request's other routing fields refer to it.
  It had been attached to `test` on the DID and toll-free order requests,
  to `voicemail_threshold` on `SetDIDInfoParams` and to the last failover on
  `SetQueueParams`, and was cut short on `SetDIDRoutingParams`. The same fix
  moves the `members` grammar from `SetRingGroupParams::language` to
  `members`, and the per-member note from `SetCallHuntingParams::press` to
  `ring_time` and `press`.
- A `bool` flag's doc no longer names voip.ms's wire values (`(Boolean: 1/0)`,
  `(Values: 'yes'/'no')`) and gives its default as `true` / `false`.
- `AddLNPPortParams`' `is_mobile`, `location_type` and `notes` docs no longer
  start with a dash, and `SetSubAccountParams::ip_restriction` is documented
  as accepting the same values as `CreateSubAccountParams::ip_restriction`.
- The corrected request-field docs are also written to `tools/param-docs.json`
  in the repository, keyed by wire method and wire field, for tools that read
  descriptions from JSON rather than rustdoc. Each entry carries the text and
  whether a caller must set the field.

## [0.17.0] - 2026-10-16

### Added

- `ApiStatus::is_success()`, true for `Success` and the new `SuccessTest`.

### Changed

- **Breaking**: `SetEmailToFAXResponse` gains `id`, the id of the
  configuration a `setEmailToFax` created or updated, which voip.ms returns and
  the docs do not list. A struct literal or exhaustive destructure of
  `SetEmailToFAXResponse` stops compiling.

### Fixed

- A call made with `test` set no longer fails. voip.ms answers it
  `success_test` (checked, nothing saved), which the crate reported as
  `Error::Api(ApiStatus::Unknown("success_test"))`; it is now a success.
  `ApiStatus::from_wire("success_test")` is `ApiStatus::SuccessTest` rather
  than `Unknown`, and a typed response's `status` reports it. Measured on a live
  account: only `test=1`, which the crate sends, is a dry run; `test=true` is
  ignored and the call takes effect.
- **Breaking**: `pin` on `SetDISAParams`, `SetConferenceMemberParams`,
  `GetDISAsResponseDISA` and `GetConferenceMembersResponseMember`, and
  `port_out_pin` on `SetDIDInfoParams` and `GetDIDsInfoResponseDID`, are
  `Option<String>` instead of `Option<u64>`. A number cannot carry a leading
  zero: voip.ms stores a DISA PIN of `0123` and refuses `123`, because a DISA
  PIN must be exactly four digits. `SetDISAParams::new` takes the PIN as
  `impl Into<String>`.

## [0.16.0] - 2026-10-15

### Added

- `Client::with_timeout(timeout)`: a copy of the client whose every request,
  typed or raw, over GET or multipart POST, must finish within `timeout`. A
  request that runs out of time is `Error::Http` and `transport()` answers
  `TransportFailure::Timeout`, which a caller's own `tokio::time::timeout`
  around the call cannot give. The limit replaces the `reqwest::Client`'s
  total timeout rather than capping it, so a longer one outlasts it.
- `GetRecordingFileResponse::audio_in(envelope)` answers whether a raw
  `getRecordingFile` envelope carries audio: the first non-blank `data`,
  borrowed from the envelope, so checking a recording no longer copies its
  base64. It reads `recordings` the way `GetRecordingFileResponse` does (one
  recording or a list) and, for an envelope the raw call returns, is an error
  exactly when deserializing into that type is.

### Fixed

- A raw call can send a numeric `serde_json::Value` when serde_json's
  `arbitrary_precision` feature is on. Any crate in the build can turn the
  feature on (rust_decimal's `serde-with-arbitrary-precision` does), and every
  `call_raw` with a `json!` number then failed with
  `ParamsError::Unencodable` before anything was sent. The number is sent as
  the text serde_json holds for it, so `1.50` goes out as `1.50`.
- **Breaking**: the e911 postal code is sent as `zip_code`, the name the docs
  and voip.ms's own PHP client use, instead of the WSDL's `zip`. The field on
  `E911ProvisionParams`, `E911ProvisionManuallyParams`, `E911UpdateParams` and
  `E911ValidateParams` is renamed from `zip` to `zip_code` to match.
- **Breaking**: `GetLNPAttachParams` gains `portid`, which the docs mark
  required and the PHP client sends but the WSDL omits, so the typed
  `get_lnp_attach` could not send it. `GetLNPAttachParams::new` takes
  `(portid, attachid)`, in that order: both are `u64`, so a call migrated from
  `new(attachid)` that appends `portid` instead of prepending it still
  compiles and asks for the wrong attachment.

## [0.15.0] - 2026-09-23

### Added

- `TimezoneOffset::for_query(zone, from, to)`, the `timezone` number the six
  record-listing methods send: `for_window` of `zone` (UTC when `None`) at
  `from`, or at `to` when there is no `from`; `UTC` when there is neither zone
  nor date; `MissingQueryDate` for a zone with no date. The typed methods call
  it, so a `call_raw` caller that uses it sends the same number.

### Fixed

- An unparseable `to` on `get_sms`, `get_mms`, `get_reseller_sms` and
  `get_reseller_mms` is `Error::InvalidParams` when `from` is a valid date too.
  0.14.0 checked `to` only when `from` was absent, and sent it to VoIP.ms
  otherwise.

## [0.14.0] - 2026-09-23

### Fixed

- **Breaking**: the six record-listing methods (`get_cdr`, `get_reseller_cdr`,
  `get_sms`, `get_mms`, `get_reseller_sms`, `get_reseller_mms`) reported every
  timestamp recorded during DST an hour late. VoIP.ms records its timestamps
  as Eastern wall clocks (observing DST) and reports each one shifted by
  `timezone + 5` hours, as if Eastern were always UTC-5, so the number sent is
  a UTC offset only in winter. 0.13 attached it as one: a call placed at
  16:28:34 UTC on 2026-09-23 came back as `17:28:34+00:00`. The typed methods
  now undo the shift for the number sent and resolve each row in `SERVER_ZONE`,
  so the same call reads `12:28:34-04:00`, whatever `timezone` was asked for.
  - The field type is `Option<Reported<WallClock>>`, not
    `Option<Reported<DateTime<FixedOffset>>>`. A row in the hour Eastern repeats
    when clocks fall back cannot be resolved, and comes back `WallClock::Bare`
    holding its Eastern wall clock instead of being guessed at.
  - A zoned value carries the Eastern offset (`-04:00` / `-05:00`), not the
    offset of the zone requested. Convert with `with_timezone` for display.
  - `timezone` now chooses whose days `date_from` / `date_to` mean, and still
    defaults to UTC. The number sent is `TimezoneOffset::for_window` of the
    zone at the start date, or the end date when there is no start: during
    Eastern DST, UTC days are sent as `-1`, since `0` would match UTC+01:00
    days.
  - `attach_offset` takes the `TimezoneOffset` that was sent instead of a
    `FixedOffset`. It writes an unresolvable row as its Eastern wall clock
    followed by the zone name (`2026-11-01 01:30:00 America/Toronto`), the
    same form `attach_zone` writes.
  - A record-listing value that is a `YYYY-MM-DD HH:MM:SS` wall clock with no
    offset still fails to deserialize, as in 0.13, since it means
    `attach_offset` was skipped: it is a shifted wall clock that names neither
    the server's zone nor the caller's. Text that is not a wall clock at all
    degrades to `Reported::Unreadable`, as any response date does.
  - Measured against the live API with that call (whose recording id embeds its
    Unix time) at `timezone` `-12`, `-5`, `-4`, `0`, `5.5` and `13`. Fractional
    numbers are honored. Two things were not measured: the reseller SMS/MMS
    pair, as the test account has no reseller client, and the winter behavior,
    as every record and read was made during DST. That `timezone=0` reports UTC
    outside DST is inferred from the same fixed shift.
- `attach_offset` trims a padded value before qualifying it. A value such as
  `" 2026-09-16 15:14:35 "` could come out as `" 2026-09-16 15:14:35 -04:00"`,
  which does not parse.

### Added

- `SERVER_ZONE` (`America/Toronto`), the zone VoIP.ms records timestamps in.
  Measured with an independent reference instant during DST for each method
  below: every one reported the Eastern wall clock at UTC-04:00.
- Six more response timestamps are qualified in `SERVER_ZONE` by their typed
  methods: `getRegistrationStatus` `register_next`, `getCallRecordings` and
  `getCallRecording` `datetime`, `getDIDsInfo` `order_date`, `getFaxMessages`
  `date` and `getMediaMMS` `date`. Each was measured against, respectively, a
  SIP registration, a call and its recording, a DID order, a fax and an MMS,
  each made for the purpose and undone where it could be (the DID and the fax
  number were canceled).
- `Client::get_voicemail_messages_in_zone(params, zone)` qualifies each
  message's `date` with the UTC offset `zone` was at when the message arrived.
  VoIP.ms renders `date` in the mailbox's current `timezone` setting and names
  neither the zone nor an offset. Pass the mailbox's zone (`getVoicemails`'
  `timezone`) and every row resolves, including rows that arrived under an
  earlier setting, because VoIP.ms renders the stored instant afresh on each
  read. The call is still one request; the crate does not look the zone up.
- `attach_zone` and `zone_timestamps`, the raw-envelope equivalent for a named
  zone. `zone_timestamps(method)` returns a `ZoneTimestamps` naming the paths
  and a `TimestampZone`: `Server` (`.zone()` is `SERVER_ZONE`) or `Supplied`
  (the mailbox's zone, which the caller holds). It is emitted by the codegen,
  like `offset_timestamps`.
- `WallClock`: `Zoned(DateTime<FixedOffset>)` or `Bare(NaiveDateTime)`, with
  `.local()` for the wall clock either way and `.zoned()` for the instant. Two
  values are equal only when they report the same wall clock with the same
  offset. Its `Display` writes the wire spelling, with the offset appended when
  it has one, and a named-zone field reads either form back as the same value.
  A record-listing field does not read a bare one back, since it refuses a wall
  clock with no offset.
- `TimezoneOffset::for_window(tz, date)`, the number whose shifted days are
  `tz`'s days at `date`. `TimezoneOffset::at` still returns the zone's plain UTC
  offset.
- `GetVoicemailMessagesParams::date_from` / `date_to` document how VoIP.ms
  matches the window. Measured against the live API, it is not the mailbox's
  zone: with a mailbox set to `Europe/Berlin`, a message reported as
  `2026-08-25 03:25:11` matches `2026-08-24`. It is Eastern days; whether they
  observe DST was not measured.

### Changed

- **Breaking**: the response timestamps above, `getVoicemailMessages`' `date`
  included, are `Option<Reported<WallClock>>` instead of
  `Option<Reported<NaiveDateTime>>`. A bare wall clock reads as
  `WallClock::Bare` and a qualified one as `WallClock::Zoned`, so an
  unqualified raw envelope of these methods still deserializes. Text that
  parses as neither is still `Reported::Unreadable`.
- **Breaking**: a record-listing request whose `timezone` zone needs a number
  outside `-12..=13` for its days is `Error::InvalidParams` before anything is
  sent, instead of going out with a window an hour off. During Eastern DST that
  is a UTC-12 zone (`Etc/GMT+12`), which 0.13 sent as `-12`; `Pacific/Kiritimati`
  (+14), which 0.13 always refused, now works during Eastern DST.
- **Breaking**: an unparseable `from` / `to` on `getSMS` / `getMMS` and their
  reseller pair is `Error::InvalidParams` whether or not a zone is named, as
  the new `ParamsError::InvalidDate { param, value }`, which names the param.
  0.13 sent it anyway when no zone was named, and reported it as a timezone
  error when one was.
- **Breaking**: `TimezoneOffsetError::MissingStartDate` is `MissingQueryDate`,
  since either date can now anchor the window, and `InvalidStartDate` is gone
  in favor of `ParamsError::InvalidDate`.
- **Breaking**: `TimezoneOffset::to_fixed_offset` is removed. Attaching the
  number sent as an offset is the error this release fixes, and a 0.13 raw
  caller doing it by hand now fails to compile instead of being an hour off.
  `TimezoneOffset`'s `Display` renders the number as the wire carries it (`-5`,
  `4.50`) instead of a `UTC-05:00` label.
- Three response timestamps stay `NaiveDateTime`, unmeasured:
  `getBackOrders` `order_date` (a back order cannot be canceled through the
  API), `getLNPDetails` `date` (a port request is a real carrier filing) and
  `getConferenceRecordings` `date` (conference recording cannot be enabled
  through the API).
- The docs no longer describe an "account's configured zone". There is no such
  setting: the portal's account pages have no zone field, `getCDR` answers
  `invalid_timezone` when `timezone` is omitted, and `getSMS` / `getMMS` treat
  an omitted one as `-5`.

### Upgrading

Code reading a record-listing or server-zone timestamp gets a `WallClock` from
`.get()`. Call `.zoned()` for the instant (`None` only for the repeated hour),
or `.local()` for the wall clock in the zone it was resolved in (Eastern, for a
record-listing or server-zone value). Record-listing instants now carry the
Eastern offset, so code that relied on them being in the requested zone should
convert with `with_timezone`. A raw caller of a record-listing method passes the
`TimezoneOffset` it sent to `attach_offset`; `to_fixed_offset()` no longer
exists. Code reading a voicemail message's `date` calls
`get_voicemail_messages_in_zone` with the mailbox's zone to get an instant.

## [0.13.0] - 2026-09-22

### Fixed

- The four methods that take a base64-encoded file are sent as a
  `multipart/form-data` POST instead of a GET, which is what makes them usable
  at all: `set_recording`, `send_fax_message`, `send_mms` (`media2`), and
  `add_lnp_file`. VoIP.ms's front end caps the request line at 8190 bytes, so a
  GET left roughly 8 kB for the whole parameter set -- about a third of a
  second of 8 kHz mono audio for `set_recording`, against 60,428 base64
  characters for a 2.8 second greeting. `add_lnp_file` is documented "Only
  accepted through POST request" and could not work over GET at any size.
  - Every other method is still a GET. The transport is decided per method from
    the presence of a base64 file parameter, so no call site changes and the
    218 methods that can stay observable in a log or proxy do.
  - `Client::call`, `call_raw`, and `call_raw_unchecked` make the same choice
    from the wire name they are given, so a caller dispatching by name gets
    the POST for those four methods without asking for it.
  - The POST is `multipart/form-data` specifically.
    `application/x-www-form-urlencoded` reaches a SOAP handler on `rest.php`
    and comes back as an XML fault, which is what makes the API look GET-only
    on a first test.
  - A multipart call carries the credentials as form fields, so for those four
    methods the API password no longer appears in the request URL.
  - Both transports render the parameters through one serializer, so a value is
    written the same way as a form field as in a query string. The crate's own
    tests assert that rendering against `serde_urlencoded`, which is what the
    query string applies.
- **Breaking**: every response date is `Option<Reported<T>>` -- 19 fields across
  `getDIDsInfo`, `getSubAccounts`, `getFAXMessages`, `getVoicemailMessages`,
  `getRegistrationStatus`, `getCharges`, `getDeposits`, `getLNPDetails`,
  `getLNPNotes`, `getBackOrders`, `getVPRIs`, `getMediaMMS`, `getCallRecording`,
  `getCallRecordings`, `getConferenceRecordings` and `getFAXNumbersInfo`. A
  strict `chrono` deserializer turns one unexpected date into a lost envelope:
  the whole response errors and the caller loses every record beside the
  offending one. `Reported::Unreadable` keeps the text instead, so an unreadable
  date costs its own field and nothing else.
  - Keeping the text rather than answering `None` is deliberate. `None` would
    discard a value the caller could still use and would be indistinguishable
    from the field being absent, which would also blind the live drift harness
    to the very class of surprise it exists to catch.
  - Read one with `.get()` (or `.value()` / `.into_value()`), and reach what
    could not be read with `.unreadable()`.
  - The zero-date placeholder reads as `None` in either spelling. A date field
    can receive `0000-00-00 00:00:00` and a datetime field a bare `0000-00-00`,
    and each reader used to fold only its own spelling and fail the envelope on
    the other.
  - Params are unchanged. They are written, never received, so they keep the
    bare `chrono::NaiveDate` / `NaiveDateTime`.
  - The six record-listing timestamps are `Option<Reported<DateTime<FixedOffset>>>`
    as well, and still refuse a value that carries no offset rather than reading
    it as UTC. The offset is now checked separately from the parse, so only the
    missing offset -- a broken contract -- fails the envelope, while a malformed
    qualified timestamp degrades like any other value. These are the API's
    longest responses, so failing one costs the most rows.
- **Breaking**: a named-zone response field reads a bare number or bool as its
  text, landing in `TimezoneName::Unrecognized`, where it used to fail the
  envelope. A list or an object is still rejected: that is a shape, not a
  spelling. `deserialize_opt_date` and `deserialize_opt_datetime` are gone --
  every response date routes through the `Reported` pair, and nothing called
  them.
- **Breaking**: `GetTransactionHistoryResponseTransaction::date` is
  `Option<TransactionDate>` instead of `Option<chrono::NaiveDateTime>`. The row
  that aggregates communication charges over the requested window reports that
  window -- `2026-08-01 to 2026-08-31` -- in place of a timestamp, and a strict
  datetime failed the whole envelope on it, so a caller whose range covered any
  billed calls got an error instead of the transactions beside it.
  `TransactionDate` reads a timestamp (`At`), a bare date (`On`), or a range
  (`Period`), and keeps anything else verbatim in `Unrecognized`, so the next
  surprise in that field cannot cost a response.
  - The docs' Output block shows only a timestamp, so the extractor had nothing
    else to infer from. The type is assigned per struct in
    `TRANSACTION_DATE_RESPONSE_PATHS`, since `date` elsewhere is a point in time
    and never a range.
  - `getCharges` and `getDeposits` do *not* get this type; their `date` is a
    plain `Reported<chrono::NaiveDate>` like every other response date. They are
    the same ledger kept for a reseller client, but neither takes a date range,
    so neither has a window to aggregate over and neither can report one.
- `TransportFailure::never_reached_upstream()` answers `false` for HTTP 408,
  where every other 4xx still answers `true`. The method claims the request
  *provably* never reached VoIP.ms, and 408 does not prove that: RFC 9110
  §15.5.9 defines it as the origin giving up on an incomplete request, which
  would be safe, but intermediaries widely return it for a slow *response*,
  where VoIP.ms may have acted and the reply been lost. A consumer gating an
  agent's retry advice on this told it that a 408 on a destructive,
  irreversible call had changed nothing, which invites a double order.
  `retry_outlook()` is unchanged -- 408 stays `AfterWaiting`, since "not now"
  is still the right reading of it.
- `cargo xtask check-flags` recognizes the `(Boolean: 1/0)` spelling the docs
  use alongside `1 = Enable / 0 = Disable`. The bare form names no value, so
  the `1=`/`0=` rule could not see it, and the audit reported "ok" while `cnam`,
  `sip_traffic`, and `setMusicOnHold`'s `volume` stayed integers.
- `cargo xtask gen` fails rather than warns when the Rust it emits does not
  parse or `rustfmt` rejects it, and writes nothing in that case. A missing
  `rustfmt` is still only a warning. Neither check reads inside a macro body, so
  an emitted `matches!` arm list that can be empty still needs its own branch;
  CI regenerates and compiles the result, which is the check that does.
- CI regenerates `src/generated.rs`, `livetest/src/response_fields.rs`, and
  `livetest/src/wire_methods.rs` and fails on a difference. A generator change
  that altered the emitted surface used to reach `main` and be found by whoever
  next ran `cargo xtask gen`, as a diff they did not make. CI also builds the
  workspace docs with `RUSTDOCFLAGS="-D warnings"`, since `build` and `clippy`
  never run rustdoc and a broken intra-doc link shipped green.
- The README's snippets compile. They named `SendSmsParams` (the type is
  `SendSMSParams`), pinned `voip-ms = "0.3"`, and claimed every `*Params` and
  `*Response` field is `Option<T>`, which stopped being true in 0.6.0. They are
  now compiled as doctests, so a call site shown there cannot drift from the
  surface again.

### Added

- `Reported<T>`: what VoIP.ms reported for a response date -- `Parsed(T)`, or
  `Unreadable(String)` holding the text when it does not parse. `value()`,
  `into_value()`, `get()` (for the `Copy` types these fields hold) and
  `unreadable()` read one without a `match`; `Display` renders either side.
- `TransactionDate`: the type `GetTransactionHistoryResponseTransaction::date`
  now holds. Four variants -- `At` (a timestamp), `On` (a date with no time of
  day), `Period { from, to }` (the window an aggregate row totals over) and
  `Unrecognized` (anything else, verbatim) -- with `at()`, `date()` and
  `period()` to read one without a `match`, plus `Display` and `FromStr` in the
  wire spelling and `Deserialize` for reading one out of a raw envelope.
  Parsing cannot fail, so a value this crate does not understand costs its own
  field and nothing else.
- `Client::call_multipart_raw`: a `multipart/form-data` POST for an upload
  method this crate hasn't been regenerated for. `Client::call_raw` chooses the
  transport from the generated table, where a method the crate has never seen
  is absent and so goes out as a GET; this is the one call that takes the
  transport from its caller. Same status handling as `call_raw`, including an
  empty-collection status. `Client::call_multipart_raw_unchecked` pairs with
  `call_raw_unchecked` under the `unchecked-raw` feature.
- `requires_multipart(method)`: whether a wire method has to be a POST.
  `Client::call`, `call_raw`, and `call_raw_unchecked` apply it to the wire
  name they are given; it is public for a caller that needs the answer without
  making the call.
- `ParamsError::Unencodable`, for parameters that have no wire-field rendering:
  a nested structure, or a value serde reports as something other than a scalar.
- `attach_offset` completes the bare wall clocks in a record-listing envelope
  with the offset the request carried, the step the typed methods take before
  deserializing. Public because a `call_raw` caller needs it too: the raw
  envelope still reports its timestamps without the offset. It takes a
  `*`-wildcard path (`/cdr/*/date`).
- `offset_timestamps(method)`: the paths `attach_offset` needs for a
  record-listing method, answered from its wire name, and `None` for any other
  name. A caller dispatching through `Client::call_raw` completes the envelope
  with `attach_offset` without spelling the paths out. It is emitted by the same
  codegen pass that types the fields, so the two cannot drift. `call_raw`
  itself still returns the timestamps as VoIP.ms sent them, and a method the
  lookup answers `Some` for must be sent an explicit `timezone`: omitting it
  selects the account's configured zone, which no API call reports.
- `TimezoneOffset::UTC` and `TimezoneOffset::to_fixed_offset`. A zone off the
  hour keeps its fraction through both (`Asia/Kolkata` sends `5.50` and its
  timestamps come back qualified `+05:30`).
- Every generated `*Params` and `*Response` struct derives `PartialEq` and
  `Eq`, so a test can compare a whole response and a consumer can dedupe or
  diff records without writing them out field by field.
- `NoParams`, the parameters of a method that takes none. Public so a caller
  reaching one of the eight parameterless methods by wire name through
  `Client::call_raw` has something to serialize.
- A `new` constructor on each `*Params` struct with between one and six fields
  the docs mark `(required)`, taking exactly those. Every field stays `Option`
  and struct-update syntax still works; the constructor only spares a caller
  from reading the API docs to learn which fields the method needs. Structs
  with more required fields than that (`AddLNPPortParams` has 12) get none: an
  unlabeled argument list that long reads worse than the struct literal. The
  offset ops' `timezone` is excluded -- the docs mark it required and the crate
  defaults it to UTC.
- An `examples/call_raw.rs` that calls any wire method by name with
  `key=value` parameters and prints the envelope. The typed methods answer what
  a value *is*; this answers what VoIP.ms actually sent, which is what settles a
  field whose documentation and response sample disagree. It sends the call
  through `Client::call_raw`, so the transport is the method's, and
  prints a non-`success` status rather than raising it, so an error envelope
  reads as easily as a successful one.
- `Client::api_username()`, so a consumer holding several clients (a reseller
  plus its sub-accounts) can label a log line from the client rather than
  carrying the username beside it. `Debug` already printed it.
- `FromStr` on `ApiStatus` and on every generated wire enum, infallible because
  each has an `Unknown` catch-all. `ApiStatus` also gained a `Success` variant:
  a typed response's `status` reports it, and it was previously the one status
  that landed in `Unknown`.
- `Seconds::as_u64`, `WaitTime::as_u64`, and `MaxMembers::as_u64`: the count,
  or `None` for the unbounded sentinel, so reading it does not need a match.
- `serde` is re-exported from the crate root. AGENTS.md and the 0.3.0 entry
  both said it already was; it was not.
- `cargo xtask check-types` reports a field a method family types one way to
  read and another way to write. It parses the emitted surface, so it describes
  what shipped rather than what the inputs say. It reports nothing today:
  every pair it found is corrected below, and the three meant to differ carry
  their reason in its `DELIBERATE` list.
- The live harness diffs every raw response against the key paths the typed
  surface models, and reports an `unmodeled` outcome for a key no `*Response`
  field claims. The existing raw-vs-typed probe could never have found `ip` and
  `useragent`: it fires only when a typed read *fails*, and an unknown key
  deserializes away without failing anything. `cargo xtask gen` emits the
  modeled paths into `livetest/src/response_fields.rs` alongside the structs and
  from the same shapes (`cargo xtask dump-fields` rebuilds that file alone), and
  the report prints the `additions` entry to paste. `getCDR` also moved to probe
  depth, so a read-only run sees a populated record -- the only place the
  per-record fields are visible at all.
- The live harness reports a `degraded` outcome for a response value the typed
  surface read into a catch-all variant (`Unreadable`, `Unrecognized`,
  `Unknown`) rather than failing on. That tolerance otherwise hides from the raw-vs-typed
  probe the very spelling change that probe exists to catch. The values the
  crate reads that way by design, such as legacy zone names, are listed in
  `EXPECTED_DEGRADED`, so only a new one fails a run.
- The response overrides gained an `additions` section, which appends a scalar
  field to an extracted shape (`{ "path": "cdr[].ip", "type": "string" }`). A
  docs-driven extractor cannot see an undocumented field by construction, and
  the alternative -- replacing the whole method's shape by hand -- would freeze
  it against later doc updates. Declaring a field the docs later pick up fails
  the codegen, so the stale entry gets deleted.

### Changed

- `reqwest`'s `multipart` feature is enabled. Feature selection is additive, so
  a consumer that names its own `reqwest` features keeps them and gains
  `multipart` -- and the dependencies it brings -- along with them.
- Parameters that cannot be rendered as fields fail as
  `Error::InvalidParams(ParamsError::Unencodable)` naming the parameter, on both
  transports. They previously surfaced as `Error::Http` wrapping the encoder's
  error, which reads as a transport failure for a request that was never sent.
- `Error::Api`'s `Display` renders the documented meaning beside the code:
  `API status: did_in_use (DID Number is already in use)`. An undocumented code
  still renders alone. `ApiStatus`'s own `Display` is unchanged.
- `src/generated.rs` carries `#![allow(clippy::upper_case_acronyms)]`. The type
  names keep VoIP.ms's acronym casing (`GetDIDsInfoParams`, `SendSMSResponse`),
  which is deliberate but departs from C-CASE, so clippy reported this crate's
  types against a consumer's own build.
- **Breaking**: the six record-listing methods report their timestamps with the
  UTC offset the call asked for. `GetCDRResponseCDR::date`,
  `GetResellerCDRResponseCDR::date`, `GetSMSResponseSMS::date`,
  `GetMMSResponseSMS::date`, `GetResellerSMSResponseSMS::date`, and
  `GetResellerMMSResponseSMS::date` are now
  `Option<chrono::DateTime<chrono::FixedOffset>>` instead of
  `Option<chrono::NaiveDateTime>`. The crate already computed the offset VoIP.ms
  would apply and then dropped it, so a caller who passed a `timezone` got back
  a wall clock with no way to recover the zone. A consumer read one as UTC and
  reported a time that had already passed.
  - The type is a fixed offset, not a zone. VoIP.ms takes one number for the
    whole range, so a range straddling a DST transition comes back at the
    pre-transition offset throughout; a `DateTime<Tz>` would shift the far side
    by an offset the server never applied.
- **Breaking**: those methods send an explicit `timezone` on every call,
  defaulting to `TimezoneOffset::UTC` when the caller names no zone. Omitting it
  selects the account's configured zone, which nothing in the API reports -- a
  timestamp returned in it could only be guessed at. A caller who relied on the
  account default now gets UTC and should pass the zone it was set to.
- **Breaking**: `GetCDRResponseCDR` carries the `ip` and `useragent` fields as
  `Option<String>`. The struct is generated without `#[non_exhaustive]` and all
  its fields are public, so a downstream struct literal or an exhaustive
  destructure without `..` stops compiling.
  `getCDR` returns both on the wire, but the docs' Output
  block does not list them, so the extractor could not see them and they were
  discarded during deserialization. A live check identified them: `ip` is the
  originating client's public address and `useragent` its SIP User-Agent. Two
  SIP clients calling from one sub-account within the same minute reported
  distinct agents and a shared public address, so the pair describes the client,
  not the account.
  - An outbound call from a registered client carries both whether it connects
    or not: a 19-second billed call and a 0-second failure reported the same
    pair. They remain best-effort, though -- an inbound row, an internal echo
    test, and two outbound attempts the record cannot be told apart from ones
    that populated carried neither. An empty scalar folds to `None`, and a
    consumer cannot read an empty `ip` as "no device placed this call".
  - The observed `useragent` arrived truncated mid-token, so the value is not
    necessarily a complete User-Agent. That, and an address voip.ms is equally
    free to clip, is why both stay `String` rather than `IpAddr` or a parsed
    agent: a strict parse would fail the whole response.
- **Breaking**: `status` on every `*Response` is `ApiStatus` rather than
  `Option<String>`. By the time a typed call returns, the crate has already
  parsed the status and decided whether it is `success` or an empty-collection
  code, so handing back the raw string made the caller parse it again. The
  field is required, not optional: a response missing `status` is already an
  `Error::InvalidResponse` before deserialization. A record's own `status` (a
  fax's, a port's, an e911 record's) is unrelated and keeps its string type.
- **Breaking**: `ApiStatus::is_empty()` is `ApiStatus::is_empty_collection()`.
  On an enum, `is_empty` reads as "this status is blank", and it shadowed the
  `is_empty` a `Vec<ApiStatus>` has. The meaning is unchanged: the code says
  the requested collection has no entries.
- **Breaking**: every field a method family typed one way to read and another
  way to write now shares one type. The response side was
  inferred from the docs' sample output and the param side declared by the
  WSDL, and each side was internally consistent, so nothing caught the
  disagreement; a caller who listed a record and then updated it converted
  each field by hand. `cargo xtask check-types` is the tripwire from here on.
  - **Record ids become `u64`** on the write side, matching what every
    response already reported: `callback`, `call_hunting`, `client`,
    `conference`, `disa`, `filtering`, `forwarding`, `group`, `ivr`,
    `mailbox`, `member`, `phonebook`, `queue`, `recording`, `ring_group`,
    `sipuri`, `timecondition`, `voicemail`, plus `canada_routing`,
    `internal_dialtime`, `internal_extension`, `internal_voicemail`,
    `priority_weight`, `reseller_client`, `reseller_package`, the four
    recording slots (`agent_announcement`, `caller_announcement`,
    `voice_announcement`, `unavailable_message_recording`), and
    `setConference`'s 20 `sound_*` prompts. `reseller_nextbilling` becomes
    `Option<chrono::NaiveDate>`.
    - The recording slots are `u64` although some are documented as a code
      *or* the word `none`. Confirmed against the live API on a ring group:
      `none` and `0` are interchangeable going in, and the read side reports
      `0` either way, so `Some(0)` clears the slot and nothing is lost.
  - **Identifiers an all-digit doc sample made look numeric become `String`**
    on the read side: `zip`, `password`, `security_code`, `dtmf_digits`, and
    `callerid_prefix`. Each lost information as a number -- a US ZIP of
    `02134`, a voicemail PIN of `0123`, a dial string carrying `*` or `#`, and
    the `MIA [555]` prefix `getDIDsInfo` actually reports. The same sample
    artifact made four fax/e-mail `id` fields strings where their own params
    are integers; those become `u64` (`getEmailToFax`, `getFaxFolders`,
    `getFaxMessages`, `getFaxNumbersInfo`).
  - `cnam` and `sip_traffic` are documented `(Boolean: 1/0)` and were spread
    across `Option<u64>` and `Option<String>` on ten param structs that did not
    agree with each other. `Some(1)` becomes `Some(true)`; the `1`/`0` wire form
    comes from the serializer, as it does for every other flag.
  - `setForwarding`'s `pause` is `Option<rust_decimal::Decimal>`: it is
    documented "0 to 10 in increments of 0.5", which the previous `String`
    obscured and a `u64` could not hold.
  - `setQueue`'s `maximum_callers` is `Option<WaitTime>`, documented "1 to 60
    or 'unlimited'" -- the count or the sentinel, the same shape
    `maximum_wait_time` already had.
  - `report_hold_time_agent` is `Option<EstimatedHoldTimeAnnounce>` on both
    sides. Its `yes` sample made the extractor read it as a boolean, but
    `getReportEstimatedHoldTime` also offers `once`, which a `bool` drops.
  - `setMusicOnHold`'s `volume` is `Option<bool>`, the `1`/`0` quiet toggle the
    docs describe. `getMusicOnHold`'s same-named field stays `String` and is
    *not* that flag: it reports the rendition the toggle produced (`mp3` or
    `quietmp3`), which a live read settled -- the docs' `mp3` sample looked
    like a misaligned column and is not.
  - Three fields are deliberately left divergent, each recorded with its
    reason: `client` on `getClients` and `getDIDsInfo` (documented to accept an
    e-mail address or a sub-account name as well as the id), `recording` on the
    call-hunting pair (whose response reports the system name `default`), and
    `volume` above.
- **Breaking**: the 25 fields named `r#type` have descriptive names. The
  DID and toll-free searches take `search_type`, `searchVanity` takes
  `vanity_type`, the SMS and MMS params and responses take `direction` (as do
  `getCallRecording` and `getCallRecordings`), a porting attachment's is
  `file_type`, `getTransactionHistory`'s is `transaction_type`,
  `getDIDCountries`'s is `international_type`, and the five reference-data
  lookups take `code`. The wire name is unchanged.
- **Breaking**: the eight methods the WSDL declares no parameters for take no
  argument: `get_call_accounts`, `get_call_billing`, `get_ip`,
  `get_lnp_list_status`, `get_locations`, `get_provinces`, `get_states`, and
  `get_vpris`, each with its `*_raw` twin. Their empty `*Params` structs are
  gone. Should one grow a parameter upstream, the method gains an argument,
  which the generator makes visible as the breaking change it is.
- **Breaking**: `ClientBuilder::build()` returns `Client` rather than
  `Result<Client>`. Its only fallible step was parsing a string literal this
  crate owns, and a failure surfaced as `Error::InvalidResponse`, a variant
  about HTTP bodies. The default URL is parsed once into a `LazyLock`, and
  `Client::new` no longer documents a panic.
- **Breaking**: a type no longer carries a trait that nothing needs. A serde
  impl is a wire contract that has to stay correct, a `Default` manufactures
  a value, and a `Hash` or an ordering is a promise about what the type is
  for. A public type keeps `Debug`, plus `Clone`, `PartialEq` and `Eq` where
  it holds plain data, and `Copy` where it is a small value.
  - `Hash` is gone from `ApiStatus`, every generated wire enum, `Routing`,
    `Seconds`, `WaitTime`, `MaxMembers`, `TimezoneOffset`, `TimezoneName`,
    `TransportFailure`, and `RetryOutlook`. Nothing in the crate hashed one,
    and none is an obvious map key.
  - `TimezoneOffset` keeps `PartialOrd` and `Ord`: it is a number of hours,
    and its order is the numeric one.
  - `ApiStatus` no longer
    implements `Serialize`, `TimezoneName` no longer implements `Serialize`
    (nothing writes a zone name; only `getTimezones` and `getVoicemails`
    report one), and `TimezoneOffset` no longer implements `Deserialize` (it
    only ever goes out, on the private wire twin). A generated wire enum now
    carries only the direction a field reaches it through, so
    `CallPickupBehavior` reads, and `DialingMode`, `SearchType` and
    `VanityType` write.
  - That also retires the 19 `#[allow(dead_code)]` attributes the generator
    emitted to hide the readers nothing called. An `allow` covering generated
    code is the shape of the problem rather than a fix for it.
  - `Default` is gone from every `*Response` and from `ApiStatus`. A response
    is received, never built, and a defaulted one claimed `status: Success`
    over empty fields; `Success` was the default only because the derive
    needed one, which is not a reason. `*Params` keep `Default` -- the
    struct-update idiom is built on it -- and the per-field
    `#[serde(default)]` is unaffected, since it defaults the field's own type.
  - Each is additive to restore, so a consumer who needs one can ask.
- **Breaking**: `Error::InvalidParams` carries a `ParamsError` rather than a
  `TimezoneOffsetError`. The variant name was general and its payload
  specific, so the next parameter check had nowhere to go.
  `ParamsError::Timezone` holds the previous payload, and `?` converts through
  both hops, so the next kind of validation is additive.
- **Breaking**: `Client::call_at` is gone. It was `call`, a JSON-pointer lookup,
  and `serde_json::from_value`, and it put a second path syntax beside the
  `*`-wildcard paths `attach_offset` takes. The generated method returns the
  same data typed; for a method or a shape the crate does not model, take the
  subtree from `call_raw`'s envelope with `Value::pointer`.
- **Breaking**: `ApiStatus::as_str` is `ApiStatus::as_wire`, the name every
  generated wire enum already used for the same operation.
- **Breaking**: `ApiStatus` no longer implements `From<String>` or `From<&str>`.
  `ApiStatus::from_wire` and `FromStr` remain, which is also what every wire
  enum offers.
- **Breaking**: `TimezoneOffset` no longer implements `TryFrom<i64>` or
  `FromStr`, and `TimezoneOffsetError::NotNumeric`, which only `FromStr`
  returned, is gone. `TimezoneOffset::new` takes any `Into<Decimal>`, an `i64`
  included, so it is the one constructor.
- **Breaking**: the six `*_TIMESTAMPS` consts (`GET_CDR_TIMESTAMPS` and its
  siblings) are private. `offset_timestamps(method)` answers the same paths
  and is the one public route to them.

### Upgrading

The multipart change asks nothing of a call site: the four methods keep their
signatures and their `*Params` structs, and the transport is chosen inside
`Client`. A consumer that derives its own artifacts from this crate's method
surface -- a generated tool catalog, for instance -- should regenerate them,
since those four methods' doc comments now name their transport.

The timestamp change does ask something. Code reading `date` off any of the six
record-listing responses now holds a `DateTime<FixedOffset>`: call
`.naive_local()` for the previous wall-clock value, or keep the offset and drop
whatever local re-zoning stood in for it. Code that passed no `timezone` and
relied on the account's configured zone now receives UTC, and should pass the
zone that account is set to.

The rest is mechanical and the compiler finds all of it:

| Was | Is |
|---|---|
| `builder.build()?` | `builder.build()` |
| `status.is_empty()` | `status.is_empty_collection()` |
| `resp.status.as_deref() == Some("success")` | `resp.status == ApiStatus::Success` |
| `client.get_ip(&GetIPParams {})` | `client.get_ip()` |
| `SearchDIDsUSAParams { r#type, .. }` | `SearchDIDsUSAParams { search_type, .. }` |
| `GetSMSResponseSMS::r#type` | `GetSMSResponseSMS::direction` |
| `cnam: Some(1)` | `cnam: Some(true)` |
| `queue: Some("32208".into())` | `queue: Some(32208)` (and every other record id) |
| `pause: Some("1.5".into())` | `pause: Some(Decimal::from_str_exact("1.5")?)` |
| `maximum_callers: Some("10".into())` | `maximum_callers: Some(WaitTime::Value(10))` |
| `report_hold_time_agent: Some("yes".into())` | `report_hold_time_agent: Some(EstimatedHoldTimeAnnounce::Yes)` |
| `client.zip` as `u64` | `client.zip` as `String` (and `password`, `security_code`, `dtmf_digits`, `callerid_prefix`) |
| `did.next_billing` as `NaiveDate` (and every other response date) | `did.next_billing.as_ref().and_then(Reported::get)` for the same value |
| `transaction.date` as `NaiveDateTime` | `transaction.date.as_ref().and_then(TransactionDate::at)` for the same value |
| `sort_by_key(\|t\| t.date)` / `max_by_key` / `t.date > cutoff` | key on `t.date.as_ref().and_then(TransactionDate::date)` -- `at()` reports `None` for a date-only row as well as an aggregate one, so ordering by it silently collects both at one end |
| `Error::InvalidParams(e)` | `Error::InvalidParams(ParamsError::Timezone(e))`, and `ParamsError` is `#[non_exhaustive]`, so a `match` on it needs a wildcard arm |
| `HashMap<ApiStatus, V>` (or keyed by any type that lost `Hash`) | key on the wire text, `status.as_wire().to_owned()`, or ask for `Hash` back |
| `status.as_str()` | `status.as_wire()` |
| `ApiStatus::from("no_did")` | `ApiStatus::from_wire("no_did")` |
| `TimezoneOffset::try_from(-5)?` / `"-5".parse::<TimezoneOffset>()?` | `TimezoneOffset::new(-5)?` / `TimezoneOffset::new(Decimal::from_str_exact("-5")?)?` |
| `client.call_at("getDIDsInfo", &params, "/dids")` | `client.get_dids_info(&params).await?.dids`, or `client.call_raw(method, &params).await?.pointer("/dids")` for a shape the crate does not model |
| `voip_ms::GET_CDR_TIMESTAMPS` | `voip_ms::offset_timestamps("getCDR").unwrap()` |

## [0.12.2] - 2026-09-17

### Added

- `Error::transport()` classifies a failed request as a `TransportFailure`, and
  returns `None` for a failure that is not one. The classification and the two
  questions that hang off it are properties of HTTP and of the VoIP.ms API, not
  of any one consumer, and they were being re-derived per consumer -- including
  one hand-written copy that had already drifted.
  - `TransportFailure` is `Rejected(reqwest::StatusCode)`, `Timeout`, `Dns`,
    `Connect`, `Body`, or `Other`. `reqwest` is re-exported, so `StatusCode` in
    the public API costs callers no new dependency. Classification order is
    part of the contract: a status is read before the predicates, and `is_dns`
    before `is_connect`, since reqwest reports a resolution failure through the
    connect error that wraps it and both predicates answer true.
  - `TransportFailure::never_reached_upstream()` reports whether the request
    provably never reached VoIP.ms, so no account state can have changed. A 4xx
    counts -- the transport refused the request before VoIP.ms could act on it.
    A 5xx, a timeout, or an unreadable reply do not: VoIP.ms may have acted and
    the response been lost.
  - `TransportFailure::retry_outlook()` reports whether repeating the identical
    call is worth anything, as `RetryOutlook::Worthwhile`, `Futile`,
    `AfterWaiting`, or `Unknown`. This is a separate question from
    `never_reached_upstream()`: 429 and 408 are `AfterWaiting`, every other 4xx
    is `Futile`, and collapsing the two told one consumer that a stale proxy
    credential answering 401 to every call was safe to retry.
  - An allow-list rejection stays out of all of this. VoIP.ms answers it on a
    200 with `ApiStatus::IPNotEnabled` in the envelope, not as an HTTP 403, so
    `transport()` returns `None` for it -- the distinction consumers kept
    getting wrong.
- No `Display` for either type. Each consumer writes its own words: a model
  reading a retry decision and a person reading a terminal diagnostic want
  different sentences, and only the reading is shared.

The addition is purely additive. `Error::Http` keeps its shape and its inner
`reqwest::Error`, and the classification reads only the error's kind, so the
URL stripping that 0.12.1 added still holds -- covered by a test that classifies
a real failed request and asserts nothing it exposes carries the password.

## [0.12.1] - 2026-09-17

### Security

- The API password no longer reaches error or `Debug` output. The crate
  authenticates by query parameter, so every request URL carries a live
  `api_password`; two paths printed it verbatim.
  - `Error::Http` now wraps a `reqwest::Error` whose URL has been stripped.
    A `reqwest::Error` renders its URL from both `Display` and `Debug`, so any
    consumer writing `format!("{e}")`, `e.to_string()`, `%e`, `?e` or `{e:#}`
    printed the password. The stripping happens in the `From<reqwest::Error>`
    conversion, so it covers every fallible call site at once. The variant
    keeps its shape and its `source()`, and the inner error's classification
    (`status()`, `is_timeout()`, `is_connect()`, `is_body()`, `is_decode()`)
    is unaffected -- all of it reads the error's kind, not its URL.
  - `Client` and `ClientBuilder` implement `Debug` by hand instead of deriving
    it. The derive printed `api_password` directly, which no URL-based
    redaction could catch. The password renders as `<redacted>`;
    `api_username` is still shown (it identifies the account and authenticates
    nothing on its own), and `base_url` is shown with any `user:pass@` userinfo
    stripped, since a caller-supplied proxy URL may embed credentials that
    `Url`'s own `Display` prints verbatim.

### Changed

- Raised the `reqwest` floor to 0.13.5. `reqwest::Error::is_dns`, which
  consumers call on the error inside `Error::Http` to classify a failure, does
  not exist in the previous 0.13.4 floor.
- Raised the `rust_decimal` floor to 1.43, its current minor. Both bumps are
  semver-compatible for callers naming the re-exported `voip_ms::reqwest` /
  `voip_ms::rust_decimal`.

## [0.12.0] - 2026-07-21

### Changed

- Every timezone across the API surface is now a `chrono_tz::Tz` (re-exported
  as `voip_ms::chrono_tz`); the crate translates to each method's wire format
  internally. Breaking for callers that passed the previous `String` /
  `rust_decimal::Decimal` values.
  - **Record-listing offset methods** (`getCDR`, `getResellerCDR`, `getSMS`,
    `getMMS`, `getResellerSMS`, `getResellerMMS`): the public `timezone` is
    `Option<Tz>`. The wire wants a numeric UTC offset (`-12` to `13`), so each
    call resolves the zone's offset at the query start date (`date_from` /
    `from`) -- DST-aware, e.g. `America/New_York` sends `-5` in January and
    `-4` in July -- via a generated `*ParamsWire` twin. A zone with no start
    date to anchor the resolution, an unparseable start date, or an offset
    outside VoIP.ms's range (e.g. `Pacific/Kiritimati`, +14) fails the call
    with the new `Error::InvalidParams` before any request is sent. VoIP.ms
    applies one offset to the whole range, so rows across a DST boundary can
    still be off by an hour -- inherent to the API, not resolvable client-side.
  - **Named-zone params** (`createVoicemail` / `setVoicemail` /
    `getTimezones`): typed `Tz`, carried on the wire as the IANA name
    (`America/New_York`).
  - **Named-zone responses** (`getVoicemails`, `getTimezones`): typed the new
    `TimezoneName` -- `Known(Tz)` for a recognized zone, `Unrecognized(String)`
    verbatim otherwise. VoIP.ms's `getTimezones` catalog still lists legacy
    names the IANA database has dropped (`Asia/Beijing`, `US/Pacific-New`,
    `Factory`, the old Saudi `Riyadh87`/`88`/`89` zones,
    `Canada/East-Saskatchewan`) -- confirmed live, where a strict `Tz` failed
    the whole response on the first one encountered.
  - New `TimezoneOffset` -- the validated numeric wire form (`-12..=13`,
    fractional-hour capable) that zones resolve into via
    `TimezoneOffset::at(tz, date)`; public for callers that need the raw
    number. `Display` renders `UTC-05:00`.

### Fixed

- `GetMediaMMSResponse::media` is now a `HashMap<String, String>` (index ->
  media URL) instead of a scalar `String` plus mis-inferred `field_0`/`field_1`/
  `field_2` siblings. The API docs render the field garbled, so the extractor
  mis-inferred its shape; live, `getMediaMMS` returns `media` as an object
  (`{"1": "https://voip.ms/media/.../media.jpeg"}`), which the old type failed
  to deserialize. Confirmed by a live `sendMMS` -> `getMediaMMS` round trip.
- `OrderFAXNumberResponse::dids` is now a `Vec<String>` (the ordered fax
  numbers) instead of a scalar `String` plus mis-inferred `0`/`1`/`2` sibling
  fields -- the same garbled-doc mis-inference as `getMediaMMS`. Live, a
  successful `orderFaxNumber` returns `dids` as an array (`["5878831590"]`),
  which the old type failed to deserialize, so every successful fax order
  errored client-side after the number was already provisioned.

## [0.11.0] - 2026-07-17

### Changed

- `DelRingGroupParams` names its id field `ring_group` (was `ringgroup`),
  matching `GetRingGroupsParams` and `SetRingGroupParams` so a consumer who
  just listed or configured a ring group reuses the same field to delete it.
  The upstream `delRingGroup` wire parameter is still `ringgroup` (a
  `#[serde(rename)]` maps it back). Breaking for callers that named the old
  field.

## [0.10.2] - 2026-07-11

### Fixed

- Corrected the wire values of three hand-curated enums, audited against the
  live reference endpoints they document (`getVoicemailAttachmentFormats`,
  `getRingStrategies`, `getPlayInstructions`):
  - `EmailAttachmentFormat::Mp3` serializes/deserializes `wavmp3` (was the
    nonexistent `mp3`).
  - `RingStrategy` drops the phantom `Linear` and `WRandom` variants
    (`getRingStrategies` rejects both; only `ringall`, `leastrecent`,
    `fewestcalls`, `random`, `rrmemory` are valid).
  - `PlayInstructions` drops the phantom `DontSay` variant
    (`getPlayInstructions` accepts only `u` / `su`).

## [0.10.1] - 2026-07-11

### Fixed

- `getConference` reports an uncapped conference's `max_members` as the word
  `Unlimited`, which the `u64` typing could not deserialize. The field is now
  a `MaxMembers` (a count or `Unlimited`), so the response decodes.
- A method that answers a successful call with an empty body (e.g.
  `delConference`) no longer fails with a JSON parse error: an empty response
  body is treated as `{"status":"success"}`.

### Removed

- The `live_api_verify` example and its `live-api-verify.yaml` workflow, both
  superseded by the `livetest` workspace member. `livetest` covers the full API
  surface (all 222 methods across functional areas) with raw-vs-typed drift
  diffing, populated-fixture lifecycles, and a pre-flight sweep, where the
  example probed a fixed ~20 methods. See "Live API verification (`livetest`)"
  in DEVELOPMENT.md for how to run it.

## [0.10.0] - 2026-07-11

### Changed

- **Breaking:** the response identifier fields `DIDAdded` (`assignDIDvPRI`),
  `DIDRemoved` (`removeDIDvPRI`), and `deleted_did` (`cancelFaxNumber`) are
  `Option<String>` (were `Option<u64>`). Each reports the single DID the call
  acted on -- a phone number, which must stay a string for the same reasons as
  every other DID field (leading zeros, non-NANP forms, values beyond `i64`).
  The doc-sample extractor inferred `integer` from an all-digit sample, and the
  method-specific wire names missed the name-based phone-number override until
  now.
- **Breaking:** the `getCDR` / `getResellerCDR` response `uniqueid` is
  `Option<String>` (was `Option<u64>`). A call-record unique id can be
  alphanumeric (e.g. `12964421x41098i8c`), which no integer type can hold, so
  the old typing failed to deserialize a real value; the
  `getTransactionHistory` `uniqueid` was already `String`.

## [0.9.0] - 2026-07-10

### Changed

- **Breaking:** integer request params are `u64` (was `i64`), matching the
  response side. Every VoIP.ms integer param is a non-negative id or count
  (the documented `-1` sentinels are enum-typed), and ids read from responses
  are `u64`, so the old `i64` forced a cast on every get/set round-trip.
- **Breaking:** decimal request params are `rust_decimal::Decimal` (was
  `f64`). The affected params are money amounts (`charge`, `payment`,
  `setup`, `monthly`, `minute`) plus `timezone`; `Decimal` serializes the
  exact value, where `f64` could ship float artifacts on the two methods
  that move money.
- **Breaking:** `date_from` / `date_to` params are `chrono::NaiveDate` (was
  `String`); its `Serialize` emits the documented `YYYY-MM-DD` wire form.
  The crate's `chrono` dependency gains the `serde` feature for this.
- **Breaking:** generated field identifiers are snake_case. Wire names that
  are camelCase (`isMobile`, `rateCenter`, `emailToFax`) or run-together
  acronyms (`sipuri`) become idiomatic idents (`is_mobile`, `rate_center`,
  `email_to_fax`, `sip_uri`) with a serde `rename` preserving the wire form
  on both the params and response side; `#![allow(non_snake_case)]` is gone
  from the generated module. Params and responses now share one
  keyword-escaping ident helper, closing a latent gap where a param named
  `match` or `ref` would have emitted invalid Rust.
- **Breaking:** `addLNPPort`'s `locationType` param and `getLNPDetails`'s
  matching response field are the new `LocationType` enum
  (`Residential`/`Business`, wire `0`/`1`) instead of a bare number.
- Name-based field-type substitution no longer applies to collection-shaped
  response fields -- a scalar override can never stand in for a list/object,
  so reference catalogs (`getNAT`, `getPlayInstructions`) keep their
  structural types without needing `field_type_skip` entries (both entries
  removed).
- New `cargo xtask check-flags`: audits the hand-curated boolean-flag tables
  against the doc-mined parameter descriptions, reporting flag-like params
  not yet typed as `bool` and stale table entries. Finding `locationType`
  above was its first catch.
- **Breaking:** the DID-identifier rule below now covers every phone-number
  field: `number`, `phone_number`, `contact`, `destination`, and `stationid`
  join `did` in the generator's built-in String-override table
  (`PHONE_STRING_FIELDS`). Concretely, `SetCallbackParams.number` and
  `SetPhonebookParams.number` change from `Option<i64>` to `Option<String>` --
  the WSDL declared them `xsd:integer` even though `setPhonebook` documents
  `sip:2563` as a valid value, so a SIP phonebook entry was previously
  impossible to send and a get/set round-trip required a lossy parse (the
  matching response fields were already `String`). All previously patched
  response fields keep their exact types; the per-method patches that
  re-stated this rule are removed from `tools/api-response-overrides.json`,
  and `cargo xtask gen` now warns when a patch is shadowed by a field-name
  override.
- **Breaking:** DID identifier fields are now `String`, never numeric. The WSDL
  declared the `did` parameter of `getFaxNumbersInfo`,
  `getFaxNumbersPortability`, `setFaxNumberEmail`, `setFaxNumberInfo`, and
  `setFaxNumberURLCallback` as `xsd:integer`, so they were generated as
  `Option<i64>`; a DID is a phone number (an identifier, not a quantity) that
  can carry leading zeros and exceed `i64` range, so passing one lost
  information. They are now `Option<String>`, uniform with every other `did`.
  Likewise `getDIDvPRI`'s `dids` response field was inferred as `Vec<u64>` from
  a numeric-looking sample but holds DIDs; it is now `Vec<String>`.

### Fixed

- Register four undocumented empty-collection statuses that the live API returns
  for an empty list but that are absent from the API's error-code table:
  `no_emailtofax` (`getEmailToFax`), `no_folder` (`getFaxFolders`),
  `no_transactions` (`getTransactionHistory`), and `no_vpri` (`getVPRIs`). The
  typed methods now return an empty response for these instead of `Error::Api`.
  Found by auditing every list-returning method against the live API.

### Removed

- The `live_api_verify` example and its `live-api-verify.yaml` workflow, both
  superseded by the `livetest` workspace member. `livetest` covers the full API
  surface (all 222 methods across functional areas) with raw-vs-typed drift
  diffing, populated-fixture lifecycles, and a pre-flight sweep, where the
  example probed a fixed ~20 methods. See "Live API verification (`livetest`)"
  in DEVELOPMENT.md for how to run it.

## [0.8.0] - 2026-07-09

### Fixed

- `searchFaxAreaCodeCAN` and `searchFaxAreaCodeUSA`: `ratecenters` is a list of
  `{area_code, available, ratecenter}` objects, not a scalar. The doc sample was
  a mis-parsed `print_r` dump that flattened the array into an `array(` scalar
  plus a spurious `0` field, so an area code with matches failed with "expected
  string, number, or bool, got [{...}]". An area code with no matches returns
  `{"status":"success"}` with no `ratecenters` field, which now deserializes to
  an empty list.

## [0.7.0] - 2026-07-09

### Fixed

- Five response fields whose types did not match what the live API returns,
  each of which failed deserialization of an otherwise-successful call:
  - `getTerminationRates`: `route` is a list of `{value, description}` entries,
    not a single object.
  - `e911AddressTypes`: `types` is a list of `{value, description}` catalog
    entries, not flattened scalars (the doc sample was a mis-parsed `print_r`
    dump).
  - `getFaxNumbersInfo`: a number's `did` is a dotted string
    (`647.948.4755`), typed `String` instead of `u64`.
  - `getLNPListStatus`: `list_status` is a string-keyed `code => description`
    map (including an empty-string key), now a
    `HashMap<String, String>` instead of a scalar.
  - `getReportEstimatedHoldTime`: the `types` entries carry free-text
    `value`/`description` strings (e.g. `"once"` / `"Yes, only once"`), not
    yes/no booleans.
- Four more responses whose `print_r` doc sample was flattened into sibling
  scalars instead of the real nested shape:
  - `e911Info`: `info` is a nested object (`did`, `full_name`, address parts,
    …), not top-level scalars.
  - `getLNPList`, `getLNPNotes`, `getLNPAttachList`: `list` is a list of
    objects (`{portid, numbers, foc_date, status}` / `{note, date, time}` /
    `{attachid, type, size}`), not flattened scalars.
- DID and phone-number identifier fields retyped from `u64` to `String`
  (`did`, SMS/MMS `contact`, CDR `destination`, `phone_number`, `number`,
  fax `stationid`/`from`/`destination`, `deleted_did`, `DIDAdded`, …): these
  are identifiers, not quantities, and can carry a `+`, formatting, or a short
  code that failed integer parsing. Caller-ID / forward override fields
  (`callerid_number`, `callerid_override`, `default_e911`, `sms_forward`) are
  likewise `String` but fold voip.ms's `-1` "not set" sentinel (and empty) to
  `None`.

### Added

- A `map` response shape kind in the codegen, emitting a bare
  `HashMap<String, V>` that defaults to empty (absent means empty, matching the
  list convention), for reference catalogs whose keys are data rather than
  schema.
- `deserialize_opt_string_sentinel_none`, a string deserializer that folds the
  `-1`/empty "not set" sentinel to `None`, for caller-ID override fields.

## [0.6.0] - 2026-07-09

### Changed

- **Breaking:** every list-valued response field is now a bare `Vec<T>` that
  defaults to empty, instead of `Option<Vec<T>>`. VoIP.ms signals an empty
  collection by omitting the field (or via an `is_empty` status that strips the
  subtree), so absent and empty always meant the same thing -- the `Option` only
  added a `None` no caller could act on differently from `Some(vec![])`. Callers
  drop the `.unwrap_or_default()` / `.unwrap()` / `.as_ref()` dance and use the
  `Vec` directly (`.is_empty()`, `.iter()`, indexing).

### Fixed

- **Breaking:** `getNAT`, `getPlayInstructions`, and `getJoinWhenEmptyTypes`
  return a list of `{value, description}` option objects, not a scalar. Their
  response fields are now `Vec<…>` of a generated element struct with
  `value: Option<String>` and `description: Option<String>`:
  - `GetNATResponse.nat`: was `Option<Nat>`, now `Vec<GetNATResponseNAT>`.
  - `GetPlayInstructionsResponse.play_instructions`: was
    `Option<PlayInstructions>`, now
    `Vec<GetPlayInstructionsResponsePlayInstruction>`.
  - `GetJoinWhenEmptyTypesResponseType.value` / `.description`: were
    `Option<bool>`, now `Option<String>`.
  The name-based `Nat` / `PlayInstructions` enum substitution wrongly overrode
  the list-typed reference-listing fields, and the extractor mis-inferred the
  `yes`/`Yes` sample cells as booleans; a live `value` of `Strict` or an array
  payload then failed to deserialize. The `Nat` and `PlayInstructions` enums are
  unchanged and still type the corresponding scalar setting fields elsewhere.

## [0.5.0] - 2026-07-07

### Changed

- **Breaking:** `date` on `getVoicemailMessages` is now `Option<chrono::NaiveDateTime>`
  instead of `Option<chrono::NaiveDate>`. VoIP.ms returns a full timestamp for
  this field, e.g. `2023-06-26 15:37:05`, which failed to deserialize as a
  bare date with "trailing input". The new type matches the identical `date`
  field on `getCDR` and `getResellerCDR`.

## [0.4.0] - 2026-07-07

### Changed

- **Breaking:** `callerid` on `getVoicemailMessages`, `getFAXMessages`,
  `getPhonebook`, and `getCallerIDFiltering` is now `Option<String>` instead of
  `Option<u64>`. VoIP.ms returns the caller's display form for inbound caller ID
  -- a name and number in angle brackets, e.g. `NAME <4164442828>` -- which
  failed to deserialize as an integer with "invalid digit found in string". The
  new type matches the identical `callerid` on `getVoicemailTranscriptions`,
  `getCDR`, and `getResellerCDR`. A purely numeric caller ID still round-trips as
  its string form.

## [0.3.2] - 2026-07-06

### Fixed

- Response list fields (`getVoicemailMessageFile`'s `message`,
  `getRecordingFile`'s `recordings`, `getConferenceRecordingFile`'s `recording`,
  and every other generated `Option<Vec<_>>` field) failed to deserialize with
  "invalid type: map, expected a sequence" when VoIP.ms returned a single-row
  result as a bare object instead of a one-element array -- which the live API
  does for the fetch-one file methods. A tolerant single-or-sequence
  deserializer now backs every list field: an array is taken as-is, a lone
  object (or scalar) becomes a one-element `Vec`, and null / absent /
  empty-string stays `None`.

## [0.3.1] - 2026-06-25

### Fixed

- Boolean flag parameters `answered`, `noanswer`, `busy`, and `failed`
  (`getCDR` / `getResellerCDR`), `activate` (`signupClient`), `portout`
  (`cancelDID`), and `advanced` (`getBalance`) serialized as bare
  `true`/`false`. They are documented as `1`/`0` flags but were left out of the
  `FLAG_01_FIELDS` override, so they missed the `1`/`0` param `serialize_with`.
  They now serialize as `1`/`0` like every other flag.

## [0.3.0] - 2026-06-25

### Changed

- **Breaking:** Removed the `rustls-tls-webpki-roots` feature. reqwest 0.13.4's
  `rustls` feature verifies against the OS trust store via
  `rustls-platform-verifier` and no longer exposes an embedded-Mozilla-roots
  toggle. `rustls-tls-native-roots` (default) and `native-tls` remain; an image
  with no OS trust store now needs `rustls-no-provider` plus a hand-built
  `ClientConfig`. The minimum reqwest is raised to 0.13.4 accordingly.
- Dropped the direct `url` dependency; the crate uses `reqwest::Url`, and
  reqwest re-exports it.

- **Breaking:** Boolean-flag parameters and fields are now typed `bool` instead
  of `i64` / `String` / `f64`. Many VoIP.ms parameters documented as
  `1 = true, 0 = false` (or `yes`/`no`) were under-typed by the WSDL; they now
  take a plain `bool`. The `1`/`0` or `yes`/`no` the API requires (a bare `bool`
  serializes `true`/`false`, which these reject) is produced by a param
  `serialize_with`, and tolerant deserialization accepts
  `1`/`0`/`yes`/`no`/`true`/`false` as string, number, or JSON bool. Affected
  fields are listed in `FLAG_01_FIELDS` / `FLAG_YES_NO_FIELDS` in
  `xtask/src/field_overrides.rs`. Validate-only flags whose `false` is
  equivalent to absent (the `test` param) are plain `bool` (default `false`,
  omitted from the request when `false`); the rest are `Option<bool>` so an
  explicit `Some(false)` ("turn it off") stays distinct from `None` ("leave
  unchanged"). Callers passing a string (e.g. `enable: Some("1".to_string())`)
  must migrate to `enable: Some(true)`, and `test` to `test: true`.
- **Breaking:** Queue/announcement duration fields documented as a number of
  seconds *or* a no-limit word are now typed `Seconds` / `WaitTime` (hand-written
  enums holding a `u64` count or an unbounded sentinel) instead of `String`:
  `retry_timer`, `wrapup_time`, `member_delay`, `announce_round_seconds`,
  `frequency_announcement`, `announce_position_frecuency` (`Seconds`, sentinel
  `none`) and `maximum_wait_time` (`WaitTime`, sentinel `unlimited`). Callers
  pass `Some(Seconds::Value(30))` / `Some(Seconds::Unlimited)`. Both are
  re-exported from the crate root and deserialize tolerantly (number, numeric
  string, or sentinel word).
- **Breaking:** `ApiStatus` is now an enum instead of a `String` newtype. It
  has one variant per documented VoIP.ms `status` code (~475, e.g.
  `ApiStatus::InvalidCredentials`, `ApiStatus::APINotEnabled`,
  `ApiStatus::NoDID`) for ergonomic `match` arms, plus an
  `ApiStatus::Unknown(String)` catch-all that preserves any undocumented code
  verbatim. `ApiStatus::description()` returns the documented human-readable
  meaning (`None` for `Unknown`), `as_str()` returns the verbatim wire string,
  `is_documented()` reports whether the code is a known variant, and
  `from_wire()` / `From<String>` / `From<&str>` parse the wire string. Code
  matching on the old `ApiStatus(String)` tuple must migrate to the variants
  (or match `ApiStatus::Unknown(s)` / call `as_str()`). The enum is generated
  by `cargo xtask gen` from the new committed `tools/api-statuses.json`,
  extracted from the docs' global error-code table via the new
  `cargo xtask extract-statuses` subcommand.
- **Breaking:** The typed list methods no longer error when the collection is
  empty. VoIP.ms returns a distinct `no_*` status per list method when there
  are no entries (`no_sms`, `no_cdr`, `no_messages`, …); the typed `Client`
  methods now fold any such status (`ApiStatus::is_empty()`) into a successful
  response with the collection field `None`, instead of `Err(Error::Api(...))`.
  Code that matched `Err(Error::Api(ApiStatus::NoSMS))` (or the other empty
  codes) on a typed call must instead handle an `Ok` whose collection field is
  `None`/empty. The `*_raw` methods are unchanged and still surface the empty
  status as `Error::Api`. Codes that look like `no_*` but signal a real failure
  (`no_base64file`, `no_callstatus`, `no_change_billingtype`, `no_provision`,
  `no_provision_update`, `no_sequences`) still error. The classification lives
  in the new `empty_statuses` array of `tools/api-response-overrides.json`.

### Added

- `ApiStatus::is_empty()`, reporting whether a status means "the requested
  collection is empty" rather than a failure. Generated from the
  `empty_statuses` array in `tools/api-response-overrides.json`.

- `field_type_skip` section in `tools/api-response-overrides.json` to suppress
  the global field-name override for one struct -- on both the `*Params` and
  `*Response` side -- where a flag/enum name is reused for an unrelated value
  (used for `getVoicemails`' `urgent` message count and `getFaxMessages`'
  free-text `folder` name).
- `field_type_override` section in `tools/api-response-overrides.json` to assign
  one struct's field a specific enum, overriding the global field-name table
  (used for the `type` field, which means different things per method).
- Generated `Client` methods and `*Params` structs now carry the official
  per-method description as a doc comment (mined from the docs into the new
  `method_docs` section of `tools/api-responses.json`; ~218 of 222 methods
  have one).
- Crate-level docs now cover IP allow-listing (and the `getIP` exemption) and
  the REST wire format.
- Re-exported `chrono`, `reqwest`, `rust_decimal`, `serde_json`, and `serde`
  from the crate root. Their types appear in the public API, so callers can now
  name those types (and `match` on `Error::Http`) without declaring a separate,
  independently-versioned dependency.
- The substituted enum types (`DtmfMode`, `MessageType`, …) and the
  hand-written `Routing` / `Seconds` / `WaitTime` now derive `Hash`, so they can
  be used as `HashMap` / `HashSet` keys. (`Copy` is not derived: the
  `Unknown(String)` catch-all holds a `String`.)

### Fixed

- `getFaxMessages`' `folder` parameter and response field were mistyped as the
  `VoicemailFolder` enum by the global `folder` override. A fax folder is a
  free-text name (`SENT` / `ALL` / user-created via `setFaxFolder`) outside that
  variant set; both are now `String`.

## [0.1.3] - 2026-05-25

### Changed

- Switched generated method naming so typed responses are now the default:
  unsuffixed methods return generated `*Response` structs, and raw JSON
  access moved to explicit `*_raw` methods.
- Renamed the low-level `Client` helpers to match: `Client::call_typed`
  → [`Client::call`], `Client::call_typed_at` → [`Client::call_at`],
  and the prior raw-JSON `Client::call` → [`Client::call_raw`].
  Generated method bodies now call `self.call(...)` for the typed
  wrapper and `self.call_raw(...)` for the `*_raw` wrapper.
- Generated PascalCase type names now preserve acronym casing
  (`GetDIDsInfoParams`, `SendSMSResponse`, `GetDTMFModesResponse`,
  `GetVPRIsResponse`, etc.) instead of title-casing acronyms
  (`GetDidsInfoParams`, `SendSmsResponse`, …). The acronym table that
  drives snake_case method names is now also used to render PascalCase
  type names, including nested element types whose wire field name is
  lowercase (`GetDIDsInfoResponseDID`, `GetSMSResponseSMS`,
  `GetSIPURIsResponseSIPURI`).
- Smarter English singularization for nested element type names:
  `-xes` / `-zes` / `-ches` / `-shes` words drop the full `es`
  (`faxes` → `fax`, so the prior `GetFAXMessagesResponseFaxe` is now
  `GetFAXMessagesResponseFAX`); `-sses` words drop just the trailing
  `es` (`addresses` → `address`); plain `-ses` words like `phrases`
  fall through to the simple `-s` strip (the prior `RecognizedPhras`
  is now `RecognizedPhrase`).
- Updated examples and docs to match the typed-by-default API.
- README link references now use absolute docs.rs URLs so they render
  on crates.io and GitHub instead of relying on rustdoc intra-doc
  resolution.
- Improved typed response deserialization robustness for string-like fields
  that VoIP.ms sometimes emits as numbers or booleans.

### Added

- New public type [`Routing`] (and `RoutingParseError`) modeling the
  tagged `kind:value` strings VoIP.ms uses for call-routing fields
  (`account:`, `fwd:`, `vm:`, `sip:`, `sys:`, `grp:`, `queue:`, `ivr:`,
  `cb:`, `tc:`, `disa:`, `did:`, `phone:`, `none:`). Generated
  `*Params` and `*Response` structs now type 12 routing-related fields
  (`routing`, `failover_*`, `fail_over_routing_*`) as
  `Option<Routing>` instead of `Option<String>`. Unknown tags
  round-trip via a `Routing::Unknown { tag, value }` catch-all so
  forward compatibility is preserved.
- New public enums for documented VoIP.ms scalars: `DtmfMode`, `Nat`,
  `EmailAttachmentFormat`, `TranscriptionFormat`, `PlayInstructions`,
  `RingStrategy`, `RingGroupOrder`, `VoicemailFolder`, `QueueEmptyBehavior`
  (`join_when_empty` / `leave_when_empty`), `EstimatedHoldTimeAnnounce`,
  `CallPickupBehavior`, `RecordingSort`, `SearchType`, `VanityType`,
  `MessageType` (SMS/MMS direction), `DialingMode`, `TollFreeCarrier`, and
  `DidBillingType` (integer-coded). Each carries an `Unknown(String)`
  variant for values not in the documented set, so VoIP.ms adding new
  options never breaks deserialization. `QueueEmptyBehavior` and
  `EstimatedHoldTimeAnnounce` also correct a latent bug: the queue response
  fields were inferred as `bool` from a `yes`/`no` sample and would have
  dropped the third value (`strict` / `once`).
- The `type` field is now typed per struct: a search mode (`SearchType`) in
  the DID/toll-free search params, a vanity prefix (`VanityType`) in
  `searchVanity`, and a message direction (`MessageType`, wire `1`/`0`) in
  the SMS/MMS params and responses. Reference-data `type` lookups whose
  valid set comes from another endpoint stay `String`.
- Generated enum deserializers now accept the wire value as a JSON string,
  number, or bool (VoIP.ms returns the SMS `type` as a bare number), not
  only a string.
- Codegen overrides schema extended with top-level `enums` and
  `field_types` sections in `tools/api-response-overrides.json`. New
  enums can be added declaratively (name, variants, wire strings) and
  mapped to one or more field names without touching the generator
  source.
- Dry-run support for runnable examples:
  `VOIP_MS_DRY_RUN=true` for `get_balance`, `list_dids`, and `send_sms`;
  `LIVE_VERIFY_DRY_RUN=true` for `live_api_verify` smoke/extended flows.

## [0.1.2] - 2026-05-25

### Changed

- Replaced the small set of hand-written starter response types
  (`StatusResponse`, `GetBalanceResponse`, `GetDidsInfoResponse`) with a
  full generated `*Response` struct per method (222 in total). Shapes are
  inferred from the official VoIP.ms HTML docs by a new
  `cargo xtask extract-responses` extractor, with hand-edited corrections
  in `tools/api-response-overrides.json`. All response fields are
  `Option<T>` and tolerate string-or-number, `0/1`, `Y/N`, and
  date/datetime placeholder forms via custom deserializers in
  `src/responses.rs`.
- `src/responses.rs` no longer re-exports any types; it now contains only
  the shared `deserialize_opt_*` helpers used by `src/generated.rs`.
- Examples updated to consume the generated `*Response` structs.

### Added

- `cargo xtask extract-responses <html>` for refreshing
  `tools/api-responses.json` from a saved copy of `apidocs.php`.
- `tools/api-response-overrides.json` schema (see `xtask/src/overrides.rs`)
  supporting per-path scalar retypes and full shape replacement.
- `DEVELOPMENT.md` documents the HTML-refresh workflow.

## [0.1.1] - 2026-05-22

### Changed

- Added and documented typed response ergonomics more clearly across user and
  maintainer docs: raw `serde_json::Value` methods, generated `*_typed`
  methods, `call_typed` / `call_typed_at`, and starter partial typed response
  structs.
- Moved contributor and maintainer workflows out of `README.md` into a new
  `DEVELOPMENT.md` guide (regeneration, testing strategy, CI/CD behavior,
  and release process), keeping README focused on crate usage.

## [0.1.0] - 2026-05-22

### Changed

- Bumped `reqwest` to `0.13` and adjusted feature flag mappings to its
  reorganized TLS surface. User-facing feature names
  (`rustls-tls-native-roots`, `rustls-tls-webpki-roots`, `native-tls`)
  are unchanged.
- Dependabot auto-merge now skips `0.x → 0.y` Cargo updates, which are
  classified as `semver-minor` by Dependabot but are breaking under
  Cargo's SemVer interpretation. Those land as reviewed PRs.

### Added

- Initial release skeleton: async `Client` over `reqwest`, typed
  `*Params` request structs and `Client` methods for all 222 VoIP.ms
  REST operations, generated from `tools/server.wsdl` by the
  `xtask` workspace member (`cargo xtask gen`).
- `Client::call` for invoking methods not yet covered by the
  generator and for typed deserialization via `serde_json::from_value`.
- `Error::Http` / `Error::Api(ApiStatus)` / `Error::InvalidResponse`
  error surface.
- TLS feature flags: `rustls-tls-native-roots` (default),
  `rustls-tls-webpki-roots`, `native-tls`.
- Examples: `get_balance`, `send_sms`, `list_dids` (run with
  `VOIP_MS_USERNAME` / `VOIP_MS_PASSWORD` set).
- CI: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`
  with coverage instrumentation and Dependabot auto-merge for
  patch/minor cargo updates.

[0.26.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.26.0
[0.25.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.25.0
[0.24.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.24.0
[0.23.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.23.0
[0.22.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.22.0
[0.21.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.21.0
[0.20.1]: https://github.com/ecliptical/voip-ms/releases/tag/v0.20.1
[0.20.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.20.0
[0.19.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.19.0
[0.18.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.18.0
[0.17.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.17.0
[0.16.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.16.0
[0.15.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.15.0
[0.14.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.14.0
[0.13.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.13.0
[0.12.2]: https://github.com/ecliptical/voip-ms/releases/tag/v0.12.2
[0.12.1]: https://github.com/ecliptical/voip-ms/releases/tag/v0.12.1
[0.12.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.12.0
[0.11.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.11.0
[0.10.2]: https://github.com/ecliptical/voip-ms/releases/tag/v0.10.2
[0.10.1]: https://github.com/ecliptical/voip-ms/releases/tag/v0.10.1
[0.10.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.10.0
[0.9.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.9.0
[0.8.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.8.0
[0.7.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.7.0
[0.6.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.6.0
[0.5.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.5.0
[0.4.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.4.0
[0.3.2]: https://github.com/ecliptical/voip-ms/releases/tag/v0.3.2
[0.3.1]: https://github.com/ecliptical/voip-ms/releases/tag/v0.3.1
[0.3.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.3.0
[0.1.3]: https://github.com/ecliptical/voip-ms/releases/tag/v0.1.3
[0.1.2]: https://github.com/ecliptical/voip-ms/releases/tag/v0.1.2
[0.1.1]: https://github.com/ecliptical/voip-ms/releases/tag/v0.1.1
[0.1.0]: https://github.com/ecliptical/voip-ms/releases/tag/v0.1.0
