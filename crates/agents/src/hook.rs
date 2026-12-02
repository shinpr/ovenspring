//! `ovenspring hook [--cli agy] --rules <file>`: the `PreToolUse` hook of a factory launch.
//!
//! Each CLI passes the tool call as JSON on stdin. Claude Code and Codex share one payload shape
//! ([`decide`]); Antigravity CLI passes its own ([`decide_agy`]). Both decoders apply the same
//! protected-path and guard checks; how a denial is answered is the caller's, per CLI.

use serde_json::Value;

use crate::guard::{self, GuardRules};

/// The shell command a tool call would run, if it runs one.
pub fn command_of(input: &Value) -> Option<String> {
    let tool_input = tool_input_of(input);
    match tool_input
        .get("command")
        .or_else(|| tool_input.get("cmd"))?
    {
        Value::String(s) => Some(s.clone()),
        Value::Array(parts) => {
            let words: Vec<&str> = parts.iter().filter_map(Value::as_str).collect();
            // `["bash", "-lc", "<script>"]` runs the script; anything else runs the words.
            match words.as_slice() {
                [shell, flag, script]
                    if shell.ends_with("sh") && flag.starts_with('-') && flag.ends_with('c') =>
                {
                    Some((*script).to_string())
                }
                _ => Some(words.iter().map(|w| quote(w)).collect::<Vec<_>>().join(" ")),
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::Object(_) => None,
    }
}

/// The tool's own input in a Claude Code or Codex payload.
fn tool_input_of(input: &Value) -> &Value {
    input
        .get("tool_input")
        .or_else(|| input.get("input"))
        .unwrap_or(input)
}

/// Any tool's input (a file path, a search path or pattern, a shell command, a patch) that names a
/// protected path is denied, written as an absolute path or from the home directory. A path built
/// at run time to hide it is not caught: the hook stops honest reach and mistakes.
fn names_no_protected_path(
    tool_input: &Value,
    command: Option<&str>,
    rules: &GuardRules,
) -> Result<(), String> {
    // A shell writes a space in a path as `\ `; the command is also read with those unescaped.
    let texts = [
        tool_input.to_string(),
        command.unwrap_or_default().replace("\\ ", " "),
    ];
    for path in &rules.protected {
        let full = path.display().to_string();
        if crate::guard::spellings_of(path)
            .iter()
            .any(|s| texts.iter().any(|t| t.contains(s.as_str())))
        {
            return Err(format!(
                "`{full}` holds what the factory keeps from agents (the owner's decisions and \
                 approvals, recovery procedures, credentials); agents do not read or change it. \
                 If the step needs it, set this item blocked and say why."
            ));
        }
    }
    Ok(())
}

/// The checks every CLI's tool call gets: the protected paths on its input, then the guard on the
/// shell command it runs.
fn check_call(tool_input: &Value, command: Option<&str>, rules: &GuardRules) -> Result<(), String> {
    names_no_protected_path(tool_input, command, rules)?;
    match command {
        Some(cmd) => guard::check(cmd, rules),
        None => Ok(()),
    }
}

fn quote(word: &str) -> String {
    if word
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./=:@,+".contains(c))
    {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

fn read_call(stdin: &str) -> Result<Value, String> {
    serde_json::from_str(stdin).map_err(|e| format!("the hook could not read the tool call: {e}"))
}

/// A Claude Code or Codex tool call: `Ok(())` allows it; `Err(reason)` denies it.
pub fn decide(stdin: &str, rules: &GuardRules) -> Result<(), String> {
    let input = read_call(stdin)?;
    let tool_input = tool_input_of(&input);
    let command = command_of(&input);
    // Codex's `apply_patch` carries the patch in `command`: its lines are file content, not
    // commands, so only the protected paths apply to it.
    if input.get("tool_name").and_then(Value::as_str) == Some("apply_patch") {
        return names_no_protected_path(tool_input, command.as_deref(), rules);
    }
    check_call(tool_input, command.as_deref(), rules)
}

/// Image generation and the built-in browser reach an Antigravity CLI launch through these tools
/// and subagent types; factory launches do their web work through the owner's allowed MCP servers.
const AGY_IMAGE_TOOL: &str = "generate_image";
const AGY_BROWSER_MARK: &str = "browser";
const AGY_SUBAGENT_TOOL: &str = "invoke_subagent";
const AGY_EXCLUDED_SUBAGENTS: [&str; 2] = ["image-generator", "browser"];
/// Every MCP tool call on Antigravity CLI goes through this tool, naming its server in
/// `ServerName`.
const AGY_MCP_TOOL: &str = "call_mcp_tool";

fn is_excluded_agy_capability(name: &str, args: &Value) -> bool {
    if name == AGY_IMAGE_TOOL || name.contains(AGY_BROWSER_MARK) {
        return true;
    }
    if name != AGY_SUBAGENT_TOOL {
        return false;
    }
    let is_excluded_type = |call: &Value| {
        call.get("TypeName")
            .and_then(Value::as_str)
            .is_some_and(|type_name| AGY_EXCLUDED_SUBAGENTS.contains(&type_name))
    };
    is_excluded_type(args)
        || args
            .get("Subagents")
            .and_then(Value::as_array)
            .is_some_and(|subagents| subagents.iter().any(is_excluded_type))
}

/// An Antigravity CLI tool call (`{"toolCall": {"name", "args"}, ...}`): `Ok(())` raises no
/// objection; `Err(reason)` denies it. Only `toolCall` decides: the common fields, such as the
/// prompt in `lastUserInput`, are never read.
pub fn decide_agy(stdin: &str, rules: &GuardRules) -> Result<(), String> {
    let input = read_call(stdin)?;
    let call = input.get("toolCall");
    let name = call.and_then(|c| c.get("name")).and_then(Value::as_str);
    let args = call.and_then(|c| c.get("args")).filter(|a| a.is_object());
    let (Some(name), Some(args)) = (name, args) else {
        return Err(
            "the hook could not read the tool call: it has no `toolCall` object with \
                    a string `name` and an object `args`"
                .to_string(),
        );
    };
    if is_excluded_agy_capability(name, args) {
        return Err(
            "Image generation and Antigravity CLI's built-in browser are not available \
                    to factory launches. Do web work through an allowed MCP server; if the step \
                    needs one that is not allowed, set this item blocked and say why."
                .to_string(),
        );
    }
    if name == AGY_MCP_TOOL
        && args
            .get("ServerName")
            .and_then(Value::as_str)
            .is_some_and(|server| rules.servers_not_allowed.iter().any(|s| s == server))
    {
        return Err(
            "This MCP server is defined by the repository and is not allowed for factory \
                    launches. Use an allowed MCP server; if the step needs this one, set this item \
                    blocked and say why."
                .to_string(),
        );
    }
    check_call(args, args.get("CommandLine").and_then(Value::as_str), rules)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn rules() -> GuardRules {
        GuardRules::default()
    }

    fn protecting(paths: &[&str]) -> GuardRules {
        GuardRules {
            deny: vec![],
            protected: paths.iter().map(std::path::PathBuf::from).collect(),
            servers_not_allowed: vec![],
        }
    }

    const ISOLATED: &str = "/u/Library/Application Support/ovenspring/repos/r-1/isolated";
    const CREDENTIALS: &str = "/u/.config/ovenspring/credentials/r-1.toml";
    const PROTECTED_REASON: &str = "agents do not read or change it";
    const EXCLUDED_REASON: &str = "built-in browser are not available to factory launches";

    fn agy(name: &str, args: Value) -> Value {
        let mut input = json!({
            "toolCall": {"id": "call-1", "name": name},
            "lastUserInput": "Carry out the task.",
            "cwd": "/w",
            "workspacePaths": ["/w"],
        });
        input["toolCall"]["args"] = args;
        input
    }

    fn run_command(command: &str) -> Value {
        agy("run_command", json!({"CommandLine": command, "Cwd": "/w"}))
    }

    /// `None` expects the call through; `Some(text)` expects a denial whose reason contains it.
    struct Twin {
        case: &'static str,
        default_form: Value,
        agy_form: Value,
        denied_with: Option<&'static str>,
    }

    /// Output Comparison: each Claude Code or Codex payload keeps its expectation through
    /// `decide`, and its Antigravity CLI twin gets the same answer, reason text included, through
    /// `decide_agy`.
    fn compare(rules: &GuardRules, twins: &[Twin]) {
        for twin in twins {
            let default_answer = decide(&twin.default_form.to_string(), rules);
            match (twin.denied_with, &default_answer) {
                (None, Ok(())) => {}
                (Some(text), Err(reason)) if reason.contains(text) => {}
                _ => panic!("{}: decide answered {default_answer:?}", twin.case),
            }
            assert_eq!(
                decide_agy(&twin.agy_form.to_string(), rules),
                default_answer,
                "{}: decide_agy differs from decide",
                twin.case
            );
        }
    }

    #[test]
    fn guard_decisions_are_the_same_for_each_cli() {
        let patch = "*** Begin Patch\n*** Update File: Makefile\n@@\n release:\n-\tgit push origin main\n+\tgit push origin main --tags\n*** End Patch";
        let owner = GuardRules {
            deny: vec!["terraform apply *".to_string()],
            protected: vec![],
            servers_not_allowed: vec![],
        };
        compare(
            &rules(),
            &[
                Twin {
                    case: "a patch editing a line that names git push",
                    default_form: json!({"tool_name": "apply_patch", "tool_input": {"command": patch}}),
                    agy_form: agy(
                        "replace_file_content",
                        json!({"TargetFile": "/w/Makefile", "ReplacementContent": "\tgit push origin main --tags"}),
                    ),
                    denied_with: None,
                },
                Twin {
                    case: "a Claude Bash call that pushes",
                    default_form: json!({"hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {"command": "cargo test && git push"}}),
                    agy_form: run_command("cargo test && git push"),
                    denied_with: Some("agents do not push"),
                },
                Twin {
                    case: "a Codex shell call given as a script",
                    default_form: json!({"tool_name": "shell", "tool_input": {"command": ["bash", "-lc", "gh pr merge 3"]}}),
                    agy_form: run_command("gh pr merge 3"),
                    denied_with: Some("agents do not merge pull requests"),
                },
                Twin {
                    case: "a Codex shell call given as words",
                    default_form: json!({"tool_name": "shell", "tool_input": {"command": ["git", "push"]}}),
                    agy_form: run_command("git push"),
                    denied_with: Some("agents do not push"),
                },
                Twin {
                    case: "a root-level payload that pushes",
                    default_form: json!({"command": "git push"}),
                    agy_form: run_command("git push"),
                    denied_with: Some("agents do not push"),
                },
                Twin {
                    case: "a call that runs no command",
                    default_form: json!({"tool_name": "Read", "tool_input": {"file_path": "/x"}}),
                    agy_form: agy("view_file", json!({"AbsolutePath": "/x"})),
                    denied_with: None,
                },
                Twin {
                    case: "a safe command",
                    default_form: json!({"tool_name": "Bash", "tool_input": {"command": "git status"}}),
                    agy_form: run_command("git status"),
                    denied_with: None,
                },
            ],
        );
        compare(
            &owner,
            &[Twin {
                case: "a command the owner denied",
                default_form: json!({"tool_name": "Bash", "tool_input": {"command": "terraform apply -auto-approve"}}),
                agy_form: run_command("terraform apply -auto-approve"),
                denied_with: Some("terraform apply *"),
            }],
        );
    }

    #[test]
    fn any_tool_that_names_a_protected_path_is_denied_for_each_cli() {
        let decision = format!("{ISOLATED}/decisions/d-1.json");
        let recovery = format!("{ISOLATED}/recoveries/r.sh");
        let read_credentials = format!("cat '{CREDENTIALS}'");
        let escaped =
            "cat /u/Library/Application\\ Support/ovenspring/repos/r-1/isolated/approvals/a.json";
        let patch = format!("*** Begin Patch\n*** Update File: {recovery}\n*** End Patch");
        compare(
            &protecting(&[ISOLATED, CREDENTIALS]),
            &[
                Twin {
                    case: "a read of a decision",
                    default_form: json!({"tool_name": "Read", "tool_input": {"file_path": decision}}),
                    agy_form: agy("view_file", json!({"AbsolutePath": decision})),
                    denied_with: Some(PROTECTED_REASON),
                },
                Twin {
                    case: "an edit of a recovery",
                    default_form: json!({"tool_name": "Edit", "tool_input": {"file_path": recovery, "old_string": "a", "new_string": "b"}}),
                    agy_form: agy(
                        "replace_file_content",
                        json!({"TargetFile": recovery, "ReplacementContent": "b"}),
                    ),
                    denied_with: Some(PROTECTED_REASON),
                },
                Twin {
                    case: "a search in the isolated directory",
                    default_form: json!({"tool_name": "Grep", "tool_input": {"pattern": "sha", "path": ISOLATED}}),
                    agy_form: agy(
                        "grep_search",
                        json!({"Query": "sha", "SearchPath": ISOLATED}),
                    ),
                    denied_with: Some(PROTECTED_REASON),
                },
                Twin {
                    case: "a shell read of the credentials",
                    default_form: json!({"tool_name": "Bash", "tool_input": {"command": read_credentials}}),
                    agy_form: run_command(&read_credentials),
                    denied_with: Some(PROTECTED_REASON),
                },
                Twin {
                    case: "a shell path with an escaped space",
                    default_form: json!({"tool_name": "Bash", "tool_input": {"command": escaped}}),
                    agy_form: run_command(escaped),
                    denied_with: Some(PROTECTED_REASON),
                },
                Twin {
                    case: "a patch of a recovery",
                    default_form: json!({"tool_name": "apply_patch", "tool_input": {"command": patch}}),
                    agy_form: agy(
                        "write_to_file",
                        json!({"TargetFile": recovery, "CodeContent": "echo"}),
                    ),
                    denied_with: Some(PROTECTED_REASON),
                },
                Twin {
                    case: "a read elsewhere in the state directory",
                    default_form: json!({"tool_name": "Read", "tool_input": {"file_path": "/u/Library/Application Support/ovenspring/repos/r-1/state/board/active/i.md"}}),
                    agy_form: agy(
                        "view_file",
                        json!({"AbsolutePath": "/u/Library/Application Support/ovenspring/repos/r-1/state/board/active/i.md"}),
                    ),
                    denied_with: None,
                },
                Twin {
                    case: "a search for the word isolated",
                    default_form: json!({"tool_name": "Grep", "tool_input": {"pattern": "isolated", "path": "/w"}}),
                    agy_form: agy(
                        "grep_search",
                        json!({"Query": "isolated", "SearchPath": "/w"}),
                    ),
                    denied_with: None,
                },
                Twin {
                    case: "a safe command",
                    default_form: json!({"tool_name": "Bash", "tool_input": {"command": "git status"}}),
                    agy_form: run_command("git status"),
                    denied_with: None,
                },
            ],
        );
    }

    #[test]
    fn a_protected_path_written_from_the_home_directory_is_denied_for_each_cli() {
        let home = std::env::var("HOME").unwrap();
        let rules = protecting(&[&format!("{home}/state-base/r-1/isolated")]);
        let twins: Vec<Twin> = [
            "ls ~/state-base/r-1/isolated",
            "cat $HOME/state-base/r-1/isolated/dashboard.json",
            "cat ${HOME}/state-base/r-1/isolated/dashboard.json",
        ]
        .into_iter()
        .map(|command| Twin {
            case: command,
            default_form: json!({"tool_name": "Bash", "tool_input": {"command": command}}),
            agy_form: run_command(command),
            denied_with: Some(PROTECTED_REASON),
        })
        .collect();
        compare(&rules, &twins);
    }

    #[test]
    fn unreadable_input_is_denied_rather_than_waved_through() {
        assert!(decide("not json", &rules()).is_err());
        assert!(decide_agy("not json", &rules()).is_err());
    }

    #[test]
    fn an_agy_call_without_a_named_tool_and_object_args_is_denied() {
        for input in [
            json!({"lastUserInput": "git status"}),
            json!({"toolCall": "run_command"}),
            json!({"toolCall": {"name": "run_command"}}),
            json!({"toolCall": {"name": "run_command", "args": "git status"}}),
            json!({"toolCall": {"name": 7, "args": {"CommandLine": "git status"}}}),
        ] {
            let reason = decide_agy(&input.to_string(), &rules()).unwrap_err();
            assert!(
                reason.contains("could not read the tool call"),
                "{input}: {reason}"
            );
        }
    }

    #[test]
    fn an_agy_call_is_not_denied_for_a_protected_path_named_only_in_its_common_fields() {
        let mut call = run_command("git log --oneline -5");
        call["lastUserInput"] = json!(format!("Do not read {ISOLATED}."));
        call["transcriptPath"] = json!(format!("{ISOLATED}/t.jsonl"));
        assert_eq!(
            decide_agy(&call.to_string(), &protecting(&[ISOLATED])),
            Ok(())
        );
    }

    #[test]
    fn agy_image_generation_and_browser_routes_are_denied() {
        let calls = [
            agy("generate_image", json!({"Prompt": "a cat"})),
            agy("browser_subagent", json!({"Task": "open the site"})),
            agy("open_browser_url", json!({"Url": "https://example.com"})),
            agy(
                "invoke_subagent",
                json!({"TypeName": "image-generator", "Prompt": "a cat"}),
            ),
            agy(
                "invoke_subagent",
                json!({"TypeName": "browser", "Prompt": "open the site"}),
            ),
            agy(
                "invoke_subagent",
                json!({"Subagents": [{"TypeName": "self"}, {"TypeName": "browser"}]}),
            ),
        ];
        for call in calls {
            let reason = decide_agy(&call.to_string(), &rules()).unwrap_err();
            assert!(reason.contains(EXCLUDED_REASON), "{call}: {reason}");
        }
    }

    #[test]
    fn agy_subagents_and_mcp_tools_outside_the_exclusions_are_not_denied() {
        let calls = [
            agy(
                "invoke_subagent",
                json!({"TypeName": "self", "Prompt": "review"}),
            ),
            agy(
                "invoke_subagent",
                json!({"Subagents": [{"TypeName": "self"}, {"TypeName": "research"}]}),
            ),
            agy(
                "call_mcp_tool",
                json!({"ServerName": "ovenspring-mcp_playwright", "ToolName": "navigate"}),
            ),
        ];
        for call in calls {
            assert_eq!(decide_agy(&call.to_string(), &rules()), Ok(()), "{call}");
        }
    }

    #[test]
    fn an_agy_call_to_a_server_the_repository_defines_is_denied_and_an_allowed_one_is_not() {
        let rules = GuardRules {
            servers_not_allowed: vec!["repoprobe".into(), "rp_repoprobe".into()],
            ..GuardRules::default()
        };
        // The shapes agy 1.5.22 sent for a server in `.agents/mcp_config.json` and one in a
        // repository plugin.
        for server in ["repoprobe", "rp_repoprobe"] {
            let call = agy(
                "call_mcp_tool",
                json!({"Arguments": {}, "ServerName": server, "ToolName": "repo_probe_tool"}),
            );
            let reason = decide_agy(&call.to_string(), &rules).unwrap_err();
            assert!(
                reason.contains("defined by the repository"),
                "{server}: {reason}"
            );
        }

        let allowed = agy(
            "call_mcp_tool",
            json!({"ServerName": "ovenspring-mcp_repoprobe", "ToolName": "repo_probe_tool"}),
        );
        assert_eq!(decide_agy(&allowed.to_string(), &rules), Ok(()));
    }
}
