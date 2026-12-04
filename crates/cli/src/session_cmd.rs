//! `ovenspring mcp` and `ovenspring status-line`: the owner's own Claude Code or Codex session
//! reads what the factory waits on them for, and responds, through the repository of the
//! directory it runs in. Both connect to that repository's running daemon and never start it:
//! they read records and leave responses for the daemon, which applies them.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{Context as _, Result};
use ovenspring_core::config::{Config, Way};
use ovenspring_daemon::session::{self, Response, SessionRequest};
use ovenspring_store::{LAUNCH_ENV, Store, state_dir_for};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, CustomRequest,
    ElicitResult, ElicitationAction, Implementation, JsonObject, ListResourcesResult,
    ListToolsResult, MetaObject, PaginatedRequestParams, ProtocolVersion,
    ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult, Resource,
    ResourceContents, ServerCapabilities, ServerConfig, ServerRequest, Tool,
};
use rmcp::service::{ElicitationMode, MaybeSendFuture, PeerRequestOptions, RequestContext};
use rmcp::{ErrorData, Peer, RoleServer, ServerHandler, ServiceExt as _};
use serde_json::{Value, json};

use crate::daemon_cmd::lock_held;

/// The status resource Codex's status-line provider reads every second.
const STATUS_URI: &str = "ui://ovenspring/status";

/// How often a call left for the daemon looks for its result.
const RESULT_POLL: Duration = Duration::from_millis(200);

/// Both revisions carry `initialize` and the server's elicitation request.
const PROTOCOL_VERSIONS: &[ProtocolVersion] =
    &[ProtocolVersion::V_2025_06_18, ProtocolVersion::V_2025_11_25];

const NOTHING_APPROVED: &str = "Nothing was approved.";
const REASON_NOT_TEXT: &str = "`reason` must be text; the factory was not paused.";

/// What an approval the CLI cannot show the form for says: where the owner can approve instead.
fn no_form(config: &Config) -> &'static str {
    if config.chooses(Way::Slack) {
        "This CLI cannot show the approval form, so nothing was approved; approve in Slack."
    } else {
        "This CLI cannot show the approval form, so nothing was approved; approve in a coding agent CLI that shows it."
    }
}

/// Prints the rows Claude Code's `statusLine` shows: whether the factory is paused, what waits on
/// the owner and the errors going on, or an empty line whenever there is nothing to show,
/// including when it cannot be read.
pub fn status_line() -> ExitCode {
    let line = crate::repository_root()
        .ok()
        .and_then(|repo| status_text(&repo).ok().flatten())
        .unwrap_or_default();
    println!("{line}");
    ExitCode::SUCCESS
}

/// Serves the MCP server over stdio until the client closes it. Inside a factory launch it
/// refuses before reading anything: the server answers for the owner, and a launch is not the
/// owner. An agy launch reaches here this way too, since agy passes its environment to the stdio
/// servers it starts, the owner's own agy registrations included.
pub fn mcp() -> Result<ExitCode> {
    if std::env::var_os(LAUNCH_ENV).is_some() {
        anyhow::bail!(
            "`ovenspring mcp` is the owner's own session server and does not start inside a factory launch ({LAUNCH_ENV} is set)"
        );
    }
    let handler = Server {
        repo: crate::repository_root().map_err(|e| e.to_string()),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("starting the MCP server's runtime")?;
    let served = runtime.block_on(async {
        let running = handler
            .serve(rmcp::transport::stdio())
            .await
            .context("starting the MCP session")?;
        running.waiting().await.context("serving the MCP session")?;
        anyhow::Ok(())
    });
    // A call still waiting for its result ends with the session.
    runtime.shutdown_background();
    served.map(|()| ExitCode::SUCCESS)
}

/// The store and settings of the repository, when its daemon runs and the owner has chosen the
/// session; otherwise why nothing is read or answered. Read on every request, so a change to
/// the setting or the daemon applies to the next one.
fn open(repo: &Path) -> Result<(Store, Config), String> {
    if !lock_held(repo) {
        return Err(format!(
            "Oven Spring is not running for this repository ({}); start it with `ovenspring start`.",
            repo.display()
        ));
    }
    let config =
        Config::load(repo).map_err(|e| format!("Oven Spring's settings could not be read: {e}"))?;
    if !config.chooses(Way::Session) {
        return Err(session::OFF.into());
    }
    let store = Store::open(state_dir_for(repo)).map_err(|e| e.to_string())?;
    Ok((store, config))
}

/// The status line, or none when there is nothing to show or nothing may be shown.
fn status_text(repo: &Path) -> Result<Option<String>, String> {
    let (store, config) = open(repo)?;
    Ok(session::status(&store, &config))
}

struct Server {
    /// The repository of the directory the server started in, or why there is none.
    repo: Result<PathBuf, String>,
}

impl Server {
    fn repo(&self) -> Result<&Path, String> {
        self.repo
            .as_ref()
            .map(PathBuf::as_path)
            .map_err(Clone::clone)
    }

    fn open(&self) -> Result<(Store, Config), String> {
        open(self.repo()?)
    }

    fn waiting(&self) -> Result<String, String> {
        let (store, config) = self.open()?;
        let waits = session::requests(&store, &config).map_err(|e| e.to_string())?;
        serde_json::to_string(&waits).map_err(|e| e.to_string())
    }

    fn read_request(&self, id: &str) -> Result<String, String> {
        let (store, config) = self.open()?;
        let reading = session::read(&store, &config, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| session::not_open(id))?;
        serde_json::to_string(&reading).map_err(|e| e.to_string())
    }

    /// The request to leave for the daemon, once the response is one the open decision takes,
    /// with the question its approval form asks and what is said when the form cannot be shown.
    fn checked(
        &self,
        arguments: &JsonObject,
    ) -> Result<(Store, SessionRequest, String, &'static str), String> {
        let (store, config) = self.open()?;
        let id = text_argument(arguments, "id")?;
        let response: Response = arguments
            .get("response")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .ok_or("`response` must be one of approve, hold, resolved, cancel, preview, answer.")?;
        let d = session::open_decision(&store, &id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| session::not_open(&id))?;
        if !session::offers(&d, config.app.start.is_some()).contains(&response) {
            return Err(session::not_offered(&d, response));
        }
        let text = match response {
            Response::Answer => Some(
                arguments
                    .get("text")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .ok_or(session::NO_TEXT)?
                    .to_owned(),
            ),
            Response::Approve
            | Response::Hold
            | Response::Resolved
            | Response::Cancel
            | Response::Preview => None,
        };
        let form = session::approval_question(&d);
        Ok((
            store,
            SessionRequest::Respond {
                decision: d.id,
                response,
                text,
            },
            form,
            no_form(&config),
        ))
    }

    async fn respond(
        &self,
        arguments: &JsonObject,
        peer: &Peer<RoleServer>,
    ) -> Result<String, String> {
        let (store, request, form, no_form) = self.checked(arguments)?;
        if matches!(
            request,
            SessionRequest::Respond {
                response: Response::Approve,
                ..
            }
        ) {
            if !peer
                .supported_elicitation_modes()
                .contains(&ElicitationMode::Form)
            {
                return Err(no_form.into());
            }
            if !approved(peer, &form).await {
                return Err(NOTHING_APPROVED.into());
            }
        }
        submitted(&store, &request).await
    }

    async fn pause(&self, arguments: &JsonObject) -> Result<String, String> {
        let (store, _) = self.open()?;
        let reason = match arguments.get("reason") {
            None | Some(Value::Null) => None,
            Some(Value::String(reason)) => Some(reason.clone()),
            Some(_) => return Err(REASON_NOT_TEXT.into()),
        };
        submitted(&store, &SessionRequest::Pause { reason }).await
    }

    async fn resume(&self) -> Result<String, String> {
        let (store, _) = self.open()?;
        submitted(&store, &SessionRequest::Resume).await
    }
}

/// Leaves `request` for the daemon and returns what it came to once the daemon has applied it,
/// however long that takes; how long the CLI waits for it is the CLI's own setting.
async fn submitted(store: &Store, request: &SessionRequest) -> Result<String, String> {
    let name = session::submit(store, request).map_err(|e| e.to_string())?;
    wait_for(store, &name).await
}

/// The result of the request named `name`, once the daemon has left it.
async fn wait_for(store: &Store, name: &str) -> Result<String, String> {
    loop {
        match session::take_result(store, name) {
            Ok(Some(result)) if result.settled => return Ok(result.text),
            Ok(Some(result)) => return Err(result.text),
            Ok(None) => tokio::time::sleep(RESULT_POLL).await,
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Whether the owner approved in the form: only an accept that checks `approve` counts.
async fn approved(peer: &Peer<RoleServer>, message: &str) -> bool {
    // Sent as given, without `mode`, which both revisions read as a form: rmcp's own
    // elicitation request always adds it, which the older revision does not define.
    let params = json!({
        "message": message,
        "requestedSchema": {
            "type": "object",
            "properties": {
                "approve": {
                    "type": "boolean",
                    "title": "Approve",
                    "description": "Check to approve. An approval here counts as yours.",
                }
            },
            "required": ["approve"],
        },
    });
    let request =
        ServerRequest::CustomRequest(CustomRequest::new("elicitation/create", Some(params)));
    let Ok(handle) = peer
        .send_cancellable_request(request, PeerRequestOptions::no_options())
        .await
    else {
        return false;
    };
    let Ok(answer) = handle.await_response().await else {
        return false;
    };
    let Some(result) = serde_json::to_value(answer)
        .ok()
        .and_then(|v| serde_json::from_value::<ElicitResult>(v).ok())
    else {
        return false;
    };
    result.action == ElicitationAction::Accept
        && result
            .content
            .as_ref()
            .and_then(|c| c.get("approve"))
            .and_then(Value::as_bool)
            == Some(true)
}

fn text_argument(arguments: &JsonObject, name: &str) -> Result<String, String> {
    arguments
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("`{name}` is required."))
}

fn object(value: &Value) -> JsonObject {
    value.as_object().cloned().unwrap_or_default()
}

fn tools() -> Vec<Tool> {
    let entry_point = object(&json!({
        "openai/ui": {
            "entrypoints": [{"type": "statusline", "resourceUri": STATUS_URI}],
        },
    }));
    vec![
        Tool::new(
            "waiting",
            "What the factory waits on you for in this repository, with each request's id and the responses it takes.",
            object(&json!({"type": "object", "properties": {}})),
        )
        .with_meta(MetaObject(entry_point)),
        Tool::new(
            "read_request",
            "One request the factory waits on you for: its full text, the documents it asks you to read, and the responses it takes.",
            object(&json!({
                "type": "object",
                "properties": {"id": {"type": "string"}},
                "required": ["id"],
            })),
        ),
        Tool::new(
            "respond",
            "Respond to a request with one of the responses it takes; `answer` needs `text`. An approval asks you in a form. Returns once the response has taken effect.",
            object(&json!({
                "type": "object",
                "properties": {
                    "id": {"type": "string"},
                    "response": {"enum": ["approve", "hold", "resolved", "cancel", "preview", "answer"]},
                    "text": {"type": "string"},
                },
                "required": ["id", "response"],
            })),
        ),
        Tool::new(
            "pause",
            "Pause the factory, as `!pause` in Slack does: agents already at work finish their step and nothing new starts until you resume. `reason` is optional. Returns once the factory is paused.",
            object(&json!({
                "type": "object",
                "properties": {"reason": {"type": "string"}},
            })),
        ),
        Tool::new(
            "resume",
            "Resume the factory, however it was paused. Returns once it has resumed.",
            object(&json!({"type": "object", "properties": {}})),
        ),
    ]
}

fn tool_result(outcome: Result<String, String>) -> CallToolResponse {
    match outcome {
        Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
        Err(text) => CallToolResult::error(vec![ContentBlock::text(text)]),
    }
    .into()
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .build(),
        )
        .with_protocol_version(ProtocolVersion::V_2025_11_25)
        .with_server_info(Implementation::new("ovenspring", env!("CARGO_PKG_VERSION")))
    }

    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(PROTOCOL_VERSIONS)
    }

    fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListToolsResult, ErrorData>> + MaybeSendFuture + '_ {
        std::future::ready(Ok(ListToolsResult::with_all_items(tools())))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let arguments = request.arguments.unwrap_or_default();
        Ok(tool_result(match request.name.as_ref() {
            "waiting" => self.waiting(),
            "read_request" => text_argument(&arguments, "id").and_then(|id| self.read_request(&id)),
            "respond" => self.respond(&arguments, &context.peer).await,
            "pause" => self.pause(&arguments).await,
            "resume" => self.resume().await,
            other => {
                return Err(ErrorData::invalid_params(
                    format!("there is no tool {other}"),
                    None,
                ));
            }
        }))
    }

    fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListResourcesResult, ErrorData>> + MaybeSendFuture + '_ {
        std::future::ready(Ok(ListResourcesResult::with_all_items(vec![
            Resource::new(STATUS_URI, "status").with_mime_type("application/json"),
        ])))
    }

    /// Never an error for the status: whatever keeps it from being shown shows nothing, because
    /// Codex stops reading the status line after one failed read.
    fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ReadResourceResponse, ErrorData>> + MaybeSendFuture + '_ {
        std::future::ready(if request.uri == STATUS_URI {
            let line = self
                .repo()
                .and_then(status_text)
                .ok()
                .flatten()
                .map_or(Value::Null, Value::String);
            Ok(ReadResourceResult::new(vec![
                ResourceContents::text(line.to_string(), STATUS_URI)
                    .with_mime_type("application/json"),
            ])
            .into())
        } else {
            Err(ErrorData::resource_not_found(
                format!("there is no resource {}", request.uri),
                None,
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choosing(ways: &str) -> Config {
        let text = format!(
            r#"
[roles.lead]
cli = "codex"
[roles.executor]
cli = "codex"
[roles.reviewer]
cli = "codex"
[roles.analyzer]
cli = "codex"
[tracker]
kind = "github"
[slack]
channel = "C0123456789"
owners = ["U0123456789"]
[owner]
ways = {ways}
"#
        );
        Config::parse(&text, "config.toml").unwrap()
    }

    #[test]
    fn without_the_approval_form_the_owner_is_sent_to_slack_only_while_slack_is_chosen() {
        let slack =
            "This CLI cannot show the approval form, so nothing was approved; approve in Slack.";
        for (ways, said) in [
            (r#"["slack"]"#, slack),
            (r#"["slack", "session"]"#, slack),
            (
                r#"["session"]"#,
                "This CLI cannot show the approval form, so nothing was approved; approve in a coding agent CLI that shows it.",
            ),
        ] {
            assert_eq!(no_form(&choosing(ways)), said, "{ways}");
        }
    }
}
