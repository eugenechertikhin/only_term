//! Сессия терминала с отдельным потоком ввода-вывода.
use alacritty_terminal::{
    event::{Event, EventListener, WindowSize},
    event_loop::{EventLoop, EventLoopSender, Msg, State},
    grid::Dimensions,
    index::Point,
    sync::FairMutex,
    term::{Config, Term},
    tty,
};
use std::{
    io,
    path::PathBuf,
    process::ExitStatus,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Shell {
    #[cfg(unix)]
    #[default]
    Bash,
    #[cfg(unix)]
    Zsh,
    #[cfg(windows)]
    #[default]
    Cmd,
    #[cfg(windows)]
    PowerShell,
}

impl Shell {
    pub fn program(self) -> &'static str {
        match self {
            #[cfg(unix)]
            Self::Bash => "bash",
            #[cfg(unix)]
            Self::Zsh => "zsh",
            #[cfg(windows)]
            Self::Cmd => "cmd.exe",
            #[cfg(windows)]
            Self::PowerShell => "powershell.exe",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Size(WindowSize);

impl Size {
    pub fn new(columns: u16, rows: u16, cell_width: u16, cell_height: u16) -> Self {
        Self(WindowSize {
            num_cols: columns.max(2),
            num_lines: rows.max(1),
            cell_width: cell_width.max(1),
            cell_height: cell_height.max(1),
        })
    }
}
impl Dimensions for Size {
    fn columns(&self) -> usize {
        self.0.num_cols.into()
    }
    fn screen_lines(&self) -> usize {
        self.0.num_lines.into()
    }
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }
}

#[cfg(target_os = "macos")]
mod locale;
mod shell;
struct Events {
    visible: AtomicBool,
    title_dirty: AtomicBool,
    title_event: FairMutex<Option<shell::TitleEvent>>,
    #[cfg(windows)]
    directory: FairMutex<Option<PathBuf>>,
    sender: OnceLock<EventLoopSender>,
    size: FairMutex<WindowSize>,
    exited: AtomicBool,
    status: OnceLock<ExitStatus>,
    wake: Box<dyn Fn() + Send + Sync>,
    on_exit: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl Events {
    fn update_title(&self, event: shell::TitleEvent) {
        *self.title_event.lock() = Some(event);
        self.title_dirty.store(true, Ordering::Release);
        (self.wake)();
    }
}

#[derive(Clone)]
struct Listener(Arc<Events>);

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        let events = &self.0;
        match event {
            Event::ChildExit(status) => {
                let _ = events.status.set(status);
            }
            Event::Exit => {
                events.exited.store(true, Ordering::Release);
                if let Some(notify) = events.on_exit.get() {
                    notify();
                }
                (events.wake)();
            }
            Event::Wakeup => {
                events.title_dirty.store(true, Ordering::Release);
                if events.visible.load(Ordering::Acquire) {
                    (events.wake)();
                }
            }
            Event::Title(title) if title.starts_with(shell::MARKER) => {
                #[cfg(windows)]
                {
                    let path = PathBuf::from(&title[shell::MARKER.len()..]);
                    if path.is_absolute()
                        && matches!(path.components().next(),Some(std::path::Component::Prefix(prefix)) if matches!(prefix.kind(),std::path::Prefix::Disk(_)))
                    {
                        *events.directory.lock() = Some(path);
                    }
                }
                events.update_title(shell::TitleEvent::Prompt);
            }
            Event::Title(title) => events.update_title(shell::TitleEvent::Text(title)),
            Event::ResetTitle => {
                events.update_title(shell::TitleEvent::Text(String::new()));
            }
            Event::PtyWrite(text) => self.reply(text),
            Event::TextAreaSizeRequest(format) => self.reply(format(*events.size.lock())),
            _ => {}
        }
    }
}

impl Listener {
    fn reply(&self, text: String) {
        if let Some(sender) = self.0.sender.get() {
            let _ = sender.send(Msg::Input(text.into_bytes().into()));
        }
    }
}

type Worker = JoinHandle<(EventLoop<tty::Pty, Listener>, State)>;

#[derive(Clone)]
pub struct Options {
    pub history: usize,
    pub follow: bool,
    pub bracketed: bool,
    pub term: String,
    pub colorterm: String,
    pub cursor: screen::CursorShape,
    pub blink: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            history: 10000,
            follow: true,
            bracketed: true,
            term: "xterm-256color".into(),
            colorterm: "truecolor".into(),
            cursor: Default::default(),
            blink: false,
        }
    }
}
impl Options {
    fn config(&self) -> Config {
        Config {
            scrolling_history: self.history,
            default_cursor_style: alacritty_terminal::vte::ansi::CursorStyle {
                shape: self.cursor,
                blinking: self.blink,
            },
            ..Default::default()
        }
    }
}

pub struct Session {
    follow: bool,
    bracketed: bool,
    shell: Shell,
    prompt: String,
    osc_title: String,
    initial_directory: Option<PathBuf>,
    #[cfg(unix)]
    pid: u32,
    term: Arc<FairMutex<Term<Listener>>>,
    events: Arc<Events>,
    sender: EventLoopSender,
    worker: Option<Worker>,
}

impl Session {
    pub fn start(
        shell: Shell,
        directory: Option<PathBuf>,
        size: Size,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        Self::configured(shell, directory, size, &Options::default(), wake)
    }

    pub fn apply(&mut self, prefs: &Options) {
        self.follow = prefs.follow;
        self.bracketed = prefs.bracketed;
        self.term.lock().set_options(prefs.config());
    }

    pub fn configured(
        shell: Shell,
        directory: Option<PathBuf>,
        size: Size,
        prefs: &Options,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        // На macOS Bash и Zsh сами выбирают файлы профиля для login shell.
        #[cfg(target_os = "macos")]
        let args = vec!["-l".into()];
        #[cfg(not(target_os = "macos"))]
        let args = Vec::new();
        let mut options = tty::Options {
            shell: Some(tty::Shell::new(shell.program().into(), args)),
            working_directory: directory,
            env: [
                ("TERM".into(), prefs.term.clone()),
                ("COLORTERM".into(), prefs.colorterm.clone()),
            ]
            .into(),
            ..Default::default()
        };
        #[cfg(target_os = "macos")]
        if std::env::var_os("LANG").is_none_or(|lang| lang.is_empty()) {
            options.env.insert("LANG".into(), locale::system_lang());
        }
        shell.integrate(&mut options);
        let pty = tty::new(&options, size.0, 0)?;
        #[cfg(unix)]
        let pid = pty.child().id();
        let events = Arc::new(Events {
            visible: AtomicBool::new(true),
            title_dirty: AtomicBool::new(false),
            title_event: FairMutex::new(None),
            #[cfg(windows)]
            directory: FairMutex::new(None),
            sender: OnceLock::new(),
            size: FairMutex::new(size.0),
            exited: AtomicBool::new(false),
            status: OnceLock::new(),
            wake: Box::new(wake),
            on_exit: OnceLock::new(),
        });
        let listener = Listener(events.clone());
        let term = Arc::new(FairMutex::new(Term::new(
            prefs.config(),
            &size,
            listener.clone(),
        )));
        // Дочитываем оставшийся вывод перед уведомлением о завершении shell.
        let io_loop = EventLoop::new(term.clone(), listener, pty, true, false)?;
        let sender = io_loop.channel();
        events.sender.get_or_init(|| sender.clone());
        let worker = Some(io_loop.spawn());
        Ok(Self {
            follow: prefs.follow,
            bracketed: prefs.bracketed,
            shell,
            prompt: String::new(),
            osc_title: String::new(),
            initial_directory: options.working_directory,
            #[cfg(unix)]
            pid,
            term,
            events,
            sender,
            worker,
        })
    }

    /// Уведомляем владельца даже при свёрнутом окне сессии.
    pub fn on_exit(&self, notify: impl Fn() + Send + Sync + 'static) {
        let callback = self.events.on_exit.get_or_init(|| Box::new(notify));
        if self.exited() {
            callback();
        }
    }

    pub fn exited(&self) -> bool {
        self.events.exited.load(Ordering::Acquire)
            || self.worker.as_ref().is_none_or(JoinHandle::is_finished)
    }

    pub fn status(&self) -> Option<ExitStatus> {
        self.events.status.get().copied()
    }

    fn send(&self, msg: Msg) -> io::Result<()> {
        if self.exited() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        self.sender.send(msg).map_err(io::Error::other)
    }

    pub fn mouse_report(&self, bytes: Vec<u8>) -> io::Result<()> {
        self.send(Msg::Input(bytes.into()))
    }
    pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        self.follow_input();
        self.send(Msg::Input(bytes.to_vec().into()))
    }

    pub fn resize(&mut self, size: Size) -> io::Result<()> {
        let current = *self.events.size.lock();
        if current.num_cols == size.0.num_cols
            && current.num_lines == size.0.num_lines
            && current.cell_width == size.0.cell_width
            && current.cell_height == size.0.cell_height
        {
            return Ok(());
        }
        let mut term = self.term.lock();
        self.send(Msg::Resize(size.0))?;
        term.resize(size);
        *self.events.size.lock() = size.0;
        Ok(())
    }

    pub fn screen_text(&self) -> String {
        let term = self.term.lock();
        term.bounds_to_string(
            Point::new(0.into(), 0.into()),
            Point::new(term.bottommost_line(), term.last_column()),
        )
    }

    pub fn history_lines(&self) -> usize {
        self.term.lock().history_size()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        // Результат потока владеет PTY, а его деструктор ждёт завершения shell.
        // Отсоединяем поток до отправки Shutdown, чтобы он сам освободил PTY.
        self.set_visible(false);
        drop(self.worker.take());
        let _ = self.sender.send(Msg::Shutdown);
    }
}
mod interaction;
pub use interaction::SelectionAction;
pub mod screen;
