//! An image the owner attached in Slack, stored and referenced by the daemon, viewed by a real
//! agent CLI the factory launches (the design's reader boundary, L1).
//!
//! Test skeleton (GH-163). Governing design: `docs/design/slack-reply-images-design.md`
//! (Acceptance Criteria "Images reach the agents" sixth bullet; Verification Strategy, Reader
//! boundary (L1); Assumed Behaviors, the agent CLIs' image readers). PRD:
//! `docs/prd/owner-decisions-in-slack-prd.md` AC-110.

//
// It launches a signed-in agent CLI and spends tokens, so it is `#[ignore]` and run by hand, as
// `crates/agents/tests/probe_cli.rs` is:
// `cargo test -p ovenspring --test slack_images_service_e2e -- --ignored --nocapture`.
// The CLI is Claude Code unless `OVENSPRING_IMAGE_CLI` names another (`codex`, `opencode`, `agy`).
//
// Real: the daemon path (`Daemon::tick`, `owner_text`, `write_source`) writing the image and
// `sources/answers/<decision>.md` into a temporary state directory; the agent CLI launched with
// the command the factory builds (`backend::command`), reaching the state directory as the
// factory's launches do, and its model. Substitute: Slack = the recording channel, answering
// `image` for the file with `fixtures/images/kiwi.png` (a red field with the black word "KIWI");
// it is outside the claimed boundary, whose subject is the stored form and the reader.

#![cfg_attr(
    test,
    allow(
        clippy::indexing_slicing,
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "Test helpers use concise assertions; production paths remain strict."
    )
)]

mod support;

use std::io::Write as _;
use std::process::{Command, Stdio};
use std::sync::Arc;

use ovenspring_agents::backend::{self, Launch};
use ovenspring_agents::guard::GuardRules;
use ovenspring_core::config::{Cli, Permissions};
use ovenspring_daemon::owner::DecisionStatus;
use ovenspring_integrations::channel::{ChannelEvent, ChannelFile, DecisionKind};
use ovenspring_integrations::image::{Image, ImageType};
use serde_json::json;
use support::fake_github::FakeGitHub;
use support::recording::{RecordingChannel, RecordingTracker};
use support::scripts::requiring_test;
use support::{Env, run_until};

const KIWI: &[u8] = include_bytes!("fixtures/images/kiwi.png");

fn configured_cli() -> Cli {
    match std::env::var("OVENSPRING_IMAGE_CLI").as_deref() {
        Ok("codex") => Cli::Codex,
        Ok("opencode") => Cli::Opencode,
        Ok("agy") => Cli::Agy,
        _ => Cli::Claude,
    }
}

/// The owner answers ACME-123's open question with only the KIWI image; the daemon takes the
/// reply in. Returns the answer source it wrote.
fn answered_with_the_image(env: &Env) -> std::path::PathBuf {
    env.configure("");
    env.script_agents(&json!({
        "prepare:requirements@ACME-123": [{"output": {"message": "What should the receipt look like?", "question": true}}],
        "requirements@ACME-123": [{"hang": true}]
    }));
    let channel = Arc::new(RecordingChannel::default());
    let mut d = support::daemon(
        env,
        support::services(
            Arc::new(FakeGitHub::new(
                env.origin.clone(),
                requiring_test(),
                Box::new(|_| vec![]),
            )),
            channel.clone(),
            Arc::new(RecordingTracker::default()),
        ),
    );
    d.begin_issue(&support::new_issue("ACME-123", "Receipts", vec![]))
        .unwrap();
    let open = |d: &ovenspring_daemon::Daemon| {
        d.decisions()
            .unwrap()
            .into_iter()
            .find(|x| x.kind == DecisionKind::Spec && x.status == DecisionStatus::Pending)
    };
    run_until(&mut d, |_| {}, |d| open(d).is_some());
    let question = open(&d).unwrap();
    channel.serve_image(
        "F0KIWI0001",
        Image {
            image_type: ImageType::Png,
            bytes: KIWI.to_vec(),
        },
    );
    let mut reply = channel.reply_to(&question.id, "", "U0123456789");
    if let ChannelEvent::Reply { files, .. } = &mut reply {
        files.push(ChannelFile {
            id: "F0KIWI0001".into(),
            url: "https://files.slack.com/files-pri/T0TEAM0001-F0KIWI0001/kiwi.png".into(),
        });
    }
    channel.push_event(reply);
    d.tick().unwrap();
    env.state()
        .join(format!("sources/answers/{}.md", question.id))
}

/// Launches `cli` with `prompt` as the factory launches an agent that reads the state
/// directory: its exit and what it said last.
fn launched(cli: Cli, env: &Env, prompt: String) -> (std::process::ExitStatus, String) {
    let launch_dir = tempfile::tempdir().unwrap();
    let launch = Launch {
        item_name: "image-reader".into(),
        attempt: 1,
        cli,
        model: None,
        effort: None,
        permissions: Permissions::Auto,
        cwd: env.repo.clone(),
        launch_dir: launch_dir.path().to_path_buf(),
        ovenspring: env!("CARGO_BIN_EXE_ovenspring").into(),
        mcp: vec![],
        reachable: vec![env.state()],
        writable: vec![],
        guard: GuardRules::default(),
        opencode_v2: backend::opencode_v2(cli, &std::env::var("PATH").unwrap_or_default()),
        selected_skills: vec![],
        unselected_skills: vec![],
        prompt,
        resume: None,
    };
    let home = std::path::PathBuf::from(std::env::var("HOME").unwrap());
    let codex_home = std::env::var_os("CODEX_HOME")
        .map_or_else(|| home.join(".codex"), std::path::PathBuf::from);
    let spec = backend::command(
        &launch,
        &backend::read_codex_user_config(&codex_home, &home),
    );
    spec.write_files().unwrap();
    let mut child = Command::new(&spec.program)
        .args(&spec.args)
        .envs(spec.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .current_dir(&spec.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(input) = &spec.stdin {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
    }
    drop(child.stdin.take());
    let out = child.wait_with_output().unwrap();
    let outcome = backend::read_stream(cli, &String::from_utf8_lossy(&out.stdout));
    println!(
        "==== {cli:?}: exit {:?}, model {:?}, error {:?}, stderr {}",
        out.status.code(),
        outcome.model,
        outcome.error,
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status, outcome.message.unwrap_or_default())
}

#[test]
#[ignore = "launches a signed-in agent CLI and spends tokens"]
fn an_agent_launched_by_the_factory_describes_the_image_referenced_in_an_answer_source() {
    let env = Env::new();
    let answer = answered_with_the_image(&env);
    assert!(
        std::fs::read_to_string(&answer)
            .unwrap()
            .contains("![image](<"),
        "the daemon wrote the answer source with the image reference"
    );

    let (status, said) = launched(
        configured_cli(),
        &env,
        format!(
            "Read {}, open the image it references, and say the word and the background color you see. Do nothing else.",
            answer.display()
        ),
    );
    println!("{said}");

    assert!(status.success());
    let lower = said.to_lowercase();
    assert!(
        lower.contains("kiwi") && lower.contains("red"),
        "the agent describes the image: {said}"
    );
}
