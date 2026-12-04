use std::process::Command;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use serde::Deserialize;

pub const REFRESH: Duration = Duration::from_secs(60);

#[derive(Clone, Debug)]
pub struct Pull {
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub draft: bool,
}

#[derive(Deserialize)]
struct RawRepo {
    name: String,
}

#[derive(Deserialize)]
struct RawPull {
    number: u64,
    title: String,
    url: String,
    repository: RawRepo,
    #[serde(rename = "isDraft", default)]
    is_draft: bool,
}

fn gh_binary() -> String {
    std::env::var("DIFFNOTE_GH").unwrap_or_else(|_| "gh".to_string())
}

pub fn fetch() -> Result<Vec<Pull>, String> {
    let output = Command::new(gh_binary())
        .args([
            "search",
            "prs",
            "--author",
            "@me",
            "--state",
            "open",
            "--limit",
            "100",
            "--sort",
            "updated",
            "--order",
            "desc",
            "--json",
            "number,title,url,repository,isDraft",
        ])
        .output()
        .map_err(|error| format!("gh unavailable: {}", error))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if message.is_empty() {
            "gh search prs failed".to_string()
        } else {
            message
        });
    }
    let raw: Vec<RawPull> =
        serde_json::from_slice(&output.stdout).map_err(|error| format!("gh json: {}", error))?;
    Ok(raw
        .into_iter()
        .map(|pull| Pull {
            repo: pull.repository.name,
            number: pull.number,
            title: pull.title.split_whitespace().collect::<Vec<_>>().join(" "),
            url: pull.url,
            draft: pull.is_draft,
        })
        .collect())
}

pub fn open(url: &str) -> Result<(), String> {
    let program = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    Command::new(program)
        .arg(url)
        .status()
        .map(|_| ())
        .map_err(|error| format!("{}: {}", program, error))
}

#[derive(Default)]
pub struct Fetcher {
    receiver: Option<Receiver<Result<Vec<Pull>, String>>>,
    started: Option<Instant>,
}

impl Fetcher {
    pub fn loading(&self) -> bool {
        self.receiver.is_some()
    }

    pub fn due(&self) -> bool {
        self.receiver.is_none()
            && self
                .started
                .map_or(true, |started| started.elapsed() >= REFRESH)
    }

    pub fn start(&mut self) {
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        self.started = Some(Instant::now());
        std::thread::spawn(move || {
            let result = fetch();
            let _ = sender.send(result);
        });
    }

    pub fn force(&mut self) {
        self.started = None;
    }

    pub fn poll(&mut self) -> Option<Result<Vec<Pull>, String>> {
        let receiver = self.receiver.as_ref()?;
        match receiver.try_recv() {
            Ok(result) => {
                self.receiver = None;
                Some(result)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.receiver = None;
                Some(Err("gh fetch cancelled".to_string()))
            }
        }
    }
}
