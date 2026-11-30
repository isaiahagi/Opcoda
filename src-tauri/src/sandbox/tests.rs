use super::*;
use crate::dirs_app::AppDirs;
use crate::settings::Scope;
use std::path::Path;

struct Fixture {
    _temp: tempfile::TempDir,
    outside: std::path::PathBuf,
    app: AppDirs,
    sandbox: Sandbox,
    backups: Backups,
}

fn fixture(scope: Scope) -> Fixture {
    let temp = tempfile::tempdir().unwrap();
    let base = dunce::canonicalize(temp.path()).unwrap();
    let root = base.join("box");
    let outside = base.join("outside");
    let data = base.join("appdata");
    for d in [&root, &outside, &data] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(outside.join("secret.txt"), "secret").unwrap();
    std::fs::write(data.join("settings.json"), "{}").unwrap();
    let app = AppDirs {
        data: data.clone(),
        default_sandbox: root.clone(),
    };
    let sandbox = Sandbox::new(&root, scope, &app).unwrap();
    let backups = Backups::new(data.join("backups").join("chat"));
    Fixture {
        _temp: temp,
        outside,
        app,
        sandbox,
        backups,
    }
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn blocks_every_way_out_of_the_folder() {
    let f = fixture(Scope::Folder);
    let secret = f.outside.join("secret.txt").to_string_lossy().into_owned();
    for attempt in [
        "../outside/secret.txt",
        "a/b/../../../outside/secret.txt",
        &secret,
        "~/anything.txt",
        "../../../../../../../../../../windows",
    ] {
        assert!(f.sandbox.resolve(attempt).is_err(), "{attempt} escaped");
        assert!(f.sandbox.resolve_entry(attempt).is_err(), "{attempt} escaped via entry");
    }
    assert!(ops::write_file(&f.sandbox, &f.backups, "../outside/new.txt", "x").is_err());
    assert!(!f.outside.join("new.txt").exists());
}

#[cfg(windows)]
#[test]
fn rejects_windows_path_tricks() {
    let f = fixture(Scope::Folder);
    for attempt in [
        "file.txt:stream",
        "CON",
        "nul.txt",
        "COM1",
        "name. ",
        "folder./x",
        "C:relative",
        r"\\localhost\c$\x",
        r"\Windows\x",
    ] {
        assert!(f.sandbox.resolve(attempt).is_err(), "{attempt} was accepted");
    }
    assert!(f.sandbox.resolve("config.json").is_ok());
    assert!(f.sandbox.resolve("console/com10.txt").is_ok());
}

#[cfg(windows)]
#[test]
fn follows_junctions_before_checking() {
    let f = fixture(Scope::Folder);
    let link = f.sandbox.root().join("door");
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(&link)
        .arg(&f.outside)
        .output()
        .unwrap();
    assert!(status.status.success(), "could not create a junction");
    assert!(f.sandbox.resolve("door/secret.txt").is_err());
    assert!(f.sandbox.resolve("door").is_err());
    assert!(ops::write_file(&f.sandbox, &f.backups, "door/new.txt", "x").is_err());
    let found = ops::search_files(&f.sandbox, "secret", ".").unwrap().message;
    assert!(!found.contains("secret.txt"), "search followed the junction: {found}");
}

#[test]
fn computer_scope_reaches_out_but_protects_app_state() {
    let f = fixture(Scope::Computer);
    let secret = f.outside.join("secret.txt");
    assert!(f.sandbox.resolve(&secret.to_string_lossy()).is_ok());
    let settings = f.app.settings_file().to_string_lossy().into_owned();
    assert!(ops::write_file(&f.sandbox, &f.backups, &settings, "{\"x\":1}").is_err());
    assert!(ops::delete_path(&f.sandbox, &f.backups, &settings).is_err());
    // Deleting a parent of protected data is refused too.
    assert!(ops::delete_path(&f.sandbox, &f.backups, &f.app.data.to_string_lossy()).is_err());
    assert_eq!(text(&f.app.settings_file()), "{}");
    let profile = f.app.browser_profile().join("Cookies");
    assert!(f.sandbox.resolve(&profile.to_string_lossy()).is_err());
}

#[test]
fn never_removes_the_root_home_or_a_drive() {
    let f = fixture(Scope::Computer);
    let root = f.sandbox.root().to_string_lossy().into_owned();
    assert!(ops::delete_path(&f.sandbox, &f.backups, &root).is_err());
    assert!(ops::delete_path(&f.sandbox, &f.backups, ".").is_err());
    assert!(ops::delete_path(&f.sandbox, &f.backups, "..").is_err());
    if let Some(home) = dirs::home_dir() {
        assert!(ops::delete_path(&f.sandbox, &f.backups, &home.to_string_lossy()).is_err());
    }
    #[cfg(windows)]
    {
        assert!(ops::delete_path(&f.sandbox, &f.backups, r"C:\").is_err());
        assert!(ops::write_file(&f.sandbox, &f.backups, r"c:\windows\opcoda-test.txt", "x").is_err());
    }
}

#[test]
fn write_edit_move_and_undo() {
    let f = fixture(Scope::Folder);
    let root = f.sandbox.root().to_path_buf();
    let created = ops::write_file(&f.sandbox, &f.backups, "src/a.txt", "one\ntwo\n")
        .unwrap()
        .change
        .unwrap();
    assert_eq!(created.kind, ChangeKind::Create);

    let edited = ops::edit_file(&f.sandbox, &f.backups, "src/a.txt", "two", "2", false)
        .unwrap()
        .change
        .unwrap();
    assert_eq!((edited.added, edited.removed), (1, 1));
    assert_eq!(text(&root.join("src/a.txt")), "one\n2\n");

    let moved = ops::move_path(&f.sandbox, "src/a.txt", "b.txt")
        .unwrap()
        .change
        .unwrap();
    assert!(root.join("b.txt").exists());

    undo(&moved, &f.backups, &f.sandbox).unwrap();
    undo(&edited, &f.backups, &f.sandbox).unwrap();
    assert_eq!(text(&root.join("src/a.txt")), "one\ntwo\n");
}

#[test]
fn undo_refuses_to_overwrite_newer_edits() {
    let f = fixture(Scope::Folder);
    ops::write_file(&f.sandbox, &f.backups, "a.txt", "v1").unwrap();
    let change = ops::write_file(&f.sandbox, &f.backups, "a.txt", "v2")
        .unwrap()
        .change
        .unwrap();
    std::fs::write(f.sandbox.root().join("a.txt"), "mine").unwrap();
    assert!(undo(&change, &f.backups, &f.sandbox).is_err());
    assert_eq!(text(&f.sandbox.root().join("a.txt")), "mine");
}

#[test]
fn edits_respect_windows_line_endings_and_ambiguity() {
    let f = fixture(Scope::Folder);
    std::fs::write(f.sandbox.root().join("w.txt"), "a\r\nb\r\na\r\n").unwrap();
    assert!(ops::edit_file(&f.sandbox, &f.backups, "w.txt", "a", "z", false).is_err());
    ops::edit_file(&f.sandbox, &f.backups, "w.txt", "a\nb", "x\ny", false).unwrap();
    assert_eq!(text(&f.sandbox.root().join("w.txt")), "x\r\ny\r\na\r\n");
}

#[test]
fn move_never_overwrites() {
    let f = fixture(Scope::Folder);
    ops::write_file(&f.sandbox, &f.backups, "a.txt", "a").unwrap();
    ops::write_file(&f.sandbox, &f.backups, "b.txt", "b").unwrap();
    assert!(ops::move_path(&f.sandbox, "a.txt", "b.txt").is_err());
    assert_eq!(text(&f.sandbox.root().join("b.txt")), "b");
}

#[test]
fn delete_goes_away_and_can_be_restored() {
    let f = fixture(Scope::Folder);
    ops::write_file(&f.sandbox, &f.backups, "gone.txt", "keep me").unwrap();
    let change = ops::delete_path(&f.sandbox, &f.backups, "gone.txt")
        .unwrap()
        .change
        .unwrap();
    assert!(!f.sandbox.root().join("gone.txt").exists());
    undo(&change, &f.backups, &f.sandbox).unwrap();
    assert_eq!(text(&f.sandbox.root().join("gone.txt")), "keep me");
}

#[test]
fn reads_and_searches() {
    let f = fixture(Scope::Folder);
    ops::write_file(&f.sandbox, &f.backups, "notes/todo.md", "buy milk\nship Opcoda\n").unwrap();
    let found = ops::search_files(&f.sandbox, "opcoda", ".").unwrap().message;
    assert!(found.contains("notes/todo.md:2"), "{found}");
    let slice = ops::read_file(&f.sandbox, "notes/todo.md", Some(2), Some(1))
        .unwrap()
        .message;
    assert!(slice.contains("ship Opcoda") && !slice.contains("buy milk"));
    std::fs::write(f.sandbox.root().join("bin.dat"), [0u8, 1, 2]).unwrap();
    assert!(ops::read_file(&f.sandbox, "bin.dat", None, None).is_err());
}

#[cfg(windows)]
#[test]
fn network_and_device_paths_are_refused_without_contacting_them() {
    for scope in [Scope::Folder, Scope::Computer] {
        let f = fixture(scope);
        let began = std::time::Instant::now();
        for attempt in [
            r"\\secret-data.invalid\share\x",
            r"//secret-data.invalid/share/x",
            r"\\?\UNC\secret-data.invalid\share\x",
            r"\\.\pipe\opcoda-test",
        ] {
            assert!(f.sandbox.resolve(attempt).is_err(), "{attempt} was accepted");
            assert!(f.sandbox.resolve_entry(attempt).is_err(), "{attempt} was accepted");
        }
        // Looking up an unknown server takes seconds; refusing by name does not.
        assert!(
            began.elapsed() < std::time::Duration::from_millis(500),
            "{:?}",
            began.elapsed()
        );
    }
}

/// The 8.3 name Windows keeps for a path, when the drive creates them.
#[cfg(windows)]
fn short_name(path: &Path) -> Option<std::path::PathBuf> {
    let script = format!(
        "(New-Object -ComObject Scripting.FileSystemObject).Get{}('{}').ShortPath",
        if path.is_dir() { "Folder" } else { "File" },
        path.display()
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .ok()?;
    let short = std::path::PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    (short.file_name() != path.file_name() && short.exists()).then_some(short)
}

#[cfg(windows)]
#[test]
fn short_names_do_not_get_around_protection() {
    let f = fixture(Scope::Computer);
    let Some(short) = short_name(&f.app.settings_file()) else {
        eprintln!("this drive does not create short names");
        return;
    };
    let short = short.to_string_lossy().into_owned();
    assert!(
        ops::delete_path(&f.sandbox, &f.backups, &short).is_err(),
        "deleted via {short}"
    );
    assert!(
        ops::move_path(&f.sandbox, &short, "stolen.json").is_err(),
        "moved via {short}"
    );
    assert!(f.sandbox.resolve(&short).is_err());
    assert_eq!(text(&f.app.settings_file()), "{}");
}

#[test]
fn app_state_cannot_be_read() {
    let f = fixture(Scope::Computer);
    for path in [
        f.app.settings_file(),
        f.app.conversations().join("a.json"),
        f.app.backups().join("b"),
    ] {
        assert!(
            ops::read_file(&f.sandbox, &path.to_string_lossy(), None, None).is_err(),
            "{}",
            path.display()
        );
    }
}

#[test]
fn never_overwrites_what_it_cannot_back_up() {
    let f = fixture(Scope::Folder);
    let big = f.sandbox.root().join("big.bin");
    std::fs::write(&big, vec![b'x'; 11 * 1024 * 1024]).unwrap();
    assert!(ops::write_file(&f.sandbox, &f.backups, "big.bin", "small").is_err());
    assert_eq!(std::fs::metadata(&big).unwrap().len(), 11 * 1024 * 1024);
}

#[cfg(windows)]
#[test]
fn renames_that_only_change_capitals_work() {
    let f = fixture(Scope::Folder);
    ops::write_file(&f.sandbox, &f.backups, "readme.txt", "x").unwrap();
    ops::move_path(&f.sandbox, "readme.txt", "ReadMe.txt").unwrap();
    let names: Vec<String> = ops::entries(&f.sandbox, ".")
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(names, ["ReadMe.txt"]);
}
