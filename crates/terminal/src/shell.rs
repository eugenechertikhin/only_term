//! Метка в конце приглашения позволяет читать результат работы shell из сетки.
use super::{Session, Shell};
use alacritty_terminal::{
    index::{Column, Point},
    term::cell::Flags,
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

impl Session {
    pub fn title(&mut self) -> &str {
        if self.events.prompt_ready.swap(false, Ordering::AcqRel) {
            let term = self.term.lock();
            let end = term.grid().cursor.point;
            let mut start = end.line;
            while start.0 > 0
                && term.grid()[start - 1i32]
                    .last()
                    .is_some_and(|c| c.flags.contains(Flags::WRAPLINE))
            {
                start -= 1i32;
            }
            let text = if end.column.0 > 0 {
                term.bounds_to_string(
                    Point::new(start, Column(0)),
                    Point::new(end.line, end.column - 1usize),
                )
            } else {
                String::new()
            };
            self.prompt = text.trim().chars().take(256).collect();
        }
        if self.prompt.is_empty() {
            self.shell.program()
        } else {
            &self.prompt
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
