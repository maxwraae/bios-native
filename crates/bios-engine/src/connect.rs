//! Connecting the agents on this computer to this copy of Bios: what `connect_agents` does, and
//! what the installers (`install.sh`, `install.ps1`) do at the end of an install.
//!
//! An agent with a command line (Claude Code, Codex, Gemini CLI, Grok Build) is told through it,
//! with its own `mcp remove` and `mcp add`: `mcp add` refuses a name it already has and would
//! leave an old path in place. An app that keeps its servers in a settings file has `bios`
//! written into that file, every other key and server kept as it was, in its order: a JSON file
//! under `mcpServers` (the Claude app, Cursor, Windsurf, Cline), under `context_servers` (Zed) or
//! under `mcp.servers` (opencode), and a TOML file under `[mcp_servers]` (the ChatGPT app, which
//! reads Codex's own `~/.codex/config.toml`). Goose and Continue keep theirs in YAML, which Bios
//! reads but does not rewrite, so for those the lines to add are shown instead.
//!
//! Each is pointed at *this* copy's `bios-cli`, replacing an earlier `bios`: whoever connects
//! means this copy to be the one their agent talks to. Only per-user settings are touched, never a
//! project's shared ones, and nothing is written for an app that is not on this computer.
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
    /// The folders whole applications are installed in: `/Applications` and the person's own on a
    /// Mac. Where an app keeps no settings of its own, this is what says whether it is here.
    pub apps: Vec<PathBuf>,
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
        let local_app_data = var("LOCALAPPDATA");
        let apps = match os {
            Os::Mac => [Some(PathBuf::from("/Applications")), under(&home, &["Applications"])].into_iter().flatten().collect(),
            Os::Windows => under(&local_app_data, &["Programs"]).into_iter().collect(),
            Os::Other => Vec::new(),
        };
        let cli = std::env::current_exe().ok().and_then(|exe| cli_beside(&exe, os));
        Places { os, home, app_data: var("APPDATA"), local_app_data, path, system, apps, cli, wait: WAIT }
    }

    /// A computer with nothing on it but what is named: no PATH, no system folders, and the
    /// usual wait. A test fills in what it needs.
    pub fn empty(os: Os) -> Places {
        Places { os, home: None, app_data: None, local_app_data: None, path: Vec::new(), system: Vec::new(), apps: Vec::new(), cli: None, wait: WAIT }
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
                dirs.extend(store_packages(&self.local_app_data, "claude_").into_iter().map(|p| p.join("LocalCache").join("Roaming").join("Claude")));
            }
            Os::Other => dirs.extend(self.home.as_ref().map(|h| h.join(".config").join("Claude"))),
        }
        dirs.retain(|d| d.is_dir());
        dirs
    }

    /// Where the ChatGPT app is on this computer, if it is. Its own folder, not its settings: it
    /// keeps no MCP settings of its own and reads Codex's `~/.codex/config.toml`, so that file
    /// says nothing about whether the app is here.
    fn chatgpt_app_dirs(&self) -> Vec<PathBuf> {
        // There is no ChatGPT app for Linux.
        let Some(name) = (match self.os {
            Os::Mac => Some("ChatGPT.app"),
            Os::Windows => Some("ChatGPT"),
            Os::Other => None,
        }) else {
            return Vec::new();
        };
        let mut dirs: Vec<PathBuf> = self.apps.iter().map(|d| d.join(name)).collect();
        if self.os == Os::Windows {
            dirs.extend(store_packages(&self.local_app_data, "openai.chatgpt"));
        }
        dirs.retain(|d| d.exists());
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

/// The folders in `%LOCALAPPDATA%\Packages` whose name starts with `prefix`, sorted: an app
/// installed from the Microsoft Store keeps its settings inside its own package.
fn store_packages(local_app_data: &Option<PathBuf>, prefix: &str) -> Vec<PathBuf> {
    let Some(packages) = local_app_data.as_ref().map(|l| l.join("Packages")) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = std::fs::read_dir(&packages)
        .into_iter()
        .flatten()
        .flatten()
        .take(4096)
        .filter(|e| e.file_name().to_string_lossy().to_lowercase().starts_with(prefix))
        .map(|e| e.path())
        .collect();
    found.sort();
    found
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
    /// On this computer, but Bios does not write its kind of settings file: the lines to add are
    /// in `manual`, and the file in `add_to`.
    Manual,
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
    /// entry to add in `add_to`.
    pub manual: String,
    /// For an app, the settings file the entry goes in by hand: its own, or where it would be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add_to: Option<String>,
    /// For an app whose JSON file keeps its servers under a key, what a sentence calls that key:
    /// `"mcpServers"`. `None` when the entry in `manual` names its own section, as TOML and YAML
    /// do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub under: Option<String>,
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
    /// The flag this agent's `mcp add` takes for one `KEY=VALUE` environment pair.
    env_flag: &'static str,
}

/// Where the path of `bios-cli` goes among an agent's words.
const CLI: &str = "<bios-cli>";

const CLAUDE_CODE: CommandLine = CommandLine {
    name: "Claude Code",
    program: "claude",
    remove: &["mcp", "remove", "--scope", "user", NAME],
    add: &["mcp", "add", "--scope", "user", NAME, "--", CLI, "mcp"],
    next: "Claude Code: type /mcp and reconnect \"bios\".",
    env_flag: "-e",
};

const CODEX: CommandLine = CommandLine {
    name: "Codex",
    program: "codex",
    remove: &["mcp", "remove", NAME],
    add: &["mcp", "add", NAME, "--", CLI, "mcp"],
    next: "Codex: start a new session, or restart the app.",
    env_flag: "--env",
};

const GEMINI: CommandLine = CommandLine {
    name: "Gemini CLI",
    program: "gemini",
    remove: &["mcp", "remove", "--scope", "user", NAME],
    add: &["mcp", "add", "--scope", "user", NAME, CLI, "mcp"],
    next: "Gemini CLI: start a new session.",
    env_flag: "-e",
};

/// xAI's own command line, which keeps its servers in `~/.grok/config.toml` and adds one itself.
const GROK: CommandLine = CommandLine {
    name: "Grok Build",
    program: "grok",
    remove: &["mcp", "remove", NAME],
    add: &["mcp", "add", NAME, "--", CLI, "mcp"],
    next: "Grok Build: start a new session.",
    env_flag: "-e",
};

impl CommandLine {
    fn add_words(&self, cli: &str) -> Vec<String> {
        self.add.iter().map(|w| if *w == CLI { cli.to_string() } else { (*w).to_string() }).collect()
    }

    /// The line a person runs to do it by hand, with the cli's path in quotes.
    fn line(&self, cli: &str) -> String {
        let words: Vec<String> = self.add.iter().map(|w| if *w == CLI { format!("\"{cli}\"") } else { (*w).to_string() }).collect();
        format!("{} {}", self.program, words.join(" "))
    }

    /// The words that add `spec` to this agent's own server list: the same template as Bios,
    /// with the server's own name, environment pairs and command.
    fn add_words_spec(&self, spec: &ServerSpec) -> Vec<String> {
        let name_at = self.add.iter().position(|w| *w == NAME).unwrap_or(self.add.len());
        let mut words: Vec<String> = self.add[..name_at].iter().map(|w| (*w).to_string()).collect();
        for (key, value) in &spec.env {
            words.push(self.env_flag.to_string());
            words.push(format!("{key}={value}"));
        }
        words.push(spec.name.clone());
        if self.add.contains(&"--") {
            words.push("--".into());
        }
        words.push(spec.command.clone());
        words.extend(spec.args.iter().cloned());
        words
    }

    /// The words that remove server `name` from this agent.
    fn remove_words_spec(&self, name: &str) -> Vec<String> {
        self.remove.iter().map(|w| if *w == NAME { name.to_string() } else { (*w).to_string() }).collect()
    }

    /// The line a person runs to add `spec` by hand.
    fn line_spec(&self, spec: &ServerSpec) -> String {
        let words: Vec<String> = self.add_words_spec(spec).iter().map(|w| if w.contains(' ') { format!("\"{w}\"") } else { w.clone() }).collect();
        format!("{} {}", self.program, words.join(" "))
    }

    /// Adds a named server through this agent's own command line.
    fn add_spec(&self, places: &Places, spec: &ServerSpec, dry_run: bool) -> Agent {
        let manual = self.line_spec(spec);
        let Some(program) = places.find(self.program) else {
            return Agent {
                agent: self.name.into(),
                status: Status::NotFound,
                said: format!("{} is not on this computer.", self.name),
                next: None,
                why: None,
                manual,
                add_to: None,
                under: None,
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
            under: None,
            program: Some(program.display().to_string()),
            files: Vec::new(),
        };
        if dry_run {
            return agent;
        }
        let _ = places.run(&program, &self.remove_words_spec(&spec.name));
        match places.run(&program, &self.add_words_spec(spec)) {
            Ok(()) => {
                agent.status = Status::Connected;
                agent.said = format!("Connected to {} as \"{}\".", self.name, spec.name);
                agent.next = Some(self.next.into());
            }
            Err(why) => {
                agent.status = Status::Failed;
                agent.said = format!("Adding {} to {} did not work: {why}. Run this yourself:\n{}", spec.name, self.name, agent.manual);
                agent.why = Some(why);
            }
        }
        agent
    }

    /// Removes a named server through this agent's own command line.
    fn remove_spec(&self, places: &Places, name: &str) -> Agent {
        let manual = format!("{} {}", self.program, self.remove_words_spec(name).join(" "));
        let Some(program) = places.find(self.program) else {
            return Agent {
                agent: self.name.into(),
                status: Status::NotFound,
                said: format!("{} is not on this computer.", self.name),
                next: None,
                why: None,
                manual,
                add_to: None,
                under: None,
                program: None,
                files: Vec::new(),
            };
        };
        let mut agent = Agent {
            agent: self.name.into(),
            status: Status::Found,
            said: format!("{} did not have \"{name}\".", self.name),
            next: None,
            why: None,
            manual,
            add_to: None,
            under: None,
            program: Some(program.display().to_string()),
            files: Vec::new(),
        };
        match places.run(&program, &self.remove_words_spec(name)) {
            Ok(()) => {
                agent.status = Status::Connected;
                agent.said = format!("Removed \"{name}\" from {}.", self.name);
                agent.next = Some(self.next.into());
            }
            Err(why) => {
                // The agent's own remove says so when it never had the server; that is not a failure.
                if why.contains("No ") || why.to_ascii_lowercase().contains("not found") || why.to_ascii_lowercase().contains("does not exist") {
                    agent.status = Status::Found;
                } else {
                    agent.status = Status::Failed;
                    agent.said = format!("Removing \"{name}\" from {} did not work: {why}. Run this yourself:\n{}", self.name, agent.manual);
                    agent.why = Some(why);
                }
            }
        }
        agent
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
                under: None,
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
            under: None,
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

/// How one server's entry is written where an app keeps them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// `{"command": "<bios-cli>", "args": ["mcp"]}`, as nearly every agent writes a stdio server.
    CommandArgs,
    /// `{"type": "local", "command": ["<bios-cli>", "mcp"], "enabled": true}`: opencode's shape,
    /// where the program and its arguments are one list and there is no `args`.
    Local,
}

/// Where in a JSON settings file an app's servers sit, and how one entry is written there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// The keys down to the object the servers sit in: `["mcpServers"]`, `["mcp", "servers"]`.
    pub path: &'static [&'static str],
    pub entry: Entry,
}

/// `mcpServers`, which the Claude app, Cursor, Windsurf and Cline all keep their servers under.
pub const MCP_SERVERS: Shape = Shape { path: &["mcpServers"], entry: Entry::CommandArgs };

/// Zed's `context_servers`: the same entry under another name.
pub const CONTEXT_SERVERS: Shape = Shape { path: &["context_servers"], entry: Entry::CommandArgs };

/// opencode's `mcp.servers`, whose entries are [`Entry::Local`].
pub const OPENCODE: Shape = Shape { path: &["mcp", "servers"], entry: Entry::Local };

/// What an app keeps its servers in.
#[derive(Clone, Copy)]
enum Keep {
    /// A JSON file of this shape.
    Json(Shape),
    /// A TOML file: `[mcp_servers.bios]`, with `command` and `args`.
    Toml,
    /// A YAML file, which Bios reads but does not rewrite: there is no YAML library in Bios, and
    /// a person's own comments, anchors and quoting are not worth guessing at. The lines to add
    /// are shown instead, written by this.
    ByHand(fn(&str) -> String),
}

/// An app that keeps its servers in a settings file of its own.
struct FileApp {
    name: &'static str,
    /// What a sentence calls it: "the Claude app", "Cursor".
    called: &'static str,
    keep: Keep,
    /// What a sentence calls the place the entry goes, for adding it by hand: `"mcpServers"`.
    /// `None` when the lines name their own section, as TOML and YAML do.
    under: Option<&'static str>,
    /// Where its file is on this kind of system, for saying where to add Bios by hand.
    somewhere: String,
    /// What the person does for the tools to appear, without the agent's name: "restart it".
    next: &'static str,
    /// Its settings files on this computer, one for each place it keeps one: empty when the app
    /// is not here.
    files: Vec<PathBuf>,
}

impl FileApp {
    /// The lines to add by hand, in the file's own language.
    fn snippet(&self, cli: &str) -> String {
        match self.keep {
            Keep::Json(shape) => format!("\"{NAME}\": {}", serde_json::to_string(&entry(shape.entry, cli)).unwrap_or_default()),
            Keep::Toml => toml_snippet(cli),
            Keep::ByHand(lines) => lines(cli),
        }
    }

    /// "Add this under "mcpServers" in ~/.cursor/mcp.json", or, where the lines say their own
    /// section, "Add this in ~/.codex/config.toml".
    fn add_this(&self, file: &str) -> String {
        match self.under {
            Some(under) => format!("Add this under {under} in {file}"),
            None => format!("Add this in {file}"),
        }
    }

    fn connect(&self, places: &Places, cli: &str, dry_run: bool) -> Agent {
        let files = &self.files;
        let snippet = self.snippet(cli);
        let shown: Vec<String> = files.iter().map(|f| places.shown(f)).collect();
        let called = capitalised(self.called);
        let where_to = shown.first().unwrap_or(&self.somewhere).clone();
        let mut agent = Agent {
            agent: self.name.into(),
            status: Status::Found,
            said: format!("{called} is on this computer."),
            next: None,
            why: None,
            manual: snippet.clone(),
            add_to: Some(where_to.clone()),
            under: self.under.map(str::to_string),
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
        if let Keep::ByHand(_) = self.keep {
            agent.status = Status::Manual;
            agent.said = format!("{called} is on this computer. Add these lines to {where_to} yourself, then {}:\n{snippet}", self.next);
            agent.next = Some(format!("{}: add these lines to {where_to} yourself, then {}.", self.name, self.next));
            return agent;
        }
        let refused: Vec<(String, String)> =
            files.iter().zip(&shown).filter_map(|(file, shown)| self.put(file, Path::new(cli)).err().map(|why| (shown.clone(), why))).collect();
        if refused.is_empty() {
            agent.status = Status::Connected;
            agent.said = format!("Connected to {} as \"bios\".", self.called);
            agent.next = Some(format!("{}: {}.", self.name, self.next));
            return agent;
        }
        let why: Vec<String> = refused.iter().map(|(file, why)| format!("{file} {why}, so it was left as it is")).collect();
        let why = why.join("; ");
        let refused_files: Vec<&str> = refused.iter().map(|(f, _)| f.as_str()).collect();
        let add_to = refused_files.join(" and in ");
        agent.status = Status::Failed;
        agent.said = format!("Connecting {} did not work: {why}. {}:\n{snippet}", self.called, self.add_this(&add_to));
        agent.add_to = Some(add_to);
        agent.why = Some(why);
        agent
    }

    /// Puts Bios into one of its settings files, in that file's own language.
    fn put(&self, file: &Path, cli: &Path) -> Result<Put, String> {
        match self.keep {
            Keep::Json(shape) => put_server(file, cli, shape),
            Keep::Toml => put_toml_server(file, cli),
            // Never reached: a by-hand app writes nothing. Said, not guessed at, so a change
            // that made one writable would be caught here rather than written wrongly.
            Keep::ByHand(_) => Err("is written by hand".into()),
        }
    }
}

/// `base/parts…`, when there is a base at all.
fn under(base: &Option<PathBuf>, parts: &[&str]) -> Option<PathBuf> {
    base.as_ref().map(|b| parts.iter().fold(b.clone(), |p, part| p.join(part)))
}

/// The settings file in each of `dirs` that is there, for an app that may keep one in more than
/// one place. A folder that is not there means the app is not on this computer, so no folder is
/// made and nothing is written.
fn files_in(dirs: &[Option<PathBuf>], name: &str) -> Vec<PathBuf> {
    dirs.iter().flatten().filter(|d| d.is_dir()).map(|d| d.join(name)).collect()
}

/// The settings files of `dirs` that are there already, for an app whose file Bios only reads.
fn files_there(dirs: &[Option<PathBuf>], name: &str) -> Vec<PathBuf> {
    files_in(dirs, name).into_iter().filter(|f| f.is_file()).collect()
}

/// The same settings file as each kind of system writes it, for saying where to add Bios by hand
/// when the app is not on this computer.
fn where_it_is(os: Os, mac: &str, windows: &str, linux: &str) -> String {
    match os {
        Os::Mac => mac,
        Os::Windows => windows,
        Os::Other => linux,
    }
    .to_string()
}

/// The Claude app, which keeps its servers in `claude_desktop_config.json`.
fn claude_app(places: &Places) -> FileApp {
    let quit = if places.os == Os::Windows {
        "quit it (right-click its icon by the clock, Quit) and open it again"
    } else {
        "quit it (Cmd-Q) and open it again"
    };
    FileApp {
        name: "Claude app",
        called: "the Claude app",
        keep: Keep::Json(MCP_SERVERS),
        under: Some("\"mcpServers\""),
        somewhere: places.claude_app_file(),
        next: quit,
        files: places.claude_app_dirs().into_iter().map(|d| d.join("claude_desktop_config.json")).collect(),
    }
}

/// The ChatGPT app, which reads the same host settings as Codex: `~/.codex/config.toml`. It is
/// told whether or not the `codex` command line is here, because most people with the app do not
/// have it; where both are, `codex mcp add` has already written the same entry and this finds
/// nothing to change.
fn chatgpt_app(places: &Places) -> FileApp {
    let installed = !places.chatgpt_app_dirs().is_empty();
    FileApp {
        name: "ChatGPT app",
        called: "the ChatGPT app",
        keep: Keep::Toml,
        under: None,
        somewhere: where_it_is(places.os, "~/.codex/config.toml", "%USERPROFILE%\\.codex\\config.toml", "~/.codex/config.toml"),
        next: "quit it and open it again",
        files: under(&places.home, &[".codex", "config.toml"]).filter(|_| installed).into_iter().collect(),
    }
}

/// The apps whose own settings file says whether they are on this computer, in the order the
/// answer lists them.
fn file_apps(places: &Places) -> Vec<FileApp> {
    let os = places.os;
    let home = &places.home;
    // Cline is a VS Code extension, and keeps its servers in VS Code's storage for it.
    let cline = ["Code", "User", "globalStorage", "saoudrizwan.claude-dev", "settings"];
    let cline_dir = match os {
        Os::Mac => under(home, &[&["Library", "Application Support"][..], &cline[..]].concat()),
        Os::Windows => under(&places.app_data, &cline),
        Os::Other => under(home, &[&[".config"][..], &cline[..]].concat()),
    };
    let zed_dir = match os {
        Os::Windows => under(&places.app_data, &["Zed"]),
        Os::Mac | Os::Other => under(home, &[".config", "zed"]),
    };
    let goose_dir = match os {
        Os::Windows => under(&places.app_data, &["Block", "goose", "config"]),
        Os::Mac | Os::Other => under(home, &[".config", "goose"]),
    };
    vec![
        FileApp {
            name: "Cursor",
            called: "Cursor",
            keep: Keep::Json(MCP_SERVERS),
            under: Some("\"mcpServers\""),
            somewhere: where_it_is(os, "~/.cursor/mcp.json", "%USERPROFILE%\\.cursor\\mcp.json", "~/.cursor/mcp.json"),
            next: "restart it",
            files: files_in(&[under(home, &[".cursor"])], "mcp.json"),
        },
        FileApp {
            name: "Windsurf",
            called: "Windsurf",
            keep: Keep::Json(MCP_SERVERS),
            under: Some("\"mcpServers\""),
            somewhere: where_it_is(
                os,
                "~/.codeium/windsurf/mcp_config.json",
                "%USERPROFILE%\\.codeium\\windsurf\\mcp_config.json",
                "~/.codeium/windsurf/mcp_config.json",
            ),
            next: "restart it",
            // Newer builds keep the same file under another name; whichever folder is there is told.
            files: files_in(&[under(home, &[".codeium", "windsurf"]), under(home, &[".config", "devin"])], "mcp_config.json"),
        },
        FileApp {
            name: "Zed",
            called: "Zed",
            keep: Keep::Json(CONTEXT_SERVERS),
            under: Some("\"context_servers\""),
            somewhere: where_it_is(os, "~/.config/zed/settings.json", "%APPDATA%\\Zed\\settings.json", "~/.config/zed/settings.json"),
            next: "restart it",
            files: files_in(&[zed_dir], "settings.json"),
        },
        FileApp {
            name: "Cline",
            called: "Cline",
            keep: Keep::Json(MCP_SERVERS),
            under: Some("\"mcpServers\""),
            somewhere: where_it_is(
                os,
                "~/Library/Application Support/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json",
                "%APPDATA%\\Code\\User\\globalStorage\\saoudrizwan.claude-dev\\settings\\cline_mcp_settings.json",
                "~/.config/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json",
            ),
            next: "reload VS Code",
            files: files_in(&[cline_dir], "cline_mcp_settings.json"),
        },
        FileApp {
            name: "opencode",
            called: "opencode",
            keep: Keep::Json(OPENCODE),
            under: Some("\"servers\" inside \"mcp\""),
            somewhere: where_it_is(os, "~/.config/opencode/opencode.json", "%APPDATA%\\opencode\\opencode.json", "~/.config/opencode/opencode.json"),
            next: "start a new session",
            files: files_in(
                &[under(home, &[".config", "opencode"]), under(&places.app_data, &["opencode"]).filter(|_| os == Os::Windows)],
                "opencode.json",
            ),
        },
        FileApp {
            name: "Goose",
            called: "Goose",
            keep: Keep::ByHand(goose_lines),
            under: None,
            somewhere: where_it_is(os, "~/.config/goose/config.yaml", "%APPDATA%\\Block\\goose\\config\\config.yaml", "~/.config/goose/config.yaml"),
            next: "start a new session",
            files: files_there(&[goose_dir], "config.yaml"),
        },
        FileApp {
            name: "Continue",
            called: "Continue",
            keep: Keep::ByHand(continue_lines),
            under: None,
            somewhere: where_it_is(os, "~/.continue/config.yaml", "%USERPROFILE%\\.continue\\config.yaml", "~/.continue/config.yaml"),
            next: "reload your editor",
            files: files_there(&[under(home, &[".continue"])], "config.yaml"),
        },
    ]
}

/// Goose's `extensions`, which name the program `cmd` and not `command`.
fn goose_lines(cli: &str) -> String {
    format!("extensions:\n  {NAME}:\n    type: stdio\n    cmd: {}\n    args: [\"mcp\"]\n    enabled: true", quoted(cli))
}

/// Continue's `mcpServers`, which is a list and not a map.
fn continue_lines(cli: &str) -> String {
    format!("mcpServers:\n  - name: {NAME}\n    command: {}\n    args: [\"mcp\"]", quoted(cli))
}

/// A path as a double-quoted scalar, which YAML and JSON write the same way.
fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| format!("\"{text}\""))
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
    // The order the answer lists them in: each command line beside the app that shares its
    // settings, then the apps that keep their own.
    let mut agents: Vec<Agent> = vec![
        CLAUDE_CODE.connect(places, &cli_text, dry_run),
        claude_app(places).connect(places, &cli_text, dry_run),
        CODEX.connect(places, &cli_text, dry_run),
        chatgpt_app(places).connect(places, &cli_text, dry_run),
        GEMINI.connect(places, &cli_text, dry_run),
        GROK.connect(places, &cli_text, dry_run),
    ];
    agents.extend(file_apps(places).iter().map(|app| app.connect(places, &cli_text, dry_run)));
    let next: Vec<String> = agents.iter().filter_map(|a| a.next.clone()).collect();
    let connect_line = CLAUDE_CODE.line(&cli_text);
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
    said.extend(agents.iter().filter(|a| a.status == Status::Manual || a.status == Status::Failed).map(|a| a.said.clone()));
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

/// The server's entry, in the shape the app writes one.
fn entry(shape: Entry, cli: &str) -> Doc {
    match shape {
        Entry::CommandArgs => Doc::Object(vec![("command".into(), Doc::Text(cli.into())), ("args".into(), Doc::List(vec![Doc::Text("mcp".into())]))]),
        Entry::Local => Doc::Object(vec![
            ("type".into(), Doc::Text("local".into())),
            ("command".into(), Doc::List(vec![Doc::Text(cli.into()), Doc::Text("mcp".into())])),
            ("enabled".into(), Doc::Bool(true)),
        ]),
    }
}

/// The whole of what an `mcpServers` file needs, for connecting an agent by hand.
fn server_json(cli: &str) -> String {
    let doc = Doc::Object(vec![("mcpServers".into(), Doc::Object(vec![(NAME.into(), entry(Entry::CommandArgs, cli))]))]);
    serde_json::to_string(&doc).unwrap_or_default()
}

/// `[mcp_servers.bios]` as [`put_toml_server`] writes it, for adding it by hand.
fn toml_snippet(cli: &str) -> String {
    let mut servers = toml_edit::Table::new();
    servers.set_implicit(true);
    servers.insert(NAME, toml_edit::Item::Table(toml_entry(cli)));
    let mut doc = toml_edit::DocumentMut::new();
    doc.insert("mcp_servers", toml_edit::Item::Table(servers));
    doc.to_string().trim_end().to_string()
}

/// The server's entry as a TOML table: `command` and `args`.
fn toml_entry(cli: &str) -> toml_edit::Table {
    let mut table = toml_edit::Table::new();
    table.insert("command", toml_edit::value(cli));
    let mut args = toml_edit::Array::new();
    args.push("mcp");
    table.insert("args", toml_edit::value(args));
    table
}

/// What putting Bios into a settings file did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Put {
    /// The file was written; the one before is kept beside it as `<name>.before-bios`.
    Written,
    /// The file already pointed `bios` at this cli, so it was not touched.
    Unchanged,
}

/// Reads a settings file: its text, or `None` when there is no file there yet. One that is not a
/// file, is too large to be anyone's settings, or is not text is refused.
fn read_settings(file: &Path) -> Result<Option<String>, String> {
    match std::fs::metadata(file) {
        Ok(meta) if !meta.is_file() => Err("is not a file".into()),
        Ok(meta) if meta.len() > MOST_SETTINGS => Err(format!("is larger than {} MB, which no settings file is", MOST_SETTINGS / 1024 / 1024)),
        Ok(_) => {
            let bytes = std::fs::read(file).map_err(|e| format!("could not be read ({e})"))?;
            let text = String::from_utf8(bytes).map_err(|_| "is not text".to_string())?;
            // Windows PowerShell 5.1 writes a byte-order mark, which a JSON reader refuses.
            Ok(Some(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("could not be read ({e})")),
    }
}

/// Writes `text` where `file` is. With `keep`, the file as it was is first kept beside it as
/// `<name>.before-bios`. The new text is written beside the file and moved into place, so the app
/// never reads half a file, and the file's permissions are kept: a settings file may hold other
/// servers' keys. A folder that is not there is made, which happens only for an app that is on
/// this computer but has not written its settings yet.
fn write_settings(file: &Path, text: &str, keep: bool) -> Result<(), String> {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or("has no file name")?;
    let permissions = std::fs::metadata(file).ok().map(|m| m.permissions());
    if keep {
        std::fs::copy(file, file.with_file_name(format!("{name}.before-bios"))).map_err(|e| format!("could not be kept as it was before ({e})"))?;
    } else if let Some(folder) = file.parent().filter(|f| !f.as_os_str().is_empty() && !f.is_dir()) {
        std::fs::create_dir_all(folder).map_err(|e| format!("could not be written: its folder could not be made ({e})"))?;
    }
    let staged = file.with_file_name(format!("{name}.bios-new"));
    std::fs::write(&staged, text).map_err(|e| format!("could not be written ({e})"))?;
    if let Some(permissions) = permissions {
        let _ = std::fs::set_permissions(&staged, permissions);
    }
    if let Err(e) = std::fs::rename(&staged, file) {
        let _ = std::fs::remove_file(&staged);
        return Err(format!("could not be written ({e})"));
    }
    Ok(())
}

/// Why a file could not be read as JSON. A settings file with comments in it (Zed's own, as it
/// comes) is said plainly: nothing here can rewrite it, and the answer is for the person to add
/// the entry themselves rather than wonder what is wrong with their file.
fn json_problem(text: &str, said: &str) -> String {
    let commented = text.lines().map(str::trim_start).any(|l| l.starts_with("//") || l.starts_with("/*"));
    if commented {
        "has comments in it, which is not valid JSON and which Bios does not rewrite".into()
    } else {
        format!("is not valid JSON ({said})")
    }
}

/// The object an app's servers sit in, with an empty object made at each key of `path` that is
/// not there yet. A key that is there but is not an object is refused.
fn servers_at<'a>(doc: &'a mut Doc, path: &[&str]) -> Result<&'a mut Vec<(String, Doc)>, String> {
    let mut at = doc;
    for key in path {
        let Doc::Object(fields) = at else {
            return Err("does not hold a JSON object".into());
        };
        if !fields.iter().any(|(k, _)| k == key) {
            fields.push(((*key).to_string(), Doc::Object(Vec::new())));
        }
        // Where a key is written twice, a JSON reader takes the last.
        let Some((_, value)) = fields.iter_mut().rev().find(|(k, _)| k == key) else {
            return Err("does not hold a JSON object".into());
        };
        if !matches!(value, Doc::Object(_)) {
            return Err(format!("has a \"{key}\" that is not a JSON object"));
        }
        at = value;
    }
    match at {
        Doc::Object(fields) => Ok(fields),
        _ => Err("does not hold a JSON object".into()),
    }
}

/// Puts `"bios"` where `shape` says an app keeps its servers in the JSON settings file `file`,
/// keeping every other key and server as it was, in its order, and replacing an earlier `bios`.
/// A file that is not there is made. A file that is not a JSON object, or whose servers are not
/// one, is refused and left as it is: it belongs to the app, and a guess could break it. The file
/// as it was is kept beside it as `<name>.before-bios`. A file that is a link is written where it
/// points, so the link stays.
pub fn put_server(file: &Path, cli: &Path, shape: Shape) -> Result<Put, String> {
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let before = read_settings(&file)?;
    let mut doc = match before.as_deref().map(str::trim).filter(|text| !text.is_empty()) {
        None => Doc::Object(Vec::new()),
        Some(text) => serde_json::from_str(text).map_err(|e| json_problem(text, &e.to_string()))?,
    };
    let ours = entry(shape.entry, &cli.display().to_string());
    let servers = servers_at(&mut doc, shape.path)?;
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
    write_settings(&file, &text, before.is_some())?;
    // Read back before saying it is saved.
    let back = std::fs::read_to_string(&file).map_err(|e| format!("could not be read back ({e})"))?;
    let back: Doc = serde_json::from_str(&back).map_err(|e| format!("did not read back as JSON ({e})"))?;
    if back.at(shape.path).and_then(|servers| servers.field(NAME)) != Some(&ours) {
        return Err("did not read back with Bios in it".into());
    }
    Ok(Put::Written)
}

/// Puts `[mcp_servers.bios]` into the TOML settings file `file`, as Codex's host config and Grok
/// Build's are, keeping every other key, server, comment and blank line exactly where it was and
/// replacing an earlier `bios`. A file that is not valid TOML, or whose `mcp_servers` is not a
/// table, is refused and left as it is. Otherwise as [`put_server`]: the file as it was is kept
/// beside it, and it is read back before being called saved.
pub fn put_toml_server(file: &Path, cli: &Path) -> Result<Put, String> {
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let before = read_settings(&file)?;
    let mut doc = match before.as_deref() {
        None => toml_edit::DocumentMut::new(),
        Some(text) => text.parse::<toml_edit::DocumentMut>().map_err(|e| format!("is not valid TOML ({e})"))?,
    };
    let cli = cli.display().to_string();
    if doc.get("mcp_servers").is_none() {
        let mut servers = toml_edit::Table::new();
        servers.set_implicit(true);
        doc.insert("mcp_servers", toml_edit::Item::Table(servers));
    }
    // A `mcp_servers = { … }` written on one line takes an entry written the same way.
    let inline = doc.get("mcp_servers").is_some_and(toml_edit::Item::is_inline_table);
    let servers = doc.get_mut("mcp_servers").and_then(toml_edit::Item::as_table_like_mut).ok_or("has an \"mcp_servers\" that is not a TOML table")?;
    if before.is_some() && is_our_toml_entry(servers.get(NAME), &cli) {
        return Ok(Put::Unchanged);
    }
    let ours = if inline {
        toml_edit::Item::Value(toml_edit::Value::InlineTable(toml_entry(&cli).into_inline_table()))
    } else {
        toml_edit::Item::Table(toml_entry(&cli))
    };
    servers.insert(NAME, ours);
    let text = doc.to_string();
    write_settings(&file, &text, before.is_some())?;
    let back = std::fs::read_to_string(&file).map_err(|e| format!("could not be read back ({e})"))?;
    let back = back.parse::<toml_edit::DocumentMut>().map_err(|e| format!("did not read back as TOML ({e})"))?;
    let written = back.get("mcp_servers").and_then(toml_edit::Item::as_table_like).and_then(|servers| servers.get(NAME));
    if !is_our_toml_entry(written, &cli) {
        return Err("did not read back with Bios in it".into());
    }
    Ok(Put::Written)
}

/// Whether a TOML `bios` is already this copy's: this `bios-cli`, with the one argument, and
/// nothing else in it.
fn is_our_toml_entry(entry: Option<&toml_edit::Item>, cli: &str) -> bool {
    let Some(table) = entry.and_then(toml_edit::Item::as_table_like) else {
        return false;
    };
    let command = table.get("command").and_then(|c| c.as_str()) == Some(cli);
    let args: Vec<&str> = table.get("args").and_then(|a| a.as_array()).into_iter().flatten().filter_map(toml_edit::Value::as_str).collect();
    command && args == ["mcp"] && table.len() == 2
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
    /// What is at `path`, as a JSON reader finds it: the last of a key written twice.
    fn at(&self, path: &[&str]) -> Option<&Doc> {
        path.iter().try_fold(self, |doc, key| doc.field(key))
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

/// A named stdio MCP server to write into an agent's settings: a plugin's server, as opposed to
/// Bios's own `bios`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerSpec {
    /// The name the agent knows it by, e.g. `bios-extras`.
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    /// `KEY`, `VALUE` pairs, in order.
    pub env: Vec<(String, String)>,
}

/// One server entry in the shape an app keeps its servers in.
fn entry_for(spec: &ServerSpec, shape: Shape) -> Doc {
    let env = || Doc::Object(spec.env.iter().map(|(k, v)| (k.clone(), Doc::Text(v.clone()))).collect());
    match shape.entry {
        Entry::CommandArgs => {
            let mut fields = vec![
                ("command".into(), Doc::Text(spec.command.clone())),
                ("args".into(), Doc::List(spec.args.iter().map(|a| Doc::Text(a.clone())).collect())),
            ];
            if !spec.env.is_empty() {
                fields.push(("env".into(), env()));
            }
            Doc::Object(fields)
        }
        Entry::Local => {
            let mut command = vec![Doc::Text(spec.command.clone())];
            command.extend(spec.args.iter().map(|a| Doc::Text(a.clone())));
            let mut fields =
                vec![("type".into(), Doc::Text("local".into())), ("command".into(), Doc::List(command)), ("enabled".into(), Doc::Bool(true))];
            if !spec.env.is_empty() {
                fields.push(("environment".into(), env()));
            }
            Doc::Object(fields)
        }
    }
}

fn spec_json(spec: &ServerSpec, shape: Shape) -> String {
    serde_json::to_string(&entry_for(spec, shape)).unwrap_or_default()
}

/// Puts a named server into the JSON settings file `file`, keeping every other key and server
/// and replacing an earlier entry of the same name. With `keep_backup`, the file as it was is kept
/// beside it as `<name>.before-bios` (Bios's own connect does this; a plugin's server does not
/// overwrite that backup).
fn put_json_named(file: &Path, spec: &ServerSpec, shape: Shape, keep_backup: bool) -> Result<Put, String> {
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let before = read_settings(&file)?;
    let mut doc = match before.as_deref().map(str::trim).filter(|text| !text.is_empty()) {
        None => Doc::Object(Vec::new()),
        Some(text) => serde_json::from_str(text).map_err(|e| json_problem(text, &e.to_string()))?,
    };
    let ours = entry_for(spec, shape);
    let servers = servers_at(&mut doc, shape.path)?;
    let theirs: Vec<&Doc> = servers.iter().filter(|(k, _)| *k == spec.name).map(|(_, v)| v).collect();
    if before.is_some() && theirs.len() == 1 && theirs[0] == &ours {
        return Ok(Put::Unchanged);
    }
    match servers.iter().position(|(k, _)| *k == spec.name) {
        Some(first) => {
            servers[first].1 = ours.clone();
            let mut at = 0;
            servers.retain(|(k, _)| {
                at += 1;
                k != &spec.name || at == first + 1
            });
        }
        None => servers.push((spec.name.clone(), ours.clone())),
    }
    let text = serde_json::to_string_pretty(&doc).map_err(|e| format!("could not be written ({e})"))? + "\n";
    write_settings(&file, &text, before.is_some() && keep_backup)?;
    let back = std::fs::read_to_string(&file).map_err(|e| format!("could not be read back ({e})"))?;
    let back: Doc = serde_json::from_str(&back).map_err(|e| format!("did not read back as JSON ({e})"))?;
    if back.at(shape.path).and_then(|servers| servers.field(&spec.name)) != Some(&ours) {
        return Err(format!("did not read back with {} in it", spec.name));
    }
    Ok(Put::Written)
}

/// Puts a named server into a JSON settings file, replacing an earlier one of the same name.
pub fn put_named_server(file: &Path, spec: &ServerSpec, shape: Shape) -> Result<Put, String> {
    put_json_named(file, spec, shape, false)
}

/// `[mcp_servers.<name>]` as text, for adding a named server by hand.
fn toml_snippet_for(spec: &ServerSpec) -> String {
    let mut servers = toml_edit::Table::new();
    servers.set_implicit(true);
    servers.insert(&spec.name, toml_edit::Item::Table(toml_entry_for(spec)));
    let mut doc = toml_edit::DocumentMut::new();
    doc.insert("mcp_servers", toml_edit::Item::Table(servers));
    doc.to_string().trim_end().to_string()
}

/// One server's TOML table: `command`, `args`, and `env` when non-empty.
fn toml_entry_for(spec: &ServerSpec) -> toml_edit::Table {
    let mut table = toml_edit::Table::new();
    table.insert("command", toml_edit::value(spec.command.as_str()));
    let mut args = toml_edit::Array::new();
    for arg in &spec.args {
        args.push(arg.as_str());
    }
    table.insert("args", toml_edit::value(args));
    if !spec.env.is_empty() {
        let mut env = toml_edit::Table::new();
        for (key, value) in &spec.env {
            env.insert(key, toml_edit::value(value.as_str()));
        }
        table.insert("env", toml_edit::Item::Table(env));
    }
    table
}

fn toml_inline_entry_for(spec: &ServerSpec) -> toml_edit::InlineTable {
    let mut table = toml_edit::InlineTable::new();
    table.insert("command", spec.command.as_str().into());
    let mut args = toml_edit::Array::new();
    for arg in &spec.args {
        args.push(arg.as_str());
    }
    table.insert("args", toml_edit::Value::Array(args));
    if !spec.env.is_empty() {
        let mut env = toml_edit::InlineTable::new();
        for (key, value) in &spec.env {
            env.insert(key, value.as_str().into());
        }
        table.insert("env", toml_edit::Value::InlineTable(env));
    }
    table
}

fn is_spec_toml_entry(entry: Option<&toml_edit::Item>, spec: &ServerSpec) -> bool {
    let Some(table) = entry.and_then(toml_edit::Item::as_table_like) else {
        return false;
    };
    if table.get("command").and_then(|c| c.as_str()) != Some(spec.command.as_str()) {
        return false;
    }
    let args: Vec<&str> = table.get("args").and_then(|a| a.as_array()).into_iter().flatten().filter_map(toml_edit::Value::as_str).collect();
    if args != spec.args.iter().map(String::as_str).collect::<Vec<_>>() {
        return false;
    }
    let env_matches = if spec.env.is_empty() {
        table.get("env").is_none()
    } else {
        table.get("env").and_then(toml_edit::Item::as_table_like).is_some_and(|env| {
            env.len() == spec.env.len() && spec.env.iter().all(|(key, value)| env.get(key).and_then(|v| v.as_str()) == Some(value.as_str()))
        })
    };
    let expected_len = if spec.env.is_empty() { 2 } else { 3 };
    env_matches && table.len() == expected_len
}

fn put_toml_named(file: &Path, spec: &ServerSpec, keep_backup: bool) -> Result<Put, String> {
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let before = read_settings(&file)?;
    let mut doc = match before.as_deref() {
        None => toml_edit::DocumentMut::new(),
        Some(text) => text.parse::<toml_edit::DocumentMut>().map_err(|e| format!("is not valid TOML ({e})"))?,
    };
    if doc.get("mcp_servers").is_none() {
        let mut servers = toml_edit::Table::new();
        servers.set_implicit(true);
        doc.insert("mcp_servers", toml_edit::Item::Table(servers));
    }
    let inline = doc.get("mcp_servers").is_some_and(toml_edit::Item::is_inline_table);
    let servers = doc.get_mut("mcp_servers").and_then(toml_edit::Item::as_table_like_mut).ok_or("has an \"mcp_servers\" that is not a TOML table")?;
    if before.is_some() && is_spec_toml_entry(servers.get(&spec.name), spec) {
        return Ok(Put::Unchanged);
    }
    let ours = if inline {
        toml_edit::Item::Value(toml_edit::Value::InlineTable(toml_inline_entry_for(spec)))
    } else {
        toml_edit::Item::Table(toml_entry_for(spec))
    };
    servers.insert(&spec.name, ours);
    let text = doc.to_string();
    write_settings(&file, &text, before.is_some() && keep_backup)?;
    let back = std::fs::read_to_string(&file).map_err(|e| format!("could not be read back ({e})"))?;
    let back = back.parse::<toml_edit::DocumentMut>().map_err(|e| format!("did not read back as TOML ({e})"))?;
    let written = back.get("mcp_servers").and_then(toml_edit::Item::as_table_like).and_then(|servers| servers.get(&spec.name));
    if !is_spec_toml_entry(written, spec) {
        return Err(format!("did not read back with {} in it", spec.name));
    }
    Ok(Put::Written)
}

/// Puts a named server into a TOML settings file, keeping every other key and entry.
pub fn put_named_toml_server(file: &Path, spec: &ServerSpec) -> Result<Put, String> {
    put_toml_named(file, spec, false)
}

/// Takes server `name` out of a JSON settings file. Absent file or absent entry is `Unchanged`.
pub fn remove_named_server(file: &Path, name: &str, shape: Shape) -> Result<Put, String> {
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let Some(before) = read_settings(&file)? else {
        return Ok(Put::Unchanged);
    };
    if before.trim().is_empty() {
        return Ok(Put::Unchanged);
    }
    let mut doc: Doc = serde_json::from_str(before.trim()).map_err(|e| json_problem(&before, &e.to_string()))?;
    let mut at = &mut doc;
    for key in shape.path {
        let Doc::Object(fields) = at else {
            return Err("does not hold a JSON object".into());
        };
        let Some((_, value)) = fields.iter_mut().rev().find(|(k, _)| k == key) else {
            return Ok(Put::Unchanged);
        };
        if !matches!(value, Doc::Object(_)) {
            return Err(format!("has a \"{key}\" that is not a JSON object"));
        }
        at = value;
    }
    let Doc::Object(servers) = at else {
        return Err("does not hold a JSON object".into());
    };
    let before_len = servers.len();
    servers.retain(|(k, _)| k != name);
    if servers.len() == before_len {
        return Ok(Put::Unchanged);
    }
    let text = serde_json::to_string_pretty(&doc).map_err(|e| format!("could not be written ({e})"))? + "\n";
    write_settings(&file, &text, false)?;
    let back = std::fs::read_to_string(&file).map_err(|e| format!("could not be read back ({e})"))?;
    let back: Doc = serde_json::from_str(&back).map_err(|e| format!("did not read back as JSON ({e})"))?;
    if back.at(shape.path).and_then(|servers| servers.field(name)).is_some() {
        return Err(format!("did not read back without {name}"));
    }
    Ok(Put::Written)
}

/// Takes server `name` out of a TOML settings file. Absent file or absent entry is `Unchanged`.
pub fn remove_named_toml_server(file: &Path, name: &str) -> Result<Put, String> {
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let Some(before) = read_settings(&file)? else {
        return Ok(Put::Unchanged);
    };
    if before.trim().is_empty() {
        return Ok(Put::Unchanged);
    }
    let mut doc = before.parse::<toml_edit::DocumentMut>().map_err(|e| format!("is not valid TOML ({e})"))?;
    let Some(servers) = doc.get_mut("mcp_servers").and_then(toml_edit::Item::as_table_like_mut) else {
        if doc.get("mcp_servers").is_some() {
            return Err("has an \"mcp_servers\" that is not a TOML table".into());
        }
        return Ok(Put::Unchanged);
    };
    if servers.remove(name).is_none() {
        return Ok(Put::Unchanged);
    }
    let text = doc.to_string();
    write_settings(&file, &text, false)?;
    let back = std::fs::read_to_string(&file).map_err(|e| format!("could not be read back ({e})"))?;
    let back = back.parse::<toml_edit::DocumentMut>().map_err(|e| format!("did not read back as TOML ({e})"))?;
    let still = back.get("mcp_servers").and_then(toml_edit::Item::as_table_like).and_then(|servers| servers.get(name)).is_some();
    if still {
        return Err(format!("did not read back without {name}"));
    }
    Ok(Put::Written)
}

fn by_hand_lines(spec: &ServerSpec) -> String {
    let args: Vec<String> = spec.args.iter().map(|a| quoted(a)).collect();
    if spec.name.is_empty() {
        return String::new();
    }
    format!(
        "extensions (Goose):\n  {}:\n    type: stdio\n    cmd: {}\n    args: [{}]\n    enabled: true\nmcpServers (Continue):\n  - name: {}\n    command: {}\n    args: [{}]",
        spec.name,
        quoted(&spec.command),
        args.join(", "),
        spec.name,
        quoted(&spec.command),
        args.join(", ")
    )
}

fn snippet_for(app: &FileApp, spec: &ServerSpec) -> String {
    match app.keep {
        Keep::Json(shape) => format!("\"{}\": {}", spec.name, spec_json(spec, shape)),
        Keep::Toml => toml_snippet_for(spec),
        Keep::ByHand(_) => by_hand_lines(spec),
    }
}

/// Adds a named server to one file-based app.
fn file_app_connect_spec(app: &FileApp, places: &Places, spec: &ServerSpec, dry_run: bool) -> Agent {
    let files = &app.files;
    let snippet = snippet_for(app, spec);
    let shown: Vec<String> = files.iter().map(|f| places.shown(f)).collect();
    let called = capitalised(app.called);
    let where_to = shown.first().unwrap_or(&app.somewhere).clone();
    let mut agent = Agent {
        agent: app.name.into(),
        status: Status::Found,
        said: format!("{called} is on this computer."),
        next: None,
        why: None,
        manual: snippet.clone(),
        add_to: Some(where_to.clone()),
        under: app.under.map(str::to_string),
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
    if let Keep::ByHand(_) = app.keep {
        agent.status = Status::Manual;
        agent.said = format!("{called} is on this computer. Add these lines to {where_to} yourself, then {}:\n{snippet}", app.next);
        agent.next = Some(format!("{}: add these lines to {where_to} yourself, then {}.", app.name, app.next));
        return agent;
    }
    let refused: Vec<(String, String)> = files
        .iter()
        .zip(&shown)
        .filter_map(|(file, shown)| {
            let result = match app.keep {
                Keep::Json(shape) => put_json_named(file, spec, shape, false),
                Keep::Toml => put_toml_named(file, spec, false),
                Keep::ByHand(_) => Err("is written by hand".to_string()),
            };
            match result {
                Ok(_) => None,
                Err(why) => Some((shown.clone(), why)),
            }
        })
        .collect();
    if refused.is_empty() {
        agent.status = Status::Connected;
        agent.said = format!("Connected to {} as \"{}\".", app.called, spec.name);
        agent.next = Some(format!("{}: {}.", app.name, app.next));
        return agent;
    }
    let why: Vec<String> = refused.iter().map(|(file, why)| format!("{file} {why}, so it was left as it is")).collect();
    let why = why.join("; ");
    let refused_files: Vec<&str> = refused.iter().map(|(f, _)| f.as_str()).collect();
    let add_to = refused_files.join(" and in ");
    agent.status = Status::Failed;
    agent.said = format!("Adding \"{}\" to {} did not work: {why}. {}:\n{snippet}", spec.name, app.called, app.add_this(&add_to));
    agent.add_to = Some(add_to);
    agent.why = Some(why);
    agent
}

/// Removes a named server from one file-based app.
fn file_app_remove_spec(app: &FileApp, places: &Places, name: &str) -> Agent {
    let files = &app.files;
    let shown: Vec<String> = files.iter().map(|f| places.shown(f)).collect();
    let called = capitalised(app.called);
    let where_to = shown.first().unwrap_or(&app.somewhere).clone();
    let mut agent = Agent {
        agent: app.name.into(),
        status: Status::Found,
        said: format!("{called} did not have \"{name}\"."),
        next: None,
        why: None,
        manual: format!("Remove \"{name}\" from {}", where_to),
        add_to: Some(where_to),
        under: app.under.map(str::to_string),
        program: None,
        files: files.iter().map(|f| f.display().to_string()).collect(),
    };
    if files.is_empty() {
        agent.status = Status::NotFound;
        agent.said = format!("{called} is not on this computer.");
        return agent;
    }
    if let Keep::ByHand(_) = app.keep {
        agent.status = Status::Manual;
        agent.said = format!("{called} keeps its settings in YAML Bios does not rewrite: remove \"{name}\" from it yourself, then {}.", app.next);
        return agent;
    }
    let mut changed = false;
    let mut refused: Vec<(String, String)> = Vec::new();
    for (file, shown) in files.iter().zip(&shown) {
        let result = match app.keep {
            Keep::Json(shape) => remove_named_server(file, name, shape),
            Keep::Toml => remove_named_toml_server(file, name),
            Keep::ByHand(_) => Ok(Put::Unchanged),
        };
        match result {
            Ok(Put::Written) => changed = true,
            Ok(Put::Unchanged) => {}
            Err(why) => refused.push((shown.clone(), why)),
        }
    }
    if !refused.is_empty() {
        let why: Vec<String> = refused.iter().map(|(file, why)| format!("{file} {why}, so it was left as it is")).collect();
        let why = why.join("; ");
        agent.status = Status::Failed;
        agent.said = format!("Removing \"{name}\" from {} did not work: {why}.", app.called);
        agent.why = Some(why);
        return agent;
    }
    if changed {
        agent.status = Status::Connected;
        agent.said = format!("Removed \"{name}\" from {}.", app.called);
        agent.next = Some(format!("{}: {}.", app.name, app.next));
    }
    agent
}

/// Adds a named MCP server (a plugin's) into every agent on this computer that Bios can find,
/// through the same writers and command lines `connect` uses. Does not need a `bios-cli` beside
/// Bios: the server's command comes from the plugin manifest.
pub fn add_server(places: &Places, spec: &ServerSpec, dry_run: bool) -> Vec<Agent> {
    let mut agents = vec![
        CLAUDE_CODE.add_spec(places, spec, dry_run),
        file_app_connect_spec(&claude_app(places), places, spec, dry_run),
        CODEX.add_spec(places, spec, dry_run),
        file_app_connect_spec(&chatgpt_app(places), places, spec, dry_run),
        GEMINI.add_spec(places, spec, dry_run),
        GROK.add_spec(places, spec, dry_run),
    ];
    agents.extend(file_apps(places).iter().map(|app| file_app_connect_spec(app, places, spec, dry_run)));
    agents
}

/// Takes the named server out of every agent on this computer that Bios can find.
pub fn remove_server(places: &Places, name: &str) -> Vec<Agent> {
    let mut agents = vec![
        CLAUDE_CODE.remove_spec(places, name),
        file_app_remove_spec(&claude_app(places), places, name),
        CODEX.remove_spec(places, name),
        file_app_remove_spec(&chatgpt_app(places), places, name),
        GEMINI.remove_spec(places, name),
        GROK.remove_spec(places, name),
    ];
    agents.extend(file_apps(places).iter().map(|app| file_app_remove_spec(app, places, name)));
    agents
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
