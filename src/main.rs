mod app;
mod app_gitops;
mod app_review;
mod comments;
mod config;
mod diff;
mod export;
mod git;
mod highlight;
mod session;
mod state;
mod theme;
mod transport;
mod ui;
mod ui_overlay;
mod upgrade;

use anyhow::Result;
use crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyEventKind,
    KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use crossterm::execute;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn main() -> Result<()> {
    git::install_tool_path();
    let mut repo =
        PathBuf::from(std::env::var("DIFFNOTE_REPO").unwrap_or_else(|_| ".".to_string()));
    let mut session: Option<String> = None;
    let mut block: Option<String> = None;
    let args: Vec<String> = std::env::args().skip(1).collect();
    if wants_version(&args) {
        println!("diffnote {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if wants_help(&args) {
        print_usage();
        return Ok(());
    }
    let mut pager = false;
    let mut wait = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--repo" if index + 1 < args.len() => {
                repo = PathBuf::from(&args[index + 1]);
                index += 2;
            }
            "--session" if index + 1 < args.len() => {
                session = Some(args[index + 1].clone());
                index += 2;
            }
            "--block" if index + 1 < args.len() => {
                block = Some(args[index + 1].clone());
                index += 2;
            }
            "--wait" => {
                wait = true;
                index += 1;
            }
            "-" | "--stdin" => {
                pager = true;
                index += 1;
            }
            _ => index += 1,
        }
    }
    if let Some(command) = args.first() {
        if command == "upgrade" {
            return upgrade::run(&args[1..]);
        }
        if command == "resolve" {
            return cli_resolve(&repo, &args[1..]);
        }
        if command == "check" {
            return cli_check(&repo);
        }
        if command == "export" {
            return cli_export(&repo, &args[1..]);
        }
        if command == "review" && !args.iter().any(|arg| arg == "--wait") {
            return cli_review(&repo, &args[1..]);
        }
    }
    upgrade::spawn_check();
    let mut terminal = ratatui::init();
    let previous_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = crossterm::execute!(std::io::stdout(), crossterm::event::DisableMouseCapture);
        previous_hook(info);
    }));
    execute!(std::io::stdout(), EnableBracketedPaste)?;
    let _ = execute!(
        std::io::stdout(),
        PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
    );
    let result = run(&mut terminal, &repo, session, block, pager, wait);
    let _ = execute!(std::io::stdout(), PopKeyboardEnhancementFlags);
    let _ = execute!(std::io::stdout(), DisableBracketedPaste);
    ratatui::restore();
    match result? {
        Some(payload) => {
            use std::io::Write;
            print!("{}", payload);
            let _ = std::io::stdout().flush();
        }
        None => {}
    }
    upgrade::nudge();
    Ok(())
}

fn repo_root(repo: &Path) -> PathBuf {
    git::root_in(repo).unwrap_or_else(|_| repo.to_path_buf())
}

fn cli_resolve(repo: &Path, rest: &[String]) -> Result<()> {
    use std::io::Write;
    let root = repo_root(repo);
    let Some(id) = rest.iter().find_map(|arg| arg.parse::<u64>().ok()) else {
        eprintln!("usage: diffnote resolve <id> [--note text]");
        std::process::exit(2);
    };
    let note = rest
        .iter()
        .position(|arg| arg == "--note")
        .and_then(|index| rest.get(index + 1).cloned());
    let mut store = comments::CommentStore::load(&root);
    if !store.resolve(id, note) {
        eprintln!("no comment with id {}", id);
        std::process::exit(1);
    }
    store.save(&root)?;
    println!("resolved comment {}", id);
    let _ = std::io::stdout().flush();
    Ok(())
}

fn cli_check(repo: &Path) -> Result<()> {
    use std::io::Write;
    let root = repo_root(repo);
    let store = comments::CommentStore::load(&root);
    let open = store.unresolved();
    for comment in &open {
        println!(
            "#{} {}:{} {}",
            comment.id,
            comment.path,
            comment.label(),
            comment.text.lines().next().unwrap_or_default()
        );
    }
    let _ = std::io::stdout().flush();
    if open.is_empty() {
        println!("no open review comments");
        return Ok(());
    }
    eprintln!("{} open review comment(s)", open.len());
    std::process::exit(1);
}

fn run(
    terminal: &mut ratatui::DefaultTerminal,
    repo: &Path,
    session: Option<String>,
    block: Option<String>,
    pager: bool,
    wait: bool,
) -> Result<Option<String>> {
    let mut app = if pager {
        let mut raw = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut raw)?;
        let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        app::App::new_pager(&root, raw)?
    } else {
        app::App::new(repo, session, block)?
    };
    app.wait_send = wait;
    if wait {
        app.status = "waiting for your review: press s to send, then diffnote exits".to_string();
    }
    crossterm::execute!(std::io::stdout(), crossterm::event::EnableMouseCapture)?;
    while !app.should_quit {
        app.poll_editor();
        app.poll_tree();
        app.poll_blame();
        app.poll_watch();
        app.poll_generate();
        terminal.draw(|frame| ui::draw(frame, &app))?;
        if app.mode == app::Mode::Loading {
            app.execute_pending();
            std::thread::sleep(Duration::from_millis(16));
            continue;
        }
        if event::poll(Duration::from_millis(250))? {
            match event::read()? {
                Event::Mouse(mouse) => app.handle_mouse(mouse),
                Event::Key(key) => {
                    if key.kind == KeyEventKind::Press || key.kind == KeyEventKind::Repeat {
                        app.handle_key(key);
                        app.save_draft();
                    }
                }
                Event::Paste(text) => app.handle_paste(text),
                _ => {}
            }
        }
    }
    app.save_session();
    crossterm::execute!(std::io::stdout(), crossterm::event::DisableMouseCapture)?;
    Ok(app.sent_payload.clone())
}

fn cli_review(repo: &Path, rest: &[String]) -> Result<()> {
    use std::io::Write;
    let root = repo_root(repo);
    let action = match rest.first().map(String::as_str) {
        Some(arg) if !arg.starts_with("--") => arg,
        _ => "list",
    };
    let json = rest.iter().any(|arg| arg == "--json");
    let mut store = comments::CommentStore::load(&root);
    match action {
        "list" => {
            let open = store.unresolved();
            if json {
                println!(
                    "{}",
                    comments::CommentStore::payload_json(&open).unwrap_or_else(|| "[]".to_string())
                );
            } else {
                for comment in &open {
                    println!(
                        "#{} [{}] {}:{} {}",
                        comment.id,
                        comment.kind.tag(),
                        comment.path,
                        comment.label(),
                        comment.text.lines().next().unwrap_or_default()
                    );
                    for reply in &comment.replies {
                        println!("   reply: {}", reply);
                    }
                }
                if open.is_empty() {
                    println!("no open review comments");
                }
            }
            let _ = std::io::stdout().flush();
            Ok(())
        }
        "add" => cli_review_add(&root, &mut store, &rest[1..]),
        "reply" => {
            let Some(id) = rest.get(1).and_then(|raw| raw.parse::<u64>().ok()) else {
                eprintln!("usage: diffnote review reply <id> <text>");
                std::process::exit(2);
            };
            let text = rest[2..].join(" ");
            if text.trim().is_empty() {
                eprintln!("reply text is empty");
                std::process::exit(2);
            }
            if !store.reply(id, text.trim().to_string()) {
                eprintln!("no comment with id {}", id);
                std::process::exit(1);
            }
            store.save(&root)?;
            println!("replied to comment {}", id);
            Ok(())
        }
        "wontfix" | "close" => {
            let Some(id) = rest.get(1).and_then(|raw| raw.parse::<u64>().ok()) else {
                eprintln!("usage: diffnote review wontfix <id> [text]");
                std::process::exit(2);
            };
            let note = rest[2..].join(" ");
            let note = if note.trim().is_empty() {
                "wontfix".to_string()
            } else {
                format!("wontfix: {}", note.trim())
            };
            if !store.resolve(id, Some(note)) {
                eprintln!("no comment with id {}", id);
                std::process::exit(1);
            }
            store.save(&root)?;
            println!("closed comment {}", id);
            Ok(())
        }
        other => {
            eprintln!("unknown review action {}: use list, reply, wontfix", other);
            std::process::exit(2);
        }
    }
}

fn cli_review_add(root: &Path, store: &mut comments::CommentStore, rest: &[String]) -> Result<()> {
    let mut kind = comments::Kind::Note;
    let mut positional: Vec<&str> = Vec::new();
    let mut index = 0;
    while index < rest.len() {
        match rest[index].as_str() {
            "--kind" => {
                let raw = rest.get(index + 1).map(String::as_str).unwrap_or_default();
                let Some(parsed) = parse_kind(raw) else {
                    eprintln!("unknown kind {}: use note, nit, issue, question", raw);
                    std::process::exit(2);
                };
                kind = parsed;
                index += 2;
            }
            other => {
                positional.push(other);
                index += 1;
            }
        }
    }
    let Some(target) = positional.first() else {
        eprintln!(
            "usage: diffnote review add <path>:<line> <text> [--kind note|nit|issue|question]"
        );
        std::process::exit(2);
    };
    let text = positional[1..].join(" ");
    if text.trim().is_empty() {
        eprintln!("comment text is empty");
        std::process::exit(2);
    }
    let (path, line_no) = split_target(target);
    let snapshot = git::snapshot(root)?;
    let Some(entry) = pick_entry(&snapshot.files, &path) else {
        eprintln!("{} is not in the working tree diff", path);
        std::process::exit(1);
    };
    let raw = git::diff_text(root, &entry.path, entry.section, 3, "")?;
    let doc = diff::parse(&raw, &entry.path);
    let found = (line_no != 0).then(|| {
        doc.lines.iter().find(|line| {
            line.kind != diff::LineKind::Header
                && line.kind != diff::LineKind::Hunk
                && line.new_no.or(line.old_no) == Some(line_no)
        })
    });
    let found = match found {
        Some(Some(line)) => Some(line),
        None => None,
        Some(None) => {
            eprintln!("{}:{} is not a changed line in this diff", entry.path, line_no);
            std::process::exit(1);
        }
    };
    store.add(
        comments::Draft {
            path: entry.path.clone(),
            section: entry.section,
            side: if found.is_some_and(|line| line.kind == diff::LineKind::Remove) {
                comments::Side::Left
            } else {
                comments::Side::Right
            },
            line_no: found.map_or(0, |line| line.new_no.or(line.old_no).unwrap_or(line_no)),
            end_line: None,
            line_text: found.map(|line| line.text.clone()).unwrap_or_default(),
            code: found.map(|line| vec![line.text.clone()]).unwrap_or_default(),
            content_hash: git::content_hash(root, &entry.path, entry.section),
            kind,
        },
        text.trim().to_string(),
    );
    store.save(root)?;
    if let Some(comment) = store.items.last() {
        println!(
            "added comment #{} on {}:{}",
            comment.id,
            comment.path,
            comment.label()
        );
    }
    Ok(())
}

fn pick_entry<'a>(files: &'a [git::FileEntry], path: &str) -> Option<&'a git::FileEntry> {
    let matches: Vec<&git::FileEntry> = files.iter().filter(|entry| entry.path == path).collect();
    matches
        .iter()
        .find(|entry| entry.section == git::Section::Unstaged)
        .or_else(|| matches.first())
        .copied()
}

fn split_target(target: &str) -> (String, usize) {
    if let Some((path, line)) = target.rsplit_once(':')
        && let Ok(number) = line.parse::<usize>()
    {
        return (path.to_string(), number);
    }
    (target.to_string(), 0)
}

fn parse_kind(raw: &str) -> Option<comments::Kind> {
    match raw {
        "note" => Some(comments::Kind::Note),
        "nit" => Some(comments::Kind::Nit),
        "issue" => Some(comments::Kind::Issue),
        "question" => Some(comments::Kind::Question),
        _ => None,
    }
}

fn cli_export(repo: &Path, rest: &[String]) -> Result<()> {
    let root = repo_root(repo);
    let scope = rest
        .iter()
        .position(|arg| arg == "--scope")
        .and_then(|index| rest.get(index + 1))
        .map(String::as_str)
        .unwrap_or("branch")
        .to_string();
    if rest.iter().any(|arg| arg == "--json") {
        println!("{}", export::json(&root, &scope)?);
        return Ok(());
    }
    let html = export::html(&root, &scope)?;
    let dir = root.join(".diffnote");
    std::fs::create_dir_all(&dir)?;
    git::ensure_excluded(&root);
    let path = dir.join("review.html");
    std::fs::write(&path, html)?;
    println!("{}", path.display());
    Ok(())
}

fn wants_version(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--version" || arg == "-V")
}

fn wants_help(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--help" || arg == "-h")
}

fn print_usage() {
    println!(
        "diffnote {}\n\n\
Usage:\n  \
  diffnote                      review the current repo\n  \
  diffnote --repo PATH          review another repo\n  \
  diffnote - | --stdin          review a patch piped on stdin\n  \
  diffnote --wait               open the TUI, print the payload on send, exit\n\n\
Review comments (for agents):\n  \
  diffnote review [list] [--json]\n  \
  diffnote review add <path>:<line> <text> [--kind note|nit|issue|question]\n  \
  diffnote review reply <id> <text>\n  \
  diffnote review wontfix <id> [text]\n  \
  diffnote resolve <id> [--note TEXT]\n  \
  diffnote check                exit 1 while comments are open\n  \
  diffnote export [--json] [--scope branch|all]\n  \
  diffnote upgrade [--check]    update to the latest release\n\n\
Keys: press ? inside the TUI.\n\
Docs: https://github.com/galihhhp/diffnote",
        env!("CARGO_PKG_VERSION")
    );
}

#[cfg(test)]
mod cli_flag_tests {
    use super::*;

    #[test]
    fn version_and_help_flags_are_recognised() {
        assert!(wants_version(&["--version".to_string()]));
        assert!(wants_version(&["-V".to_string()]));
        assert!(!wants_version(&["review".to_string()]));
        assert!(!wants_version(&[]));
        assert!(wants_help(&["--help".to_string()]));
        assert!(wants_help(&["-h".to_string()]));
        assert!(!wants_help(&["list".to_string()]));
        assert!(!env!("CARGO_PKG_VERSION").is_empty());
    }

    #[test]
    fn targets_split_into_path_and_line() {
        assert_eq!(
            split_target("src/a.rs:12"),
            ("src/a.rs".to_string(), 12)
        );
        assert_eq!(split_target("src/a.rs"), ("src/a.rs".to_string(), 0));
        assert_eq!(split_target("dir/x:y.rs:3"), ("dir/x:y.rs".to_string(), 3));
        assert_eq!(split_target("a.rs:not"), ("a.rs:not".to_string(), 0));
        assert_eq!(parse_kind("issue"), Some(comments::Kind::Issue));
        assert_eq!(parse_kind("nope"), None);
    }

    #[test]
    fn review_add_anchors_a_line_in_a_real_repo() {
        let repo = std::env::temp_dir().join(format!("diffnote-add-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&repo);
        std::fs::create_dir_all(&repo).unwrap();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .current_dir(&repo)
                .args(args)
                .status()
                .unwrap();
        };
        git(&["init", "-q"]);
        git(&["config", "user.email", "t@example.com"]);
        git(&["config", "user.name", "t"]);
        std::fs::write(repo.join("a.txt"), "one\n").unwrap();
        git(&["add", "a.txt"]);
        git(&["commit", "-qm", "init"]);
        std::fs::write(repo.join("a.txt"), "one\ntwo\n").unwrap();
        let mut store = comments::CommentStore::load(&repo);
        let args: Vec<String> = ["a.txt:2", "make", "this", "two", "--kind", "issue"]
            .into_iter()
            .map(String::from)
            .collect();
        cli_review_add(&repo, &mut store, &args).unwrap();
        let saved = comments::CommentStore::load(&repo);
        assert_eq!(saved.items.len(), 1);
        assert_eq!(saved.items[0].line_no, 2);
        assert_eq!(saved.items[0].line_text, "two");
        assert_eq!(saved.items[0].kind, comments::Kind::Issue);
        assert_eq!(saved.items[0].text, "make this two");
        assert_eq!(saved.version, state::VERSION as u32);
        let _ = std::fs::remove_dir_all(&repo);
    }
}
