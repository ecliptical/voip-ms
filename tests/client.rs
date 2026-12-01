use rust_decimal::Decimal;
use serde_json::{Value, json};
use voip_ms::{
    ApiStatus, Client, Error, GetBalanceParams, GetCDRParams, GetConferenceParams, GetDISAsParams,
    GetSubAccountsParams, GetSubAccountsResponse, MaxMembers, ParamsError, SetDISAParams,
    SetEmailToFAXParams, SetFAXFolderParams,
};
use wiremock::matchers::{
    body_string_contains, header_regex, method, path, query_param, query_param_is_missing,
};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// Build a `Client` pointed at a mock server's REST endpoint.
async fn fixture() -> (MockServer, Client) {
    let server = MockServer::start().await;
    let base_url = format!("{}/api/v1/rest.php", server.uri()).parse().unwrap();
    let client = Client::builder("user@example.com", "secret")
        .base_url(base_url)
        .build();
    (server, client)
}

#[tokio::test]
async fn call_success_returns_full_envelope() {
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("api_username", "user@example.com"))
        .and(query_param("api_password", "secret"))
        .and(query_param("method", "getBalance"))
        .and(query_param("advanced", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "balance": {
                "current_balance": "1.234",
                "spent_total": "0.000"
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let resp = client
        .get_balance_raw(&GetBalanceParams {
            advanced: Some(true),
        })
        .await
        .unwrap();

    assert_eq!(resp["status"], "success");
    assert_eq!(resp["balance"]["current_balance"], "1.234");
}

#[tokio::test]
async fn api_status_other_than_success_is_an_error() {
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"status": "invalid_credentials"})),
        )
        .mount(&server)
        .await;

    let err = client
        .get_balance_raw(&GetBalanceParams::default())
        .await
        .unwrap_err();

    match err {
        Error::Api(s) => {
            assert_eq!(s, ApiStatus::InvalidCredentials);
            assert_eq!(s.as_wire(), "invalid_credentials");
            assert_eq!(s.description(), Some("Username or Password is incorrect"));
            assert!(s.is_documented());
        }
        other => panic!("expected Error::Api, got {other:?}"),
    }
}

#[test]
fn api_status_variants_and_descriptions() {
    // A documented code round-trips to its typed variant and description.
    let status = ApiStatus::from_wire("api_not_enabled");
    assert_eq!(status, ApiStatus::APINotEnabled);
    assert_eq!(status.as_wire(), "api_not_enabled");
    assert_eq!(
        status.description(),
        Some("API has not been enabled or has been disabled")
    );
    assert!(status.is_documented());
    assert_eq!(status.to_string(), "api_not_enabled");

    // Acronym-aware variant naming.
    assert_eq!(ApiStatus::from_wire("no_did"), ApiStatus::NoDID);

    // Codes the docs ship capitalized keep their wire casing on the wire
    // side while normalizing to the lowercase-sibling variant form.
    assert_eq!(
        ApiStatus::InvalidThreshold.as_wire(),
        "Invalid_threshold",
        "verbatim wire casing is preserved"
    );
    assert_eq!(
        ApiStatus::from_wire("Invalid_threshold"),
        ApiStatus::InvalidThreshold
    );

    // An undocumented code is preserved verbatim with no description.
    let unknown = ApiStatus::from_wire("brand_new_code");
    assert_eq!(unknown, ApiStatus::Unknown("brand_new_code".to_string()));
    assert_eq!(unknown.as_wire(), "brand_new_code");
    assert_eq!(unknown.description(), None);
    assert!(!unknown.is_documented());

    // Empty-collection statuses are flagged; `no_*` codes that signal a
    // real failure are not.
    assert!(ApiStatus::NoSMS.is_empty_collection());
    assert!(ApiStatus::NoCDR.is_empty_collection());
    assert!(ApiStatus::NoMessages.is_empty_collection());
    assert!(!ApiStatus::NoProvision.is_empty_collection());
    assert!(!ApiStatus::NoBase64file.is_empty_collection());
    assert!(!ApiStatus::NoCallstatus.is_empty_collection());
    assert!(!ApiStatus::InvalidCredentials.is_empty_collection());
    assert!(!ApiStatus::Unknown("whatever".to_string()).is_empty_collection());
}

#[tokio::test]
async fn http_error_status_is_surfaced() {
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;

    let err = client
        .get_balance_raw(&GetBalanceParams::default())
        .await
        .unwrap_err();

    assert!(matches!(err, Error::Http(_)), "got {err:?}");
}

#[tokio::test]
async fn response_without_status_field_is_invalid() {
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"unexpected": "shape"})))
        .mount(&server)
        .await;

    let err = client
        .get_balance_raw(&GetBalanceParams::default())
        .await
        .unwrap_err();

    assert!(matches!(err, Error::InvalidResponse(_)), "got {err:?}");
}

#[tokio::test]
async fn empty_body_is_treated_as_success() {
    // delConference and similar answer a successful call with an empty body;
    // that must read as success, not a JSON parse error.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .respond_with(ResponseTemplate::new(200).set_body_string(""))
        .mount(&server)
        .await;

    let body = client
        .call_raw("delConference", &GetBalanceParams::default())
        .await
        .expect("empty body must classify as success");
    assert_eq!(body["status"], "success");
}

#[tokio::test]
async fn omitted_optional_params_are_not_sent() {
    let (server, client) = fixture().await;

    // Match a request that has the credentials + method but NO `advanced` param.
    let mock = Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getBalance"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"status": "success"})))
        .expect(1)
        .mount_as_scoped(&server)
        .await;

    client
        .get_balance_raw(&GetBalanceParams { advanced: None })
        .await
        .unwrap();

    // Drop the scoped mock to verify the expectation.
    let received = server.received_requests().await.unwrap();
    assert_eq!(received.len(), 1);
    let qs = received[0].url.query().unwrap_or_default();
    assert!(
        !qs.contains("advanced="),
        "advanced param should be omitted, query was: {qs}"
    );
    drop(mock);
}

#[tokio::test]
async fn typed_response_via_call_raw_helper() {
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getBalance"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "balance": {"current_balance": "5.00"}
        })))
        .mount(&server)
        .await;

    #[derive(serde::Deserialize)]
    struct Balance {
        current_balance: String,
    }

    let body: Value = client
        .call_raw("getBalance", &GetBalanceParams::default())
        .await
        .unwrap();

    let balance: Balance = serde_json::from_value(body["balance"].clone()).unwrap();
    assert_eq!(balance.current_balance, "5.00");
}

#[tokio::test]
async fn typed_response_via_call_helper() {
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getBalance"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "balance": {"current_balance": "7.50"}
        })))
        .mount(&server)
        .await;

    #[derive(serde::Deserialize)]
    struct Envelope {
        balance: Balance,
        status: String,
    }

    #[derive(serde::Deserialize)]
    struct Balance {
        current_balance: String,
    }

    let envelope: Envelope = client
        .call("getBalance", &GetBalanceParams::default())
        .await
        .unwrap();

    assert_eq!(envelope.status, "success");
    assert_eq!(envelope.balance.current_balance, "7.50");
}

#[tokio::test]
async fn typed_response_via_generated_default_method() {
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getBalance"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "balance": {"current_balance": "12.00"}
        })))
        .mount(&server)
        .await;

    let envelope = client
        .get_balance(&GetBalanceParams::default())
        .await
        .unwrap();

    let current_balance = envelope
        .balance
        .as_ref()
        .and_then(|balance| balance.current_balance);
    assert_eq!(current_balance, Some(Decimal::new(1200, 2)));
}

#[tokio::test]
async fn typed_get_sub_accounts_tolerates_minus_one_sentinel_values() {
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getSubAccounts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "accounts": [
                {
                    "id": "123",
                    "account": "100000_fixture",
                    "username": "fixture-sub",
                    "callerid_number": "-1",
                    "canada_routing": -1
                }
            ]
        })))
        .mount(&server)
        .await;

    let envelope: GetSubAccountsResponse = client
        .get_sub_accounts(&GetSubAccountsParams::default())
        .await
        .unwrap();

    let account = envelope
        .accounts
        .first()
        .expect("expected at least one sub-account");
    assert_eq!(account.id, Some(123));
    assert_eq!(account.caller_id_number, None);
    assert_eq!(account.canada_routing, None);
}

#[tokio::test]
async fn typed_get_sub_accounts_decodes_enum_and_routing_fields() {
    use voip_ms::{DtmfMode, Nat};

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getSubAccounts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "accounts": [
                {
                    "id": "1",
                    "account": "100000_fixture",
                    "dtmf_mode": "rfc2833",
                    "nat": "route"
                }
            ]
        })))
        .mount(&server)
        .await;

    let envelope: GetSubAccountsResponse = client
        .get_sub_accounts(&GetSubAccountsParams::default())
        .await
        .unwrap();

    let account = envelope
        .accounts
        .first()
        .expect("expected at least one sub-account");

    assert_eq!(account.dtmf_mode, Some(DtmfMode::Rfc2833));
    assert_eq!(account.nat, Some(Nat::Route));
}

#[tokio::test]
async fn routing_param_serializes_as_tagged_string() {
    use voip_ms::{Routing, SetDIDInfoParams};

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "setDIDInfo"))
        .and(query_param("routing", "account:100001_VoIP"))
        .and(query_param("failover_unreachable", "none:"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let params = SetDIDInfoParams {
        did: Some("5551234567".into()),
        routing: Some(Routing::Account("100001_VoIP".into())),
        failover_unreachable: Some(Routing::None),
        ..Default::default()
    };
    client.set_did_info_raw(&params).await.unwrap();
}

#[tokio::test]
async fn virtual_did_digits_keep_leading_zeros_on_the_wire() {
    use voip_ms::OrderDIDVirtualParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "orderDIDVirtual"))
        .and(query_param("digits", "001"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let params = OrderDIDVirtualParams {
        virtual_did_digits: Some("001".parse().unwrap()),
        ..Default::default()
    };
    client.order_did_virtual_raw(&params).await.unwrap();
}

#[tokio::test]
async fn flag_params_serialize_to_wire_form() {
    // A `1`/`0` flag param is a plain `Option<bool>`; its `serialize_with`
    // emits `1`/`0`, not the `true`/`false` a bare `bool` would produce, which
    // VoIP.ms rejects for these parameters.
    use voip_ms::SetSMSParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "setSMS"))
        .and(query_param("enable", "1"))
        .and(query_param("email_enabled", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let params = SetSMSParams {
        did: Some("5551234567".into()),
        enabled: Some(true),
        email_enabled: Some(false),
        ..Default::default()
    };
    client.set_sms_raw(&params).await.unwrap();
}

#[tokio::test]
async fn yes_no_flag_param_serializes_to_word() {
    use voip_ms::SetConferenceMemberParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "setConferenceMember"))
        .and(query_param("admin", "yes"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let params = SetConferenceMemberParams {
        admin: Some(true),
        ..Default::default()
    };
    client.set_conference_member_raw(&params).await.unwrap();
}

#[tokio::test]
async fn money_and_id_params_serialize_exactly() {
    // Money params are `Decimal`, whose `Serialize` emits the exact decimal
    // string -- no float artifacts on the two methods that move money. Ids are
    // `u64`, matching the response side.
    use voip_ms::AddChargeParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "addCharge"))
        .and(query_param("client", "250071"))
        .and(query_param("charge", "1.25"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let params = AddChargeParams {
        client: Some(250071),
        charge: Some(Decimal::new(125, 2)),
        test: true,
        ..Default::default()
    };
    client.add_charge_raw(&params).await.unwrap();
}

#[tokio::test]
async fn date_params_serialize_as_iso_dates() {
    // Date-range params are `NaiveDate`; its `Serialize` emits the
    // `YYYY-MM-DD` wire form the docs specify.
    use voip_ms::GetCDRParams;
    use voip_ms::chrono::NaiveDate;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getCDR"))
        .and(query_param("date_from", "2026-01-01"))
        .and(query_param("date_to", "2026-01-31"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let params = GetCDRParams {
        date_from: NaiveDate::from_ymd_opt(2026, 1, 1),
        date_to: NaiveDate::from_ymd_opt(2026, 1, 31),
        ..Default::default()
    };
    client.get_cdr_raw(&params).await.unwrap();
}

#[tokio::test]
async fn snake_cased_param_keeps_camel_case_wire_name() {
    // A field whose wire name is camelCase gets a snake_case Rust ident with
    // a serde `rename` back to the wire form; `is_mobile` is also a `1`/`0`
    // flag, so both attributes compose on the same field.
    use voip_ms::AddLNPPortParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "addLNPPort"))
        .and(query_param("isMobile", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let params = AddLNPPortParams {
        is_mobile: Some(true),
        ..Default::default()
    };
    client.add_lnp_port_raw(&params).await.unwrap();
}

#[tokio::test]
async fn corrected_wsdl_params_use_the_names_the_server_reads() {
    // The WSDL declares the e911 postal code as `zip` and omits
    // `getLNPAttach`'s `portid`; the docs and voip.ms's PHP client send
    // `zip_code` and `portid`.
    use voip_ms::{E911ValidateParams, GetLNPAttachParams};

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "e911Validate"))
        .and(query_param("zip_code", "02134"))
        .and(query_param_is_missing("zip"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getLNPAttach"))
        .and(query_param("portid", "42"))
        .and(query_param("attachid", "7"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let e911 = E911ValidateParams {
        zip_code: Some("02134".into()),
        ..Default::default()
    };
    client.e911_validate_raw(&e911).await.unwrap();
    client
        .get_lnp_attach_raw(&GetLNPAttachParams::new(42, 7))
        .await
        .unwrap();
}

#[tokio::test]
async fn true_only_flag_present_when_true() {
    // `test` is a plain `bool`: `true` serializes `1`, and `false` (the
    // default) is left off the wire entirely.
    use voip_ms::OrderDIDParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "orderDID"))
        .and(query_param("test", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let params = OrderDIDParams {
        test: true,
        ..Default::default()
    };
    client.order_did_raw(&params).await.unwrap();
}

#[tokio::test]
async fn true_only_flag_absent_when_false() {
    use voip_ms::OrderDIDParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "orderDID"))
        .and(query_param_is_missing("test"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let params = OrderDIDParams::default();
    client.order_did_raw(&params).await.unwrap();
}

#[tokio::test]
async fn unknown_enum_value_is_preserved_verbatim() {
    use voip_ms::DtmfMode;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getSubAccounts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "accounts": [
                { "id": "1", "dtmf_mode": "future_mode" }
            ]
        })))
        .mount(&server)
        .await;

    let envelope: GetSubAccountsResponse = client
        .get_sub_accounts(&GetSubAccountsParams::default())
        .await
        .unwrap();
    let account = envelope.accounts.into_iter().next().unwrap();
    assert_eq!(
        account.dtmf_mode,
        Some(DtmfMode::Unknown("future_mode".into())),
    );
}

#[tokio::test]
async fn queue_empty_behavior_param_serializes_to_wire() {
    // The third value (`strict`) is why this is an enum, not a bool: a bool
    // would lose it. The param serializes to its bare wire string.
    use voip_ms::{QueueEmptyBehavior, SetQueueParams};

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "setQueue"))
        .and(query_param("leave_when_empty", "strict"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let params = SetQueueParams {
        leave_when_empty: Some(QueueEmptyBehavior::Strict),
        ..Default::default()
    };
    client.set_queue_raw(&params).await.unwrap();
}

#[tokio::test]
async fn queue_empty_behavior_response_deserializes_third_value() {
    use voip_ms::QueueEmptyBehavior;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getQueues"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "queues": [
                { "queue_name": "support", "leave_when_empty": "strict" }
            ]
        })))
        .mount(&server)
        .await;

    let envelope = client
        .get_queues(&voip_ms::GetQueuesParams::default())
        .await
        .unwrap();
    let queue = envelope.queues.into_iter().next().unwrap();
    assert_eq!(queue.leave_when_empty, Some(QueueEmptyBehavior::Strict));
}

#[tokio::test]
async fn per_struct_type_enum_serializes() {
    // The same field name (`type`) is a search mode here and a message
    // direction elsewhere; the per-struct override picks the right enum.
    use voip_ms::{GetSMSParams, MessageType, SearchDIDsUSAParams, SearchType};

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "searchDIDsUSA"))
        .and(query_param("type", "starts"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;
    client
        .search_dids_usa_raw(&SearchDIDsUSAParams {
            search_type: Some(SearchType::Starts),
            ..Default::default()
        })
        .await
        .unwrap();

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getSMS"))
        .and(query_param("type", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;
    client
        .get_sms_raw(&GetSMSParams {
            direction: Some(MessageType::Received),
            ..Default::default()
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn per_struct_enum_params_send_their_wire_value() {
    // `call_type` and `format` are enums only on these two methods; elsewhere
    // `call_type` is a `getCallTypes` code.
    use voip_ms::{
        CallRecordingType, GetCallRecordingsParams, GetVoicemailMessageFileParams,
        VoicemailFileFormat,
    };

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getCallRecordings"))
        .and(query_param("call_type", "outgoing"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;
    client
        .get_call_recordings_raw(&GetCallRecordingsParams {
            call_type: Some(CallRecordingType::Outgoing),
            ..Default::default()
        })
        .await
        .unwrap();

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getVoicemailMessageFile"))
        .and(query_param("format", "wav"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;
    client
        .get_voicemail_message_file_raw(&GetVoicemailMessageFileParams {
            format: Some(VoicemailFileFormat::Wav),
            ..Default::default()
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn message_type_response_deserializes_numeric_wire() {
    // VoIP.ms returns the SMS `type` as a bare JSON number (1 = received,
    // 0 = sent), not a string -- the enum deserializer must tolerate that.
    use voip_ms::MessageType;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getSMS"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "sms": [
                { "id": 1, "type": 1 },
                { "id": 2, "type": 0 }
            ]
        })))
        .mount(&server)
        .await;

    let envelope = client
        .get_sms(&voip_ms::GetSMSParams::default())
        .await
        .unwrap();
    let msgs = envelope.sms;
    assert_eq!(msgs[0].direction, Some(MessageType::Received));
    assert_eq!(msgs[1].direction, Some(MessageType::Sent));
}

#[tokio::test]
async fn empty_collection_status_yields_empty_response() {
    // VoIP.ms answers an empty SMS list with `{"status": "no_sms"}` and no
    // `sms` field. For the typed call that is an empty list, not an error:
    // it succeeds with an empty `sms`. The `*_raw` escape hatch keeps the
    // verbatim contract and still surfaces it as `Error::Api`.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getSMS"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "no_sms" })))
        .mount(&server)
        .await;

    let envelope = client
        .get_sms(&voip_ms::GetSMSParams::default())
        .await
        .unwrap();
    assert_eq!(envelope.status, ApiStatus::NoSMS);
    assert!(envelope.sms.is_empty());

    let err = client
        .get_sms_raw(&voip_ms::GetSMSParams::default())
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Api(ApiStatus::NoSMS)), "got {err:?}");
}

#[tokio::test]
async fn an_empty_port_list_nested_under_invalid_yields_empty_response() {
    // The live answer for an account with no port requests: `invalid`, with
    // the empty-list code nested under `error`. The typed call reads it as
    // `no_ports` and succeeds empty; the raw call reports `no_ports`.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getLNPList"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "invalid",
            "error": [{ "code": "no_ports", "description": "Theres no ports to show." }],
            "message": "invalid"
        })))
        .mount(&server)
        .await;

    let params = voip_ms::GetLNPListParams::default();
    let envelope = client.get_lnp_list(&params).await.unwrap();
    assert_eq!(envelope.status, ApiStatus::NoPorts);
    assert!(envelope.list.is_empty());

    let err = client.get_lnp_list_raw(&params).await.unwrap_err();
    assert!(matches!(err, Error::Api(ApiStatus::NoPorts)), "got {err:?}");
}

#[tokio::test]
async fn a_sub_account_lookup_that_matches_none_yields_empty_response() {
    // `getSubAccounts` with `account` set to a name the account does not have
    // answers `no_subaccount` (confirmed live).
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getSubAccounts"))
        .and(query_param("account", "100000_alice"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "status": "no_subaccount" })),
        )
        .mount(&server)
        .await;

    let params = voip_ms::GetSubAccountsParams {
        account: Some("100000_alice".to_string()),
    };
    let envelope = client.get_sub_accounts(&params).await.unwrap();
    assert_eq!(envelope.status, ApiStatus::NoSubaccount);
    assert!(envelope.accounts.is_empty());

    let err = client.get_sub_accounts_raw(&params).await.unwrap_err();
    assert!(
        matches!(err, Error::Api(ApiStatus::NoSubaccount)),
        "got {err:?}"
    );
}

#[tokio::test]
async fn real_error_no_status_still_errors() {
    // `no_*` codes that signal a genuine failure (rather than an empty list)
    // are still surfaced as `Error::Api`.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "no_provision" })))
        .mount(&server)
        .await;

    let err = client
        .e911_provision_raw(&voip_ms::E911ProvisionParams::default())
        .await
        .unwrap_err();
    assert!(
        matches!(err, Error::Api(ApiStatus::NoProvision)),
        "got {err:?}"
    );
}

#[tokio::test]
async fn integer_coded_enum_round_trips() {
    // billing_type is a numeric coded enum on the wire (1 = per minute,
    // 2 = flat); it serializes to the digit and parses back from a number.
    use voip_ms::{DidBillingType, GetDIDsInfoParams, SetDIDBillingTypeParams};

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "setDIDBillingType"))
        .and(query_param("billing_type", "2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;
    client
        .set_did_billing_type_raw(&SetDIDBillingTypeParams {
            billing_type: Some(DidBillingType::Flat),
            ..Default::default()
        })
        .await
        .unwrap();

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getDIDsInfo"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "dids": [ { "did": "5551234567", "billing_type": 1 } ]
        })))
        .mount(&server)
        .await;
    let envelope = client
        .get_dids_info(&GetDIDsInfoParams::default())
        .await
        .unwrap();
    let did = envelope.dids.into_iter().next().unwrap();
    assert_eq!(did.billing_type, Some(DidBillingType::PerMinute));
}

#[tokio::test]
async fn seconds_param_serializes_value_and_sentinel() {
    // A queue duration is a count of seconds OR a no-limit sentinel that
    // serializes to its documented word (`none` / `unlimited`).
    use voip_ms::{Seconds, SetQueueParams, WaitTime};

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "setQueue"))
        .and(query_param("retry_timer", "30"))
        .and(query_param("wrapup_time", "none"))
        .and(query_param("maximum_wait_time", "unlimited"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    client
        .set_queue_raw(&SetQueueParams {
            retry_timer: Some(Seconds::Value(30)),
            wrapup_time: Some(Seconds::Unlimited),
            maximum_wait_time: Some(WaitTime::Unlimited),
            ..Default::default()
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn seconds_response_deserializes_number_and_sentinel() {
    use voip_ms::{Seconds, WaitTime};

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getQueues"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "queues": [
                { "queue_name": "q", "retry_timer": 30, "maximum_wait_time": "unlimited" }
            ]
        })))
        .mount(&server)
        .await;

    let envelope = client
        .get_queues(&voip_ms::GetQueuesParams::default())
        .await
        .unwrap();
    let queue = envelope.queues.into_iter().next().unwrap();
    assert_eq!(queue.retry_timer, Some(Seconds::Value(30)));
    assert_eq!(queue.maximum_wait_time, Some(WaitTime::Unlimited));
}

#[tokio::test]
async fn fax_message_folder_is_free_text_not_voicemail_enum() {
    // `folder` is a `VoicemailFolder` enum on voicemail methods, but a fax
    // folder is a free-text name (`SENT`/`ALL`/user-created) outside that
    // variant set; `getFaxMessages.folder` must stay a `String` so it
    // serializes verbatim. (Regression: the global `folder` override once
    // mistyped this as `VoicemailFolder`.)
    use voip_ms::GetFAXMessagesParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getFaxMessages"))
        .and(query_param("folder", "SENT"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    client
        .get_fax_messages_raw(&GetFAXMessagesParams {
            folder: Some("SENT".into()),
            ..Default::default()
        })
        .await
        .unwrap();
}

#[test]
fn single_object_list_field_coerces_to_one_element_vec() {
    use voip_ms::GetVoicemailMessageFileResponse;

    // A fetch-one method returns its list field as a bare object, not a
    // one-element array; the tolerant deserializer wraps it into a `Vec`.
    let single: GetVoicemailMessageFileResponse = serde_json::from_value(json!({
        "status": "success",
        "message": { "mailbox": "1001", "folder": "INBOX", "message_num": "1", "data": "Zm9v" }
    }))
    .unwrap();
    let msgs = single.message;
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].data.as_deref(), Some("Zm9v"));

    // A genuine array is preserved as-is (no regression).
    let many: GetVoicemailMessageFileResponse = serde_json::from_value(json!({
        "status": "success",
        "message": [
            { "message_num": "1", "data": "Zm9v" },
            { "message_num": "2", "data": "YmFy" }
        ]
    }))
    .unwrap();
    assert_eq!(many.message.len(), 2);

    // A null / absent list field stays empty.
    let empty: GetVoicemailMessageFileResponse =
        serde_json::from_value(json!({ "status": "success", "message": null })).unwrap();
    assert!(empty.message.is_empty());
}

#[test]
fn callerid_accepts_named_display_form() {
    use voip_ms::{GetFAXMessagesResponse, GetVoicemailMessagesResponse};

    // VoIP.ms fills `callerid` on an inbound message with the caller's
    // display form -- a name and number in angle brackets -- not a bare
    // number. Typed as `String`, the whole envelope must still deserialize.
    let vm: GetVoicemailMessagesResponse = serde_json::from_value(json!({
        "status": "success",
        "messages": [{
            "mailbox": "1001",
            "folder": "INBOX",
            "message_num": "1",
            "callerid": "PARKWOODSDENTAL <4164442828>",
            "duration": "00:00:06"
        }]
    }))
    .unwrap();
    let messages = vm.messages;
    assert_eq!(
        messages[0].caller_id.as_deref(),
        Some("PARKWOODSDENTAL <4164442828>")
    );

    // A purely numeric caller ID still round-trips as its string form.
    let fax: GetFAXMessagesResponse = serde_json::from_value(json!({
        "status": "success",
        "faxes": [{ "id": "42", "callerid": "5552341234" }]
    }))
    .unwrap();
    let faxes = fax.faxes;
    assert_eq!(faxes[0].caller_id.as_deref(), Some("5552341234"));
}

#[test]
fn voicemail_message_date_accepts_full_timestamp() {
    use voip_ms::GetVoicemailMessagesResponse;

    // VoIP.ms fills `date` on a voicemail message with a full timestamp, not
    // a bare date. Typed as `NaiveDate`, this failed with "trailing input".
    let vm: GetVoicemailMessagesResponse = serde_json::from_value(json!({
        "status": "success",
        "messages": [{
            "mailbox": "1001",
            "folder": "INBOX",
            "message_num": "1",
            "date": "2023-06-26 15:37:05",
            "duration": "00:00:06"
        }]
    }))
    .unwrap();
    let messages = vm.messages;
    assert_eq!(
        messages[0].date.as_ref().and_then(voip_ms::Reported::get),
        Some(voip_ms::WallClock::Bare(
            chrono::NaiveDate::from_ymd_opt(2023, 6, 26)
                .unwrap()
                .and_hms_opt(15, 37, 5)
                .unwrap()
        ))
    );
}

/// A `getVoicemailMessages` envelope as VoIP.ms sends it for a mailbox in
/// `America/Toronto`: one row either side of the 2026-03-08 spring-forward, one
/// in the hour the 2026-11-01 fall-back repeats, and one with no date.
fn voicemail_messages_envelope() -> Value {
    json!({
        "status": "success",
        "messages": [
            { "mailbox": 101, "message_num": "1", "date": "2026-03-08 01:30:00" },
            { "mailbox": 101, "message_num": "2", "date": "2026-03-08 03:30:00" },
            { "mailbox": 101, "message_num": "3", "date": "2026-11-01 01:30:00" },
            { "mailbox": 101, "message_num": "4", "date": "" },
        ],
    })
}

/// What [`voicemail_messages_envelope`]'s rows read as once qualified in
/// `America/Toronto`.
fn assert_voicemail_messages_in_toronto(messages: &[voip_ms::GetVoicemailMessagesResponseMessage]) {
    use voip_ms::{Reported, WallClock};

    let dates: Vec<_> = messages
        .iter()
        .map(|m| m.date.as_ref().and_then(Reported::get))
        .collect();
    let zoned = |at: &str| {
        Some(WallClock::Zoned(
            chrono::DateTime::parse_from_rfc3339(at).unwrap(),
        ))
    };
    assert_eq!(dates[0], zoned("2026-03-08T01:30:00-05:00"));
    assert_eq!(dates[1], zoned("2026-03-08T03:30:00-04:00"));
    // 01:30 happens twice that night, so no offset is guessed at.
    assert_eq!(
        dates[2],
        Some(WallClock::Bare(
            chrono::NaiveDate::from_ymd_opt(2026, 11, 1)
                .unwrap()
                .and_hms_opt(1, 30, 0)
                .unwrap()
        ))
    );
    assert_eq!(dates[3], None);
    // Either side of the change names the same kind of instant: 06:30 UTC and
    // 07:30 UTC, an hour apart as the wall clocks are two.
    let utc = |i: usize| {
        dates[i]
            .and_then(|d| d.zoned())
            .map(|d| d.to_utc().to_rfc3339())
    };
    assert_eq!(utc(0).as_deref(), Some("2026-03-08T06:30:00+00:00"));
    assert_eq!(utc(1).as_deref(), Some("2026-03-08T07:30:00+00:00"));
}

#[tokio::test]
async fn typed_voicemail_messages_in_zone_qualifies_each_row() {
    // One request, and no zone on it: the method takes none, so the zone comes
    // from the caller and is applied to the response.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getVoicemailMessages"))
        .and(query_param("mailbox", "101"))
        .and(query_param_is_missing("timezone"))
        .respond_with(ResponseTemplate::new(200).set_body_json(voicemail_messages_envelope()))
        .expect(1)
        .mount(&server)
        .await;

    let response = client
        .get_voicemail_messages_in_zone(
            &voip_ms::GetVoicemailMessagesParams::new(101),
            chrono_tz::America::Toronto,
        )
        .await
        .unwrap();
    assert_voicemail_messages_in_toronto(&response.messages);
}

#[tokio::test]
async fn typed_voicemail_messages_without_a_zone_stay_bare() {
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getVoicemailMessages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(voicemail_messages_envelope()))
        .mount(&server)
        .await;

    let response = client
        .get_voicemail_messages(&voip_ms::GetVoicemailMessagesParams::new(101))
        .await
        .unwrap();
    let date = response.messages[0]
        .date
        .as_ref()
        .and_then(voip_ms::Reported::get);
    assert_eq!(
        date,
        Some(voip_ms::WallClock::Bare(
            chrono::NaiveDate::from_ymd_opt(2026, 3, 8)
                .unwrap()
                .and_hms_opt(1, 30, 0)
                .unwrap()
        ))
    );
}

#[tokio::test]
async fn a_raw_voicemail_messages_call_is_qualified_by_attach_zone() {
    // The raw envelope is what VoIP.ms sent; `attach_zone` over the paths
    // `zone_timestamps` names is the step a raw caller takes before
    // deserializing.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getVoicemailMessages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(voicemail_messages_envelope()))
        .mount(&server)
        .await;

    let mut envelope = client
        .call_raw("getVoicemailMessages", &json!({ "mailbox": 101 }))
        .await
        .unwrap();
    assert_eq!(envelope["messages"][0]["date"], "2026-03-08 01:30:00");

    let timestamps = voip_ms::zone_timestamps("getVoicemailMessages")
        .unwrap()
        .paths;
    voip_ms::attach_zone(&mut envelope, chrono_tz::America::Toronto, timestamps);
    assert_eq!(envelope["messages"][0]["date"], "2026-03-08 01:30:00-05:00");
    assert_eq!(envelope["messages"][1]["date"], "2026-03-08 03:30:00-04:00");
    assert_eq!(
        envelope["messages"][2]["date"],
        "2026-11-01 01:30:00 America/Toronto"
    );
    assert_eq!(envelope["messages"][3]["date"], "");

    let typed: voip_ms::GetVoicemailMessagesResponse = serde_json::from_value(envelope).unwrap();
    assert_voicemail_messages_in_toronto(&typed.messages);
}

#[tokio::test]
async fn a_single_voicemail_message_is_qualified_on_both_routes() {
    // A one-message mailbox comes back as the object itself, not a list of one.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getVoicemailMessages"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "messages": { "mailbox": 101, "message_num": "17", "date": "2026-09-22 18:47:40" },
        })))
        .expect(2)
        .mount(&server)
        .await;

    let expected = Some(voip_ms::WallClock::Zoned(
        chrono::DateTime::parse_from_rfc3339("2026-09-22T18:47:40-04:00").unwrap(),
    ));
    let params = voip_ms::GetVoicemailMessagesParams::new(101);

    let typed = client
        .get_voicemail_messages_in_zone(&params, chrono_tz::America::Toronto)
        .await
        .unwrap();
    assert_eq!(typed.messages.len(), 1);
    assert_eq!(
        typed.messages[0]
            .date
            .as_ref()
            .and_then(voip_ms::Reported::get),
        expected
    );

    let mut envelope = client.get_voicemail_messages_raw(&params).await.unwrap();
    voip_ms::attach_zone(
        &mut envelope,
        chrono_tz::America::Toronto,
        voip_ms::zone_timestamps("getVoicemailMessages")
            .unwrap()
            .paths,
    );
    assert_eq!(envelope["messages"]["date"], "2026-09-22 18:47:40-04:00");
    let raw: voip_ms::GetVoicemailMessagesResponse = serde_json::from_value(envelope).unwrap();
    assert_eq!(
        raw.messages[0]
            .date
            .as_ref()
            .and_then(voip_ms::Reported::get),
        expected
    );
}

#[test]
fn zone_timestamps_names_each_zone_source_and_its_paths() {
    use voip_ms::{SERVER_ZONE, TimestampZone, ZoneTimestamps};

    assert_eq!(
        voip_ms::zone_timestamps("getVoicemailMessages"),
        Some(ZoneTimestamps {
            zone: TimestampZone::Supplied,
            paths: &["/messages/*/date"],
        })
    );
    assert_eq!(
        voip_ms::zone_timestamps("getDIDsInfo"),
        Some(ZoneTimestamps {
            zone: TimestampZone::Server,
            paths: &["/dids/*/order_date"],
        })
    );
    assert_eq!(TimestampZone::Server.zone(), Some(SERVER_ZONE));
    assert_eq!(TimestampZone::Supplied.zone(), None);
    // The two lookups do not overlap: a timestamp is qualified one way.
    assert_eq!(voip_ms::zone_timestamps("getCDR"), None);
    assert_eq!(voip_ms::offset_timestamps("getVoicemailMessages"), None);
    assert_eq!(voip_ms::zone_timestamps("someBrandNewMethod"), None);
}

#[tokio::test]
async fn a_server_zone_method_qualifies_its_timestamps_on_its_own() {
    // `order_date` is recorded in the server zone: a DID ordered live between
    // 17:19:00 and 17:19:32 UTC on 2026-09-23 reported 13:19:31. The typed read
    // qualifies each row at its own instant, and leaves the repeated hour bare.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getDIDsInfo"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "dids": [
                { "did": "6474785865", "order_date": "2026-09-23 13:19:31" },
                { "did": "6474782641", "order_date": "2026-01-08 11:43:17" },
                { "did": "6474785907", "order_date": "2026-11-01 01:30:00" },
            ],
        })))
        .expect(1)
        .mount(&server)
        .await;

    let dids = client
        .get_dids_info(&voip_ms::GetDIDsInfoParams::default())
        .await
        .unwrap()
        .dids;
    let order_date = |i: usize| dids[i].order_date.as_ref().and_then(voip_ms::Reported::get);
    assert_eq!(
        order_date(0)
            .and_then(|d| d.zoned())
            .map(|d| d.to_utc().to_rfc3339()),
        Some("2026-09-23T17:19:31+00:00".to_string())
    );
    assert_eq!(
        order_date(1).map(|d| d.to_string()),
        Some("2026-01-08 11:43:17-05:00".to_string())
    );
    assert!(matches!(order_date(2), Some(voip_ms::WallClock::Bare(_))));
}

#[test]
fn termination_rates_route_is_a_list() {
    use voip_ms::GetTerminationRatesResponse;

    // VoIP.ms returns `route` as a one-element list of `{value, description}`,
    // not a bare object. Typed as a single object, deserializing the array
    // mapped its first element positionally onto the `value` field and failed
    // with "expected string or number, got {...}".
    let resp: GetTerminationRatesResponse = serde_json::from_value(json!({
        "status": "success",
        "route": [{ "value": "1", "description": "Value" }],
        "rates": [{
            "destination": "Canada - 204 Manitoba",
            "prefix": "1204",
            "increment": "6",
            "rate": 0.0052
        }]
    }))
    .unwrap();

    let route = resp.route.first().expect("one route entry");
    assert_eq!(route.value, Some(1));
    assert_eq!(route.description.as_deref(), Some("Value"));
    assert_eq!(resp.rates[0].prefix, Some(1204));
    assert_eq!(resp.rates[0].rate, Some(Decimal::new(52, 4)));
}

#[test]
fn e911_address_types_is_a_list() {
    use voip_ms::E911AddressTypesResponse;

    // The address types come back as a list of `{value, description}` catalog
    // entries (like every other reference catalog), not flattened scalars.
    let resp: E911AddressTypesResponse = serde_json::from_value(json!({
        "status": "success",
        "types": [
            { "value": "Apartment", "description": "Apartment" },
            { "value": "Basement", "description": "Basement" }
        ]
    }))
    .unwrap();

    assert_eq!(resp.types.len(), 2);
    assert_eq!(resp.types[0].value.as_deref(), Some("Apartment"));
    assert_eq!(resp.types[1].description.as_deref(), Some("Basement"));
}

#[test]
fn search_fax_area_code_can_is_a_ratecenter_list() {
    use voip_ms::SearchFAXAreaCodeCANResponse;

    // Matching area codes return `ratecenters` as a list of
    // `{area_code, available, ratecenter}` objects; typed as a scalar it
    // failed with "expected string, number, or bool, got [{...}]".
    let resp: SearchFAXAreaCodeCANResponse = serde_json::from_value(json!({
        "status": "success",
        "ratecenters": [
            { "area_code": "514", "available": "yes", "ratecenter": "ILE-PERROT" },
            { "area_code": "514", "available": "yes", "ratecenter": "LACHINE" },
            { "area_code": "514", "available": "yes", "ratecenter": "POINTE-CLAIRE" },
            { "area_code": "514", "available": "yes", "ratecenter": "STE-GENEVIEVE" },
            { "area_code": "514", "available": "yes", "ratecenter": "ROXBORO" }
        ]
    }))
    .unwrap();

    assert_eq!(resp.rate_centers.len(), 5);
    assert_eq!(resp.rate_centers[0].area_code, Some(514));
    assert_eq!(resp.rate_centers[0].available, Some(true));
    assert_eq!(
        resp.rate_centers[0].rate_center.as_deref(),
        Some("ILE-PERROT")
    );
    assert_eq!(resp.rate_centers[4].rate_center.as_deref(), Some("ROXBORO"));
}

#[test]
fn search_fax_area_code_usa_is_a_ratecenter_list() {
    use voip_ms::SearchFAXAreaCodeUSAResponse;

    // Same shape as the Canadian variant: a list of
    // `{area_code, available, ratecenter}` objects.
    let resp: SearchFAXAreaCodeUSAResponse = serde_json::from_value(json!({
        "status": "success",
        "ratecenters": [
            { "area_code": "415", "available": "yes", "ratecenter": "BELVEDERE (MARIN)" }
        ]
    }))
    .unwrap();

    assert_eq!(resp.rate_centers.len(), 1);
    assert_eq!(resp.rate_centers[0].area_code, Some(415));
    assert_eq!(resp.rate_centers[0].available, Some(true));
    assert_eq!(
        resp.rate_centers[0].rate_center.as_deref(),
        Some("BELVEDERE (MARIN)")
    );
}

#[test]
fn search_fax_area_code_empty_is_success() {
    use voip_ms::{SearchFAXAreaCodeCANResponse, SearchFAXAreaCodeUSAResponse};

    // Area codes with zero matches return `{"status":"success"}` with no
    // `ratecenters` field at all; the list must default to empty, not fail.
    let can: SearchFAXAreaCodeCANResponse =
        serde_json::from_value(json!({ "status": "success" })).unwrap();
    assert!(can.rate_centers.is_empty());

    let usa: SearchFAXAreaCodeUSAResponse =
        serde_json::from_value(json!({ "status": "success" })).unwrap();
    assert!(usa.rate_centers.is_empty());
}

#[test]
fn fax_numbers_info_did_accepts_dotted_string() {
    use voip_ms::GetFAXNumbersInfoResponse;

    // A fax number's `did` arrives dotted (`647.948.4755`), not as a bare
    // integer. Typed `u64`, it failed with "invalid digit found in string".
    let resp: GetFAXNumbersInfoResponse = serde_json::from_value(json!({
        "status": "success",
        "numbers": [{ "id": "0000", "did": "647.948.4755" }]
    }))
    .unwrap();

    assert_eq!(resp.numbers[0].did.as_deref(), Some("647.948.4755"));
}

#[test]
fn fax_number_settings_read_as_the_types_they_are_written_with() {
    use voip_ms::{GetFAXNumbersInfoResponse, SetFAXNumberInfoParams};

    // A live row: `retry` and `attach_file` are the `url_callback_retry` and
    // `email_attach_file` switches, and `max_attempts` is undocumented.
    let resp: GetFAXNumbersInfoResponse = serde_json::from_value(json!({
        "status": "success",
        "numbers": [{
            "id": "33204",
            "did": "647.945.9597",
            "retry": "1",
            "attach_file": "0",
            "max_attempts": "5"
        }]
    }))
    .unwrap();
    let number = &resp.numbers[0];
    assert_eq!(number.retry, Some(true));
    assert_eq!(number.attach_file, Some(false));
    assert_eq!(number.max_attempts, Some(5));

    let params = SetFAXNumberInfoParams {
        did: number.did.clone(),
        url_callback_retry: number.retry,
        email_attach_file: number.attach_file,
        max_attempts: number.max_attempts,
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&params).unwrap(),
        json!({
            "did": "647.945.9597",
            "email_attach_file": "0",
            "url_callback_retry": "1",
            "max_attempts": 5
        })
    );
}

#[test]
fn conference_members_and_phonebook_groups_read_the_list_key_sent() {
    use voip_ms::{GetConferenceMembersResponse, GetPhonebookGroupsResponse};

    // Live envelopes: the lists arrive under `member` and `phonebook_groups`,
    // where the docs print `members` and `phonebooks`.
    let members: GetConferenceMembersResponse = serde_json::from_value(json!({
        "status": "success",
        "member": [{
            "admin": "no",
            "announce_join_leave": "no",
            "announce_only_user": "yes",
            "announce_user_count": "no",
            "announcement": "0",
            "description": "issue51-delete-me",
            "drop_silence": "yes",
            "jitter_buffer": "yes",
            "member": "7197",
            "moh_when_empty": "default",
            "name": "issue51-member",
            "pin": "4321",
            "quiet": "no",
            "silence_threshold": "2500",
            "start_muted": "no",
            "talk_detection": "yes",
            "talking_threshold": "160"
        }]
    }))
    .unwrap();
    assert_eq!(members.members.len(), 1);
    assert_eq!(members.members[0].member, Some(7197));
    assert_eq!(members.members[0].pin.as_deref(), Some("4321"));

    let groups: GetPhonebookGroupsResponse = serde_json::from_value(json!({
        "status": "success",
        "phonebook_groups": [{
            "members": "",
            "name": "issue51-group",
            "phonebook_group": "17582"
        }]
    }))
    .unwrap();
    assert_eq!(groups.phonebook_groups.len(), 1);
    assert_eq!(groups.phonebook_groups[0].phonebook_group, Some(17582));
}

#[test]
fn a_did_reads_back_the_fields_the_docs_omit() {
    use voip_ms::{GetDIDsInfoResponse, InboundDialingMode, SmsDialingMode};

    let resp: GetDIDsInfoResponse = serde_json::from_value(json!({
        "status": "success",
        "dids": [{
            "did": "6474781287",
            "dialmode": "2",
            "inbound_dialing_mode": "1",
            "mms_available": 1,
            "record_calls": "1",
            "sms_sipaccount": "552036_demo",
            "sms_sipaccount_enabled": "1",
            "transcription_start_delay": "10",
            "voicemail_threshold": "15",
            "webhook": "https://example.com/hook",
            "webhook_enabled": "1"
        }]
    }))
    .unwrap();

    let did = &resp.dids[0];
    assert_eq!(did.sms_dialing_mode, Some(SmsDialingMode::E164));
    assert_eq!(did.inbound_dialing_mode, Some(InboundDialingMode::E164));
    assert_eq!(did.mms_available, Some(true));
    assert_eq!(did.record_calls, Some(true));
    assert_eq!(did.sms_sip_account.as_deref(), Some("552036_demo"));
    assert_eq!(did.sms_sip_account_enabled, Some(true));
    assert_eq!(did.transcription_start_delay, Some(10));
    assert_eq!(did.voicemail_threshold, Some(15));
    assert_eq!(did.webhook.as_deref(), Some("https://example.com/hook"));
    assert_eq!(did.webhook_enabled, Some(true));
}

#[test]
fn did_and_sms_settings_the_wsdl_omits_are_sent_under_their_wire_names() {
    use voip_ms::{InboundDialingMode, SetDIDInfoParams, SetSMSParams, SmsDialingMode};

    // Each wire form below was sent live and read back on `getDIDsInfo`.
    let info = SetDIDInfoParams {
        inbound_dialing_mode: Some(InboundDialingMode::E164),
        transcription_summary: Some(true),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&info).unwrap(),
        json!({ "inbound_dialing_mode": "1", "transcription_summary": "yes" })
    );

    let sms = SetSMSParams {
        sms_dialing_mode: Some(SmsDialingMode::E164),
        webhook_enabled: Some(true),
        webhook: Some("https://example.com/hook".into()),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&sms).unwrap(),
        json!({
            "dialmode": "2",
            "webhook_enable": "1",
            "webhook": "https://example.com/hook"
        })
    );
}

#[test]
fn an_international_location_reads_fees_with_cents() {
    use voip_ms::{GetDIDsInternationalNationalResponse, rust_decimal::Decimal};

    // A live row (Belgium). A `u64` fee failed the whole response on `4.50`.
    let resp: GetDIDsInternationalNationalResponse = serde_json::from_value(json!({
        "status": "success",
        "locations": [{
            "area_code": "78",
            "channels": 2,
            "country": "BELGIUM",
            "location_id": "a8368",
            "location_name": "NATIONAL",
            "minute": "0.009000",
            "monthly": "4.50",
            "monthly_per_minute": "3.00",
            "setup": "4.50",
            "setup_per_minute": "0.00",
            "stock": 378
        }]
    }))
    .unwrap();

    let location = &resp.locations[0];
    assert_eq!(location.setup, Some(Decimal::new(450, 2)));
    assert_eq!(location.minute, Some(Decimal::new(9, 3)));
    assert_eq!(location.monthly, Some(Decimal::new(450, 2)));
}

#[test]
fn allow225_is_sent_as_one_or_zero() {
    use voip_ms::{CreateSubAccountParams, SetSubAccountParams};

    // Measured live: `allow225=1` and `allow225=0` each read back as sent.
    let on = SetSubAccountParams {
        id: Some(829236),
        allow225: Some(true),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&on).unwrap(),
        json!({ "id": 829236, "allow225": "1" })
    );

    let off = CreateSubAccountParams {
        allow225: Some(false),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&off).unwrap(),
        json!({ "allow225": "0" })
    );
}

#[test]
fn a_sub_account_reads_back_the_fields_the_docs_omit() {
    use voip_ms::DialingMode;

    // A live row carries these as strings; the docs' Output block lists none
    // of them.
    let resp: GetSubAccountsResponse = serde_json::from_value(json!({
        "status": "success",
        "accounts": [{
            "id": "829236",
            "allow225": "1",
            "dialing_mode": "2",
            "internal_extension_location": "1713",
            "transcription_start_delay": "10"
        }]
    }))
    .unwrap();

    let account = &resp.accounts[0];
    assert_eq!(account.allow225, Some(true));
    assert_eq!(account.dialing_mode, Some(DialingMode::Nanpa));
    assert_eq!(account.internal_extension_location, Some(1713));
    assert_eq!(account.transcription_start_delay, Some(10));
}

#[test]
fn lnp_list_status_is_a_string_keyed_map() {
    use voip_ms::GetLNPListStatusResponse;

    // `list_status` is a `code => description` map whose keys are data
    // (including an empty-string key). Typed as a scalar, it failed with
    // "expected string, number, or bool, got {...}".
    let resp: GetLNPListStatusResponse = serde_json::from_value(json!({
        "status": "success",
        "list_status": {
            "awaiting_documentation": "Awaiting Documentation",
            "cancelled": "Cancelled",
            "completed": "Completed",
            "": "Port cancel upon customer request"
        }
    }))
    .unwrap();

    assert_eq!(
        resp.list_status
            .get("awaiting_documentation")
            .map(String::as_str),
        Some("Awaiting Documentation")
    );
    assert_eq!(
        resp.list_status.get("").map(String::as_str),
        Some("Port cancel upon customer request")
    );
    assert_eq!(resp.list_status.len(), 4);
}

#[test]
fn locations_map_each_id_to_its_name_in_either_wire_form() {
    use std::collections::HashMap;
    use voip_ms::{DelLocationParams, GetLocationsResponse};

    // Both envelopes were read live: a list while the built-in location is the
    // only one, an object keyed by id once another exists.
    let only_built_in: GetLocationsResponse = serde_json::from_value(json!({
        "status": "success",
        "locations": ["Reachable by everyone"]
    }))
    .unwrap();
    assert_eq!(
        only_built_in.locations,
        HashMap::from([(0, "Reachable by everyone".to_string())])
    );

    let with_custom: GetLocationsResponse = serde_json::from_value(json!({
        "status": "success",
        "locations": { "0": "Reachable by everyone", "1713": "Office" }
    }))
    .unwrap();
    assert_eq!(
        with_custom.locations,
        HashMap::from([
            (0, "Reachable by everyone".to_string()),
            (1713, "Office".to_string()),
        ])
    );

    // The key is the id `delLocation` takes, with no conversion between.
    let (&id, name) = with_custom
        .locations
        .iter()
        .find(|(_, name)| *name == "Office")
        .unwrap();
    let params = DelLocationParams::new(name.clone(), id);
    assert_eq!(
        serde_json::to_value(&params).unwrap(),
        json!({ "name": "Office", "id": 1713 })
    );
}

#[test]
fn transcription_speakers_map_each_speaker_number_to_a_phone_number() {
    use std::collections::HashMap;
    use voip_ms::GetCallTranscriptionsResponse;

    // The docs' sample, as `json_encode` sends it: the speakers are numbered
    // from 1, so they arrive as an object rather than a list.
    let resp: GetCallTranscriptionsResponse = serde_json::from_value(json!({
        "status": "success",
        "transcriptions": [{
            "date": "2024-10-11 08:48:40",
            "duration": "00:07",
            "speakers": { "1": "3314315459", "2": "19283528012" },
            "locale": "en-US",
            "confidence": "94.18%",
            "recognized_phrases": [{
                "time": "2024-10-11 08:48:21",
                "duration": 2.84,
                "speaker": 2,
                "phrase": "That number has not yet been assigned."
            }]
        }]
    }))
    .unwrap();

    let transcription = &resp.transcriptions[0];
    assert_eq!(
        transcription.speakers,
        HashMap::from([
            (1, "3314315459".to_string()),
            (2, "19283528012".to_string()),
        ])
    );

    // A phrase's `speaker` is the key, with no conversion between.
    let speaker = transcription.recognized_phrases[0].speaker.unwrap();
    assert_eq!(
        transcription.speakers.get(&speaker).map(String::as_str),
        Some("19283528012")
    );
}

#[test]
fn report_estimated_hold_time_values_are_strings() {
    use voip_ms::GetReportEstimatedHoldTimeResponse;

    // The types catalog carries free-text values -- `value: "once"` with
    // `description: "Yes, only once"` -- not booleans. Typed `bool`, the
    // "Yes, only once" description failed the yes/no coercion.
    let resp: GetReportEstimatedHoldTimeResponse = serde_json::from_value(json!({
        "status": "success",
        "types": [
            { "value": "yes", "description": "Yes" },
            { "value": "no", "description": "No" },
            { "value": "once", "description": "Yes, only once" }
        ]
    }))
    .unwrap();

    assert_eq!(resp.types.len(), 3);
    assert_eq!(resp.types[2].value.as_deref(), Some("once"));
    assert_eq!(resp.types[2].description.as_deref(), Some("Yes, only once"));
}

#[test]
fn e911_info_is_a_list_of_records() {
    use voip_ms::E911InfoResponse;

    // A live answer for a DID with a provisioned address, its values replaced
    // by the docs' sample. `info` is a list holding the one record; read as a
    // single object, serde took the list positionally and failed on `did` with
    // "expected string, number, or bool, got {...}".
    let resp: E911InfoResponse = serde_json::from_value(json!({
        "info": [
            {
                "address_number": "401",
                "address_type": "Hanger",
                "city": "RICHMOND",
                "country": "US",
                "did": "7472127447",
                "email": "user@example.com",
                "full_name": "test",
                "language": "EN",
                "other_info": "",
                "state": "VA",
                "street_name": "W BROAD ST",
                "street_number": "23",
                "zip_code": "12345"
            }
        ],
        "status": "success"
    }))
    .unwrap();

    assert_eq!(resp.status, ApiStatus::Success);
    let [info] = resp.info.as_slice() else {
        panic!("expected one record, got {:?}", resp.info);
    };
    assert_eq!(info.did.as_deref(), Some("7472127447"));
    assert_eq!(info.full_name.as_deref(), Some("test"));
    assert_eq!(info.street_number.as_deref(), Some("23"));
    assert_eq!(info.street_name.as_deref(), Some("W BROAD ST"));
    assert_eq!(info.address_type.as_deref(), Some("Hanger"));
    assert_eq!(info.address_number.as_deref(), Some("401"));
    assert_eq!(info.city.as_deref(), Some("RICHMOND"));
    assert_eq!(info.state.as_deref(), Some("VA"));
    assert_eq!(info.zip_code.as_deref(), Some("12345"));
    assert_eq!(info.country.as_deref(), Some("US"));
    assert_eq!(info.language.as_deref(), Some("EN"));
    assert_eq!(info.email.as_deref(), Some("user@example.com"));
    assert_eq!(info.other_info, None);
}

#[tokio::test]
async fn e911_info_reports_a_did_without_e911_as_e911_disable() {
    // The live answer for a DID with no e911 record. The docs list the code as
    // `e911_disabled`; the server sends `e911_disable`.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "e911Info"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "e911_disable" })))
        .mount(&server)
        .await;

    let err = client
        .e911_info(&voip_ms::E911InfoParams {
            did: Some("7472127447".into()),
        })
        .await
        .unwrap_err();
    assert!(
        matches!(err, Error::Api(ApiStatus::E911Disable)),
        "got {err:?}"
    );
}

#[test]
fn lnp_list_is_a_list_of_orders() {
    use voip_ms::GetLNPListResponse;

    // `list` is a list of port orders, not flattened sibling scalars.
    let resp: GetLNPListResponse = serde_json::from_value(json!({
        "status": "success",
        "list": [
            { "portid": "0000", "numbers": "5551234567", "foc_date": "2019-01-08", "status": "processing" },
            { "portid": "1111", "numbers": "5551234568", "foc_date": false, "status": "completed" }
        ]
    }))
    .unwrap();

    assert_eq!(resp.list.len(), 2);
    assert_eq!(resp.list[0].port_id.as_deref(), Some("0000"));
    assert_eq!(resp.list[1].status.as_deref(), Some("completed"));
}

#[test]
fn lnp_notes_and_attach_list_are_lists() {
    use voip_ms::{GetLNPAttachListResponse, GetLNPNotesResponse};

    let notes: GetLNPNotesResponse = serde_json::from_value(json!({
        "status": "success",
        "list": [{ "note": "Order submitted.", "date": "2019-02-25", "time": "15:05:11" }]
    }))
    .unwrap();
    assert_eq!(notes.list.len(), 1);
    assert_eq!(notes.list[0].note.as_deref(), Some("Order submitted."));

    let attach: GetLNPAttachListResponse = serde_json::from_value(json!({
        "status": "success",
        "list": [{ "attachid": "000", "type": "pdf", "size": "151600" }]
    }))
    .unwrap();
    assert_eq!(attach.list.len(), 1);
    assert_eq!(attach.list[0].attachment_id.as_deref(), Some("000"));
}

#[test]
fn phone_number_identifier_fields_accept_formatted_strings() {
    use voip_ms::{GetForwardingsResponse, GetSMSResponse};

    // DID / peer-contact / caller-id fields are identifiers, not integers: they
    // can carry formatting, `+`, short codes, or non-NANP forms. Typed as `u64`
    // any of those failed integer parsing.
    let sms: GetSMSResponse = serde_json::from_value(json!({
        "status": "success",
        "sms": [{ "id": "1", "did": "+1 647-478-1287", "contact": "911" }]
    }))
    .unwrap();
    assert_eq!(sms.sms[0].did.as_deref(), Some("+1 647-478-1287"));
    assert_eq!(sms.sms[0].contact.as_deref(), Some("911"));

    let fwd: GetForwardingsResponse = serde_json::from_value(json!({
        "status": "success",
        "forwardings": [{ "forwarding": "1", "phone_number": "011 44 20 7946 0000" }]
    }))
    .unwrap();
    assert_eq!(
        fwd.forwardings[0].phone_number.as_deref(),
        Some("011 44 20 7946 0000")
    );
}

#[test]
fn callerid_override_fields_are_strings_with_minus_one_as_none() {
    use voip_ms::{GetForwardingsResponse, GetSubAccountsResponse};

    // Caller-ID override fields are phone-number strings, but voip.ms signals
    // "not set" with a `-1` sentinel (a value a real caller ID never takes),
    // which folds to `None`; a real (possibly formatted) value survives.
    let unset: GetSubAccountsResponse = serde_json::from_value(json!({
        "status": "success",
        "accounts": [{ "id": "1", "account": "a", "callerid_number": "-1", "default_e911": "" }]
    }))
    .unwrap();
    assert_eq!(unset.accounts[0].caller_id_number, None);
    assert_eq!(unset.accounts[0].default_e911, None);

    let set: GetSubAccountsResponse = serde_json::from_value(json!({
        "status": "success",
        "accounts": [{ "id": "1", "account": "a", "callerid_number": "+1 (647) 478-1287" }]
    }))
    .unwrap();
    assert_eq!(
        set.accounts[0].caller_id_number.as_deref(),
        Some("+1 (647) 478-1287")
    );

    let fwd: GetForwardingsResponse = serde_json::from_value(json!({
        "status": "success",
        "forwardings": [{ "forwarding": "1", "callerid_override": "-1" }]
    }))
    .unwrap();
    assert_eq!(fwd.forwardings[0].caller_id_override, None);
}

#[tokio::test]
async fn typed_get_cdr_decodes_alphanumeric_uniqueid() {
    // A CDR `uniqueid` can be alphanumeric (e.g. `12964421x41098i8c`), so the
    // field must be `String`: the earlier `u64` typing failed to deserialize a
    // real value outright.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getCDR"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "cdr": [{ "destination": "5551234567", "uniqueid": "12964421x41098i8c" }]
        })))
        .mount(&server)
        .await;

    let envelope = client.get_cdr(&GetCDRParams::default()).await.unwrap();
    let cdr = envelope.cdr.first().expect("expected at least one CDR row");
    assert_eq!(cdr.unique_id.as_deref(), Some("12964421x41098i8c"));
    assert_eq!(cdr.destination.as_deref(), Some("5551234567"));
}

#[tokio::test]
async fn typed_get_cdr_decodes_ip_and_useragent() {
    // `ip` and `useragent` are on the wire but absent from the docs' Output
    // block, so they reach the generated struct through an `additions` entry in
    // the overrides rather than the extractor. Most rows send them as `""`,
    // which folds to `None` like any other unset scalar. The populated values
    // here are the shape a live outbound call from a registered softphone
    // returned, truncated User-Agent included -- neither is guaranteed well
    // formed, which is why both stay `String` rather than becoming `IpAddr` or
    // a parsed agent.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getCDR"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "cdr": [
                {
                    "uniqueid": "128238059",
                    "ip": "203.0.113.7",
                    "useragent": "VoIP_ms Softphone/0.0.6 (build 2335157"
                },
                { "uniqueid": "128238060", "ip": "", "useragent": "" }
            ]
        })))
        .mount(&server)
        .await;

    let envelope = client.get_cdr(&GetCDRParams::default()).await.unwrap();
    assert_eq!(envelope.cdr[0].ip.as_deref(), Some("203.0.113.7"));
    assert_eq!(
        envelope.cdr[0].user_agent.as_deref(),
        Some("VoIP_ms Softphone/0.0.6 (build 2335157")
    );
    assert_eq!(envelope.cdr[1].ip, None);
    assert_eq!(envelope.cdr[1].user_agent, None);
}

#[tokio::test]
async fn typed_get_conference_decodes_unlimited_max_members() {
    // getConference reports an uncapped conference's max_members as the word
    // `Unlimited`; the earlier `u64` typing failed to deserialize it.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getConference"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "conference": [
                { "conference": "7397", "name": "lvt", "max_members": "Unlimited" },
                { "conference": "7398", "name": "capped", "max_members": "40" }
            ]
        })))
        .mount(&server)
        .await;

    let envelope = client
        .get_conference(&GetConferenceParams::default())
        .await
        .unwrap();
    assert_eq!(
        envelope.conference[0].max_members,
        Some(MaxMembers::Unlimited)
    );
    assert_eq!(
        envelope.conference[1].max_members,
        Some(MaxMembers::Value(40))
    );
}

#[tokio::test]
async fn record_listing_timezone_resolves_zone_to_its_window_number() {
    // VoIP.ms shifts its Eastern wall clocks by `timezone + 5` hours, so the
    // number that makes the window a zone's days is the zone's offset minus
    // Eastern's, less five. Kolkata (+5:30) against Eastern DST (-4) in July is
    // 5.5 + 4 - 5.
    use voip_ms::GetSMSParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getSMS"))
        .and(query_param("from", "2026-07-15"))
        .and(query_param("timezone", "4.50"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let params = GetSMSParams {
        from: Some("2026-07-15".into()),
        timezone: Some(voip_ms::chrono_tz::Asia::Kolkata),
        ..Default::default()
    };
    client.get_sms_raw(&params).await.unwrap();
}

#[tokio::test]
async fn cdr_timezone_resolves_its_window_number_from_date_from() {
    // The CDR variant anchors the resolution on `date_from` (a typed date).
    // New York keeps Eastern's own DST, so it is -5 in January and July alike.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getCDR"))
        .and(query_param("timezone", "-5"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let params = GetCDRParams {
        date_from: voip_ms::chrono::NaiveDate::from_ymd_opt(2026, 1, 15),
        date_to: voip_ms::chrono::NaiveDate::from_ymd_opt(2026, 1, 16),
        timezone: Some(voip_ms::chrono_tz::America::New_York),
        ..Default::default()
    };
    client.get_cdr_raw(&params).await.unwrap();
}

/// A record-listing date as the typed read qualifies it.
fn zoned(rfc3339: &str) -> Option<voip_ms::Reported<voip_ms::WallClock>> {
    Some(voip_ms::Reported::Parsed(voip_ms::WallClock::Zoned(
        voip_ms::chrono::DateTime::parse_from_rfc3339(rfc3339).unwrap(),
    )))
}

#[tokio::test]
async fn record_listing_without_a_zone_asks_for_utc_days() {
    // No zone means UTC days: in September, while Eastern is on DST, that is
    // -1, since `0` would report UTC+01:00.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getCDR"))
        .and(query_param("timezone", "-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "cdr": [{ "date": "2026-09-23 16:28:34", "seconds": "48" }],
        })))
        .expect(1)
        .mount(&server)
        .await;

    let params = GetCDRParams {
        date_from: voip_ms::chrono::NaiveDate::from_ymd_opt(2026, 9, 23),
        date_to: voip_ms::chrono::NaiveDate::from_ymd_opt(2026, 9, 23),
        ..Default::default()
    };
    let envelope = client.get_cdr(&params).await.unwrap();
    assert_eq!(envelope.cdr[0].date, zoned("2026-09-23T12:28:34-04:00"));
}

#[tokio::test]
async fn record_listing_timestamps_name_the_instant_whatever_was_sent() {
    // A call placed at 16:28:34 UTC on 2026-09-23 read back live at
    // `timezone=-4` as 13:28:34 -- an hour past its Eastern wall clock, because
    // the shift assumes UTC-5. Undoing the shift and resolving in the server
    // zone gives the real instant.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getCDR"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "cdr": [{ "date": "2026-09-23 13:28:34" }],
        })))
        .expect(1)
        .mount(&server)
        .await;

    let mut envelope = client
        .call_raw(
            "getCDR",
            &json!({ "date_from": "2026-09-23", "timezone": -4 }),
        )
        .await
        .unwrap();
    voip_ms::attach_offset(
        &mut envelope,
        voip_ms::TimezoneOffset::new(-4).unwrap(),
        voip_ms::offset_timestamps("getCDR").unwrap(),
    );
    let typed: voip_ms::GetCDRResponse = serde_json::from_value(envelope).unwrap();
    let date = typed.cdr[0].date.as_ref().and_then(voip_ms::Reported::get);
    assert_eq!(
        date.and_then(|d| d.zoned())
            .map(|d| d.to_utc().to_rfc3339()),
        Some("2026-09-23T16:28:34+00:00".to_string())
    );
}

#[tokio::test]
async fn record_listing_leaves_the_repeated_hour_bare() {
    // 06:30 at `timezone=0` on 2026-11-01 is 01:30 Eastern, which that night
    // happens twice; either offset would be a guess. It comes back bare on the
    // Eastern clock its resolved neighbor uses, not the shifted one.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getCDR"))
        .and(query_param("timezone", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "cdr": [{ "date": "2026-11-01 06:30:00" }, { "date": "2026-11-01 08:30:00" }],
        })))
        .expect(1)
        .mount(&server)
        .await;

    let params = GetCDRParams {
        // November 2: Eastern is back on -5, so UTC days are `0`.
        date_from: voip_ms::chrono::NaiveDate::from_ymd_opt(2026, 11, 2),
        ..Default::default()
    };
    let envelope = client.get_cdr(&params).await.unwrap();
    assert_eq!(
        envelope.cdr[0].date,
        Some(voip_ms::Reported::Parsed(voip_ms::WallClock::Bare(
            voip_ms::chrono::NaiveDate::from_ymd_opt(2026, 11, 1)
                .unwrap()
                .and_hms_opt(1, 30, 0)
                .unwrap()
        )))
    );
    assert_eq!(envelope.cdr[1].date, zoned("2026-11-01T03:30:00-05:00"));
}

#[tokio::test]
async fn record_listing_timestamps_qualify_a_single_bare_record() {
    // VoIP.ms returns a one-row list as a bare object; the timestamp in it is
    // reached and qualified the same way a list element's is.
    use voip_ms::GetSMSParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getSMS"))
        .and(query_param("timezone", "0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "sms": { "id": "111120", "date": "2026-03-30 10:24:16" },
        })))
        .expect(1)
        .mount(&server)
        .await;

    // No start date, so no window to match: `0` goes out and is undone.
    let envelope = client.get_sms(&GetSMSParams::default()).await.unwrap();
    assert_eq!(envelope.sms[0].date, zoned("2026-03-30T05:24:16-04:00"));
}

#[tokio::test]
async fn record_listing_odd_timestamp_costs_only_its_own_row() {
    // Text that is not a wall clock is left as it arrived by `attach_offset`
    // and degrades to `Unreadable`; it is not the unqualified value the guard
    // refuses, so the rows beside it still read.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getCDR"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "cdr": [
                { "date": "2026-02-30 00:00:00", "uniqueid": "1" },
                { "date": "2026-09-23T17:28:34", "uniqueid": "2" },
                { "date": "2026-09-23 17:28:34", "uniqueid": "3" },
            ],
        })))
        .expect(1)
        .mount(&server)
        .await;

    let params = GetCDRParams {
        // A January start sends `0`, which moves every row back five hours.
        date_from: voip_ms::chrono::NaiveDate::from_ymd_opt(2026, 1, 15),
        ..Default::default()
    };
    let envelope = client.get_cdr(&params).await.unwrap();
    assert_eq!(
        envelope.cdr[0].date,
        Some(voip_ms::Reported::Unreadable("2026-02-30 00:00:00".into()))
    );
    assert_eq!(
        envelope.cdr[1].date,
        Some(voip_ms::Reported::Unreadable("2026-09-23T17:28:34".into()))
    );
    assert_eq!(envelope.cdr[2].date, zoned("2026-09-23T12:28:34-04:00"));
}

#[tokio::test]
async fn record_listing_blank_timestamp_does_not_lose_the_response() {
    // A blank `date` is one record's missing value, not a broken envelope: it
    // folds to `None` and every other record still deserializes.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getCDR"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "cdr": [
                { "date": "", "uniqueid": "1" },
                { "date": "0000-00-00 00:00:00", "uniqueid": "2" },
                { "date": "2026-09-16 19:14:35", "uniqueid": "3" },
            ],
        })))
        .expect(1)
        .mount(&server)
        .await;

    let envelope = client.get_cdr(&GetCDRParams::default()).await.unwrap();
    assert_eq!(envelope.cdr.len(), 3);
    assert_eq!(envelope.cdr[0].date, None);
    assert_eq!(envelope.cdr[1].date, None);
    assert_eq!(envelope.cdr[2].date, zoned("2026-09-16T14:14:35-04:00"));
}

#[tokio::test]
async fn record_listing_half_hour_zone_round_trips_its_fraction() {
    // The live API honors a fractional number: the call at 16:28:34 UTC read
    // at `5.5` came back as 22:58:34. Kolkata in September sends 4.5, and the
    // qualified timestamp is the same instant.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getCDR"))
        .and(query_param("timezone", "4.50"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "cdr": [{ "date": "2026-09-23 21:58:34" }],
        })))
        .expect(1)
        .mount(&server)
        .await;

    let params = GetCDRParams {
        date_from: voip_ms::chrono::NaiveDate::from_ymd_opt(2026, 9, 23),
        date_to: voip_ms::chrono::NaiveDate::from_ymd_opt(2026, 9, 23),
        timezone: Some(voip_ms::chrono_tz::Asia::Kolkata),
        ..Default::default()
    };
    let envelope = client.get_cdr(&params).await.unwrap();
    assert_eq!(envelope.cdr[0].date, zoned("2026-09-23T12:28:34-04:00"));
}

#[tokio::test]
async fn record_listing_timezone_without_a_query_date_errors() {
    // A zone with neither a start nor an end date has no day to resolve its
    // window at; the call fails before any request is sent.
    use voip_ms::{GetSMSParams, TimezoneOffsetError};

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(0)
        .mount(&server)
        .await;

    let params = GetSMSParams {
        timezone: Some(voip_ms::chrono_tz::America::New_York),
        ..Default::default()
    };
    let err = client.get_sms_raw(&params).await.unwrap_err();
    assert!(matches!(
        err,
        Error::InvalidParams(ParamsError::Timezone(TimezoneOffsetError::MissingQueryDate))
    ));
}

#[tokio::test]
async fn record_listing_window_falls_back_to_the_end_date() {
    // With only `to`, the window's day is still resolved -- here UTC in July,
    // during Eastern DST, is -1 -- rather than sending `0`, which would match
    // UTC+01:00 days.
    use voip_ms::GetSMSParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getSMS"))
        .and(query_param("to", "2026-07-15"))
        .and(query_param("timezone", "-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let params = GetSMSParams {
        to: Some("2026-07-15".into()),
        ..Default::default()
    };
    client.get_sms_raw(&params).await.unwrap();
}

#[tokio::test]
async fn record_listing_unparseable_date_errors_without_a_zone_too() {
    // An unparseable date fails the same way whether or not a zone is named,
    // rather than falling back to a number chosen for no day. The error names
    // the date param, not the timezone the caller may never have set.
    use voip_ms::GetSMSParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(0)
        .mount(&server)
        .await;

    for timezone in [None, Some(voip_ms::chrono_tz::America::New_York)] {
        let params = GetSMSParams {
            from: Some("15/07/2026".into()),
            timezone,
            ..Default::default()
        };
        let err = client.get_sms_raw(&params).await.unwrap_err();
        assert_eq!(
            err.to_string(),
            Error::InvalidParams(ParamsError::InvalidDate {
                param: "from",
                value: "15/07/2026".into(),
            })
            .to_string(),
            "{timezone:?}"
        );
    }

    // A bad `to` fails whether `from` is absent or a valid date.
    for from in [None, Some("2026-07-15")] {
        let params = GetSMSParams {
            from: from.map(Into::into),
            to: Some("July".into()),
            ..Default::default()
        };
        let err = client.get_sms_raw(&params).await.unwrap_err();
        assert!(
            matches!(
                &err,
                Error::InvalidParams(ParamsError::InvalidDate { param: "to", value }) if value == "July"
            ),
            "{from:?}: {err:?}"
        );
    }
}

#[tokio::test]
async fn record_listing_blank_start_date_falls_through_to_the_end_date() {
    // A blank `from` counts as absent, so `to` anchors the window.
    use voip_ms::GetSMSParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getSMS"))
        .and(query_param("timezone", "-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let params = GetSMSParams {
        from: Some("  ".into()),
        to: Some("2026-07-15".into()),
        ..Default::default()
    };
    client.get_sms_raw(&params).await.unwrap();
}

#[tokio::test]
async fn cdr_window_falls_back_to_date_to() {
    // The typed-date variant anchors on `date_to` when `date_from` is absent:
    // UTC in July, during Eastern DST, is -1; in January, 0.
    let (server, client) = fixture().await;

    for (date_to, number) in [((2026, 7, 15), "-1"), ((2026, 1, 15), "0")] {
        let _guard = Mock::given(method("GET"))
            .and(path("/api/v1/rest.php"))
            .and(query_param("method", "getCDR"))
            .and(query_param("timezone", number))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
            .expect(1)
            .mount_as_scoped(&server)
            .await;

        let params = GetCDRParams {
            date_to: voip_ms::chrono::NaiveDate::from_ymd_opt(date_to.0, date_to.1, date_to.2),
            ..Default::default()
        };
        client.get_cdr_raw(&params).await.unwrap();
    }
}

#[tokio::test]
async fn record_listing_utc_minus_12_is_refused_during_eastern_dst() {
    // A UTC-12 zone's days need -13 during Eastern DST, which VoIP.ms does not
    // accept. The call fails before any request is sent rather than matching a
    // window an hour off.
    use voip_ms::TimezoneOffsetError;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(0)
        .mount(&server)
        .await;

    let params = GetCDRParams {
        date_from: voip_ms::chrono::NaiveDate::from_ymd_opt(2026, 7, 15),
        timezone: Some(voip_ms::chrono_tz::Etc::GMTPlus12),
        ..Default::default()
    };
    let err = client.get_cdr(&params).await.unwrap_err();
    assert!(matches!(
        err,
        Error::InvalidParams(ParamsError::Timezone(TimezoneOffsetError::OutOfRange(_)))
    ));
}

#[tokio::test]
async fn named_zone_timezone_serializes_as_iana_name() {
    // The voicemail / getTimezones `timezone` is a named zone, not an offset:
    // the wire carries the IANA name verbatim. The response side is tolerant --
    // voip.ms's catalog still lists legacy names (`Asia/Beijing`) the IANA
    // database has dropped, which must survive verbatim instead of failing
    // the whole response.
    use voip_ms::{GetTimezonesParams, TimezoneName};

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getTimezones"))
        .and(query_param("timezone", "America/New_York"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "timezones": [
                { "value": "America/New_York", "description": "America/New York" },
                { "value": "Asia/Beijing", "description": "Asia/Beijing" }
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let params = GetTimezonesParams {
        timezone: Some(voip_ms::chrono_tz::America::New_York),
    };
    let envelope = client.get_timezones(&params).await.unwrap();
    assert_eq!(
        envelope.timezones[0].value,
        Some(TimezoneName::Known(voip_ms::chrono_tz::America::New_York))
    );
    assert_eq!(
        envelope.timezones[1].value,
        Some(TimezoneName::Unrecognized("Asia/Beijing".into()))
    );
}

#[tokio::test]
async fn a_base64_file_parameter_travels_as_a_multipart_post() {
    // 60 kB of base64 is more than seven times the 8190-byte request line
    // voip.ms accepts, so the call cannot be a GET. Every field moves into the
    // body -- including the credentials, which no longer ride in the URL.
    use voip_ms::SetRecordingParams;

    let (server, client) = fixture().await;
    let payload = "QUJD".repeat(15_000);

    Mock::given(method("POST"))
        .and(path("/api/v1/rest.php"))
        .and(header_regex(
            "content-type",
            "^multipart/form-data; boundary=",
        ))
        .and(query_param_is_missing("api_password"))
        .and(query_param_is_missing("method"))
        // Every field matched as a whole part. A bare substring would hold for
        // a body that put the value under a different name, which is the
        // regression these are here to catch.
        .and(body_string_contains(
            "name=\"method\"\r\n\r\nsetRecording\r\n",
        ))
        .and(body_string_contains(
            "name=\"api_username\"\r\n\r\nuser@example.com\r\n",
        ))
        .and(body_string_contains(
            "name=\"api_password\"\r\n\r\nsecret\r\n",
        ))
        .and(body_string_contains(format!(
            "name=\"file\"\r\n\r\n{payload}\r\n"
        )))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "status": "success", "recording": 295001 })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let resp = client
        .set_recording(&SetRecordingParams {
            name: Some("greeting".into()),
            file: Some(payload),
            ..Default::default()
        })
        .await
        .unwrap();

    assert_eq!(resp.recording, Some(295001));
}

#[tokio::test]
async fn every_file_carrying_method_posts_and_the_rest_do_not() {
    // The four methods with a base64 file parameter, and one without to pin the
    // contrast: transport is decided per method, not per payload size.
    use voip_ms::{AddLNPFileParams, SendFAXMessageParams, SendMMSParams, SetRecordingParams};

    let (server, client) = fixture().await;

    Mock::given(method("POST"))
        .and(path("/api/v1/rest.php"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(4)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getBalance"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    client
        .set_recording(&SetRecordingParams {
            file: Some("QUJD".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    client
        .send_fax_message(&SendFAXMessageParams {
            file: Some("QUJD".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    client
        .send_mms(&SendMMSParams {
            media2: Some("QUJD".into()),
            ..Default::default()
        })
        .await
        .unwrap();
    client
        .add_lnp_file(&AddLNPFileParams {
            port_id: Some(1),
            file: Some("QUJD".into()),
        })
        .await
        .unwrap();
    client
        .get_balance(&GetBalanceParams::default())
        .await
        .unwrap();
}

#[tokio::test]
async fn multipart_fields_carry_the_same_wire_forms_as_the_query_string() {
    // The transport moves where a value rides, not how it is encoded: a `1`/`0`
    // flag is still `1`, a `None` is still absent, and a `+` inside a base64
    // payload reaches the part unescaped, where a query string would percent-
    // encode it.
    use voip_ms::SendFAXMessageParams;

    let (server, client) = fixture().await;

    Mock::given(method("POST"))
        .and(path("/api/v1/rest.php"))
        .and(body_string_contains("name=\"send_email_enabled\""))
        .and(body_string_contains("name=\"file\"\r\n\r\nQQ+/word==\r\n"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let resp = client
        .send_fax_message_raw(&SendFAXMessageParams {
            to_number: Some("5551234567".into()),
            send_email_enabled: Some(true),
            file: Some("QQ+/word==".into()),
            ..Default::default()
        })
        .await
        .unwrap();

    assert_eq!(resp["status"], "success");
    let body = &server.received_requests().await.unwrap()[0].body;
    let body = String::from_utf8_lossy(body);
    assert!(
        body.contains("name=\"send_email_enabled\"\r\n\r\n1\r\n"),
        "a 1/0 flag keeps its wire form as a form field: {body}"
    );
    assert!(
        !body.contains("from_name"),
        "a None field is omitted, as it is from the query string: {body}"
    );
}

#[tokio::test]
async fn a_base64_response_payload_survives_its_escaped_slashes() {
    // voip.ms escapes `/` as `\/` inside a JSON string, which base64 is full
    // of. Nothing in this crate unescapes it by hand -- serde does.
    use voip_ms::GetRecordingFileParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getRecordingFile"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"{"status":"success","recordings":[{"value":295001,"data":"UklGRi\/\/AABXQVZF"}]}"#,
        ))
        .expect(1)
        .mount(&server)
        .await;

    let resp = client
        .get_recording_file(&GetRecordingFileParams {
            recording: Some(295001),
        })
        .await
        .unwrap();

    assert_eq!(resp.recordings[0].data.as_deref(), Some("UklGRi//AABXQVZF"));
}

#[tokio::test]
async fn the_multipart_hatch_posts_a_method_the_table_does_not_know() {
    // The one case `call_multipart_raw` exists for: an upload method VoIP.ms
    // added after this crate was generated, which `call_raw` would send as a
    // GET.
    let (server, client) = fixture().await;

    Mock::given(method("POST"))
        .and(path("/api/v1/rest.php"))
        .and(header_regex(
            "content-type",
            "^multipart/form-data; boundary=",
        ))
        .and(body_string_contains(
            "name=\"method\"\r\n\r\nsomeBrandNewUpload\r\n",
        ))
        .and(body_string_contains("name=\"file\"\r\n\r\nQUJD\r\n"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    let posted = client
        .call_multipart_raw("someBrandNewUpload", &json!({ "file": "QUJD" }))
        .await
        .unwrap();
    assert_eq!(posted["status"], "success");
}

#[cfg(feature = "unchecked-raw")]
#[tokio::test]
async fn the_unchecked_multipart_hatch_posts_a_method_the_table_does_not_know() {
    // The unchecked form of the same hatch: a non-success envelope comes back
    // in the body rather than as `Error::Api`.
    let (server, client) = fixture().await;

    Mock::given(method("POST"))
        .and(path("/api/v1/rest.php"))
        .and(body_string_contains(
            "name=\"method\"\r\n\r\nsomeBrandNewUpload\r\n",
        ))
        .and(body_string_contains("name=\"file\"\r\n\r\nQUJD\r\n"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"status": "invalid_credentials"})),
        )
        .expect(1)
        .mount(&server)
        .await;

    let posted = client
        .call_multipart_raw_unchecked("someBrandNewUpload", &json!({ "file": "QUJD" }))
        .await
        .expect("an error status is returned in the body, not as Err");
    assert_eq!(posted["status"], "invalid_credentials");
}

#[test]
fn requires_multipart_does_not_claim_a_name_it_has_never_seen() {
    // A method this crate has not been regenerated for gets the default
    // transport, which a caller reaching for a brand-new wire name has to know:
    // `call_raw` can only answer for the 222 names in the table, so an
    // ungenerated upload method needs `call_multipart_raw`.
    //
    // Which names the predicate *does* match is asserted as a set over the whole
    // generated surface, in livetest's `completeness` suite -- the only place the
    // list of all 222 methods exists. Repeating four of them here would be a
    // second thing to update and no case that check would miss.
    assert!(!voip_ms::requires_multipart("someBrandNewMethod"));
}

#[tokio::test]
async fn call_raw_takes_the_transport_the_method_requires() {
    // The choice a caller dispatching by wire name would otherwise re-derive,
    // with both arms reached through the one generic call.
    let (server, client) = fixture().await;

    Mock::given(method("POST"))
        .and(path("/api/v1/rest.php"))
        .and(header_regex(
            "content-type",
            "^multipart/form-data; boundary=",
        ))
        .and(body_string_contains(
            "name=\"method\"\r\n\r\nsetRecording\r\n",
        ))
        .and(body_string_contains("name=\"file\"\r\n\r\nQUJD\r\n"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "status": "success", "recording": 295001 })),
        )
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getBalance"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "status": "success", "balance": {} })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let posted = client
        .call_raw("setRecording", &json!({ "file": "QUJD" }))
        .await
        .unwrap();
    assert_eq!(posted["recording"], 295001);

    let got = client
        .call_raw("getBalance", &GetBalanceParams::default())
        .await
        .unwrap();
    assert_eq!(got["status"], "success");
}

#[test]
fn offset_timestamps_answers_each_record_listing_method_with_its_paths() {
    let expected: [(&str, &[&str]); 6] = [
        ("getCDR", &["/cdr/*/date"]),
        ("getSMS", &["/sms/*/date"]),
        ("getMMS", &["/sms/*/date"]),
        ("getResellerCDR", &["/cdr/*/date"]),
        ("getResellerSMS", &["/sms/*/date"]),
        ("getResellerMMS", &["/sms/*/date"]),
    ];
    for (method, paths) in expected {
        assert_eq!(voip_ms::offset_timestamps(method), Some(paths), "{method}");
    }

    assert_eq!(voip_ms::offset_timestamps("getBalance"), None);
    assert_eq!(voip_ms::offset_timestamps("someBrandNewMethod"), None);
}

#[tokio::test]
async fn a_raw_record_listing_call_returns_the_shifted_wall_clock() {
    // The raw contract is what VoIP.ms sent: a wall clock shifted by the number
    // sent, with no offset. That is neither the server's clock nor the
    // caller's, so the typed shape refuses it until `attach_offset`, given the
    // same number, turns it into the instant.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getCDR"))
        .and(query_param("timezone", "-4"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "cdr": [{ "date": "2026-09-16 16:14:35" }],
        })))
        .expect(1)
        .mount(&server)
        .await;

    let timezone = voip_ms::TimezoneOffset::new(-4).unwrap();
    let mut envelope = client
        .call_raw(
            "getCDR",
            &json!({ "date_from": "2026-09-01", "date_to": "2026-09-16", "timezone": timezone }),
        )
        .await
        .unwrap();
    assert_eq!(envelope["cdr"][0]["date"], "2026-09-16 16:14:35");
    let unqualified = serde_json::from_value::<voip_ms::GetCDRResponse>(envelope.clone());
    assert!(
        unqualified
            .unwrap_err()
            .to_string()
            .contains("qualify the envelope with attach_offset")
    );

    let timestamps = voip_ms::offset_timestamps("getCDR").unwrap();
    voip_ms::attach_offset(&mut envelope, timezone, timestamps);
    let typed: voip_ms::GetCDRResponse = serde_json::from_value(envelope).unwrap();
    assert_eq!(typed.cdr[0].date, zoned("2026-09-16T15:14:35-04:00"));
}

#[cfg(feature = "unchecked-raw")]
#[tokio::test]
async fn call_raw_unchecked_takes_the_same_transport() {
    // A diagnostic dump has to go out the way the call did, or it describes a
    // request that was never made. Both arms surface a non-success envelope
    // verbatim rather than as `Error::Api`.
    let (server, client) = fixture().await;

    Mock::given(method("POST"))
        .and(path("/api/v1/rest.php"))
        .and(body_string_contains("name=\"file\"\r\n\r\nQUJD\r\n"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "status": "invalid_credentials" })),
        )
        .expect(1)
        .mount(&server)
        .await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getBalance"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "status": "invalid_credentials" })),
        )
        .expect(1)
        .mount(&server)
        .await;

    let posted = client
        .call_raw_unchecked("setRecording", &json!({ "file": "QUJD" }))
        .await
        .expect("an error status is returned in the body, not as Err");
    assert_eq!(posted["status"], "invalid_credentials");

    let got = client
        .call_raw_unchecked("getBalance", &GetBalanceParams::default())
        .await
        .expect("an error status is returned in the body, not as Err");
    assert_eq!(got["status"], "invalid_credentials");
}

#[tokio::test]
async fn parameters_with_no_field_rendering_are_refused_before_anything_is_sent() {
    // A nested value has no form field and no query parameter, so the call
    // fails as invalid parameters rather than as a transport error -- and on
    // both transports, which render their fields the same way.
    let (server, client) = fixture().await;

    Mock::given(path("/api/v1/rest.php"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(0)
        .mount(&server)
        .await;

    let nested = json!({ "routing": { "kind": "sys", "value": "hangup" } });
    for error in [
        client.call_raw("setDISA", &nested).await.unwrap_err(),
        client
            .call_multipart_raw("setRecording", &nested)
            .await
            .unwrap_err(),
    ] {
        let voip_ms::Error::InvalidParams(voip_ms::ParamsError::Unencodable(message)) = error
        else {
            panic!("expected InvalidParams, got {error}");
        };

        assert!(message.contains("`routing`"), "{message}");
    }
}

/// A method the WSDL declares no parameters for takes no argument, so a call
/// site does not name an empty struct to say nothing.
#[tokio::test]
async fn a_parameterless_method_takes_no_argument() {
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getIP"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "status": "success", "ip": "203.0.113.7" })),
        )
        .expect(2)
        .mount(&server)
        .await;

    let typed = client.get_ip().await.unwrap();
    assert_eq!(typed.ip.as_deref(), Some("203.0.113.7"));

    let raw = client.get_ip_raw().await.unwrap();
    assert_eq!(raw["ip"], "203.0.113.7");
}

/// A consumer holding several clients (a reseller plus its sub-accounts)
/// labels a log line from the client itself rather than carrying the username
/// beside it.
#[test]
fn the_client_names_the_account_it_speaks_for() {
    let client = Client::new("user@example.com", "secret");
    assert_eq!(client.api_username(), "user@example.com");
}

/// The read and write sides of a record now share a type, so a caller who
/// listed one and then updated it passes the value straight through. Each of
/// these param fields was `Option<String>` while its response counterpart was
/// already a number, a decimal, or an enum.
#[tokio::test]
async fn realigned_params_serialize_to_the_wire_form_the_response_reports() {
    use voip_ms::{EstimatedHoldTimeAnnounce, SetForwardingParams, SetQueueParams, WaitTime};

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "setQueue"))
        // A record id the response reports as a number.
        .and(query_param("queue", "32208"))
        // A count, or the documented word for no cap.
        .and(query_param("maximum_callers", "unlimited"))
        .and(query_param("priority_weight", "1"))
        // Three-valued (`yes`/`no`/`once`), not the boolean its `yes` sample
        // made it look like.
        .and(query_param("report_hold_time_agent", "once"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    client
        .set_queue_raw(&SetQueueParams {
            queue: Some(32208),
            maximum_callers: Some(WaitTime::Unlimited),
            priority_weight: Some(1),
            report_hold_time_agent: Some(EstimatedHoldTimeAnnounce::Once),
            ..Default::default()
        })
        .await
        .unwrap();

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "setForwarding"))
        .and(query_param("forwarding", "19183"))
        // Documented "0 to 10 in increments of 0.5", so a half second has to
        // survive the round trip.
        .and(query_param("pause", "1.5"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    client
        .set_forwarding_raw(&SetForwardingParams {
            forwarding: Some(19183),
            pause: Some(Decimal::from_str_exact("1.5").unwrap()),
            ..Default::default()
        })
        .await
        .unwrap();
}

/// An identifier an all-digit doc sample made the extractor read as a number.
/// A US ZIP with a leading zero and a voicemail PIN with one both survive now;
/// as `u64` each lost its padding.
#[tokio::test]
async fn identifier_fields_keep_their_leading_zeros() {
    use voip_ms::{GetClientsParams, GetVoicemailsParams};

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getClients"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "clients": [{ "client": "561115", "zip": "02134" }],
        })))
        .mount(&server)
        .await;

    let clients = client
        .get_clients(&GetClientsParams::default())
        .await
        .unwrap();
    assert_eq!(clients.clients[0].client, Some(561115));
    assert_eq!(clients.clients[0].zip_code.as_deref(), Some("02134"));

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getVoicemails"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "voicemails": [{ "mailbox": "1001", "password": "0123" }],
        })))
        .mount(&server)
        .await;

    let boxes = client
        .get_voicemails(&GetVoicemailsParams::default())
        .await
        .unwrap();
    assert_eq!(boxes.voicemails[0].mailbox, Some(1001));
    assert_eq!(boxes.voicemails[0].password.as_deref(), Some("0123"));
}

/// `getClients` and `getDIDsInfo` document their `client` parameter as an id
/// *or* an e-mail address / sub-account name, so those two keep a `String`
/// where every other `client` is the numeric id the responses report.
#[tokio::test]
async fn the_polymorphic_client_filters_still_take_a_string() {
    use voip_ms::GetClientsParams;

    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getClients"))
        .and(query_param("client", "john@example.com"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "status": "success" })))
        .expect(1)
        .mount(&server)
        .await;

    client
        .get_clients_raw(&GetClientsParams {
            client_filter: Some("john@example.com".into()),
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn an_unreadable_date_costs_its_own_field_and_nothing_else() {
    use voip_ms::{GetDIDsInfoParams, Reported, chrono::NaiveDate};

    // A response is one value built from one envelope, so a date VoIP.ms
    // spells in a form this crate does not model reads as `Unreadable` with
    // the text intact: the records beside it survive, and the value is still
    // there to salvage.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getDIDsInfo"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "dids": [
                { "did": "5551234567", "next_billing": "2026-10-08" },
                { "did": "5557654321", "next_billing": "08/10/2026" },
                { "did": "5559999999", "next_billing": "0000-00-00" },
            ],
        })))
        .expect(1)
        .mount(&server)
        .await;

    let envelope = client
        .get_dids_info(&GetDIDsInfoParams::default())
        .await
        .unwrap();

    assert_eq!(envelope.dids.len(), 3);
    assert_eq!(
        envelope.dids[0].next_billing,
        Some(Reported::Parsed(
            NaiveDate::from_ymd_opt(2026, 10, 8).unwrap()
        ))
    );
    assert_eq!(
        envelope.dids[1].next_billing,
        Some(Reported::Unreadable("08/10/2026".to_string()))
    );
    // The placeholder is still absence, not an unreadable value.
    assert_eq!(envelope.dids[2].next_billing, None);
    // And the row that could not be read still carries the rest of itself.
    assert_eq!(envelope.dids[1].did.as_deref(), Some("5557654321"));
}

#[tokio::test]
async fn a_transaction_history_span_does_not_lose_the_response() {
    use voip_ms::{GetTransactionHistoryParams, TransactionDate, chrono::NaiveDate};

    // The row that totals a usage-metered charge over the requested window
    // reports that window in place of a timestamp: it reads as a `Period`, and
    // every row beside it still deserializes.
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getTransactionHistory"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "transactions": [
                {
                    "date": "2026-09-08 01:19:49",
                    "uniqueid": "61971626x8ae57cb9",
                    "type": "DID6474785907",
                    "description": "DID Monthly Fee: 6474785907",
                    "ammount": "-0.85",
                },
                {
                    "date": "2026-08-01 to 2026-08-31",
                    "uniqueid": "n/a",
                    "type": "CNAM Queries",
                    "description": "CNAM Queries",
                    "ammount": "-0.1760",
                },
                { "date": "", "uniqueid": "3" },
                { "date": "2026-08-14", "uniqueid": "4" },
            ],
        })))
        .expect(1)
        .mount(&server)
        .await;

    let envelope = client
        .get_transaction_history(&GetTransactionHistoryParams {
            date_from: NaiveDate::from_ymd_opt(2026, 8, 1),
            date_to: NaiveDate::from_ymd_opt(2026, 9, 21),
        })
        .await
        .unwrap();

    assert_eq!(envelope.transactions.len(), 4);
    assert_eq!(
        envelope.transactions[0].date,
        Some(TransactionDate::At(
            NaiveDate::from_ymd_opt(2026, 9, 8)
                .unwrap()
                .and_hms_opt(1, 19, 49)
                .unwrap()
        ))
    );
    // The migration path the changelog gives: the previous wall clock, and
    // `None` where the row names a window rather than a point in time.
    assert_eq!(
        envelope.transactions[0]
            .date
            .as_ref()
            .and_then(TransactionDate::at),
        Some(
            NaiveDate::from_ymd_opt(2026, 9, 8)
                .unwrap()
                .and_hms_opt(1, 19, 49)
                .unwrap()
        )
    );
    assert_eq!(
        envelope.transactions[1]
            .date
            .as_ref()
            .and_then(TransactionDate::at),
        None
    );
    assert_eq!(
        envelope.transactions[1].date,
        Some(TransactionDate::Period {
            from: NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(),
            to: NaiveDate::from_ymd_opt(2026, 8, 31).unwrap(),
        })
    );
    assert_eq!(envelope.transactions[2].date, None);
    // A date with no time of day stays a date rather than gaining a midnight.
    assert_eq!(
        envelope.transactions[3].date,
        Some(TransactionDate::On(
            NaiveDate::from_ymd_opt(2026, 8, 14).unwrap()
        ))
    );
    // The synthesized row names no transaction and is metered to four decimal
    // places; both survive beside the range.
    assert_eq!(envelope.transactions[1].unique_id.as_deref(), Some("n/a"));
    assert_eq!(
        envelope.transactions[1].amount,
        Some(Decimal::from_str_exact("-0.1760").unwrap())
    );
}

#[tokio::test]
async fn a_queue_announcement_holding_text_does_not_lose_the_response() {
    use voip_ms::{GetQueuesParams, Reported};

    let (server, client) = fixture().await;

    let cases: [(Value, Option<Reported<u64>>); 9] = [
        (json!("none"), None),
        (json!("NONE"), None),
        (json!(""), None),
        (json!("-1"), None),
        (json!("0"), Some(Reported::Parsed(0))),
        (json!("12345"), Some(Reported::Parsed(12345))),
        (json!(12345), Some(Reported::Parsed(12345))),
        (
            json!("welcome-agent"),
            Some(Reported::Unreadable("welcome-agent".to_string())),
        ),
        (Value::Null, None),
    ];
    // Each value goes in both slots, the agent's directly and the callers'
    // from the next case, so neither slot sees only one kind of value.
    let queues: Vec<Value> = cases
        .iter()
        .enumerate()
        .map(|(i, (agent, _))| {
            json!({
                "queue": i.to_string(),
                "agent_announcement": agent,
                "voice_announcement": cases[(i + 1) % cases.len()].0,
            })
        })
        .collect();

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getQueues"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "queues": queues,
        })))
        .expect(1)
        .mount(&server)
        .await;

    let envelope = client
        .get_queues(&GetQueuesParams::default())
        .await
        .unwrap();

    assert_eq!(envelope.queues.len(), cases.len());
    for (i, queue) in envelope.queues.iter().enumerate() {
        assert_eq!(queue.agent_announcement, cases[i].1, "agent, case {i}");
        assert_eq!(
            queue.voice_announcement,
            cases[(i + 1) % cases.len()].1,
            "voice, case {i}"
        );
    }
}

/// Awaits `call` under an outer bound, so a limit that never fires fails the
/// test instead of hanging the binary.
async fn settled<T>(call: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(std::time::Duration::from_secs(10), call)
        .await
        .expect("call settled within the outer timeout")
}

/// A `Client` for `base_url` whose HTTP client has a total timeout of `limit`.
fn bounded_client(base_url: &str, limit: std::time::Duration) -> Client {
    let http = voip_ms::reqwest::Client::builder()
        .timeout(limit)
        .build()
        .unwrap();
    Client::builder("user@example.com", "secret")
        .base_url(format!("{base_url}/api/v1/rest.php").parse().unwrap())
        .http_client(http)
        .build()
}

#[tokio::test]
async fn a_request_past_its_own_limit_is_a_classified_timeout() {
    use std::time::Duration;
    use voip_ms::TransportFailure;

    let server = MockServer::start().await;
    let client = bounded_client(&server.uri(), Duration::from_secs(30));
    Mock::given(method("GET"))
        .and(query_param("method", "getBalance"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "status": "success" }))
                .set_delay(Duration::from_secs(3)),
        )
        .mount(&server)
        .await;

    // The HTTP client's own limit outlasts the delay, so without the shorter
    // per-request one this call would succeed.
    let err = settled(
        client
            .with_timeout(Duration::from_millis(250))
            .call_raw("getBalance", &json!({})),
    )
    .await
    .expect_err("the per-request limit must expire before the delayed reply");

    assert!(matches!(err, Error::Http(_)), "{err:?}");
    assert_eq!(err.transport(), Some(TransportFailure::Timeout));
}

#[tokio::test]
async fn a_multipart_post_past_its_own_limit_is_a_classified_timeout() {
    use std::time::Duration;
    use voip_ms::{SetRecordingParams, TransportFailure};

    let (server, client) = fixture().await;
    Mock::given(method("POST"))
        .and(header_regex(
            "content-type",
            "^multipart/form-data; boundary=",
        ))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "status": "success", "recording": 295001 }))
                .set_delay(Duration::from_secs(3)),
        )
        .expect(1)
        .mount(&server)
        .await;

    let err = settled(
        client
            .with_timeout(Duration::from_millis(250))
            .set_recording(&SetRecordingParams {
                name: Some("greeting".into()),
                file: Some("QUJD".into()),
                ..Default::default()
            }),
    )
    .await
    .expect_err("the per-request limit must expire before the delayed reply");

    assert!(matches!(err, Error::Http(_)), "{err:?}");
    assert_eq!(err.transport(), Some(TransportFailure::Timeout));
}

/// reqwest replaces the HTTP client's total limit with a request's own rather
/// than taking the smaller, so a longer per-request limit outlasts the
/// client's. The client the copy came from keeps its limit.
#[tokio::test]
async fn a_per_request_limit_replaces_the_http_clients_own() {
    use std::time::Duration;
    use voip_ms::TransportFailure;

    let server = MockServer::start().await;
    let client = bounded_client(&server.uri(), Duration::from_millis(250));
    Mock::given(method("GET"))
        .and(query_param("method", "getBalance"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "status": "success" }))
                .set_delay(Duration::from_secs(1)),
        )
        .mount(&server)
        .await;

    let longer = settled(
        client
            .with_timeout(Duration::from_secs(5))
            .call_raw("getBalance", &json!({})),
    )
    .await;
    assert_eq!(longer.unwrap()["status"], "success");

    let err = settled(client.call_raw("getBalance", &json!({})))
        .await
        .expect_err("the HTTP client's own limit must expire before the delayed reply");
    assert_eq!(err.transport(), Some(TransportFailure::Timeout));
}

/// The limit runs until the body has been read, and a body that stalls past it
/// is a timeout rather than an unreadable reply. reqwest reports it as a decode
/// error wrapping the timeout, so it stays `Timeout` only while `classify`
/// reads `is_timeout` before `is_body` and `is_decode`.
#[tokio::test]
async fn a_body_stalled_past_the_limit_is_a_classified_timeout() {
    use std::time::Duration;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use voip_ms::TransportFailure;

    // wiremock delays a whole response, so this peer sends the headers and the
    // start of the body itself, then stalls before the rest.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let peer = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = [0; 4096];
        let _ = socket.read(&mut request).await;
        socket
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                  Content-Length: 100\r\n\r\n{\"status\"",
            )
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_secs(3)).await;
    });

    let client = bounded_client(&format!("http://{addr}"), Duration::from_secs(30));
    let err = settled(
        client
            .with_timeout(Duration::from_millis(250))
            .call_raw("getBalance", &json!({})),
    )
    .await
    .expect_err("the per-request limit must expire before the body completes");
    peer.abort();

    assert!(matches!(err, Error::Http(_)), "{err:?}");
    assert_eq!(err.transport(), Some(TransportFailure::Timeout));
}

#[tokio::test]
async fn a_test_call_answered_success_test_is_not_an_error() {
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "setFaxFolder"))
        .and(query_param("test", "1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success_test",
            "message": "success_test"
        })))
        .expect(1)
        .mount(&server)
        .await;

    let resp = client
        .set_fax_folder(&SetFAXFolderParams {
            test: true,
            ..SetFAXFolderParams::new("probe")
        })
        .await
        .unwrap();

    assert_eq!(resp.status, ApiStatus::SuccessTest);
    assert!(resp.status.is_success());
}

#[tokio::test]
async fn a_pin_keeps_its_leading_zero_both_ways() {
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "setDISA"))
        .and(query_param("pin", "0123"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"status": "success", "disa": 18816})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "getDISAs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "status": "success",
            "disa": [{"disa": "18816", "name": "probe", "pin": "0123"}]
        })))
        .expect(1)
        .mount(&server)
        .await;

    let created = client
        .set_disa(&SetDISAParams::new("probe", "0123", 5))
        .await
        .unwrap();
    assert_eq!(created.disa, Some(18816));

    let listed = client
        .get_disas(&GetDISAsParams { disa: Some(18816) })
        .await
        .unwrap();
    assert_eq!(listed.disa[0].pin.as_deref(), Some("0123"));
}

#[tokio::test]
async fn set_email_to_fax_reports_the_configuration_id() {
    let (server, client) = fixture().await;

    Mock::given(method("GET"))
        .and(path("/api/v1/rest.php"))
        .and(query_param("method", "setEmailToFax"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"status": "success", "id": 37876})),
        )
        .expect(1)
        .mount(&server)
        .await;

    let resp = client
        .set_email_to_fax(&SetEmailToFAXParams::default())
        .await
        .unwrap();

    assert_eq!(resp.id, Some(37876));
}
