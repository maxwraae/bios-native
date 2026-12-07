//! Connecting the agents on this computer to this copy of Bios: what `connect_agents` does, and
//! what the installers (`install.sh`, `install.ps1`) do at the end of an install.
//!
//! An agent with a command line (Claude Code, Codex, Gemini CLI) is told through it, with its own
//! `mcp remove` and `mcp add`: `mcp add` refuses a name it already has and would leave an old path
//! in place. An app that keeps its servers in an `mcpServers` JSON file (the Claude app, Cursor)
//! has `bios` written into that file, every other key and server kept as it was, in its order.
//! Each is pointed at *this* copy's `bios-cli`, replacing an earlier `bios`: whoever connects
//! means this copy to be the one their agent talks to. Only per-user settings are touched, never a
//! project's shared ones.
//!
//! Where the programs and files are is a [`Places`]: this computer's ([`Places::here`]) in a real
//! run, a made-up one in a test ([`crate::Session::with_places`]), so no test reaches a real
//! agent's settings.

use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{SerializeMap, SerializeSeq, Serializer};
use serde::{Deserialize, Serialize};

/// The server's name in every agent.
pub const NAME: &str = "bios";

/// A settings file larger than this is not an agent's settings, and is left alone.
const MOST_SETTINGS: u64 = 8 * 1024 * 1024;

/// What is read of a command line's answer, to say why it failed.
const MOST_SAID: u64 = 16 * 1024;

/// How long an agent's command line has to add a server, unless the places say otherwise.
const WAIT: Duration = Duration::from_secs(60);

/// The system a computer runs, as connecting needs to know it: where agents keep their settings
/// and what their programs are called. A value, not only a `cfg`, so the Windows rules are tested
/// on any computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Other,
}

impl Os {
    /// The system this program was built for.
    pub fn here() -> Os {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Other
        }
    }

    /// The file a program called `name` is on this system: `bios-cli.exe` on Windows, `bios-cli`
    /// elsewhere. On the system Bios runs on it is `name` followed by
    /// [`std::env::consts::EXE_SUFFIX`].
    pub fn program(self, name: &str) -> String {
        match self {
            Os::Windows => format!("{name}.exe"),
            Os::Mac | Os::Other => name.to_string(),
        }
    }

    /// The names a command line called `name` can have on disk, in the order the system's own
    /// search tries them: on Windows an npm-installed agent is a `.cmd` beside no `.exe`.
    fn program_files(self, name: &str) -> Vec<String> {
        match self {
            Os::Windows => [".exe", ".cmd", ".bat", ".com"].iter().map(|ext| format!("{name}{ext}")).collect(),
            Os::Mac | Os::Other => vec![name.to_string()],
        }
    }
}

/// Where `bios-cli` is for a program running as `exe`: `exe` itself when it is `bios-cli`, else
/// the `bios-cli` that ships beside it (`bios-cli.exe` on Windows). `None` when there is none.
pub fn cli_beside(exe: &Path, os: Os) -> Option<PathBuf> {
    let own = os.program("bios-cli");
    let named = exe.file_name().map(|n| n.to_string_lossy().into_owned());
    let is_cli = named.is_some_and(|n| if os == Os::Windows { n.eq_ignore_ascii_case(&own) } else { n == own });
    if is_cli {
        return Some(exe.to_path_buf());
    }
    let beside = exe.parent()?.join(own);
    beside.is_file().then_some(beside)
}

/// Where the agents' programs and settings are on one computer, and the `bios-cli` they are
/// pointed at.
#[derive(Clone, Debug)]
pub struct Places {
    pub os: Os,
    /// The person's home folder: `HOME`, or `USERPROFILE` on Windows.
    pub home: Option<PathBuf>,
    /// `%APPDATA%`, on Windows.
    pub app_data: Option<PathBuf>,
    /// `%LOCALAPPDATA%`, on Windows.
    pub local_app_data: Option<PathBuf>,
    /// The folders on the PATH this program was started with. A window opened from the Finder or
    /// the Start menu has a short one, so the usual places agents are installed in are searched
    /// after it ([`Places::find`]).
    pub path: Vec<PathBuf>,
    /// Folders outside the home folder that agents are installed in: Homebrew's, `/usr/local/bin`.
    pub system: Vec<PathBuf>,
    /// The `bios-cli` agents are pointed at.
    pub cli: Option<PathBuf>,
    /// How long an agent's command line has to answer before it is stopped.
    pub wait: Duration,
}

impl Places {
    /// This computer, as the running program sees it, pointing agents at the `bios-cli` that is
    /// this program or ships beside it.
    pub fn here() -> Places {
        let os = Os::here();
        let var = |key: &str| std::env::var_os(key).filter(|v| !v.is_empty()).map(PathBuf::from);
        let home = match os {
            Os::Windows => var("USERPROFILE").or_else(|| var("HOME")),
            Os::Mac | Os::Other => var("HOME"),
        };
        let path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).filter(|d| !d.as_os_str().is_empty()).collect()).unwrap_or_default();
        let system = match os {
            Os::Windows => Vec::new(),
            Os::Mac | Os::Other => vec![PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin")],
        };
        let cli = std::env::current_exe().ok().and_then(|exe| cli_beside(&exe, os));
        Places { os, home, app_data: var("APPDATA"), local_app_data: var("LOCALAPPDATA"), path, system, cli, wait: WAIT }
    }

    /// A computer with nothing on it but what is named: no PATH, no system folders, and the
    /// usual wait. A test fills in what it needs.
    pub fn empty(os: Os) -> Places {
        Places { os, home: None, app_data: None, local_app_data: None, path: Vec::new(), system: Vec::new(), cli: None, wait: WAIT }
    }

    /// The folders searched for an agent's command line, in order: the PATH, then where its
    /// installers put it in the home folder, then the system's own.
    pub fn program_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = self.path.clone();
        let under = |base: &Option<PathBuf>, parts: &[&str]| base.as_ref().map(|b| parts.iter().fold(b.clone(), |p, part| p.join(part)));
        match self.os {
            Os::Windows => {
                dirs.extend(under(&self.home, &[".local", "bin"]));
                dirs.extend(under(&self.app_data, &["npm"]));
                dirs.extend(under(&self.local_app_data, &["pnpm"]));
                dirs.extend(under(&self.home, &[".bun", "bin"]));
                dirs.extend(under(&self.local_app_data, &["Volta", "bin"]));
                dirs.extend(under(&self.home, &["scoop", "shims"]));
                dirs.extend(under(&self.local_app_data, &["Microsoft", "WinGet", "Links"]));
            }
            Os::Mac | Os::Other => {
                dirs.extend(under(&self.home, &[".local", "bin"]));
                dirs.extend(under(&self.home, &[".claude", "local"]));
                dirs.extend(under(&self.home, &[".npm-global", "bin"]));
                dirs.extend(under(&self.home, &[".bun", "bin"]));
                dirs.extend(under(&self.home, &[".volta", "bin"]));
                let pnpm: &[&str] = if self.os == Os::Mac { &["Library", "pnpm"] } else { &[".local", "share", "pnpm"] };
                dirs.extend(under(&self.home, pnpm));
                dirs.extend(under(&self.home, &[".nvm", "versions", "node"]).map(|nvm| node_versions(&nvm)).unwrap_or_default());
                dirs.extend(under(&self.home, &[".asdf", "shims"]));
                dirs.extend(under(&self.home, &[".local", "share", "mise", "shims"]));
            }
        }
        dirs.extend(self.system.iter().cloned());
        let mut seen = Vec::new();
        dirs.retain(|d| {
            let new = !seen.contains(d);
            seen.push(d.clone());
            new
        });
        dirs
    }

    /// Where the command line called `name` is, searched as [`Places::program_dirs`] lists.
    pub fn find(&self, name: &str) -> Option<PathBuf> {
        let files = self.os.program_files(name);
        self.program_dirs().into_iter().flat_map(|dir| files.iter().map(move |f| dir.join(f)).collect::<Vec<_>>()).find(|p| runnable(p, self.os))
    }

    /// The folders the Claude app keeps its settings in that are on this computer. On Windows the
    /// copy from the Microsoft Store keeps its own, inside its package; each one there is told,
    /// as the app reads its package's copy when it has one.
    pub fn claude_app_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        match self.os {
            Os::Mac => dirs.extend(self.home.as_ref().map(|h| h.join("Library").join("Application Support").join("Claude"))),
            Os::Windows => {
                dirs.extend(self.app_data.as_ref().map(|a| a.join("Claude")));
                if let Some(packages) = self.local_app_data.as_ref().map(|l| l.join("Packages")) {
                    let mut store: Vec<PathBuf> = std::fs::read_dir(&packages)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .take(4096)
                        .filter(|e| e.file_name().to_string_lossy().to_lowercase().starts_with("claude_"))
                        .map(|e| e.path().join("LocalCache").join("Roaming").join("Claude"))
                        .collect();
                    store.sort();
                    dirs.extend(store);
                }
            }
            Os::Other => dirs.extend(self.home.as_ref().map(|h| h.join(".config").join("Claude"))),
        }
        dirs.retain(|d| d.is_dir());
        dirs
    }

    /// Where the Claude app's settings file is on this kind of system, for saying where to add
    /// Bios by hand when the app is not there.
    fn claude_app_file(&self) -> String {
        match self.os {
            Os::Mac => "~/Library/Application Support/Claude/claude_desktop_config.json".into(),
            Os::Windows => "%APPDATA%\\Claude\\claude_desktop_config.json".into(),
            Os::Other => "~/.config/Claude/claude_desktop_config.json".into(),
        }
    }

    /// A path as the person reads it: the home folder written as ~ (not on Windows, where ~
    /// means nothing).
    fn shown(&self, path: &Path) -> String {
        match (&self.home, self.os) {
            (Some(home), Os::Mac | Os::Other) => match path.strip_prefix(home) {
                Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
                Ok(rest) => format!("~/{}", rest.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")),
                Err(_) => path.display().to_string(),
            },
            _ => path.display().to_string(),
        }
    }

    /// Runs an agent's command line with `args`. A window opened from the Finder or the Start menu
    /// has a short PATH, and the agent's program may need what sits beside it (node, for one
    /// installed with npm), so it is run with its own folder and the usual places on its PATH.
    fn run(&self, program: &Path, args: &[String]) -> Result<(), String> {
        let mut command = Command::new(program);
        command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        if let Some(home) = self.home.as_ref().filter(|h| h.is_dir()) {
            command.current_dir(home);
        }
        let dirs = program.parent().map(Path::to_path_buf).into_iter().chain(self.program_dirs());
        if let Ok(path) = std::env::join_paths(dirs) {
            command.env("PATH", path);
        }
        #[cfg(windows)]
        {
            // No console window flashing up over Bios while the agent's program runs.
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|e| format!("it could not be started ({e})"))?;
        let said = [child.stdout.take().map(drain), child.stderr.take().map(drain)];
        let deadline = Instant::now() + self.wait;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("it did not finish within {} seconds, so it was stopped", self.wait.as_secs().max(1)));
                }
                Err(e) => return Err(format!("it could not be waited for ({e})")),
            }
        };
        if status.success() {
            return Ok(());
        }
        // What it said on its error stream, else on its output: the last line, which is the reason.
        let [out, err] = said.map(|rx| rx.and_then(|rx| rx.recv_timeout(Duration::from_millis(500)).ok()).unwrap_or_default());
        let last = |text: &str| text.lines().map(str::trim).rfind(|l| !l.is_empty()).map(|l| l.chars().take(300).collect::<String>());
        Err(match last(&err).or_else(|| last(&out)) {
            Some(line) => format!("it said: {line}"),
            None => match status.code() {
                Some(code) => format!("it stopped with exit code {code}"),
                None => "it was stopped".into(),
            },
        })
    }
}

/// The `bin` folders of the node versions nvm installed, the newest first.
fn node_versions(nvm: &Path) -> Vec<PathBuf> {
    let mut versions: Vec<(Vec<u64>, PathBuf)> = std::fs::read_dir(nvm)
        .into_iter()
        .flatten()
        .flatten()
        .take(256)
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let numbers = name.trim_start_matches('v').split('.').map(|n| n.parse().unwrap_or(0)).collect();
            (numbers, e.path().join("bin"))
        })
        .collect();
    versions.sort_by(|a, b| b.0.cmp(&a.0));
    versions.into_iter().map(|(_, bin)| bin).collect()
}

/// Whether `path` is a program that can be run: a file, and on a Mac or Linux one marked
/// executable.
fn runnable(path: &Path, os: Os) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    if os != Os::Windows {
        use std::os::unix::fs::PermissionsExt;
        return meta.permissions().mode() & 0o111 != 0;
    }
    let _ = os;
    true
}

/// Reads what a program says on one stream, on its own thread, so a program that says a lot is
/// never stuck waiting to be read. The first part is kept; the rest is read and dropped.
fn drain(stream: impl Read + Send + 'static) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("bios-connect-output".into()).spawn(move || {
        let mut stream = stream;
        let mut kept = Vec::new();
        let _ = (&mut stream).take(MOST_SAID).read_to_end(&mut kept);
        let _ = std::io::copy(&mut stream, &mut std::io::sink());
        let _ = tx.send(String::from_utf8_lossy(&kept).into_owned());
    });
    rx
}

/// How one agent stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// On this computer; nothing was changed (a dry run).
    Found,
    /// Bios was added to it.
    Connected,
    /// Not on this computer.
    NotFound,
    /// On this computer, but adding Bios did not work.
    Failed,
}

/// One agent, and what connecting it did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agent {
    /// What the person calls it: "Claude Code", "Claude app".
    pub agent: String,
    pub status: Status,
    /// What happened, in a sentence for the person.
    pub said: String,
    /// What the person does for Bios's tools to appear in it, once it is connected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    /// Why it did not work.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// How to connect it by hand, as text to copy: a line to run in a terminal, or for an app the
    /// entry to add under "mcpServers" in `add_to`.
    pub manual: String,
    /// For an app, the settings file the entry goes in by hand: its own, or where it would be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add_to: Option<String>,
    /// Its command line, when it has one and it was found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    /// Its settings files, for an app that keeps its servers in one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

/// Everything connecting found and did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connection {
    /// The `bios-cli` each agent is pointed at.
    pub cli: String,
    pub dry_run: bool,
    pub agents: Vec<Agent>,
    /// The whole of it, in a few sentences for the person.
    pub said: String,
    /// What is left for the person to do, one line per agent connected.
    pub next: Vec<String>,
    /// The line that connects Claude Code from a terminal.
    pub connect_line: String,
    /// The server, as any agent that keeps an `mcpServers` file takes it.
    pub server_json: String,
}

/// An agent with a command line that adds servers itself.
struct CommandLine {
    name: &'static str,
    program: &'static str,
    remove: &'static [&'static str],
    /// `add`'s words, the cli's path where [`CLI`] stands.
    add: &'static [&'static str],
    next: &'static str,
}

/// Where the path of `bios-cli` goes among an agent's words.
const CLI: &str = "<bios-cli>";

const COMMAND_LINES: [CommandLine; 3] = [
    CommandLine {
        name: "Claude Code",
        program: "claude",
        remove: &["mcp", "remove", "--scope", "user", NAME],
        add: &["mcp", "add", "--scope", "user", NAME, "--", CLI, "mcp"],
        next: "Claude Code: type /mcp and reconnect \"bios\".",
    },
    CommandLine {
        name: "Codex",
        program: "codex",
        remove: &["mcp", "remove", NAME],
        add: &["mcp", "add", NAME, "--", CLI, "mcp"],
        next: "Codex: start a new session, or restart the app.",
    },
    CommandLine {
        name: "Gemini CLI",
        program: "gemini",
        remove: &["mcp", "remove", "--scope", "user", NAME],
        add: &["mcp", "add", "--scope", "user", NAME, CLI, "mcp"],
        next: "Gemini CLI: start a new session.",
    },
];

impl CommandLine {
    fn add_words(&self, cli: &str) -> Vec<String> {
        self.add.iter().map(|w| if *w == CLI { cli.to_string() } else { (*w).to_string() }).collect()
    }

    /// The line a person runs to do it by hand, with the cli's path in quotes.
    fn line(&self, cli: &str) -> String {
        let words: Vec<String> = self.add.iter().map(|w| if *w == CLI { format!("\"{cli}\"") } else { (*w).to_string() }).collect();
        format!("{} {}", self.program, words.join(" "))
    }

    fn connect(&self, places: &Places, cli: &str, dry_run: bool) -> Agent {
        let manual = self.line(cli);
        let Some(program) = places.find(self.program) else {
            return Agent {
                agent: self.name.into(),
                status: Status::NotFound,
                said: format!("{} is not on this computer.", self.name),
                next: None,
                why: None,
                manual,
                add_to: None,
                program: None,
                files: Vec::new(),
            };
        };
        let mut agent = Agent {
            agent: self.name.into(),
            status: Status::Found,
            said: format!("{} is on this computer.", self.name),
            next: None,
            why: None,
            manual,
            add_to: None,
            program: Some(program.display().to_string()),
            files: Vec::new(),
        };
        if dry_run {
            return agent;
        }
        let remove: Vec<String> = self.remove.iter().map(|w| (*w).to_string()).collect();
        // Nothing to remove is not a failure: the add says whether it worked.
        let _ = places.run(&program, &remove);
        match places.run(&program, &self.add_words(cli)) {
            Ok(()) => {
                agent.status = Status::Connected;
                agent.said = format!("Connected to {} as \"bios\".", self.name);
                agent.next = Some(self.next.into());
            }
            Err(why) => {
                agent.status = Status::Failed;
                agent.said = format!("Connecting {} did not work: {why}. Run this yourself:\n{}", self.name, agent.manual);
                agent.why = Some(why);
            }
        }
        agent
    }
}

/// An app that keeps its servers in an `mcpServers` JSON file.
struct FileApp<'a> {
    name: &'static str,
    /// What a sentence calls it: "the Claude app", "Cursor".
    called: &'static str,
    /// Where its file is on this kind of system, for saying where to add Bios by hand.
    somewhere: &'a str,
    next: &'a str,
}

impl FileApp<'_> {
    fn connect(&self, places: &Places, files: &[PathBuf], cli: &str, dry_run: bool) -> Agent {
        let entry = format!("\"bios\": {}", entry_json(cli));
        let shown: Vec<String> = files.iter().map(|f| places.shown(f)).collect();
        let called = capitalised(self.called);
        let mut agent = Agent {
            agent: self.name.into(),
            status: Status::Found,
            said: format!("{called} is on this computer."),
            next: None,
            why: None,
            manual: entry.clone(),
            add_to: Some(shown.first().map_or(self.somewhere, String::as_str).to_string()),
            program: None,
            files: files.iter().map(|f| f.display().to_string()).collect(),
        };
        if files.is_empty() {
            agent.status = Status::NotFound;
            agent.said = format!("{called} is not on this computer.");
            return agent;
        }
        if dry_run {
            return agent;
        }
        let refused: Vec<(String, String)> =
            files.iter().zip(&shown).filter_map(|(file, shown)| put_server(file, Path::new(cli)).err().map(|why| (shown.clone(), why))).collect();
        if refused.is_empty() {
            agent.status = Status::Connected;
            agent.said = format!("Connected to {} as \"bios\".", self.called);
            agent.next = Some(self.next.into());
            return agent;
        }
        let why: Vec<String> = refused.iter().map(|(file, why)| format!("{file} {why}, so it was left as it is")).collect();
        let why = why.join("; ");
        let refused_files: Vec<&str> = refused.iter().map(|(f, _)| f.as_str()).collect();
        let add_to = refused_files.join(" and in ");
        agent.status = Status::Failed;
        agent.said = format!("Connecting {} did not work: {why}. Add this under \"mcpServers\" in {add_to}:\n{entry}", self.called);
        agent.add_to = Some(add_to);
        agent.why = Some(why);
        agent
    }
}

/// A sentence's first word: "the Claude app" as "The Claude app".
fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// Connects every agent on this computer to the `bios-cli` the places name, or with `dry_run`
/// only says which are there.
pub fn connect(places: &Places, dry_run: bool) -> Result<Connection, String> {
    let cli = places.cli.as_ref().ok_or(
        "There is no bios-cli beside this copy of Bios, so there is nothing to connect an agent to. Bios's download has it beside the app; install Bios from it and connect again.",
    )?;
    let cli_text = cli.display().to_string();
    // macOS runs an app opened straight from a download from a temporary copy, whose path is gone
    // after it quits: an agent pointed there would find nothing.
    if cli_text.contains("/AppTranslocation/") {
        return Err("Bios is running from a temporary copy macOS made of it, because it was opened where it was downloaded. Move Bios to Applications, open it from there, and connect again.".into());
    }
    let mut agents: Vec<Agent> = Vec::new();
    agents.push(COMMAND_LINES[0].connect(places, &cli_text, dry_run));
    let quit = if places.os == Os::Windows {
        "Claude app: quit it (right-click its icon by the clock, Quit) and open it again."
    } else {
        "Claude app: quit it (Cmd-Q) and open it again."
    };
    let claude_files: Vec<PathBuf> = places.claude_app_dirs().into_iter().map(|d| d.join("claude_desktop_config.json")).collect();
    let claude_app = FileApp { name: "Claude app", called: "the Claude app", somewhere: &places.claude_app_file(), next: quit };
    agents.push(claude_app.connect(places, &claude_files, &cli_text, dry_run));
    agents.extend(COMMAND_LINES[1..].iter().map(|c| c.connect(places, &cli_text, dry_run)));
    let cursor_files: Vec<PathBuf> = places.home.iter().map(|h| h.join(".cursor")).filter(|d| d.is_dir()).map(|d| d.join("mcp.json")).collect();
    let somewhere = if places.os == Os::Windows { "%USERPROFILE%\\.cursor\\mcp.json" } else { "~/.cursor/mcp.json" };
    let cursor = FileApp { name: "Cursor", called: "Cursor", somewhere, next: "Cursor: restart it." };
    agents.push(cursor.connect(places, &cursor_files, &cli_text, dry_run));
    let next: Vec<String> = agents.iter().filter_map(|a| a.next.clone()).collect();
    let connect_line = COMMAND_LINES[0].line(&cli_text);
    let said = summary(&agents, &next, &connect_line, &cli_text, dry_run);
    Ok(Connection { cli: cli_text.clone(), dry_run, agents, said, next, connect_line, server_json: server_json(&cli_text) })
}

/// The whole of it in a few sentences, as the installers end.
fn summary(agents: &[Agent], next: &[String], line: &str, cli: &str, dry_run: bool) -> String {
    let named = |status: Status| -> Vec<String> { agents.iter().filter(|a| a.status == status).map(|a| the(&a.agent)).collect() };
    let mut said = Vec::new();
    if dry_run {
        let found = named(Status::Found);
        if found.is_empty() {
            said.push("No agent was found on this computer.".to_string());
        } else {
            said.push(format!("On this computer: {}. Connecting adds Bios to each, pointing it at this copy.", and_list(&found)));
        }
        return said.join(" ");
    }
    let connected = named(Status::Connected);
    if !connected.is_empty() {
        said.push(format!("Connected to {} as \"bios\".", and_list(&connected)));
    }
    said.extend(agents.iter().filter(|a| a.status == Status::Failed).map(|a| a.said.clone()));
    if !next.is_empty() {
        said.push(format!("One thing left, for the tools to appear:\n{}", next.join("\n")));
    } else if named(Status::Failed).is_empty() {
        said.push(format!(
            "No agent was found on this computer to connect. For Claude Code, run:\n{line}\nAny other agent: add a stdio MCP server named \"bios\" whose command is\n{cli}\nwith the one argument: mcp"
        ));
    }
    said.join("\n\n")
}

/// "Claude app" as a sentence names it.
fn the(name: &str) -> String {
    if name == "Claude app" { "the Claude app".into() } else { name.into() }
}

/// "a", "a and b", "a, b and c".
fn and_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The server's entry: `{"command": "<cli>", "args": ["mcp"]}`.
fn entry(cli: &str) -> Doc {
    Doc::Object(vec![("command".into(), Doc::Text(cli.into())), ("args".into(), Doc::List(vec![Doc::Text("mcp".into())]))])
}

fn entry_json(cli: &str) -> String {
    serde_json::to_string(&entry(cli)).unwrap_or_default()
}

/// The whole of what an `mcpServers` file needs, for connecting an agent by hand.
fn server_json(cli: &str) -> String {
    let doc = Doc::Object(vec![("mcpServers".into(), Doc::Object(vec![(NAME.into(), entry(cli))]))]);
    serde_json::to_string(&doc).unwrap_or_default()
}

/// What putting Bios into a settings file did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Put {
    /// The file was written; the one before is kept beside it as `<name>.before-bios`.
    Written,
    /// The file already pointed `bios` at this cli, so it was not touched.
    Unchanged,
}

/// Puts `"bios": {"command": <cli>, "args": ["mcp"]}` under `mcpServers` in the JSON settings
/// file `file`, keeping every other key and server as it was, in its order, and replacing an
/// earlier `bios`. A file that is not there is made, in a folder that is. A file that is not a
/// JSON object, or whose `mcpServers` is not one, is refused and left as it is: it belongs to the
/// app, and a guess could break it. The file as it was is kept beside it as `<name>.before-bios`.
/// A file that is a link is written where it points, so the link stays.
pub fn put_server(file: &Path, cli: &Path) -> Result<Put, String> {
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let before = match std::fs::metadata(&file) {
        Ok(meta) if !meta.is_file() => return Err("is not a file".into()),
        Ok(meta) if meta.len() > MOST_SETTINGS => {
            return Err(format!("is larger than {} MB, which no settings file is", MOST_SETTINGS / 1024 / 1024));
        }
        Ok(_) => Some(std::fs::read(&file).map_err(|e| format!("could not be read ({e})"))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("could not be read ({e})")),
    };
    let mut doc = match &before {
        None => Doc::Object(Vec::new()),
        Some(bytes) => {
            let text = std::str::from_utf8(bytes).map_err(|_| "is not text".to_string())?;
            // Windows PowerShell 5.1 writes a byte-order mark, which a JSON reader refuses.
            let text = text.strip_prefix('\u{feff}').unwrap_or(text);
            if text.trim().is_empty() {
                Doc::Object(Vec::new())
            } else {
                serde_json::from_str(text).map_err(|e| format!("is not valid JSON ({e})"))?
            }
        }
    };
    let Doc::Object(top) = &mut doc else {
        return Err("does not hold a JSON object".into());
    };
    if !top.iter().any(|(k, _)| k == "mcpServers") {
        top.push(("mcpServers".into(), Doc::Object(Vec::new())));
    }
    // Where a key is written twice, a JSON reader takes the last.
    let Some((_, Doc::Object(servers))) = top.iter_mut().rev().find(|(k, _)| k == "mcpServers") else {
        return Err("has an \"mcpServers\" that is not a JSON object".into());
    };
    let ours = entry(&cli.display().to_string());
    let theirs: Vec<&Doc> = servers.iter().filter(|(k, _)| k == NAME).map(|(_, v)| v).collect();
    if before.is_some() && theirs.len() == 1 && theirs[0] == &ours {
        return Ok(Put::Unchanged);
    }
    match servers.iter().position(|(k, _)| k == NAME) {
        Some(first) => {
            servers[first].1 = ours.clone();
            let mut at = 0;
            servers.retain(|(k, _)| {
                at += 1;
                k != NAME || at == first + 1
            });
        }
        None => servers.push((NAME.into(), ours.clone())),
    }
    let text = serde_json::to_string_pretty(&doc).map_err(|e| format!("could not be written ({e})"))? + "\n";
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or("has no file name")?;
    // A settings file may hold other servers' keys: the copy and the new file keep its permissions.
    let permissions = std::fs::metadata(&file).ok().map(|m| m.permissions());
    if before.is_some() {
        std::fs::copy(&file, file.with_file_name(format!("{name}.before-bios"))).map_err(|e| format!("could not be kept as it was before ({e})"))?;
    }
    // Written beside it and moved into place, so the app never reads half a file.
    let staged = file.with_file_name(format!("{name}.bios-new"));
    std::fs::write(&staged, &text).map_err(|e| format!("could not be written ({e})"))?;
    if let Some(permissions) = permissions {
        let _ = std::fs::set_permissions(&staged, permissions);
    }
    if let Err(e) = std::fs::rename(&staged, &file) {
        let _ = std::fs::remove_file(&staged);
        return Err(format!("could not be written ({e})"));
    }
    // Read back before saying it is saved.
    let back = std::fs::read_to_string(&file).map_err(|e| format!("could not be read back ({e})"))?;
    let back: Doc = serde_json::from_str(&back).map_err(|e| format!("did not read back as JSON ({e})"))?;
    if back.server(NAME) != Some(&ours) {
        return Err("did not read back with Bios in it".into());
    }
    Ok(Put::Written)
}

/// A JSON value that keeps each object's keys in the order the file has them, so a person's
/// settings file reads the same after Bios adds itself, apart from the one entry. (`serde_json`'s
/// own `Value` sorts them.)
#[derive(Clone, Debug, PartialEq)]
enum Doc {
    Null,
    Bool(bool),
    Number(serde_json::Number),
    Text(String),
    List(Vec<Doc>),
    Object(Vec<(String, Doc)>),
}

impl Doc {
    /// `mcpServers.<name>`, as a JSON reader finds it: the last of a key written twice.
    fn server(&self, name: &str) -> Option<&Doc> {
        self.field("mcpServers").and_then(|servers| servers.field(name))
    }

    /// An object's field, as a JSON reader finds it: the last of a key written twice.
    fn field(&self, key: &str) -> Option<&Doc> {
        match self {
            Doc::Object(fields) => fields.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for Doc {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Doc, D::Error> {
        deserializer.deserialize_any(DocVisitor)
    }
}

struct DocVisitor;

impl<'de> Visitor<'de> for DocVisitor {
    type Value = Doc;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("JSON")
    }

    fn visit_unit<E>(self) -> Result<Doc, E> {
        Ok(Doc::Null)
    }

    fn visit_none<E>(self) -> Result<Doc, E> {
        Ok(Doc::Null)
    }

    fn visit_bool<E>(self, b: bool) -> Result<Doc, E> {
        Ok(Doc::Bool(b))
    }

    fn visit_i64<E>(self, n: i64) -> Result<Doc, E> {
        Ok(Doc::Number(n.into()))
    }

    fn visit_u64<E>(self, n: u64) -> Result<Doc, E> {
        Ok(Doc::Number(n.into()))
    }

    fn visit_f64<E: de::Error>(self, n: f64) -> Result<Doc, E> {
        serde_json::Number::from_f64(n).map(Doc::Number).ok_or_else(|| E::custom("a number JSON cannot hold"))
    }

    fn visit_str<E>(self, s: &str) -> Result<Doc, E> {
        Ok(Doc::Text(s.to_owned()))
    }

    fn visit_string<E>(self, s: String) -> Result<Doc, E> {
        Ok(Doc::Text(s))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Doc, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element()? {
            items.push(item);
        }
        Ok(Doc::List(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Doc, A::Error> {
        let mut fields = Vec::new();
        while let Some((key, value)) = map.next_entry::<String, Doc>()? {
            fields.push((key, value));
        }
        Ok(Doc::Object(fields))
    }
}

impl Serialize for Doc {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Doc::Null => serializer.serialize_unit(),
            Doc::Bool(b) => serializer.serialize_bool(*b),
            Doc::Number(n) => n.serialize(serializer),
            Doc::Text(t) => serializer.serialize_str(t),
            Doc::List(items) => {
                let mut seq = serializer.serialize_seq(Some(items.len()))?;
                for item in items {
                    seq.serialize_element(item)?;
                }
                seq.end()
            }
            Doc::Object(fields) => {
                let mut map = serializer.serialize_map(Some(fields.len()))?;
                for (key, value) in fields {
                    map.serialize_entry(key, value)?;
                }
                map.end()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_settings_file_reads_back_in_its_own_order() {
        let text = r#"{"zeta":1,"alpha":{"b":[1,2.5,"x",null,true],"a":{}},"mcpServers":{"web":{"command":"npx","args":["-y","w"]}}}"#;
        let doc: Doc = serde_json::from_str(text).unwrap();
        assert_eq!(serde_json::to_string(&doc).unwrap(), text, "keys stay where they were, numbers as they were");
    }

    #[test]
    fn lists_read_as_a_person_says_them() {
        assert_eq!(and_list(&["a".into()]), "a");
        assert_eq!(and_list(&["a".into(), "b".into()]), "a and b");
        assert_eq!(and_list(&["a".into(), "b".into(), "c".into()]), "a, b and c");
    }
}
