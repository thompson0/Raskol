use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use raskol_api::ApiDoc;
use raskol_protocol::{
    ChatSendData, ErrorCode, GatewayWsSchema, LoginResponse, PresenceSetData, PresenceStatus,
    PresenceUpdatedData, RelationshipKind, RelationshipRemovedData, RelationshipUpdatedData,
    SessionReadyData, SignalingWsSchema, SubscribeData, UserSummary, WsEnvelope, WsErrorData,
};
use schemars::schema_for;
use ts_rs::TS;
use utoipa::OpenApi;
use uuid::Uuid;

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("gen-contracts") => generate_into(Path::new(".")),
        Some("check-contracts") => check_contracts(Path::new(".")),
        Some(other) => {
            bail!("unknown xtask command '{other}'; expected gen-contracts or check-contracts")
        }
        None => bail!("missing command; expected gen-contracts or check-contracts"),
    }
}

fn generate_into(root: &Path) -> anyhow::Result<()> {
    let contracts_dir = root.join("contracts");
    let fixtures_dir = contracts_dir.join("fixtures");
    let ts_dir = root.join("packages/contracts/src");

    fs::create_dir_all(&fixtures_dir).context("create contracts/fixtures")?;
    fs::create_dir_all(&ts_dir).context("create packages/contracts/src")?;

    for (rel, content) in render_contract_files()? {
        let dest = contracts_dir.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&dest, content).with_context(|| format!("write {}", dest.display()))?;
    }

    export_ts_bindings(&ts_dir)?;
    Ok(())
}

fn check_contracts(root: &Path) -> anyhow::Result<()> {
    let tmp = std::env::temp_dir().join(format!("raskol-contracts-check-{}", std::process::id()));
    if tmp.exists() {
        fs::remove_dir_all(&tmp)?;
    }
    fs::create_dir_all(&tmp)?;

    let res = (|| -> anyhow::Result<()> {
        generate_into(&tmp)?;

        compare_dirs(&tmp.join("contracts"), &root.join("contracts"))?;
        compare_dirs(
            &tmp.join("packages/contracts/src"),
            &root.join("packages/contracts/src"),
        )?;
        Ok(())
    })();

    let _ = fs::remove_dir_all(&tmp);
    res
}

fn render_contract_files() -> anyhow::Result<BTreeMap<PathBuf, String>> {
    let mut files = BTreeMap::new();

    let openapi = serde_json::to_string_pretty(&ApiDoc::openapi())? + "\n";
    files.insert(PathBuf::from("openapi.json"), openapi);

    let gw_schema = serde_json::to_string_pretty(&schema_for!(GatewayWsSchema))? + "\n";
    files.insert(PathBuf::from("ws-gateway.schema.json"), gw_schema);

    let sig_schema = serde_json::to_string_pretty(&schema_for!(SignalingWsSchema))? + "\n";
    files.insert(PathBuf::from("ws-signaling.schema.json"), sig_schema);

    let sample_ts = 1_763_500_000_000_i64;
    let user_id = Uuid::parse_str("01933f00-0000-7000-8000-000000000010")?;
    let session_id = Uuid::parse_str("01933f00-0000-7000-8000-000000000011")?;
    let conv_id = Uuid::parse_str("01933f00-0000-7000-8000-000000000020")?;
    let msg_id = Uuid::parse_str("01933f00-0000-7000-8000-000000000030")?;
    let nonce = Uuid::parse_str("01933f00-0000-7000-8000-000000000031")?;

    let ready_fixture = WsEnvelope::new(
        Uuid::parse_str("01933f00-0000-7000-8000-000000000001")?,
        "session.ready",
        sample_ts,
        SessionReadyData {
            session_id,
            user: UserSummary {
                id: user_id,
                handle: "alice".to_owned(),
                display_name: "Alice".to_owned(),
                avatar_url: None,
                is_guest: false,
            },
        },
    );
    files.insert(
        PathBuf::from("fixtures/session.ready.json"),
        serde_json::to_string_pretty(&ready_fixture)? + "\n",
    );

    let error_fixture = WsEnvelope::new(
        Uuid::parse_str("01933f00-0000-7000-8000-000000000002")?,
        "error",
        sample_ts,
        WsErrorData {
            code: ErrorCode::RateLimited,
            message: "rate limit exceeded".to_owned(),
            retryable: true,
            retry_after_ms: Some(1500),
        },
    );
    files.insert(
        PathBuf::from("fixtures/error.json"),
        serde_json::to_string_pretty(&error_fixture)? + "\n",
    );

    let chat_send_fixture = WsEnvelope::new(
        msg_id,
        "chat.send",
        sample_ts,
        ChatSendData {
            conversation_id: conv_id,
            nonce,
            content: "gg wp!".to_owned(),
            reply_to_id: None,
            attachment_ids: None,
        },
    );
    files.insert(
        PathBuf::from("fixtures/chat.send.json"),
        serde_json::to_string_pretty(&chat_send_fixture)? + "\n",
    );

    let presence_fixture = WsEnvelope::new(
        Uuid::parse_str("01933f00-0000-7000-8000-000000000003")?,
        "presence.updated",
        sample_ts,
        PresenceUpdatedData {
            user_id,
            status: PresenceStatus::Online,
            activity: Some("Playing Counter-Strike 2".to_owned()),
        },
    );
    files.insert(
        PathBuf::from("fixtures/presence.updated.json"),
        serde_json::to_string_pretty(&presence_fixture)? + "\n",
    );

    let presence_set_fixture = WsEnvelope::new(
        Uuid::parse_str("01933f00-0000-7000-8000-000000000004")?,
        "presence.set",
        sample_ts,
        PresenceSetData {
            status: PresenceStatus::Dnd,
            activity: Some("In game".to_owned()),
        },
    );
    files.insert(
        PathBuf::from("fixtures/presence.set.json"),
        serde_json::to_string_pretty(&presence_set_fixture)? + "\n",
    );

    let subscribe_fixture = WsEnvelope::new(
        Uuid::parse_str("01933f00-0000-7000-8000-000000000005")?,
        "subscribe",
        sample_ts,
        SubscribeData {
            guild_ids: vec![Uuid::parse_str("01933f00-0000-7000-8000-000000000040")?],
            conversation_ids: vec![Uuid::parse_str("01933f00-0000-7000-8000-000000000020")?],
        },
    );
    files.insert(
        PathBuf::from("fixtures/subscribe.json"),
        serde_json::to_string_pretty(&subscribe_fixture)? + "\n",
    );

    let relationship_updated_fixture = WsEnvelope::new(
        Uuid::parse_str("01933f00-0000-7000-8000-000000000006")?,
        "relationship.updated",
        sample_ts,
        RelationshipUpdatedData {
            user: UserSummary {
                id: user_id,
                handle: "alice".to_owned(),
                display_name: "Alice".to_owned(),
                avatar_url: None,
                is_guest: false,
            },
            kind: RelationshipKind::Friend,
        },
    );
    files.insert(
        PathBuf::from("fixtures/relationship.updated.json"),
        serde_json::to_string_pretty(&relationship_updated_fixture)? + "\n",
    );

    let relationship_removed_fixture = WsEnvelope::new(
        Uuid::parse_str("01933f00-0000-7000-8000-000000000007")?,
        "relationship.removed",
        sample_ts,
        RelationshipRemovedData { user_id },
    );
    files.insert(
        PathBuf::from("fixtures/relationship.removed.json"),
        serde_json::to_string_pretty(&relationship_removed_fixture)? + "\n",
    );

    let mfa_fixture = LoginResponse::MfaRequired {
        challenge_token: "mfa-challenge-token".to_owned(),
        expires_in: 300,
    };
    files.insert(
        PathBuf::from("fixtures/login.mfa_required.json"),
        serde_json::to_string_pretty(&mfa_fixture)? + "\n",
    );

    Ok(files)
}

fn export_ts_bindings(ts_dir: &Path) -> anyhow::Result<()> {
    let cfg = ts_rs::Config::new().with_out_dir(ts_dir);

    raskol_protocol::ErrorCode::export_all(&cfg)?;
    raskol_protocol::ProblemDetails::export_all(&cfg)?;
    raskol_protocol::WsErrorData::export_all(&cfg)?;
    raskol_protocol::HealthResponse::export_all(&cfg)?;
    raskol_protocol::DependencyCheckStatus::export_all(&cfg)?;
    raskol_protocol::ReadyChecks::export_all(&cfg)?;
    raskol_protocol::ReadyResponse::export_all(&cfg)?;
    raskol_protocol::VersionResponse::export_all(&cfg)?;
    raskol_protocol::EmptyData::export_all(&cfg)?;
    raskol_protocol::PresenceStatus::export_all(&cfg)?;
    raskol_protocol::UserSummary::export_all(&cfg)?;
    raskol_protocol::SessionReadyData::export_all(&cfg)?;
    raskol_protocol::ChatSendData::export_all(&cfg)?;
    raskol_protocol::PresenceUpdatedData::export_all(&cfg)?;
    raskol_protocol::GatewayClientMessage::export_all(&cfg)?;
    raskol_protocol::GatewayServerMessage::export_all(&cfg)?;
    raskol_protocol::PresenceSetData::export_all(&cfg)?;
    raskol_protocol::SubscribeData::export_all(&cfg)?;
    raskol_protocol::RegisterRequest::export_all(&cfg)?;
    raskol_protocol::RegisterResponse::export_all(&cfg)?;
    raskol_protocol::LoginRequest::export_all(&cfg)?;
    raskol_protocol::LoginResponse::export_all(&cfg)?;
    raskol_protocol::TotpEnrollResponse::export_all(&cfg)?;
    raskol_protocol::TotpConfirmRequest::export_all(&cfg)?;
    raskol_protocol::RecoveryCodesResponse::export_all(&cfg)?;
    raskol_protocol::MfaVerifyRequest::export_all(&cfg)?;
    raskol_protocol::MfaReauthRequest::export_all(&cfg)?;
    raskol_protocol::GuestRequest::export_all(&cfg)?;
    raskol_protocol::RefreshRequest::export_all(&cfg)?;
    raskol_protocol::LogoutRequest::export_all(&cfg)?;
    raskol_protocol::VerifyEmailRequest::export_all(&cfg)?;
    raskol_protocol::PasswordResetRequest::export_all(&cfg)?;
    raskol_protocol::PasswordResetConfirmRequest::export_all(&cfg)?;
    raskol_protocol::TokenPair::export_all(&cfg)?;
    raskol_protocol::AuthSession::export_all(&cfg)?;
    raskol_protocol::SelfUser::export_all(&cfg)?;
    raskol_protocol::UserProfile::export_all(&cfg)?;
    raskol_protocol::UpdateProfileRequest::export_all(&cfg)?;
    raskol_protocol::RelationshipKind::export_all(&cfg)?;
    raskol_protocol::RelationshipAction::export_all(&cfg)?;
    raskol_protocol::RelationshipUpdateRequest::export_all(&cfg)?;
    raskol_protocol::Relationship::export_all(&cfg)?;
    raskol_protocol::RelationshipList::export_all(&cfg)?;
    raskol_protocol::RelationshipUpdatedData::export_all(&cfg)?;
    raskol_protocol::RelationshipRemovedData::export_all(&cfg)?;
    raskol_protocol::MediaKind::export_all(&cfg)?;
    raskol_protocol::MediaSource::export_all(&cfg)?;
    raskol_protocol::IcePeerConnection::export_all(&cfg)?;
    raskol_protocol::IceCandidateData::export_all(&cfg)?;
    raskol_protocol::RoomSessionReadyData::export_all(&cfg)?;
    raskol_protocol::SignalingClientMessage::export_all(&cfg)?;
    raskol_protocol::SignalingServerMessage::export_all(&cfg)?;
    raskol_protocol::WsEnvelope::<serde_json::Value>::export_all(&cfg)?;

    let mut exports = Vec::new();
    for entry in fs::read_dir(ts_dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("ts") {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .context("invalid ts filename")?;
            if stem != "index" {
                exports.push(stem.to_owned());
            }
        }
    }
    exports.sort();

    let mut index =
        String::from("// Auto-generated by `cargo run -p xtask -- gen-contracts`. Do not edit.\n");
    for stem in exports {
        index.push_str(&format!("export * from \"./{stem}\";\n"));
    }
    fs::write(ts_dir.join("index.ts"), index)?;
    Ok(())
}

fn compare_dirs(generated: &Path, committed: &Path) -> anyhow::Result<()> {
    let gen_files = collect_files(generated, generated)?;
    let com_files = collect_files(committed, committed)?;

    if gen_files.keys().collect::<Vec<_>>() != com_files.keys().collect::<Vec<_>>() {
        bail!(
            "contract file set mismatch between generated ({:?}) and committed ({:?}); run `cargo run -p xtask -- gen-contracts`",
            gen_files.keys().collect::<Vec<_>>(),
            com_files.keys().collect::<Vec<_>>()
        );
    }

    for (rel, gen_content) in &gen_files {
        let com_content = com_files
            .get(rel)
            .with_context(|| format!("missing committed file {}", rel.display()))?;
        if gen_content != com_content {
            bail!(
                "contract drift detected in {}; run `cargo run -p xtask -- gen-contracts`",
                rel.display()
            );
        }
    }

    Ok(())
}

fn collect_files(base: &Path, dir: &Path) -> anyhow::Result<BTreeMap<PathBuf, String>> {
    let mut out = BTreeMap::new();
    if !dir.exists() {
        return Ok(out);
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            out.extend(collect_files(base, &path)?);
        } else {
            let rel = path.strip_prefix(base)?.to_path_buf();
            let content =
                fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
            out.insert(rel, content);
        }
    }
    Ok(out)
}
