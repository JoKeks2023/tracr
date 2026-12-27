//! Where a running session lives, and how to bring that terminal tab to the
//! front (T-0060). The process id comes from Claude Code's registry; its
//! controlling terminal (`ttys004`) and the app above it come from one `ps`.
//! Nothing is typed into a terminal and nothing is read from it: the scripts
//! below compare the name of the tty and select the tab.

use std::collections::HashMap;
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Serialize;

/// The terminal apps whose tabs can be found by their tty.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TerminalApp {
    Terminal,
    Iterm2,
    Ghostty,
}

/// The tab of one process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub app: TerminalApp,
    /// As the terminal apps name it: `/dev/ttys004`.
    pub tty: String,
}

/// What came of a jump.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Jump {
    Done,
    /// The session ended, or its tab is not one tracr can find (tmux, an editor, ssh).
    NotFound,
    /// macOS does not let tracr control the terminal app (Privacy & Security › Automation).
    NotAllowed,
}

#[derive(Debug, Clone)]
struct Process {
    parent: i64,
    tty: Option<String>,
    program: String,
}

/// The running processes at one moment.
#[derive(Debug, Clone, Default)]
pub struct Processes(HashMap<i64, Process>);

impl Processes {
    pub fn now() -> Self {
        Command::new("ps")
            .args(["-axww", "-o", "pid=,ppid=,tty=,comm="])
            .output()
            .map(|o| Self::parse(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default()
    }

    /// Lines of `pid ppid tty program`. The program is last because its path can contain spaces.
    pub fn parse(text: &str) -> Self {
        fn word(s: &str) -> Option<(&str, &str)> {
            let s = s.trim_start();
            let end = s.find(char::is_whitespace)?;
            Some((&s[..end], &s[end..]))
        }
        Self(
            text.lines()
                .filter_map(|line| {
                    let (pid, rest) = word(line)?;
                    let (parent, rest) = word(rest)?;
                    let (tty, program) = word(rest)?;
                    Some((
                        pid.parse().ok()?,
                        Process {
                            parent: parent.parse().ok()?,
                            // `??` (macOS) and `?` (Linux): no controlling terminal.
                            tty: (!tty.starts_with('?')).then(|| tty.to_owned()),
                            program: program.trim().to_owned(),
                        },
                    ))
                })
                .collect(),
        )
    }

    pub fn alive(&self, pid: i64) -> bool {
        self.0.contains_key(&pid)
    }

    /// The tab a process runs in. `None` without a tty, or when no known terminal app is above it.
    pub fn place(&self, pid: i64) -> Option<Place> {
        let tty = self.0.get(&pid)?.tty.as_ref()?;
        let mut at = pid;
        // The chain is short (shell, login, app); the limit guards against a loop in a torn table.
        for _ in 0..32 {
            let p = self.0.get(&at)?;
            if let Some(app) = app_of(&p.program) {
                return Some(Place {
                    app,
                    tty: format!("/dev/{tty}"),
                });
            }
            at = p.parent;
        }
        None
    }
}

fn app_of(program: &str) -> Option<TerminalApp> {
    if program.contains("/Terminal.app/Contents/MacOS/") {
        Some(TerminalApp::Terminal)
    } else if program.contains("/iTerm.app/Contents/MacOS/")
        // iTerm2 keeps its shells under a server of its own, so that they survive a restart of the app.
        || program
            .rsplit('/')
            .next()
            .is_some_and(|n| n.starts_with("iTermServer"))
    {
        Some(TerminalApp::Iterm2)
    } else if program.contains("/Ghostty.app/Contents/MacOS/") {
        Some(TerminalApp::Ghostty)
    } else {
        None
    }
}

/// The script gets the tty as an argument, never as part of its text.
fn script(app: TerminalApp) -> &'static str {
    match app {
        TerminalApp::Terminal => {
            r#"on run argv
  set wanted to item 1 of argv
  tell application id "com.apple.Terminal"
    repeat with w in windows
      try
        repeat with t in tabs of w
          if tty of t is wanted then
            set selected of t to true
            if miniaturized of w then set miniaturized of w to false
            set index of w to 1
            activate
            return "done"
          end if
        end repeat
      end try
    end repeat
  end tell
  return "missing"
end run"#
        }
        TerminalApp::Iterm2 => {
            r#"on run argv
  set wanted to item 1 of argv
  tell application id "com.googlecode.iterm2"
    repeat with w in windows
      repeat with t in tabs of w
        repeat with s in sessions of t
          if tty of s is wanted then
            tell w to select
            tell t to select
            tell s to select
            activate
            return "done"
          end if
        end repeat
      end repeat
    end repeat
  end tell
  return "missing"
end run"#
        }
        TerminalApp::Ghostty => {
            r#"on run argv
  set wanted to item 1 of argv
  tell application id "com.mitchellh.ghostty"
    repeat with t in terminals
      if tty of t is wanted then
        focus t
        activate
        return "done"
      end if
    end repeat
  end tell
  return "missing"
end run"#
        }
    }
}

/// Reads the answer of `osascript`. -1743 is "not authorised to send Apple events".
fn outcome(success: bool, stdout: &str, stderr: &str) -> Result<Jump> {
    match (success, stdout.trim()) {
        (true, "done") => Ok(Jump::Done),
        (true, _) => Ok(Jump::NotFound),
        (false, _) if stderr.contains("(-1743)") => Ok(Jump::NotAllowed),
        (false, _) => bail!("the terminal app did not answer: {}", stderr.trim()),
    }
}

/// Brings a tab to the front. The first time macOS asks the user, and this waits for the answer.
pub fn show(place: &Place) -> Result<Jump> {
    let o = Command::new("/usr/bin/osascript")
        .args(["-e", script(place.app), &place.tty])
        .output()
        .context("osascript could not be started")?;
    outcome(
        o.status.success(),
        &String::from_utf8_lossy(&o.stdout),
        &String::from_utf8_lossy(&o.stderr),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "
    1     0 ??       /sbin/launchd
  500     1 ??       /System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal
  501   500 ttys004  login
  502   501 ttys004  -zsh
  503   502 ttys004  claude
  600     1 ??       /Users/x/Library/Application Support/iTerm2/iTermServer-3.5.0
  601   600 ttys010  -zsh
  602   601 ttys010  claude
  700     1 ??       /Applications/Ghostty.app/Contents/MacOS/ghostty
  701   700 ttys011  claude
  800     1 ??       /Applications/Visual Studio Code.app/Contents/MacOS/Code
  801   800 ttys012  claude
  900     1 ??       tmux
  901   900 ttys013  claude
  950   502 ??       claude
  960   961 ttys014  claude
  961   960 ttys014  -zsh
";

    #[test]
    fn a_session_is_placed_by_its_tty_and_the_terminal_app_above_it() {
        let p = Processes::parse(TABLE);
        let at = |pid| p.place(pid).map(|x| (x.app, x.tty));
        assert_eq!(
            at(503),
            Some((TerminalApp::Terminal, "/dev/ttys004".into()))
        );
        assert_eq!(at(602), Some((TerminalApp::Iterm2, "/dev/ttys010".into())));
        assert_eq!(at(701), Some((TerminalApp::Ghostty, "/dev/ttys011".into())));
        assert_eq!(at(801), None, "an editor's terminal cannot be selected");
        assert_eq!(at(901), None, "tmux: the tab shows another tty");
        assert_eq!(at(950), None, "no controlling terminal");
        assert_eq!(at(960), None, "a loop ends");
        assert_eq!(at(12345), None);
        assert!(p.alive(503) && !p.alive(12345));
    }

    #[test]
    fn this_process_is_in_the_real_table() {
        assert!(Processes::now().alive(i64::from(std::process::id())));
    }

    #[test]
    fn the_answer_of_osascript_is_told_apart() {
        assert_eq!(outcome(true, "done\n", "").unwrap(), Jump::Done);
        assert_eq!(outcome(true, "missing\n", "").unwrap(), Jump::NotFound);
        let refused = "execution error: Not authorised to send Apple events to Terminal. (-1743)";
        assert_eq!(outcome(false, "", refused).unwrap(), Jump::NotAllowed);
        assert!(outcome(false, "", "execution error: timed out (-1712)").is_err());
    }
}
