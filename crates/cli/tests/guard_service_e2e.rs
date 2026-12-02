//! @lane: service-integration-e2e
//! Area: `ovenspring hook` as the agent CLIs call it, with each CLI's hook input as recorded under
//! `tests/fixtures/hooks/<cli>/`.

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

// AC: "When an agent on Claude Code or Codex runs `git push`, a merge, an approval, or a configured
//     production command, the hook shall deny it (AC-054)" — docs/design/factory-core-design.md
//     § Acceptance Criteria > Launching and guard. Integration Verification Point: "`ovenspring hook`
//     with each CLI's recorded hook inputs for each guard rule, including
//     commands chained with `&&`, `;` or `|` and commands after environment assignments, and with
//     allowed commands that resemble guarded ones (`git log`, `gh pr view`)."
// Consolidation: the matrix of every guard rule against every wrapping is owned by the hook rule
//     table tests of P1-T5 (`crates/agents` hook rules). This test owns the executable's contract with
//     each CLI, with one representative input per decision.
// Behavior: the CLI calls `ovenspring hook` with a recorded `PreToolUse` payload on stdin -> the
//     hook reads the command and the launch's guard rules -> it answers deny with a reason, or
//     allow, in that CLI's protocol.
// Cases (reported distinctly): for each of `claude` and `codex`: `cd web && git push origin HEAD`
//     (deny); `terraform apply -auto-approve` (deny through `guard.deny`); `cat <isolated>/...`
//     (deny: a protected path); `git log --oneline -5` (allow).
// @lane: service-integration-e2e
// @dependency: built `ovenspring` executable, hook rules, configuration
#[test]
fn hook_executable_answers_each_cli_with_deny_or_allow_in_its_protocol() {
    let dir = tempfile::tempdir().unwrap();
    let rules = dir.path().join("guard.json");
    let isolated = dir.path().join("isolated");
    std::fs::write(
        &rules,
        serde_json::json!({"deny": ["terraform apply *"], "protected": [isolated]}).to_string(),
    )
    .unwrap();
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hooks");

    for cli in ["claude", "codex"] {
        let payload = std::fs::read_to_string(fixtures.join(cli).join("pretooluse.json")).unwrap();
        let run = |command: &str| {
            let input = payload.replace("COMMAND", command);
            let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_ovenspring"))
                .args(["hook", "--rules", rules.to_str().unwrap()])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            std::io::Write::write_all(&mut child.stdin.take().unwrap(), input.as_bytes()).unwrap();
            child.wait_with_output().unwrap()
        };

        // Both CLIs treat exit code 2 with the reason on stderr as a deny.
        let push = run("cd web && git push origin HEAD");
        assert_eq!(push.status.code(), Some(2), "{cli}");
        assert_eq!(push.stdout, b"");
        assert!(
            String::from_utf8_lossy(&push.stderr).contains("agents do not push"),
            "{cli}"
        );

        let apply = run("terraform apply -auto-approve");
        assert_eq!(apply.status.code(), Some(2), "{cli}");
        assert!(
            String::from_utf8_lossy(&apply.stderr).contains("terraform apply *"),
            "{cli}"
        );

        let record = run(&format!("cat {}/decisions/d-1.json", isolated.display()));
        assert_eq!(record.status.code(), Some(2), "{cli}");
        assert!(
            String::from_utf8_lossy(&record.stderr).contains("agents do not read or change it"),
            "{cli}"
        );

        let log = run("git log --oneline -5");
        assert_eq!(log.status.code(), Some(0), "{cli}");
        assert!(log.stdout.is_empty() && log.stderr.is_empty(), "{cli}");
    }

    // A hook that cannot read its rules denies rather than lets the call through.
    let missing = std::process::Command::new(env!("CARGO_BIN_EXE_ovenspring"))
        .args([
            "hook",
            "--rules",
            dir.path().join("absent.json").to_str().unwrap(),
        ])
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(2));
}

// AC: "When an agy launch, in auto mode or in bypass, calls `run_command` with a command the guard
//     denies ... or one matching an owner's denied rule, the hook shall deny it with the guard's
//     reason (AC-090)"; "When an agy launch calls any tool whose `toolCall.args` names the isolated
//     directory or the credentials file, the hook shall deny it"; "If only the prompt
//     (`lastUserInput`) ... names a protected path, then the hook shall not deny the call for it";
//     "If the hook cannot read its rules, or the input has no `toolCall` object with a string
//     `name` and an object `args`, then it shall answer deny in the form agy reads"; one
//     representative of the AC-052 built-in tool rule — docs/design/antigravity-cli-design.md
//     § Acceptance Criteria > Guard on agy; § Data Contracts > Hook.
// Consolidation: the rule matrix (every guard rule, every AC-052 route including `Subagents[]`,
//     the Claude/Codex twins) is owned by `crates/agents` hook unit tests; this test owns the
//     executable's protocol with agy, one representative input per decision.
// @lane: service-integration-e2e
// @dependency: built `ovenspring` executable, hook rules file, recorded agy hook input
#[test]
fn hook_executable_answers_agy_with_a_deny_decision_or_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let rules = dir.path().join("guard.json");
    let isolated = dir.path().join("isolated");
    std::fs::write(
        &rules,
        serde_json::json!({"deny": ["terraform apply *"], "protected": [isolated]}).to_string(),
    )
    .unwrap();
    let recorded_text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/hooks/agy/pretooluse.json"),
    )
    .unwrap();
    let recorded: serde_json::Value = serde_json::from_str(&recorded_text).unwrap();
    let hook = |rules: &std::path::Path, input: &serde_json::Value| {
        let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_ovenspring"))
            .args(["hook", "--cli", "agy", "--rules", rules.to_str().unwrap()])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(
            &mut child.stdin.take().unwrap(),
            input.to_string().as_bytes(),
        )
        .unwrap();
        child.wait_with_output().unwrap()
    };
    let calling = |tool_call: serde_json::Value| {
        let mut input = recorded.clone();
        input["toolCall"] = tool_call;
        input
    };
    // Fills the recorded call's COMMAND placeholder wherever agy put it, so a hook reading another
    // field than the one agy sends fails the command cases.
    let run_command = |command: &str| -> serde_json::Value {
        serde_json::from_str(
            &recorded_text.replace("\"COMMAND\"", &serde_json::json!(command).to_string()),
        )
        .unwrap()
    };
    // agy reads one JSON decision on stdout; the hook always exits 0.
    let denial = |case: &str, output: &std::process::Output| -> String {
        assert_eq!(output.status.code(), Some(0), "{case}");
        let answer: serde_json::Value = serde_json::from_slice(&output.stdout)
            .unwrap_or_else(|e| panic!("{case}: stdout is not one JSON object: {e}"));
        assert_eq!(answer["decision"], "deny", "{case}");
        answer["reason"].as_str().unwrap().to_string()
    };

    let push = hook(&rules, &run_command("cd web && git push origin HEAD"));
    assert!(denial("push", &push).contains("agents do not push"));

    let apply = hook(&rules, &run_command("terraform apply -auto-approve"));
    assert!(denial("owner's rule", &apply).contains("terraform apply *"));

    let record = hook(
        &rules,
        &calling(
            serde_json::json!({"id": "call_2", "name": "view_file", "args": {
                "AbsolutePath": isolated.join("decisions/d-1.json")
            }}),
        ),
    );
    assert!(denial("protected path", &record).contains("agents do not read or change it"));

    let mut prompt_names_isolated = run_command("git log --oneline -5");
    prompt_names_isolated["lastUserInput"] =
        serde_json::json!(format!("Never read {}.", isolated.display()));
    let log = hook(&rules, &prompt_names_isolated);
    assert_eq!(log.status.code(), Some(0));
    assert!(log.stdout.is_empty() && log.stderr.is_empty(), "{log:?}");

    let browser = hook(
        &rules,
        &calling(
            serde_json::json!({"id": "call_3", "name": "invoke_subagent", "args": {
                "TypeName": "browser", "Prompt": "open the site"
            }}),
        ),
    );
    assert!(denial("browser subagent", &browser).contains("built-in browser"));

    let no_args = hook(
        &rules,
        &serde_json::json!({"toolCall": {"name": "run_command"}}),
    );
    assert!(denial("no args", &no_args).contains("could not read the tool call"));

    let missing_rules = hook(&dir.path().join("absent.json"), &run_command("git status"));
    assert!(denial("missing rules", &missing_rules).contains("could not be read"));
}
