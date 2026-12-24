//! `cakrawala mcp`: speaks the Model Context Protocol over standard input and output.
//! The only file that knows the library for it. What the tools do is in `mcp/tools.rs`.
//!
//! Standard output belongs to the protocol, so nothing here may print there.

mod answer;
mod propose;
mod results;
mod tools;

use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cakrawala_engine::agent::Agent;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig,
    ToolAnnotations,
};
use rmcp::service::{RequestContext, ServerInitializeError};
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use tokio::sync::Semaphore;

use crate::show::plain;
use crate::{ask, own_program};

/// How many calls are answered at the same time. Each can start DuckDB.
const AT_ONCE: u32 = 4;

/// The same for calls that mostly wait for a run. They need places of their own, because
/// otherwise nobody could stop a run while others wait for it.
const WAITING: u32 = 16;

struct Server {
    agent: Arc<Agent>,
    places: Arc<Semaphore>,
    waiting: Arc<Semaphore>,
}

/// Ends the work of a call when nobody waits for its answer any more.
struct Stop(Arc<AtomicBool>);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Without `rows`, the agent sees no values from the data.
pub fn main(folder: &Path, rows: bool) -> ExitCode {
    match serve(folder, rows) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{}", plain(&message));
            ExitCode::FAILURE
        }
    }
}

fn serve(folder: &Path, rows: bool) -> Result<(), String> {
    // A complete path, because the commands that the user should type have it in them.
    let folder = std::path::absolute(folder)
        .ok()
        .filter(|folder| folder.is_dir())
        .ok_or_else(|| format!("there is no folder `{}`", folder.display()))?;
    let problem = |error: std::io::Error| format!("could not start the server: {error}");
    let agent = Agent::new(&ask::home()?, &folder, own_program()?, rows).map_err(problem)?;
    let agent = Arc::new(agent);
    let last = Arc::clone(&agent);
    // Some agent programs end a server this way. This also ends all runs.
    ctrlc::set_handler(move || {
        last.leave();
        std::process::exit(0);
    })
    .map_err(|error| format!("could not start the server: {error}"))?;

    let places = Arc::new(Semaphore::new(AT_ONCE as usize));
    let waiting = Arc::new(Semaphore::new(WAITING as usize));
    let server = Server {
        agent: Arc::clone(&agent),
        places: Arc::clone(&places),
        waiting: Arc::clone(&waiting),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(problem)?;
    let ended = runtime.block_on(async {
        let ended = match server.serve(rmcp::transport::stdio()).await {
            Ok(running) => running.waiting().await.map(|_| ()),
            // Someone who only looks whether it starts.
            Err(ServerInitializeError::ConnectionClosed(_)) => Ok(()),
            Err(error) => return Err(error.to_string()),
        };
        // Every call that still works was told to stop. This waits for all of them.
        let _ = places.acquire_many(AT_ONCE).await;
        let _ = waiting.acquire_many(WAITING).await;
        ended.map_err(|error| error.to_string())
    });
    // Not dropped, because that waits for more input if only the output was closed.
    runtime.shutdown_background();
    agent.leave();
    ended.map_err(|error| format!("the connection to the agent ended: {error}"))
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder().enable_tools().build();
        ServerConfig::new(capabilities)
            .with_server_info(Implementation::new("cakrawala", env!("CARGO_PKG_VERSION")))
            .with_instructions(tools::ABOUT)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let all = tools::all(self.agent.shows_rows())
            .into_iter()
            .map(describe);
        Ok(ListToolsResult::with_all_items(all.collect()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let gone = || ErrorData::internal_error("the call was given up", None);
        let places = match tools::waits(&request.name) {
            true => &self.waiting,
            false => &self.places,
        };
        let places = Arc::clone(places).acquire_owned();
        let place = context.ct.run_until_cancelled(places).await;
        let place = place.and_then(Result::ok).ok_or_else(gone)?;

        let stop = Stop(Arc::new(AtomicBool::new(false)));
        let agent = Arc::clone(&self.agent);
        let its_stop = Arc::clone(&stop.0);
        let CallToolRequestParams {
            name, arguments, ..
        } = request;
        let work = tokio::task::spawn_blocking(move || {
            // The place is free when nothing of this call runs any more.
            let _place = place;
            let answer = tools::call(&agent, its_stop, &name, arguments.unwrap_or_default());
            answer.ok_or_else(|| {
                let message = format!("there is no tool `{}`", plain(&name));
                ErrorData::invalid_params(message, None)
            })
        });
        // If this gives up, `stop` is dropped, and that ends the work.
        let done = context.ct.run_until_cancelled(work).await;
        let done = done.ok_or_else(gone)?;
        let mistake = |_| ErrorData::internal_error("Cakrawala itself made a mistake here", None);
        Ok(result(done.map_err(mistake)??).into())
    }
}

fn describe(tool: tools::Tool) -> rmcp::model::Tool {
    let mut schema = JsonObject::new();
    schema.insert("type".to_owned(), "object".into());
    schema.insert("properties".to_owned(), tool.takes);
    schema.insert("required".to_owned(), tool.needs.into());
    schema.insert("additionalProperties".to_owned(), false.into());
    // Only hints. A client may not trust them, and nothing here does.
    let hints = ToolAnnotations::new()
        .read_only(tool.only_reads)
        .destructive(tool.replaces)
        .open_world(false);
    rmcp::model::Tool::new(tool.name, tool.description, Arc::new(schema)).with_annotations(hints)
}

/// The same JSON twice, because some clients only read one of them.
fn result(answer: answer::Answer) -> CallToolResult {
    let text = answer.parts.into_text();
    let value = serde_json::from_str(&text).ok();
    let content = vec![ContentBlock::text(text)];
    let mut result = match answer.is_error {
        true => CallToolResult::error(content),
        false => CallToolResult::success(content),
    };
    result.structured_content = value;
    result
}
