//! The tools a model can call: their descriptions, their risk and what they do.

use super::approval::Risk;
use crate::browser::{self, Access, Browser, ElementInfo};
use crate::providers::{ToolCall, ToolSpec};
use crate::sandbox::{ops, Backups, Change, Sandbox};
use crate::settings::{BrowserSettings, ToolToggles};
use crate::shell::{self, Ending};
use crate::skills::SkillStore;
use crate::util;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use url::Url;

pub struct ToolContext<'a> {
    pub chat: String,
    /// "Full access" is on for this chat.
    pub unrestricted: bool,
    /// Everything allowed with "in this chat" so far.
    pub grants: HashSet<String>,
    pub toggles: ToolToggles,
    pub sandbox: &'a Sandbox,
    pub backups: Backups,
    pub browser: &'a Browser,
    pub browser_settings: BrowserSettings,
    pub skills: &'a SkillStore,
    pub command_timeout: Duration,
    pub cancel: CancellationToken,
}

impl ToolContext<'_> {
    /// Files the browser may open: only when file access is switched on.
    fn file_scope(&self) -> Option<&Sandbox> {
        self.toggles.files.then_some(self.sandbox)
    }
}

/// What the user is shown before an action runs.
#[derive(Debug)]
pub struct Plan {
    pub risk: Risk,
    pub title: String,
    pub detail: String,
    pub preview: Option<String>,
    /// The preview is a line diff rather than plain text.
    pub diff: bool,
    /// The page element the user was shown.
    pub element: Option<ElementInfo>,
    /// A local file the browser is about to open.
    pub file: Option<PathBuf>,
}

impl Plan {
    fn new(risk: Risk, title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            risk,
            title: title.into(),
            detail: detail.into(),
            preview: None,
            diff: false,
            element: None,
            file: None,
        }
    }
}

pub struct ToolOutput {
    pub message: String,
    pub change: Option<Change>,
}

impl ToolOutput {
    fn text(message: String) -> Self {
        Self { message, change: None }
    }
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required })
}

fn string(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn integer(description: &str) -> Value {
    json!({ "type": "integer", "description": description })
}

fn boolean(description: &str) -> Value {
    json!({ "type": "boolean", "description": description })
}

fn spec(name: &'static str, description: &'static str, parameters: Value) -> ToolSpec {
    ToolSpec {
        name,
        description,
        parameters,
    }
}

pub fn specs(toggles: ToolToggles, has_skills: bool) -> Vec<ToolSpec> {
    let mut list = Vec::new();
    if toggles.files {
        list.extend([
            spec("list_directory", "List the files and folders in a folder.", object(json!({ "path": string("Folder path. Default is the working folder.") }), &[])),
            spec(
                "read_file",
                "Read a text file.",
                object(json!({ "path": string("File path"), "offset": integer("First line to read, starting at 1"), "limit": integer("Number of lines to read") }), &["path"]),
            ),
            spec(
                "search_files",
                "Find files by name, and lines inside files, that contain some text.",
                object(json!({ "query": string("Text to look for"), "path": string("Folder to search. Default is the working folder.") }), &["query"]),
            ),
            spec(
                "write_file",
                "Create a file, or replace everything in an existing file.",
                object(json!({ "path": string("File path"), "content": string("The complete new content of the file") }), &["path", "content"]),
            ),
            spec(
                "edit_file",
                "Change part of a file by replacing exact text. Read the file first.",
                object(
                    json!({
                        "path": string("File path"),
                        "old_text": string("Exact text to replace, including indentation"),
                        "new_text": string("Replacement text"),
                        "replace_all": boolean("Replace every occurrence instead of exactly one"),
                    }),
                    &["path", "old_text", "new_text"],
                ),
            ),
            spec("create_folder", "Create a folder, including any missing parents.", object(json!({ "path": string("Folder path") }), &["path"])),
            spec(
                "move_path",
                "Move or rename a file or folder. Never overwrites.",
                object(json!({ "from": string("Current path"), "to": string("New path") }), &["from", "to"]),
            ),
            spec("delete_path", "Delete a file or folder by moving it to the Recycle Bin.", object(json!({ "path": string("Path to delete") }), &["path"])),
        ]);
    }
    if toggles.terminal {
        list.push(spec(
            "run_command",
            if cfg!(windows) {
                "Run a PowerShell command in the working folder and get its output. Commands must finish on their own; don't start servers or ask for input."
            } else {
                "Run a shell command in the working folder and get its output. Commands must finish on their own; don't start servers or ask for input."
            },
            object(json!({ "command": string("The command to run"), "timeout_seconds": integer("Optional time limit, up to 600") }), &["command"]),
        ));
    }
    if toggles.browser {
        list.extend([
            spec("browser_search", "Search the web in your browser.", object(json!({ "query": string("What to search for") }), &["query"])),
            spec(
                "browser_navigate",
                "Open a web page, or an HTML file from the working folder, in your browser.",
                object(json!({ "url": string("Web address or file path") }), &["url"]),
            ),
            spec("browser_read", "Read the current page again, or read further into a long page.", object(json!({ "offset": integer("Character position to continue from") }), &[])),
            spec("browser_click", "Click an element on the current page.", object(json!({ "element": integer("The element number from the page listing") }), &["element"])),
            spec(
                "browser_type",
                "Type into a field on the current page, replacing its content. For drop-down lists give the option text.",
                object(
                    json!({ "element": integer("The element number"), "text": string("Text to type"), "submit": boolean("Press Enter afterwards") }),
                    &["element", "text"],
                ),
            ),
            spec(
                "browser_scroll",
                "Scroll the current page.",
                object(json!({ "direction": { "type": "string", "enum": ["up", "down"] } }), &["direction"]),
            ),
            spec("browser_back", "Go back to the previous page.", object(json!({}), &[])),
        ]);
    }
    if toggles.skills && has_skills {
        list.push(spec(
            "use_skill",
            "Load the full instructions of one of the listed skills.",
            object(json!({ "name": string("Skill name") }), &["name"]),
        ));
    }
    list
}

/// Typed access to arguments, forgiving about the shapes small models send.
struct Args<'a>(&'a Value);

impl Args<'_> {
    fn find(&self, names: &[&str]) -> Option<&Value> {
        names.iter().find_map(|n| self.0.get(*n)).filter(|v| !v.is_null())
    }

    fn text(&self, names: &[&str]) -> Result<String> {
        match self.find(names) {
            Some(Value::String(s)) => Ok(s.clone()),
            // A model may send JSON content as an object.
            Some(v @ (Value::Object(_) | Value::Array(_))) => Ok(serde_json::to_string_pretty(v)?),
            Some(v) => Ok(v.to_string()),
            None => bail!("Missing the \"{}\" argument", names[0]),
        }
    }

    fn required(&self, names: &[&str]) -> Result<String> {
        let value = self.text(names)?;
        if value.trim().is_empty() {
            bail!("The \"{}\" argument is empty", names[0]);
        }
        Ok(value)
    }

    fn path(&self) -> Result<String> {
        self.required(&["path", "file_path", "filename", "file"])
    }

    fn folder(&self) -> String {
        self.text(&["path", "folder", "directory"])
            .unwrap_or_else(|_| ".".into())
    }

    fn number(&self, names: &[&str]) -> Option<u64> {
        match self.find(names)? {
            Value::Number(n) => n.as_u64().or_else(|| n.as_f64().map(|f| f.max(0.0) as u64)),
            Value::String(s) => s.trim().trim_matches(['[', ']']).parse().ok(),
            _ => None,
        }
    }

    fn flag(&self, names: &[&str]) -> bool {
        match self.find(names) {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => s.eq_ignore_ascii_case("true"),
            _ => false,
        }
    }

    fn element(&self) -> Result<u32> {
        self.number(&["element", "id", "element_id", "index"])
            .and_then(|n| u32::try_from(n).ok())
            .context("Give the element number from the page listing")
    }
}

const OLD: &[&str] = &["old_text", "old_string", "old"];
const NEW: &[&str] = &["new_text", "new_string", "new"];

/// Folders whose files get run by other programs.
fn is_sensitive(sandbox: &Sandbox, path: &Path) -> bool {
    let relative = path.strip_prefix(sandbox.root()).unwrap_or(path);
    relative.components().any(|c| {
        matches!(c, Component::Normal(name) if [".git", ".vscode", ".husky"].iter().any(|s| name.eq_ignore_ascii_case(s)))
    })
}

fn change_risk(sandbox: &Sandbox, paths: &[&Path]) -> Risk {
    if paths.iter().any(|p| !sandbox.is_inside_root(p)) {
        Risk::Write { outside: true }
    } else if paths.iter().any(|p| is_sensitive(sandbox, p)) {
        Risk::Sensitive
    } else {
        Risk::Write { outside: false }
    }
}

fn enabled(ctx: &ToolContext, name: &str) -> Result<()> {
    if specs(ctx.toggles, true).iter().any(|s| s.name == name) {
        return Ok(());
    }
    let available: Vec<&str> = specs(ctx.toggles, !ctx.skills.enabled().is_empty())
        .iter()
        .map(|s| s.name)
        .collect();
    bail!(
        "There is no tool called \"{name}\" available. Tools: {}",
        available.join(", ")
    )
}

/// Check a call and describe it, without changing anything.
pub async fn plan(ctx: &ToolContext<'_>, call: &ToolCall) -> Result<Plan> {
    enabled(ctx, &call.name)?;
    if !call.arguments.is_object() {
        bail!("The arguments were not valid JSON. Send them as a JSON object.");
    }
    let args = Args(&call.arguments);
    let sandbox = ctx.sandbox;
    let read_risk = |path: &std::path::Path| {
        if sandbox.is_inside_root(path) {
            Risk::Safe
        } else {
            Risk::ReadOutside
        }
    };
    let write_risk = |path: &std::path::Path| change_risk(sandbox, &[path]);

    Ok(match call.name.as_str() {
        "list_directory" => {
            let path = sandbox.resolve(&args.folder())?;
            Plan::new(read_risk(&path), "List a folder", sandbox.display(&path))
        }
        "read_file" => {
            let path = sandbox.resolve(&args.path()?)?;
            Plan::new(
                read_risk(&path),
                format!("Read {}", sandbox.display(&path)),
                path.to_string_lossy(),
            )
        }
        "search_files" => {
            let path = sandbox.resolve(&args.folder())?;
            let query = args.required(&["query", "pattern", "text"])?;
            Plan::new(
                read_risk(&path),
                format!("Search for \"{query}\""),
                path.to_string_lossy(),
            )
        }
        "write_file" => {
            let path = sandbox.resolve(&args.path()?)?;
            sandbox.check_write(&path)?;
            let content = args.text(&["content", "text", "contents"])?;
            let existing = std::fs::read_to_string(&path).ok();
            let verb = if path.exists() { "Replace" } else { "Create" };
            let mut plan = Plan::new(
                write_risk(&path),
                format!("{verb} {}", sandbox.display(&path)),
                path.to_string_lossy(),
            );
            plan.diff = existing.is_some();
            plan.preview = Some(match existing {
                Some(before) => ops::diff_preview(&before, &content),
                None => util::approval_preview(&content),
            });
            plan
        }
        "edit_file" => {
            let raw = args.path()?;
            let path = sandbox.resolve(&raw)?;
            sandbox.check_write(&path)?;
            let (before, after) = ops::plan_edit(
                sandbox,
                &raw,
                &args.text(OLD)?,
                &args.text(NEW)?,
                args.flag(&["replace_all"]),
            )?;
            let mut plan = Plan::new(
                write_risk(&path),
                format!("Edit {}", sandbox.display(&path)),
                path.to_string_lossy(),
            );
            plan.preview = Some(ops::diff_preview(&before, &after));
            plan.diff = true;
            plan
        }
        "create_folder" => {
            let path = sandbox.resolve(&args.path()?)?;
            sandbox.check_write(&path)?;
            Plan::new(
                write_risk(&path),
                format!("Create folder {}", sandbox.display(&path)),
                path.to_string_lossy(),
            )
        }
        "move_path" => {
            let from = sandbox.resolve_entry(&args.required(&["from", "source", "path"])?)?;
            let to = sandbox.resolve_entry(&args.required(&["to", "destination", "new_path"])?)?;
            sandbox.check_remove(&from)?;
            sandbox.check_write(&to)?;
            Plan::new(
                change_risk(sandbox, &[&from, &to]),
                format!("Move {}", sandbox.display(&from)),
                format!("{}  →  {}", from.display(), to.display()),
            )
        }
        "delete_path" => {
            let path = sandbox.resolve_entry(&args.path()?)?;
            sandbox.check_remove(&path)?;
            let meta = std::fs::symlink_metadata(&path)
                .with_context(|| format!("{} was not found", sandbox.display(&path)))?;
            let risk = Risk::Delete {
                outside: !sandbox.is_inside_root(&path),
            };
            let mut plan = Plan::new(
                risk,
                format!("Delete {}", sandbox.display(&path)),
                path.to_string_lossy(),
            );
            if meta.is_dir() {
                let count = std::fs::read_dir(&path).map(|d| d.count()).unwrap_or(0);
                plan.preview = Some(format!(
                    "A folder with {count} items directly inside. It goes to the Recycle Bin."
                ));
            }
            plan
        }
        "run_command" => {
            let command = args.required(&["command", "cmd"])?;
            let mut plan = Plan::new(
                Risk::Command,
                "Run a command",
                format!("in {}", sandbox.root().display()),
            );
            plan.preview = Some(command);
            plan
        }
        "browser_search" => {
            let query = args.required(&["query", "q"])?;
            Plan::new(Risk::Safe, format!("Search the web for \"{query}\""), "")
        }
        "browser_navigate" => {
            let url = browser::target_url(&args.required(&["url", "address", "path"])?, ctx.file_scope())?;
            let file = browser::local_file(&url, ctx.file_scope());
            let risk = navigation_risk(ctx, &url, file.as_deref());
            let place = browser::site_of(&url).unwrap_or_else(|| "a local file".into());
            let mut plan = Plan::new(risk, format!("Open {place}"), url.to_string());
            plan.file = file;
            plan
        }
        "browser_read" => Plan::new(Risk::Safe, "Read the page", ""),
        "browser_scroll" => Plan::new(Risk::Safe, "Scroll the page", ""),
        "browser_back" => Plan::new(Risk::Safe, "Go back", ""),
        "browser_click" | "browser_type" => {
            let element = args.element()?;
            let location = ctx.browser.location().await?;
            let target = ctx.browser.inspect(element).await?;
            // HTML files from the computer have no network, and blank pages hold nothing.
            let (risk, place) = match browser::site_of(&location) {
                Some(site) => (Risk::Interact { host: site.clone() }, site),
                None if matches!(location.scheme(), "file" | "about") => (Risk::Safe, "a local page".to_string()),
                None => (
                    Risk::Interact {
                        host: "this page".into(),
                    },
                    "this page".to_string(),
                ),
            };
            let mut detail = format!("{} \"{}\"", target.tag, target.label);
            if !target.href.is_empty() {
                detail.push_str(&format!("  \u{2192}  {}", target.href));
            }
            let mut plan = if call.name == "browser_click" {
                Plan::new(risk, format!("Click on {place}"), detail)
            } else {
                let text = args.text(&["text", "value"])?;
                let submit = if args.flag(&["submit"]) {
                    ", then press Enter"
                } else {
                    ""
                };
                let mut plan = Plan::new(risk, format!("Type on {place}{submit}"), detail);
                plan.preview = Some(util::approval_preview(&text));
                plan
            };
            plan.element = Some(target);
            plan
        }
        "use_skill" => {
            let name = args.required(&["name", "skill"])?;
            Plan::new(Risk::Safe, format!("Use the {name} skill"), "")
        }
        other => bail!("There is no tool called \"{other}\""),
    })
}

fn navigation_risk(ctx: &ToolContext, url: &Url, file: Option<&Path>) -> Risk {
    if url.scheme() == "file" {
        // Judged by where the file really is, after following any links.
        let inside = file.is_some_and(|p| ctx.sandbox.is_inside_root(p));
        return if inside { Risk::Safe } else { Risk::ReadOutside };
    }
    match browser::site_of(url) {
        Some(site) if browser::is_search_engine(&site) => Risk::Safe,
        Some(site) => Risk::Website { host: site },
        None => Risk::Safe,
    }
}

/// What the browser may do for this one approved action.
fn browser_access(ctx: &ToolContext, plan: &Plan) -> Access {
    let mut access = Access {
        chat: ctx.chat.clone(),
        open: ctx.unrestricted,
        sites: ctx
            .grants
            .iter()
            .filter_map(|g| g.strip_prefix("site:").or_else(|| g.strip_prefix("interact:")))
            .map(str::to_string)
            .collect(),
        any_file: ctx.grants.contains("read-outside"),
        file: None,
    };
    match &plan.risk {
        Risk::Website { host } | Risk::Interact { host } => {
            access.sites.insert(host.clone());
        }
        Risk::ReadOutside => access.file = plan.file.clone(),
        _ => {}
    }
    access
}

/// Browser work can take a while, so Stop interrupts it.
async fn page(ctx: &ToolContext<'_>, work: impl std::future::Future<Output = Result<String>>) -> Result<ToolOutput> {
    tokio::select! {
        _ = ctx.cancel.cancelled() => bail!("Stopped by the user"),
        result = work => Ok(ToolOutput::text(result?)),
    }
}

/// File work runs off the async threads.
async fn blocking(
    ctx: &ToolContext<'_>,
    work: impl FnOnce(&Sandbox, &Backups) -> Result<ops::Outcome> + Send + 'static,
) -> Result<ToolOutput> {
    let sandbox = ctx.sandbox.clone();
    let backups = ctx.backups.clone();
    let outcome = tokio::task::spawn_blocking(move || work(&sandbox, &backups))
        .await
        .map_err(|_| anyhow!("the file operation crashed"))??;
    Ok(ToolOutput {
        message: outcome.message,
        change: outcome.change,
    })
}

pub async fn execute(ctx: &ToolContext<'_>, call: &ToolCall, plan: &Plan) -> Result<ToolOutput> {
    enabled(ctx, &call.name)?;
    let args = Args(&call.arguments);
    match call.name.as_str() {
        "list_directory" => {
            let path = args.folder();
            blocking(ctx, move |s, _| ops::list_directory(s, &path)).await
        }
        "read_file" => {
            let path = args.path()?;
            let offset = args.number(&["offset", "start_line"]).map(|n| n as usize);
            let limit = args
                .number(&["limit", "max_lines"])
                .map(|n| n as usize)
                .filter(|n| *n > 0);
            blocking(ctx, move |s, _| ops::read_file(s, &path, offset, limit)).await
        }
        "search_files" => {
            let query = args.required(&["query", "pattern", "text"])?;
            let path = args.folder();
            blocking(ctx, move |s, _| ops::search_files(s, &query, &path)).await
        }
        "write_file" => {
            let path = args.path()?;
            let content = args.text(&["content", "text", "contents"])?;
            blocking(ctx, move |s, b| ops::write_file(s, b, &path, &content)).await
        }
        "edit_file" => {
            let path = args.path()?;
            let (old, new, all) = (args.text(OLD)?, args.text(NEW)?, args.flag(&["replace_all"]));
            blocking(ctx, move |s, b| ops::edit_file(s, b, &path, &old, &new, all)).await
        }
        "create_folder" => {
            let path = args.path()?;
            blocking(ctx, move |s, _| ops::create_folder(s, &path)).await
        }
        "move_path" => {
            let from = args.required(&["from", "source", "path"])?;
            let to = args.required(&["to", "destination", "new_path"])?;
            blocking(ctx, move |s, _| ops::move_path(s, &from, &to)).await
        }
        "delete_path" => {
            let path = args.path()?;
            blocking(ctx, move |s, b| ops::delete_path(s, b, &path)).await
        }
        "run_command" => {
            let command = args.required(&["command", "cmd"])?;
            // A model may ask for less time than the user's limit, never more.
            let timeout = args
                .number(&["timeout_seconds", "timeout"])
                .map(|s| Duration::from_secs(s.max(1)).min(ctx.command_timeout))
                .unwrap_or(ctx.command_timeout);
            let result = shell::run(&command, ctx.sandbox.root(), timeout, &ctx.cancel).await?;
            let status = match result.ending {
                Ending::Exited(0) => "Exit code 0".to_string(),
                Ending::Exited(code) => format!("Failed with exit code {code}"),
                Ending::TimedOut => format!("Stopped after {} seconds (time limit)", timeout.as_secs()),
                Ending::Cancelled => "Stopped by the user".to_string(),
            };
            let output = if result.output.is_empty() {
                "(no output)".to_string()
            } else {
                result.output
            };
            let message = format!("{status}\n{output}");
            if result.ending == Ending::Exited(0) {
                Ok(ToolOutput::text(message))
            } else {
                Err(anyhow!(message))
            }
        }
        "browser_search" => {
            let query = args.required(&["query", "q"])?;
            let url = Url::parse(&browser::search_url(ctx.browser_settings.search_engine, &query))?;
            let access = browser_access(ctx, plan);
            page(
                ctx,
                ctx.browser
                    .navigate(&ctx.browser_settings, &url, ctx.file_scope(), &access),
            )
            .await
        }
        "browser_navigate" => {
            let url = browser::target_url(&args.required(&["url", "address", "path"])?, ctx.file_scope())?;
            // The file must still be the one that was judged and approved.
            if browser::local_file(&url, ctx.file_scope()) != plan.file {
                bail!("That file changed while waiting, so it was not opened");
            }
            let access = browser_access(ctx, plan);
            page(
                ctx,
                ctx.browser
                    .navigate(&ctx.browser_settings, &url, ctx.file_scope(), &access),
            )
            .await
        }
        "browser_read" => {
            let offset = args.number(&["offset"]).unwrap_or(0) as usize;
            let access = browser_access(ctx, plan);
            page(ctx, ctx.browser.read(offset, ctx.file_scope(), &access)).await
        }
        "browser_click" => {
            let element = args.element()?;
            let expected = plan.element.as_ref().context("The element was not checked")?;
            let access = browser_access(ctx, plan);
            page(ctx, ctx.browser.click(element, expected, ctx.file_scope(), &access)).await
        }
        "browser_type" => {
            let element = args.element()?;
            let text = args.text(&["text", "value"])?;
            let expected = plan.element.as_ref().context("The element was not checked")?;
            let access = browser_access(ctx, plan);
            let submit = args.flag(&["submit"]);
            page(
                ctx,
                ctx.browser
                    .type_text(element, &text, submit, expected, ctx.file_scope(), &access),
            )
            .await
        }
        "browser_scroll" => {
            let down = !args.text(&["direction"]).unwrap_or_default().eq_ignore_ascii_case("up");
            let access = browser_access(ctx, plan);
            page(ctx, ctx.browser.scroll(down, ctx.file_scope(), &access)).await
        }
        "browser_back" => {
            let access = browser_access(ctx, plan);
            page(ctx, ctx.browser.back(ctx.file_scope(), &access)).await
        }
        "use_skill" => {
            let name = args.required(&["name", "skill"])?;
            match ctx.skills.find_enabled(&name) {
                Some(skill) => Ok(ToolOutput::text(format!(
                    "Instructions for the {} skill:\n\n{}",
                    skill.name, skill.instructions
                ))),
                None => {
                    let names: Vec<String> = ctx.skills.enabled().into_iter().map(|s| s.name).collect();
                    bail!("No skill called \"{name}\". Available: {}", names.join(", "))
                }
            }
        }
        other => bail!("There is no tool called \"{other}\""),
    }
}
