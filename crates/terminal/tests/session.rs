use std::{
    thread,
    time::{Duration, Instant},
};
use terminal::{Session, Shell, Size};

fn wait_for(session: &Session, ready: impl Fn(&Session) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !ready(session) {
        assert!(
            Instant::now() < deadline,
            "Таймаут PTY: {:?}",
            session.screen_text()
        );
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn shell_output_and_exit() {
    let session = Session::start(Shell::default(), None, Size::new(80, 24, 8, 16), || {}).unwrap();
    #[cfg(unix)]
    session
        .write(b"unset HISTFILE; printf 'oterm-%d\\n' 123\r")
        .unwrap();
    #[cfg(windows)]
    session.write(b"set /a 120+3\r").unwrap();
    #[cfg(unix)]
    wait_for(&session, |s| s.screen_text().contains("oterm-123"));
    #[cfg(windows)]
    wait_for(&session, |s| s.screen_text().contains("123"));
    session.write(b"exit 7\r").unwrap();
    wait_for(&session, Session::exited);
    #[cfg(unix)]
    assert_eq!(session.status().unwrap().code(), Some(7));
    assert!(session.write(b"x").is_err());
}

#[cfg(unix)]
#[test]
fn resize_history_and_unicode() {
    let mut session = Session::start(Shell::Bash, None, Size::new(80, 24, 8, 16), || {}).unwrap();
    session.resize(Size::new(95, 8, 9, 16)).unwrap();
    session.write("unset HISTFILE; for i in {1..20}; do echo $i; done; printf '\\033[32mПривет-%d\\033[0m\\n' 42; stty size\r".as_bytes()).unwrap();
    wait_for(&session, |s| {
        s.screen_text().contains("8 95") && s.screen_text().contains("Привет-42")
    });
    assert!(session.history_lines() > 0);
}

#[cfg(unix)]
#[test]
fn working_directory_and_final_output() {
    let session = Session::start(
        Shell::Bash,
        Some("/".into()),
        Size::new(80, 24, 8, 16),
        || {},
    )
    .unwrap();
    session
        .write(b"unset HISTFILE; printf 'cwd=[%s]\\n' \"$PWD\"; exit\r")
        .unwrap();
    wait_for(&session, Session::exited);
    assert!(session.screen_text().contains("cwd=[/]"));
}

#[cfg(unix)]
#[test]
fn screen_updates_after_input_interrupt_and_resize() {
    use terminal::screen::{Color, Flags, NamedColor, Screen};
    let mut session = Session::start(Shell::Bash, None, Size::new(90, 15, 8, 16), || {}).unwrap();
    let mut screen = Screen::default();
    screen.update(&session);
    session
        .write(
            "unset HISTFILE; printf '\\033[2J\\033[H\\033[31mЯ界%d\\033[0m' 17; sleep 20\r"
                .as_bytes(),
        )
        .unwrap();
    wait_for(&session, |s| s.screen_text().contains("Я界17"));
    screen.update(&session);
    let row = &screen.rows[0];
    assert_eq!(row[0].c, 'Я');
    assert_eq!(row[0].fg, Color::Named(NamedColor::Red));
    assert!(row[1].flags.contains(Flags::WIDE_CHAR));
    assert_eq!(row[3].c, '1');
    assert_eq!(screen.cursor.as_ref().unwrap().point.column.0, 5);
    session.write(b"\x03").unwrap();
    session.resize(Size::new(72, 12, 8, 16)).unwrap();
    session.write(b"printf 'ok-%d\\n' 42\r").unwrap();
    wait_for(&session, |s| s.screen_text().contains("ok-42"));
    screen.update(&session);
    assert_eq!(screen.rows.len(), 12);
    assert_eq!(screen.rows[0].len(), 72);
}

#[cfg(unix)]
#[test]
fn scroll_select_and_return_to_prompt() {
    use terminal::{SelectionAction, screen::Screen};
    let session = Session::start(Shell::Bash, None, Size::new(100, 10, 8, 16), || {}).unwrap();
    session.write("unset HISTFILE; printf '\\033[2J\\033[H\\033[3J'; for i in {1..50}; do echo Привет $i; done; read answer\r".as_bytes()).unwrap();
    wait_for(&session, |s| s.screen_text().contains("Привет 50"));
    let mut screen = Screen::default();
    session.scroll_to(usize::MAX);
    screen.update(&session);
    assert_eq!(screen.offset, screen.history);
    assert!(screen.history >= 40);
    session.select(SelectionAction::Word, 2, 0, false);
    assert_eq!(session.selected_text().as_deref(), Some("Привет"));
    session.select(SelectionAction::Line, 2, 0, false);
    assert_eq!(session.selected_text().as_deref(), Some("Привет 1\n"));
    session.select(SelectionAction::Start, 4, 0, true);
    session.select(SelectionAction::Extend, 1, 0, false);
    assert_eq!(session.selected_text().as_deref(), Some("риве"));
    screen.update(&session);
    assert!(screen.selected(1, 0));
    assert!(!screen.selected(0, 0));
    session.scroll(-2);
    screen.update(&session);
    assert_eq!(screen.offset, screen.history - 2);
    assert!(!screen.selected(1, 0));
    session.select_all();
    let all = session.selected_text().unwrap();
    assert!(all.starts_with("Привет 1\n"));
    assert!(all.contains("Привет 50"));
    session.paste("текст").unwrap();
    screen.update(&session);
    assert_eq!(screen.offset, 0);
    assert!(session.selected_text().is_none());
}

#[cfg(unix)]
#[test]
fn clear_screen_does_not_interrupt_read() {
    use terminal::screen::Screen;
    let session = Session::start(Shell::Bash, None, Size::new(80, 10, 8, 16), || {}).unwrap();
    session
        .write(
            b"unset HISTFILE; for i in {1..40}; do echo line $i; done; read x; echo received-$x\r",
        )
        .unwrap();
    wait_for(&session, |s| s.screen_text().contains("line 40"));
    let mut screen = Screen::default();
    session.scroll(5);
    screen.update(&session);
    assert_eq!(screen.offset, 5);
    session.select_all();
    session.clear_screen();
    screen.update(&session);
    assert_eq!((screen.history, screen.offset), (0, 0));
    assert!(session.selected_text().is_none());
    assert!(session.screen_text().trim().is_empty());
    session.write(b"42\r").unwrap();
    wait_for(&session, |s| s.screen_text().contains("received-42"));
}

#[cfg(unix)]
#[test]
fn prompt_directory_and_clear_during_edit() {
    let mut session = Session::start(Shell::Bash, None, Size::new(120, 12, 8, 16), || {}).unwrap();
    session
        .write(b"unset HISTFILE; cd /; PS1='[\\w] > '; printf 'row %s\\n' {1..30}\r")
        .unwrap();
    wait_for(&session, |s| s.screen_text().contains("[/] >"));
    assert_eq!(session.title(), "[/] >");
    assert_eq!(session.directory().unwrap(), std::path::Path::new("/"));
    session.write(b"echo keep").unwrap();
    wait_for(&session, |s| s.screen_text().contains("echo keep"));
    session.clear_screen();
    assert_eq!(session.history_lines(), 0);
    assert_eq!(session.screen_text().trim(), "[/] > echo keep");
    session.write(b"-editing\r").unwrap();
    wait_for(&session, |s| s.screen_text().contains("\nkeep-editing"));
}

#[cfg(unix)]
#[test]
fn background_session_and_inherited_directory() {
    let size = Size::new(100, 12, 8, 16);
    let first = Session::start(Shell::Bash, None, size, || {}).unwrap();
    first
        .write(b"unset HISTFILE; cd /; echo ready-$((2+2))\r")
        .unwrap();
    wait_for(&first, |s| s.screen_text().contains("ready-4"));
    first.set_visible(false);
    let second = Session::start(Shell::Bash, first.directory(), size, || {}).unwrap();
    second
        .write(b"unset HISTFILE; echo second:$PWD; cd /tmp\r")
        .unwrap();
    wait_for(&second, |s| s.screen_text().contains("second:/"));
    first.write(b"echo background-$((3+4))\r").unwrap();
    wait_for(&first, |s| s.screen_text().contains("background-7"));
    assert!(!second.screen_text().contains("background-7"));
    assert_eq!(first.directory().unwrap(), std::path::Path::new("/"));
    drop(second);
    first.set_visible(true);
    first.write(b"echo active-$((3+5))\r").unwrap();
    wait_for(&first, |s| s.screen_text().contains("active-8"));
}

#[cfg(unix)]
#[test]
fn session_options_apply_without_restarting_shell() {
    use terminal::{
        Options,
        screen::{CursorShape, Screen},
    };
    let mut prefs = Options {
        history: 5,
        term: "xterm".into(),
        colorterm: "24bit".into(),
        ..Default::default()
    };
    let mut session =
        Session::configured(Shell::Bash, None, Size::new(80, 8, 8, 16), &prefs, || {}).unwrap();
    session.write(b"unset HISTFILE; marker=running; for i in {1..25}; do echo $i; done; echo env-$TERM-$COLORTERM\r").unwrap();
    wait_for(&session, |s| s.screen_text().contains("env-xterm-24bit"));
    assert_eq!(session.history_lines(), 5);
    prefs.history = 2;
    prefs.cursor = CursorShape::Beam;
    prefs.blink = true;
    prefs.term = "vt100".into();
    session.apply(&prefs);
    assert_eq!(session.history_lines(), 2);
    let mut screen = Screen::default();
    screen.update(&session);
    assert!(screen.blink);
    assert_eq!(screen.cursor.unwrap().shape, CursorShape::Beam);
    session.write(b"echo still-$marker-$TERM\r").unwrap();
    wait_for(&session, |s| {
        s.screen_text().contains("still-running-xterm")
    });
}

#[cfg(unix)]
#[test]
fn closing_session_does_not_wait_for_slow_shell() {
    use std::sync::mpsc::{self, RecvTimeoutError, TryRecvError};
    let (lifetime, finished) = mpsc::channel::<()>();
    let session = Session::start(Shell::Bash, None, Size::new(80, 24, 8, 16), move || {
        let _keep_alive = &lifetime;
    })
    .unwrap();
    // Сессия игнорирует HUP, но завершается сама даже при падении теста.
    session
        .write(b"unset HISTFILE; trap '' HUP; echo ready-$((20+2)); exec /bin/sleep 1\r")
        .unwrap();
    wait_for(&session, |s| s.screen_text().contains("ready-22"));
    drop(session);
    // Вызывающий поток уже свободен, пока PTY ещё ждёт shell.
    assert_eq!(finished.try_recv(), Err(TryRecvError::Empty));
    assert_eq!(
        finished.recv_timeout(Duration::from_secs(5)),
        Err(RecvTimeoutError::Disconnected)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn macos_login_profiles() {
    use std::{env, fs, process::Command};

    // Отдельный процесс изолирует HOME и ZDOTDIR от остальных тестов PTY.
    if let Some(dir) = env::var_os("OTERM_TEST_LOGIN_HOME") {
        let cwd = std::path::PathBuf::from(dir)
            .join("work")
            .canonicalize()
            .unwrap();
        for (shell, marker) in [
            (Shell::Bash, "bash-profile-ok"),
            (Shell::Zsh, "zsh-profile-ok"),
        ] {
            let session =
                Session::start(shell, Some(cwd.clone()), Size::new(80, 24, 8, 16), || {}).unwrap();
            wait_for(&session, |s| s.screen_text().contains(marker));
            assert_eq!(session.directory().unwrap().canonicalize().unwrap(), cwd);
            assert!(!session.screen_text().contains("unexpected-bashrc"));
            session
                .write(b"echo check-$LANG-$LC_CTYPE-$LC_ALL\r")
                .unwrap();
            if env::var("LANG").as_deref() == Ok("C") {
                wait_for(&session, |s| {
                    s.screen_text().contains("check-C-en_US.UTF-8-C")
                });
            } else {
                wait_for(&session, |s| s.screen_text().contains(".UTF-8--"));
                if matches!(shell, Shell::Bash) {
                    session.write("echo Привет-$((2+3))".as_bytes()).unwrap();
                    wait_for(&session, |s| s.screen_text().contains("echo Привет-"));
                    session.write(b"\r").unwrap();
                    wait_for(&session, |s| s.screen_text().contains("Привет-5"));
                }
            }
            session.write(b"exit\r").unwrap();
            wait_for(&session, Session::exited);
        }
        return;
    }

    let home = env::temp_dir().join(format!("oterm-login-{}", std::process::id()));
    fs::create_dir(&home).unwrap();
    fs::create_dir(home.join("work")).unwrap();
    fs::write(
        home.join(".profile"),
        "shopt -q login_shell && echo bash-profile-ok\n",
    )
    .unwrap();
    fs::write(home.join(".bashrc"), "echo unexpected-bashrc\n").unwrap();
    fs::write(
        home.join(".zprofile"),
        "[[ -o login ]] && echo zsh-profile-ok\n",
    )
    .unwrap();
    for lang in [None, Some(""), Some("C")] {
        let mut child = Command::new(env::current_exe().unwrap());
        child
            .args(["--exact", "macos_login_profiles"])
            .env_clear()
            .env("OTERM_TEST_LOGIN_HOME", &home)
            .env("HOME", &home)
            .env("ZDOTDIR", &home)
            .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
        if let Some(lang) = lang {
            child.env("LANG", lang);
        }
        if lang == Some("C") {
            child.env("LC_CTYPE", "en_US.UTF-8").env("LC_ALL", "C");
        }
        assert!(child.status().unwrap().success(), "LANG={lang:?}");
    }
    fs::remove_dir_all(home).unwrap();
}

#[cfg(unix)]
#[test]
fn remote_titles_follow_prompts_and_return_to_local_shell() {
    let mut session = Session::start(Shell::Bash, None, Size::new(120, 24, 8, 16), || {}).unwrap();
    session
        .write(b"unset HISTFILE; PS1='local> '; echo local-$((1+2))\r")
        .unwrap();
    wait_for(&session, |s| s.screen_text().contains("local-3\nlocal>"));
    assert_eq!(session.title(), "local>");

    // Вложенный Bash без интеграции имитирует вывод SSH без подключения к серверу.
    session.write(b"env -u PROMPT_COMMAND HISTFILE=/dev/null PS1='e.chertikhin@pm:~$ ' /bin/bash --norc -i\r").unwrap();
    wait_for(&session, |s| {
        s.screen_text().trim_end().ends_with("e.chertikhin@pm:~$")
    });
    assert_eq!(session.title(), "e.chertikhin@pm:~$");
    session
        .write(b"PS1='\\[\\e]0;pm\\a\\]e.chertikhin@pm:\\w$ '; cd /var/log\r")
        .unwrap();
    wait_for(&session, |s| {
        s.screen_text().trim_end().ends_with("pm:/var/log$")
    });
    assert_eq!(session.title(), "e.chertikhin@pm:/var/log$");
    session.write(b"PS1='root@pm:~# '\r").unwrap();
    wait_for(&session, |s| {
        s.screen_text().trim_end().ends_with("root@pm:~#")
    });
    assert_eq!(session.title(), "root@pm:~#");
    session.write(b"echo test #").unwrap();
    wait_for(&session, |s| {
        s.screen_text().trim_end().ends_with("echo test #")
    });
    assert_eq!(session.title(), "root@pm:~#");
    session.write(b"\rprintf '\\033[?1049h\\033[H\\033]2;editor\\007fake@host:/# '; read -r x; printf '\\033[?1049l'\r").unwrap();
    wait_for(&session, |s| {
        s.screen_text().trim_end().ends_with("fake@host:/#")
    });
    assert_eq!(session.title(), "root@pm:~#");
    session.write(b"\r").unwrap();
    wait_for(&session, |s| {
        s.screen_text().trim_end().ends_with("root@pm:~#")
    });
    session
        .write(b"printf '\\033]2;remote title\\007waiting'; read -r x\r")
        .unwrap();
    wait_for(&session, |s| {
        s.screen_text().trim_end().ends_with("waiting")
    });
    assert_eq!(session.title(), "remote title");
    session.write(b"\rexit\r").unwrap();
    wait_for(&session, |s| s.screen_text().trim_end().ends_with("local>"));
    assert_eq!(session.title(), "local>");
}
