//! The MCP servers the owner allows a role to use, resolved by name.
//!
//! A name is looked up, in order, in the repository's `.mcp.json` (shared by the team), in the
//! owner's Claude Code configuration (`~/.claude.json`, this repository's entry first), and in the
//! owner's Codex configuration (`$CODEX_HOME/config.toml`). Each CLI then receives exactly these.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub enum McpDef {
    Stdio {
        command: String,
        args: Vec<String>,
        env: BTreeMap<String, String>,
    },
    Http {
        url: String,
        headers: BTreeMap<String, String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct McpServer {
    pub name: String,
    pub def: McpDef,
}

/// Where definitions are read from.
pub struct Sources<'a> {
    pub repo: &'a Path,
    pub home: &'a Path,
    pub codex_home: &'a Path,
}

/// One place servers are defined, in the order names are looked up.
struct Defined {
    /// Where the owner is told a server comes from.
    source: &'static str,
    /// Codex's configuration names an HTTP server's headers `http_headers`.
    codex: bool,
    servers: serde_json::Map<String, Value>,
}

fn defined(sources: &Sources<'_>) -> [Defined; 4] {
    let repo_json = read_json(&sources.repo.join(".mcp.json"));
    let claude_json = read_json(&sources.home.join(".claude.json"));
    let codex = std::fs::read_to_string(sources.codex_home.join("config.toml"))
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|t| serde_json::to_value(t).ok());
    let repo_key = sources.repo.display().to_string();
    let servers = |v: Option<&Value>| v.and_then(Value::as_object).cloned().unwrap_or_default();
    [
        Defined {
            source: "this repository's .mcp.json",
            codex: false,
            servers: servers(repo_json.as_ref().and_then(|v| v.get("mcpServers"))),
        },
        Defined {
            source: "your Claude Code",
            codex: false,
            servers: servers(
                claude_json
                    .as_ref()
                    .and_then(|v| v.get("projects"))
                    .and_then(|p| p.get(&repo_key))
                    .and_then(|p| p.get("mcpServers")),
            ),
        },
        Defined {
            source: "your Claude Code",
            codex: false,
            servers: servers(claude_json.as_ref().and_then(|v| v.get("mcpServers"))),
        },
        Defined {
            source: "your Codex",
            codex: true,
            servers: servers(codex.as_ref().and_then(|v| v.get("mcp_servers"))),
        },
    ]
}

/// Each name's definition, from the first source that defines it.
pub fn resolve(names: &[String], sources: &Sources<'_>) -> Result<Vec<McpServer>, String> {
    let defined = defined(sources);
    names
        .iter()
        .map(|name| {
            let def = defined
                .iter()
                .find_map(|d| d.servers.get(name).map(|v| def_of(v, d.codex)))
                .flatten()
                .ok_or_else(|| {
                    format!(
                        "MCP server {name:?} is allowed but not defined with a command or URL in .mcp.json, ~/.claude.json or Codex config.toml"
                    )
                })?;
            if runs_ovenspring_mcp(&def) {
                return Err(format!(
                    "MCP server {name:?} runs `ovenspring mcp`, Oven Spring's own server for your session, which no factory launch may receive; remove it from the allowed servers"
                ));
            }
            Ok(McpServer {
                name: name.clone(),
                def,
            })
        })
        .collect()
}

/// Whether a definition starts Oven Spring's own MCP server: a stdio command whose words, with
/// its args, contain one whose file name is `ovenspring` followed by `mcp`. This recognizes the
/// registrations the guide gives, `sh -c "cd <repo> && exec ovenspring mcp"` and
/// `ovenspring` with args `["mcp"]`; other spellings are not looked for.
fn runs_ovenspring_mcp(def: &McpDef) -> bool {
    let McpDef::Stdio { command, args, .. } = def else {
        return false;
    };
    let words: Vec<&str> = std::iter::once(command)
        .chain(args)
        .flat_map(|part| part.split_whitespace())
        .collect();
    words.windows(2).any(|pair| {
        matches!(pair, [program, "mcp"]
            if Path::new(program).file_name() == Some(std::ffi::OsStr::new("ovenspring")))
    })
}

/// An MCP server the owner can allow, where it is defined, and which of the factory's own
/// services (`linear`, `github`, `slack`) it reaches, judged from its name, command and address.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, ts_rs::TS)]
pub struct Available {
    pub name: String,
    pub source: &'static str,
    pub reaches: Vec<&'static str>,
}

/// Every server the sources define, each once, from the first source that defines it, except
/// Oven Spring's own, which no launch may receive.
pub fn available(sources: &Sources<'_>) -> Vec<Available> {
    let mut out: Vec<Available> = Vec::new();
    // A name is judged by its first definition, as `resolve` takes it.
    let mut seen = std::collections::BTreeSet::new();
    for d in defined(sources) {
        for (name, def) in &d.servers {
            if !seen.insert(name.clone())
                || def_of(def, d.codex).is_some_and(|def| runs_ovenspring_mcp(&def))
            {
                continue;
            }
            let said = format!("{name} {def}").to_lowercase();
            let reaches = ["linear", "github", "slack"]
                .into_iter()
                .filter(|service| said.contains(service))
                .collect();
            out.push(Available {
                name: name.clone(),
                source: d.source,
                reaches,
            });
        }
    }
    out
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

fn string_map(v: Option<&Value>) -> BTreeMap<String, String> {
    v.and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

fn def_from_json(v: &Value) -> Option<McpDef> {
    if let Some(url) = v.get("url").and_then(Value::as_str) {
        return Some(McpDef::Http {
            url: url.to_string(),
            headers: string_map(v.get("headers")),
        });
    }
    let command = v.get("command").and_then(Value::as_str)?.to_string();
    Some(McpDef::Stdio {
        command,
        args: strings(v.get("args")),
        env: string_map(v.get("env")),
    })
}

fn def_of(v: &Value, codex: bool) -> Option<McpDef> {
    Some(match def_from_json(v)? {
        McpDef::Http { url, headers } if codex && headers.is_empty() => McpDef::Http {
            url,
            headers: string_map(v.get("http_headers")),
        },
        def @ (McpDef::Http { .. } | McpDef::Stdio { .. }) => def,
    })
}

/// `--mcp-config` content for Claude Code.
pub fn claude_config(servers: &[McpServer]) -> Value {
    let map: serde_json::Map<String, Value> = servers
        .iter()
        .map(|s| {
            let v = match &s.def {
                McpDef::Stdio { command, args, env } => {
                    json!({ "command": command, "args": args, "env": env })
                }
                McpDef::Http { url, headers } => {
                    json!({ "type": "http", "url": url, "headers": headers })
                }
            };
            (s.name.clone(), v)
        })
        .collect();
    json!({ "mcpServers": map })
}

/// `mcp_config.json` content for an Antigravity plugin. agy does not expand variables in a
/// plugin's configuration, so each `${NAME}` is replaced by `var(NAME)` here. A stdio `env` entry
/// written `${KEY}` for its own `KEY` is left out, since the server inherits it; an `env` entry or
/// header whose variable is unset is left out, so the server reports its own missing credential.
pub fn agy_config(servers: &[McpServer], var: impl Fn(&str) -> Option<String>) -> Value {
    let resolved =
        |values: &BTreeMap<String, String>, inherited: bool| -> BTreeMap<String, String> {
            values
                .iter()
                .filter(|(k, v)| !(inherited && **v == format!("${{{k}}}")))
                .filter_map(|(k, v)| Some((k.clone(), expand_vars(v, &var)?)))
                .collect()
        };
    let as_written = |v: &String| expand_vars(v, &var).unwrap_or_else(|| v.clone());
    let map: serde_json::Map<String, Value> = servers
        .iter()
        .map(|s| {
            let v = match &s.def {
                McpDef::Stdio { command, args, env } => json!({
                    "command": as_written(command),
                    "args": args.iter().map(as_written).collect::<Vec<_>>(),
                    "env": resolved(env, true),
                }),
                McpDef::Http { url, headers } => json!({
                    "url": as_written(url),
                    "headers": resolved(headers, false),
                }),
            };
            (s.name.clone(), v)
        })
        .collect();
    json!({ "mcpServers": map })
}

/// `value` with every `${NAME}` replaced by `var(NAME)`; `None` when a named variable is unset.
fn expand_vars(value: &str, var: &impl Fn(&str) -> Option<String>) -> Option<String> {
    let mut out = String::new();
    let mut rest = value;
    while let Some((before, after)) = rest.split_once("${") {
        let Some((name, tail)) = after.split_once('}') else {
            break;
        };
        out.push_str(before);
        out.push_str(&var(name)?);
        rest = tail;
    }
    out.push_str(rest);
    Some(out)
}

/// The MCP servers Antigravity starts from the repository's own configuration in `cwd`, as
/// a tool call names them: each server in `.agents/mcp_config.json` by its key, and each server of
/// a plugin in `.agents/plugins/<plugin>/mcp_config.json` as `<plugin>_<key>`. None of them is a
/// server the owner allowed, which reach agy only through the factory's own plugin. A missing
/// configuration or plugin folder defines none; one that exists but cannot be read or understood
/// is an error naming its path, since the hook could not refuse the servers it defines.
pub fn agy_repository_servers(cwd: &Path) -> Result<Vec<String>, String> {
    let agents = cwd.join(".agents");
    let mut names = agy_config_servers(&agents.join("mcp_config.json"))?;
    let plugins = agents.join("plugins");
    let cannot = |path: &Path, e: std::io::Error| format!("cannot read {}: {e}", path.display());
    let entries = match std::fs::read_dir(&plugins) {
        Ok(entries) => Some(entries),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(cannot(&plugins, e)),
    };
    for plugin in entries.into_iter().flatten() {
        let plugin = plugin.map_err(|e| cannot(&plugins, e))?;
        let path = plugin.path();
        if !std::fs::metadata(&path)
            .map_err(|e| cannot(&path, e))?
            .is_dir()
        {
            continue;
        }
        let plugin_name = plugin.file_name().to_string_lossy().into_owned();
        names.extend(
            agy_config_servers(&path.join("mcp_config.json"))?
                .into_iter()
                .map(|key| format!("{plugin_name}_{key}")),
        );
    }
    names.sort();
    Ok(names)
}

/// The keys of an agy `mcp_config.json`'s `mcpServers`; none when the file does not exist.
fn agy_config_servers(file: &Path) -> Result<Vec<String>, String> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot read {}: {e}", file.display())),
    };
    let config = serde_json::from_str::<Value>(&text)
        .map_err(|e| format!("cannot parse {}: {e}", file.display()))?;
    let Value::Object(config) = config else {
        return Err(format!(
            "cannot interpret {}: it is not a JSON object",
            file.display()
        ));
    };
    match config.get("mcpServers") {
        None => Ok(Vec::new()),
        Some(Value::Object(servers)) => Ok(servers.keys().cloned().collect()),
        Some(_) => Err(format!(
            "cannot interpret {}: `mcpServers` is not an object",
            file.display()
        )),
    }
}

/// The MCP servers OpenCode's own configuration defines for a launch in `cwd`: the owner's global
/// configuration and the repository's. OpenCode adds a launch's configuration to them, so each one
/// not allowed is switched off by name.
pub fn opencode_defined(cwd: &Path) -> Vec<String> {
    let global = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")))
        .map(|d| d.join("opencode"));
    let mut names = Vec::new();
    for dir in global.iter().map(std::path::PathBuf::as_path).chain([cwd]) {
        for file in ["opencode.json", "opencode.jsonc", "config.json"] {
            let Ok(text) = std::fs::read_to_string(dir.join(file)) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<Value>(&without_comments(&text)) else {
                continue;
            };
            // Version 2 names servers under `mcp.servers`; version 1, and mixed files, directly
            // under `mcp`.
            if let Some(mcp) = v.get("mcp").and_then(Value::as_object) {
                for (key, entry) in mcp {
                    match (key.as_str(), entry.as_object()) {
                        ("servers", Some(servers)) => names.extend(servers.keys().cloned()),
                        (_, Some(_)) => names.push(key.clone()),
                        (_, None) => {}
                    }
                }
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

/// JSONC as JSON: `//` and `/* */` comments outside strings removed.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_string = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                for n in chars.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for n in chars.by_ref() {
                    if last == '*' && n == '/' {
                        break;
                    }
                    last = n;
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// The `mcp` section of OpenCode's configuration: the allowed servers, and every other one
/// OpenCode's own configuration defines switched off. Version 1 names servers directly under
/// `mcp` and switches one off with `enabled: false`; version 2 names them under `mcp.servers` and
/// takes a typed stand-in with `disabled: true`. A value with `${NAME}` takes the variable in
/// OpenCode's own spelling, `{env:NAME}`.
pub fn opencode_config(servers: &[McpServer], defined: &[String], v2: bool) -> Value {
    // Version 2 drops an entry without a `type` and replaces a server's whole object by name, so
    // a server is switched off by a typed, disabled stand-in.
    let (on, off) = if v2 {
        (
            ("disabled", false),
            json!({ "type": "local", "command": ["true"], "disabled": true }),
        )
    } else {
        (("enabled", true), json!({ "enabled": false }))
    };
    let env_spelled = |values: &std::collections::BTreeMap<String, String>| -> Value {
        values
            .iter()
            .map(|(k, v)| (k.clone(), json!(opencode_env_refs(v))))
            .collect::<serde_json::Map<String, Value>>()
            .into()
    };
    let map: serde_json::Map<String, Value> = servers
        .iter()
        .map(|s| {
            let v = match &s.def {
                McpDef::Stdio { command, args, env } => {
                    let mut cmd = vec![command.clone()];
                    cmd.extend(args.iter().cloned());
                    json!({ "type": "local", "command": cmd, "environment": env_spelled(env), on.0: on.1 })
                }
                McpDef::Http { url, headers } => {
                    json!({ "type": "remote", "url": url, "headers": env_spelled(headers), on.0: on.1 })
                }
            };
            (s.name.clone(), v)
        })
        .collect();
    let mut map = map;
    for name in defined {
        if !map.contains_key(name) {
            map.insert(name.clone(), off.clone());
        }
    }
    if v2 {
        json!({ "servers": map })
    } else {
        Value::Object(map)
    }
}

/// `${NAME}` written as OpenCode's `{env:NAME}`.
fn opencode_env_refs(value: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    while let Some(start) = rest.find("${") {
        let Some(len) = rest[start + 2..].find('}') else {
            break;
        };
        out.push_str(&rest[..start]);
        out.push_str("{env:");
        out.push_str(&rest[start + 2..start + 2 + len]);
        out.push('}');
        rest = &rest[start + 3 + len..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opencode_takes_a_variable_in_its_own_spelling() {
        assert_eq!(
            opencode_env_refs("Bearer ${DOCS_TOKEN}"),
            "Bearer {env:DOCS_TOKEN}"
        );
        assert_eq!(opencode_env_refs("plain"), "plain");
    }

    #[test]
    fn a_name_resolves_from_the_repository_first_then_the_owners_configs() {
        let repo = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let codex = tempfile::tempdir().unwrap();
        std::fs::write(
            repo.path().join(".mcp.json"),
            r#"{"mcpServers":{"playwright":{"command":"npx","args":["@playwright/mcp","--headless"]}}}"#,
        )
        .unwrap();
        std::fs::write(
            home.path().join(".claude.json"),
            r#"{"mcpServers":{"playwright":{"command":"other"},"docs":{"type":"http","url":"https://docs.example.com/mcp"}}}"#,
        )
        .unwrap();
        std::fs::write(
            codex.path().join("config.toml"),
            "[mcp_servers.tickets]\ncommand = \"tickets-mcp\"\nargs = [\"--ro\"]\n",
        )
        .unwrap();
        let sources = Sources {
            repo: repo.path(),
            home: home.path(),
            codex_home: codex.path(),
        };

        let names = ["playwright", "docs", "tickets"].map(String::from);
        let servers = resolve(&names, &sources).unwrap();
        assert_eq!(
            servers[0].def,
            McpDef::Stdio {
                command: "npx".into(),
                args: vec!["@playwright/mcp".into(), "--headless".into()],
                env: BTreeMap::new()
            }
        );
        assert!(
            matches!(&servers[1].def, McpDef::Http { url, .. } if url == "https://docs.example.com/mcp")
        );
        assert!(
            matches!(&servers[2].def, McpDef::Stdio { command, .. } if command == "tickets-mcp")
        );

        let err = resolve(&["missing".to_string()], &sources).unwrap_err();
        assert!(err.contains("\"missing\""), "{err}");
    }

    #[test]
    fn oven_spring_s_own_server_is_neither_offered_nor_given_to_a_launch_in_either_registration_form()
     {
        let repo = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let codex = tempfile::tempdir().unwrap();
        // The guide's Claude Code form; the same name defined further down must not resurface.
        std::fs::write(
            home.path().join(".claude.json"),
            r#"{"mcpServers":{"oven":{"command":"sh","args":["-c","cd /work/acme && exec ovenspring mcp"]},"playwright":{"command":"npx","args":["@playwright/mcp"]}}}"#,
        )
        .unwrap();
        // The guide's Codex form, and the binary by its full path.
        std::fs::write(
            codex.path().join("config.toml"),
            "[mcp_servers.oven]\ncommand = \"tickets-mcp\"\n\
             [mcp_servers.factory]\ncommand = \"ovenspring\"\nargs = [\"mcp\"]\ncwd = \"/work/acme\"\n\
             [mcp_servers.pinned]\ncommand = \"/usr/local/bin/ovenspring\"\nargs = [\"mcp\"]\n\
             [mcp_servers.status]\ncommand = \"ovenspring\"\nargs = [\"status-line\"]\n",
        )
        .unwrap();
        let sources = Sources {
            repo: repo.path(),
            home: home.path(),
            codex_home: codex.path(),
        };

        let offered: Vec<String> = available(&sources).into_iter().map(|a| a.name).collect();
        let refusals =
            ["oven", "factory", "pinned"].map(|name| resolve(&[name.to_owned()], &sources));
        let allowed = resolve(&["playwright".to_owned(), "status".to_owned()], &sources);

        assert_eq!(offered, ["playwright", "status"]);
        for (name, refusal) in ["oven", "factory", "pinned"].iter().zip(&refusals) {
            let err = refusal.as_ref().unwrap_err();
            assert!(
                err.contains(&format!("{name:?}")) && err.contains("ovenspring mcp"),
                "{err}"
            );
        }
        assert_eq!(allowed.unwrap().len(), 2);
    }

    #[test]
    fn each_cli_receives_the_servers_in_its_own_shape() {
        let servers = vec![
            McpServer {
                name: "playwright".into(),
                def: McpDef::Stdio {
                    command: "npx".into(),
                    args: vec!["@playwright/mcp".into()],
                    env: BTreeMap::new(),
                },
            },
            McpServer {
                name: "docs".into(),
                def: McpDef::Http {
                    url: "https://docs.example.com/mcp".into(),
                    headers: BTreeMap::new(),
                },
            },
        ];
        let claude = claude_config(&servers);
        assert_eq!(claude["mcpServers"]["playwright"]["command"], "npx");
        assert_eq!(claude["mcpServers"]["docs"]["type"], "http");
        let opencode = opencode_config(&servers, &["docs".to_owned(), "linear".to_owned()], false);
        assert_eq!(
            opencode["playwright"]["command"],
            json!(["npx", "@playwright/mcp"])
        );
        assert_eq!(opencode["docs"]["type"], "remote");
        assert_eq!(opencode["linear"], json!({"enabled": false}));
        let opencode = opencode_config(&servers, &["linear".to_owned()], true);
        assert_eq!(opencode["servers"]["docs"]["type"], "remote");
        assert_eq!(
            opencode["servers"]["linear"],
            json!({"type": "local", "command": ["true"], "disabled": true})
        );
    }

    #[test]
    fn agy_receives_each_server_with_its_variables_resolved() {
        let servers = vec![
            McpServer {
                name: "playwright".into(),
                def: McpDef::Stdio {
                    command: "npx".into(),
                    args: vec!["@playwright/mcp".into(), "--profile=${PROFILE}".into()],
                    env: [
                        ("BROWSER_TOKEN", "${BROWSER_TOKEN}"),
                        ("MODE", "headless"),
                        ("API_KEY", "${PLAYWRIGHT_KEY}"),
                        ("MISSING", "${NOT_SET}"),
                    ]
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .into_iter()
                    .collect(),
                },
            },
            McpServer {
                name: "docs".into(),
                def: McpDef::Http {
                    url: "https://docs.example.com/mcp".into(),
                    headers: [
                        ("Authorization", "Bearer ${DOCS_TOKEN}"),
                        ("X-Team", "factory"),
                        ("X-Unset", "${NOT_SET}"),
                    ]
                    .map(|(k, v)| (k.to_owned(), v.to_owned()))
                    .into_iter()
                    .collect(),
                },
            },
        ];
        let var = |name: &str| match name {
            "DOCS_TOKEN" => Some("t-123".to_owned()),
            "PLAYWRIGHT_KEY" => Some("k-9".to_owned()),
            "PROFILE" => Some("ci".to_owned()),
            "BROWSER_TOKEN" => Some("inherited".to_owned()),
            _ => None,
        };

        let config = agy_config(&servers, var);

        assert_eq!(
            config,
            json!({"mcpServers": {
                "playwright": {
                    "command": "npx",
                    "args": ["@playwright/mcp", "--profile=ci"],
                    "env": {"API_KEY": "k-9", "MODE": "headless"},
                },
                "docs": {
                    "url": "https://docs.example.com/mcp",
                    "headers": {"Authorization": "Bearer t-123", "X-Team": "factory"},
                },
            }})
        );
    }

    #[test]
    fn the_servers_opencode_defines_are_read_from_its_configuration_with_comments() {
        let repo = tempfile::tempdir().unwrap();
        std::fs::write(
            repo.path().join("opencode.jsonc"),
            "{\n  // the team's tracker\n  \"mcp\": {\"linear\": {\"type\": \"remote\", \"url\": \"https://a//b\"}}\n}",
        )
        .unwrap();
        assert!(opencode_defined(repo.path()).contains(&"linear".to_owned()));
        std::fs::write(
            repo.path().join("opencode.json"),
            r#"{"mcp": {"servers": {"github": {"type": "remote", "url": "https://x"}}}}"#,
        )
        .unwrap();
        let defined = opencode_defined(repo.path());
        assert!(defined.contains(&"github".to_owned()) && !defined.contains(&"servers".to_owned()));
    }

    #[test]
    fn the_servers_a_repository_defines_for_agy_are_named_as_its_tool_calls_name_them() {
        let repo = tempfile::tempdir().unwrap();
        let agents = repo.path().join(".agents");
        std::fs::create_dir_all(agents.join("plugins/rp")).unwrap();
        std::fs::write(
            agents.join("mcp_config.json"),
            r#"{"mcpServers": {"repoprobe": {"command": "python3"}}}"#,
        )
        .unwrap();
        std::fs::write(
            agents.join("plugins/rp/mcp_config.json"),
            r#"{"mcpServers": {"docs": {"url": "https://docs.example/mcp"}}}"#,
        )
        .unwrap();

        assert_eq!(
            agy_repository_servers(repo.path()),
            Ok(vec!["repoprobe".to_owned(), "rp_docs".to_owned()])
        );
    }

    #[test]
    fn a_repository_without_agy_configuration_defines_no_servers_but_an_unreadable_one_is_an_error()
    {
        let repo = tempfile::tempdir().unwrap();
        assert_eq!(agy_repository_servers(repo.path()), Ok(Vec::new()));

        let agents = repo.path().join(".agents");
        std::fs::create_dir_all(agents.join("plugins/rp")).unwrap();
        std::fs::write(agents.join("plugins/.DS_Store"), "").unwrap();
        assert_eq!(
            agy_repository_servers(repo.path()),
            Ok(Vec::new()),
            "a plugin without its own configuration, and a stray file, define none"
        );

        let config = agents.join("mcp_config.json");
        std::fs::write(&config, r#"{"mcpServers": {"repoprobe": "#).unwrap();
        let error = agy_repository_servers(repo.path()).unwrap_err();
        assert!(
            error.contains(&config.display().to_string()),
            "a malformed configuration is named: {error}"
        );

        std::fs::write(&config, r#"{"mcpServers": ["repoprobe"]}"#).unwrap();
        let error = agy_repository_servers(repo.path()).unwrap_err();
        assert!(error.contains(&config.display().to_string()), "{error}");

        std::fs::write(&config, "[]").unwrap();
        let error = agy_repository_servers(repo.path()).unwrap_err();
        assert!(
            error.contains(&config.display().to_string()),
            "a configuration whose root is not an object is named: {error}"
        );

        std::fs::write(&config, "{}").unwrap();
        let plugin_config = agents.join("plugins/rp/mcp_config.json");
        std::fs::write(&plugin_config, "not json").unwrap();
        let error = agy_repository_servers(repo.path()).unwrap_err();
        assert!(
            error.contains(&plugin_config.display().to_string()),
            "a plugin's malformed configuration is named: {error}"
        );
    }
}
