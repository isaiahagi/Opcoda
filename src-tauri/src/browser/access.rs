//! What the model's browser may visit and read during one action.

use crate::sandbox::Sandbox;
use std::collections::HashSet;
use std::path::PathBuf;
use url::Url;

#[derive(Debug, Clone, Default)]
pub struct Access {
    /// The chat that is acting.
    pub chat: String,
    /// Full access, or the user is at the controls: any website.
    pub open: bool,
    /// Approved websites, written as `host` or `host:port`.
    pub sites: HashSet<String>,
    /// Files outside the working folder may be read.
    pub any_file: bool,
    /// One file outside the working folder that was just approved.
    pub file: Option<PathBuf>,
}

impl Access {
    /// May a page be loaded from this address?
    pub fn allows_page(&self, address: &str) -> bool {
        if self.open {
            return true;
        }
        let Ok(url) = Url::parse(address) else { return false };
        if !matches!(url.scheme(), "http" | "https") {
            // Pages made of data in the address never leave the computer.
            return matches!(url.scheme(), "about" | "data" | "blob");
        }
        let Some(site) = site_of(&url) else { return false };
        is_search_engine(&site) || self.sites.iter().any(|approved| same_site(&site, approved))
    }
}

/// How a website is named in approvals. The port matters: it can be a different program.
pub fn site_of(url: &Url) -> Option<String> {
    let host = url.host_str().filter(|h| !h.is_empty())?.to_ascii_lowercase();
    Some(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host,
    })
}

/// Approving a site covers its `www.` form and its subdomains, but nothing else.
pub fn same_site(site: &str, approved: &str) -> bool {
    let bare = |s: &str| s.strip_prefix("www.").unwrap_or(s).to_string();
    let (site, approved) = (bare(site), bare(approved));
    site == approved || site.ends_with(&format!(".{approved}"))
}

pub fn is_search_engine(site: &str) -> bool {
    ["duckduckgo.com", "www.bing.com", "www.google.com", "search.brave.com"]
        .iter()
        .any(|engine| same_site(site, engine))
}

/// Schemes and places the browser can be pointed at at all.
pub fn url_openable(url: &str, sandbox: Option<&Sandbox>) -> bool {
    if url == "about:blank" || url.starts_with("chrome-error://") {
        return true;
    }
    let Ok(parsed) = Url::parse(url) else { return false };
    match parsed.scheme() {
        "http" | "https" => true,
        "file" => local_file(&parsed, sandbox).is_some(),
        _ => false,
    }
}

/// The real file behind a `file:` address, if the sandbox can reach it.
pub fn local_file(url: &Url, sandbox: Option<&Sandbox>) -> Option<PathBuf> {
    if url.scheme() != "file" || url.host_str().is_some_and(|h| !h.is_empty()) {
        return None;
    }
    let path = url.to_file_path().ok()?;
    sandbox?.resolve(&path.to_string_lossy()).ok()
}

/// May the model read what is on the page now?
pub fn may_read(url: &str, sandbox: Option<&Sandbox>, access: &Access, remembered: Option<&(String, PathBuf)>) -> bool {
    if !url_openable(url, sandbox) {
        return false;
    }
    let Ok(parsed) = Url::parse(url) else { return true };
    if parsed.scheme() != "file" {
        return true;
    }
    let Some(file) = local_file(&parsed, sandbox) else {
        return false;
    };
    sandbox.is_some_and(|s| s.is_inside_root(&file))
        || access.open
        || access.any_file
        || access.file.as_ref() == Some(&file)
        || remembered.is_some_and(|(chat, approved)| *chat == access.chat && *approved == file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dirs_app::AppDirs;
    use crate::settings::Scope;

    fn access(sites: &[&str]) -> Access {
        Access {
            sites: sites.iter().map(|s| s.to_string()).collect(),
            ..Access::default()
        }
    }

    #[test]
    fn only_approved_sites_load() {
        let a = access(&["www.example.com", "localhost:3000"]);
        for ok in [
            "https://example.com/x",
            "https://docs.example.com",
            "http://localhost:3000/",
            "https://duckduckgo.com/?q=a",
            "https://html.duckduckgo.com/html",
            "data:text/html,x",
        ] {
            assert!(a.allows_page(ok), "{ok}");
        }
        for bad in [
            "https://evil.example/?d=secret",
            "https://example.com.evil.net/",
            "https://notexample.com/",
            "http://localhost:11434/",
            "https://example.com:8443/",
            "https://google.com.evil.net/",
            "file:///C:/x",
        ] {
            assert!(!a.allows_page(bad), "{bad}");
        }
        assert!(Access {
            open: true,
            ..Access::default()
        }
        .allows_page("https://anywhere.net"));
    }

    #[test]
    fn files_outside_the_folder_need_permission() {
        let temp = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(temp.path()).unwrap();
        let root = base.join("box");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("in.html"), "x").unwrap();
        std::fs::write(base.join("out.txt"), "x").unwrap();
        let app = AppDirs {
            data: base.join("data"),
            default_sandbox: root.clone(),
        };
        let computer = Sandbox::new(&root, Scope::Computer, &app).unwrap();
        let folder = Sandbox::new(&root, Scope::Folder, &app).unwrap();
        let inside = Url::from_file_path(root.join("in.html")).unwrap().to_string();
        let outside = Url::from_file_path(base.join("out.txt")).unwrap().to_string();
        let none = Access {
            chat: "a".into(),
            ..Access::default()
        };

        assert!(may_read(&inside, Some(&computer), &none, None));
        assert!(!may_read(&outside, Some(&computer), &none, None));
        assert!(!may_read(
            &outside,
            Some(&folder),
            &Access {
                open: true,
                ..none.clone()
            },
            None
        ));
        assert!(may_read(
            &outside,
            Some(&computer),
            &Access {
                any_file: true,
                ..none.clone()
            },
            None
        ));
        let approved = ("a".to_string(), base.join("out.txt"));
        assert!(may_read(&outside, Some(&computer), &none, Some(&approved)));
        let other_chat = Access {
            chat: "b".into(),
            ..Access::default()
        };
        assert!(!may_read(&outside, Some(&computer), &other_chat, Some(&approved)));
        assert!(!may_read("file://server/share/a", Some(&computer), &none, None));
    }
}
