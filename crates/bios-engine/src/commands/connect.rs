//! Connecting the agents on this computer to Bios: the `connect_agents` command.
//!
//! It acts on the person's computer, not on a project, so it runs in any session
//! ([`crate::Session::for_app`] when no project is open). It is the person's alone: the window's
//! Help > Connect an Agent and `bios-cli connect` run it, and MCP does not offer it
//! ([`super::is_for_agents`] says why).

use serde_json::Value;

use crate::{Args, CommandSpec, Effect, Failure, Kind, Param, Run, Session, connect};

pub const COMMANDS: &[CommandSpec] = &[CommandSpec {
    name: "connect_agents",
    description: "Connect the agents on this computer to this copy of Bios, as the installers do: Claude Code, Codex and Gemini CLI through their own `mcp add`, and the Claude app and Cursor by adding \"bios\" under \"mcpServers\" in their settings file, keeping everything else in it. An earlier \"bios\" is replaced, so each one points at this copy. A settings file that is not valid JSON is left as it is. Says, for each agent, whether it was connected, is not on this computer, or did not work and why; the one step left for its tools to appear; and how to connect it by hand.",
    params: &[Param {
        name: "dry_run",
        kind: Kind::Boolean,
        required: false,
        description: "true: change nothing, only say which agents are on this computer. Default false.",
    }],
    effect: Effect::Write,
    run: Run::Call(connect_agents),
}];

fn connect_agents(session: &Session, args: &Args) -> Result<Value, Failure> {
    let dry_run = args.opt_bool("dry_run")?.unwrap_or(false);
    let connection = connect::connect(&session.places(), dry_run).map_err(Failure)?;
    serde_json::to_value(connection).map_err(|e| Failure(e.to_string()))
}
