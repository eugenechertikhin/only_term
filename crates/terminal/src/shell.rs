//! Метка в конце приглашения позволяет читать результат работы shell из сетки.
use super::{Session, Shell};
use alacritty_terminal::{
    index::{Column, Point},
    term::{TermMode, cell::Flags},
    tty,
};
use std::{path::PathBuf, sync::atomic::Ordering};

pub(super) const MARKER: &str = "oterm-prompt:";

impl Shell {
    pub(super) fn integrate(self, options: &mut tty::Options) {
        match self {
            #[cfg(unix)]
            Self::Bash => {
                // Bash 3.2 на macOS тоже поддерживает PROMPT_COMMAND.
                let mut hook = std::env::var("PROMPT_COMMAND").unwrap_or_default();
                hook.push_str(include_str!("prompt.bash"));
                options.env.insert("PROMPT_COMMAND".into(), hook);
            }
            #[cfg(unix)]
            Self::Zsh => {
                let prompt = std::env::var("PS1").unwrap_or_else(|_| "%m%# ".into());
                options
                    .env
                    .insert("PS1".into(), format!("{prompt}%{{\x1b]2;{MARKER}\x07%}}"));
            }
            #[cfg(windows)]
            Self::Cmd => {
                let prompt = std::env::var("PROMPT").unwrap_or_else(|_| "$P$G".into());
                options
                    .env
                    .insert("PROMPT".into(), format!("{prompt}$E]2;{MARKER}$P$E\\"));
            }
            #[cfg(windows)]
            Self::PowerShell => {
                let script = concat!(
                    "$global:otermPrompt = $function:prompt; ",
                    "function global:prompt { $p = & $global:otermPrompt; ",
                    "$p + [char]27 + ']2;oterm-prompt:' + $PWD.Path + [char]7 }"
                );
                options.shell = Some(tty::Shell::new(
                    self.program().into(),
                    vec!["-NoExit".into(), "-Command".into(), script.into()],
                ));
            }
        }
    }
}

pub(super) enum TitleEvent {
    Prompt,
    Text(String),
}

// Без интеграции принимаем только приглашение вида user@host:/path$ или user@host:~#.
fn remote_prompt(text: &str) -> bool {
    let Some(body) = text.strip_suffix(['$', '#']) else {
        return false;
    };
    let Some((login, path)) = body.split_once(':') else {
        return false;
    };
    let Some((user, host)) = login.split_once('@') else {
        return false;
    };
    let valid = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '.' | '_' | '-'))
    };
    valid(user)
        && valid(host)
        && (path.starts_with('/') || path == "~" || path.starts_with("~/"))
        && !path.contains("$ ")
        && !path.contains("# ")
}

impl Session {
    pub fn title(&mut self) -> &str {
        if self.events.title_dirty.swap(false, Ordering::AcqRel) {
            self.refresh_title();
        }
        if !self.osc_title.is_empty() {
            &self.osc_title
        } else if self.prompt.is_empty() {
            self.shell.program()
        } else {
            &self.prompt
        }
    }

    fn refresh_title(&mut self) {
        let term = self.term.lock();
        let event = self.events.title_event.lock().take();
        if term.mode().contains(TermMode::ALT_SCREEN) {
            return;
        }
        let marked = matches!(event, Some(TitleEvent::Prompt));
        if let Some(TitleEvent::Text(title)) = event {
            self.osc_title = title
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(256)
                .collect();
        }
        let end = term.grid().cursor.point;
        if end.column.0 == 0 {
            return;
        }
        // Не копируем строки обычного вывода при каждом обновлении сетки.
        if !marked {
            let row = &term.grid()[end.line];
            let mut col = end.column.0;
            while col > 0 && row[Column(col - 1)].c == ' ' {
                col -= 1;
            }
            if col == 0 || !matches!(row[Column(col - 1)].c, '$' | '#') {
                return;
            }
        }
        let mut start = end.line;
        while start.0 > 0
            && term.grid()[start - 1i32]
                .last()
                .is_some_and(|c| c.flags.contains(Flags::WRAPLINE))
        {
            start -= 1i32;
        }
        let text = term.bounds_to_string(
            Point::new(start, Column(0)),
            Point::new(end.line, end.column - 1usize),
        );
        drop(term);
        let text = text.trim();
        if marked || remote_prompt(text) {
            self.prompt = text.chars().take(256).collect();
            self.osc_title.clear();
        }
    }

    pub fn directory(&self) -> Option<PathBuf> {
        #[cfg(unix)]
        let current = directory_of(self.pid);
        #[cfg(windows)]
        let current = self.events.directory.lock().clone();
        current
            .or_else(|| self.initial_directory.clone())
            .filter(|p| p.is_dir())
            .or_else(std::env::home_dir)
    }

    pub fn set_visible(&self, visible: bool) {
        self.events.visible.store(visible, Ordering::Release);
    }
}

#[cfg(target_os = "linux")]
fn directory_of(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

#[cfg(target_os = "macos")]
fn directory_of(pid: u32) -> Option<PathBuf> {
    use std::{ffi::OsStr, mem::MaybeUninit, os::unix::ffi::OsStrExt};
    let mut info = MaybeUninit::<libc::proc_vnodepathinfo>::zeroed();
    let size = size_of::<libc::proc_vnodepathinfo>() as i32;
    // SAFETY: proc_pidinfo получает буфер нужного типа и его точный размер.
    let written = unsafe {
        libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if written != size {
        return None;
    }
    // SAFETY: ядро записало полную структуру, путь читаем в пределах массива.
    let path = unsafe { info.assume_init() }.pvi_cdir.vip_path;
    let bytes: Vec<_> = path
        .into_iter()
        .flatten()
        .take_while(|b| *b != 0)
        .map(|b| b as u8)
        .collect();
    Some(PathBuf::from(OsStr::from_bytes(&bytes)))
}
