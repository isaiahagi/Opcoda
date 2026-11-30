//! Turns whatever path a model sends into a real, checked path.
//!
//! The rule that keeps the sandbox honest: the path that gets checked is the exact path that
//! gets used. Existing parts are canonicalized (so links and junctions are followed) before
//! the containment check.

use crate::dirs_app::AppDirs;
use crate::settings::Scope;
use anyhow::{bail, Context, Result};
use std::path::{Component, Path, PathBuf, Prefix};

#[derive(Debug, Clone)]
pub struct Sandbox {
    root: PathBuf,
    /// The working folder as it was written, which may differ for network or linked folders.
    given: PathBuf,
    scope: Scope,
    home: Option<PathBuf>,
    /// Nothing inside these may ever be changed.
    locked: Vec<PathBuf>,
    /// Nothing inside these may even be read.
    private: Vec<PathBuf>,
}

impl Sandbox {
    pub fn new(root: &Path, scope: Scope, app: &AppDirs) -> Result<Self> {
        if !root.is_absolute() {
            bail!("The working folder must be a full path");
        }
        let given = root.to_path_buf();
        let root = dunce::canonicalize(root)
            .with_context(|| format!("The working folder {} was not found", root.display()))?;
        if !root.is_dir() {
            bail!("{} is not a folder", root.display());
        }

        // Opcoda's own state: a model must not read other chats or rewrite its own permissions.
        let state = [
            app.settings_file(),
            app.skills_file(),
            app.conversations(),
            app.backups(),
            app.browser_profile(),
        ];
        let mut locked: Vec<PathBuf> = state.to_vec();
        let mut private: Vec<PathBuf> = state.to_vec();
        // The program itself and the data of its own window.
        locked.extend(std::env::current_exe().ok());
        if let Some(local) = dirs::data_local_dir() {
            let window_data = local.join("com.opcoda.desktop");
            locked.push(window_data.clone());
            private.push(window_data);
        }
        #[cfg(windows)]
        {
            for var in ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"] {
                if let Some(v) = std::env::var_os(var) {
                    locked.push(PathBuf::from(v));
                }
            }
            if let Some(config) = dirs::config_dir() {
                locked.push(config.join(r"Microsoft\Windows\Start Menu\Programs\Startup"));
            }
        }
        #[cfg(not(windows))]
        for dir in [
            "/bin", "/sbin", "/usr", "/etc", "/boot", "/sys", "/proc", "/System", "/Library",
        ] {
            locked.push(PathBuf::from(dir));
        }
        let canonical = |p: PathBuf| canonical_existing(&p).unwrap_or(p);
        locked = locked.into_iter().map(canonical).collect();
        private = private.drain(..).map(canonical).collect();
        let home = dirs::home_dir().map(canonical);
        Ok(Self {
            root,
            given,
            scope,
            home,
            locked,
            private,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn is_inside_root(&self, path: &Path) -> bool {
        path.starts_with(&self.root)
    }

    /// Short form for messages: relative inside the working folder, absolute elsewhere.
    pub fn display(&self, path: &Path) -> String {
        match path.strip_prefix(&self.root) {
            Ok(rel) if rel.as_os_str().is_empty() => ".".into(),
            Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
            Err(_) => path.to_string_lossy().into_owned(),
        }
    }

    /// Resolve a path for reading or writing. Links are followed and must land somewhere allowed.
    pub fn resolve(&self, input: &str) -> Result<PathBuf> {
        let wanted = self.lexical(input)?;
        let real = canonical_existing(&wanted)?;
        self.check_reach(&real, input)?;
        Ok(real)
    }

    /// Resolve a path that is about to be moved or deleted: the final name is not followed,
    /// so removing a link removes the link and never its target.
    pub fn resolve_entry(&self, input: &str) -> Result<PathBuf> {
        let wanted = self.lexical(input)?;
        let (Some(parent), Some(name)) = (wanted.parent(), wanted.file_name()) else {
            bail!("A whole drive can't be moved or deleted");
        };
        let candidate = canonical_existing(parent)?.join(name);
        // Windows also accepts short names such as DOCUME~1, so check what the name really means.
        let real = match std::fs::symlink_metadata(&candidate) {
            Ok(meta) if !meta.file_type().is_symlink() => {
                dunce::canonicalize(&candidate).with_context(|| format!("can't access {}", candidate.display()))?
            }
            _ => candidate,
        };
        self.check_reach(&real, input)?;
        Ok(real)
    }

    fn check_reach(&self, real: &Path, input: &str) -> Result<()> {
        let inside = self.is_inside_root(real);
        if self.scope == Scope::Folder && !inside {
            bail!(
                "\"{input}\" is outside the sandbox folder {}. Only paths inside it are allowed.",
                self.root.display()
            );
        }
        if !inside && is_network_path(real) {
            bail!("Network and device paths are not allowed");
        }
        if self.private.iter().any(|p| within(real, p)) {
            bail!("\"{input}\" holds private app data and can't be accessed");
        }
        Ok(())
    }

    /// Refuse changes to system folders and to Opcoda's own state.
    pub fn check_write(&self, path: &Path) -> Result<()> {
        if self.locked.iter().any(|p| within(path, p)) {
            bail!("{} is protected and can't be changed", path.display());
        }
        Ok(())
    }

    /// Extra rules for moving and deleting: nothing that would take a protected place with it.
    pub fn check_remove(&self, path: &Path) -> Result<()> {
        self.check_write(path)?;
        if path.parent().is_none() {
            bail!("A whole drive can't be moved or deleted");
        }
        if within(&self.root, path) {
            bail!("The working folder itself (or a folder containing it) can't be moved or deleted");
        }
        if self.home.as_deref().is_some_and(|home| within(home, path)) {
            bail!("Your user folder can't be moved or deleted");
        }
        if self.locked.iter().any(|p| within(p, path)) {
            bail!(
                "{} contains protected items and can't be moved or deleted",
                path.display()
            );
        }
        Ok(())
    }

    /// Make an absolute path with `.` and `..` resolved, rejecting tricky names.
    fn lexical(&self, input: &str) -> Result<PathBuf> {
        let trimmed = input.trim().trim_matches('"');
        let trimmed = if trimmed.is_empty() { "." } else { trimmed };
        if trimmed.contains('\0') {
            bail!("The path contains an invalid character");
        }
        let expanded = match trimmed.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
                let home = self.home.clone().context("Your user folder could not be found")?;
                home.join(rest.trim_start_matches(['/', '\\']))
            }
            _ => PathBuf::from(trimmed),
        };
        let has_prefix = matches!(expanded.components().next(), Some(Component::Prefix(_)));
        if has_prefix && !expanded.has_root() {
            bail!("\"{input}\" is ambiguous. Use a full path such as C:\\folder\\file");
        }
        let joined = if expanded.is_absolute() {
            expanded
        } else {
            self.root.join(expanded)
        };

        let mut out = PathBuf::new();
        let mut depth = 0usize;
        for component in joined.components() {
            match component {
                Component::Prefix(_) | Component::RootDir => out.push(component.as_os_str()),
                Component::CurDir => {}
                Component::ParentDir => {
                    if depth == 0 {
                        bail!("\"{input}\" goes above the top of the drive");
                    }
                    out.pop();
                    depth -= 1;
                }
                Component::Normal(name) => {
                    check_name(&name.to_string_lossy(), input)?;
                    out.push(name);
                    depth += 1;
                }
            }
        }
        // Decide from the text alone before touching the disk: merely looking at a network
        // path contacts the server named in it.
        if !within(&out, &self.root) && !within(&out, &self.given) {
            if self.scope == Scope::Folder {
                bail!(
                    "\"{input}\" is outside the sandbox folder {}. Only paths inside it are allowed.",
                    self.root.display()
                );
            }
            if is_network_path(&out) {
                bail!("Network and device paths are not allowed");
            }
        }
        Ok(out)
    }
}

/// Is this a name Windows treats as a device, whatever its extension?
pub fn is_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let numbered = |p: &str| stem.len() == 4 && stem.starts_with(p) && stem.as_bytes()[3].is_ascii_digit();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || numbered("COM") || numbered("LPT")
}

/// Reject names Windows silently rewrites or treats as devices.
fn check_name(name: &str, input: &str) -> Result<()> {
    if cfg!(windows) {
        if name.contains([':', '*', '?', '<', '>', '|', '"']) || name.chars().any(|c| (c as u32) < 32) {
            bail!("\"{input}\" contains characters that aren't allowed in file names");
        }
        if name.ends_with('.') || name.ends_with(' ') {
            bail!("\"{input}\": file names can't end with a dot or a space");
        }
        if is_device_name(name) {
            bail!("\"{input}\" uses a reserved Windows device name");
        }
    }
    Ok(())
}

/// Canonicalize the longest part of `path` that exists, then re-append the rest.
fn canonical_existing(path: &Path) -> Result<PathBuf> {
    let mut existing = path;
    let mut rest = Vec::new();
    loop {
        match std::fs::symlink_metadata(existing) {
            Ok(_) => break,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let (Some(parent), Some(name)) = (existing.parent(), existing.file_name()) else {
                    bail!("{} was not found", path.display());
                };
                rest.push(name.to_os_string());
                existing = parent;
            }
            Err(e) => return Err(e).with_context(|| format!("can't access {}", existing.display())),
        }
    }
    let mut real = dunce::canonicalize(existing)
        .with_context(|| format!("{} is a broken link or can't be accessed", existing.display()))?;
    real.extend(rest.into_iter().rev());
    Ok(real)
}

fn is_network_path(path: &Path) -> bool {
    match path.components().next() {
        Some(Component::Prefix(p)) => !matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)),
        _ => false,
    }
}

/// Is `path` equal to or below `base`? Case is ignored on Windows.
fn within(path: &Path, base: &Path) -> bool {
    if cfg!(windows) {
        let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        lower(path).starts_with(lower(base))
    } else {
        path.starts_with(base)
    }
}
