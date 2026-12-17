use super::*;
use std::time::{Duration, Instant};

fn wait_for(session: &Session, text: &str) {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !session.screen_text().contains(text) {
        assert!(Instant::now() < deadline, "Таймаут ожидания {text}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn window_sessions_have_independent_directories_sizes_and_lifetimes() {
    let ctx = egui::Context::default();
    let config = Config::parse(Default::default(), &toml_edit::DocumentMut::new());
    let (lifetime, _finished) = std::sync::mpsc::channel();
    let mut first = Window::new(&ctx, ViewportId::ROOT, &config, lifetime.clone()).unwrap();
    let session = &mut first.tabs.current_mut().unwrap().session;
    session.resize(Size::new(96, 20, 8, 16)).unwrap();
    session.write(b"unset HISTFILE; cd /; stty size\r").unwrap();
    wait_for(session, "20 96");
    first.command(&ctx, Command::New(Placement::End));
    assert_eq!(first.tabs.iter().count(), 2);

    let mut config = config;
    config.layout = first.snapshot();
    config.layout.active = 0;
    config.layout.tabs[0].title = Some("Проект".into());
    assert_eq!(
        config.layout.tabs[1].directory.as_deref(),
        Some(std::path::Path::new("/"))
    );
    assert!(config.layout.tabs[1].title.is_none());
    let restored = Window::new(&ctx, ViewportId::ROOT, &config, lifetime.clone()).unwrap();
    assert_eq!(restored.snapshot(), config.layout);
    drop(restored);
    let mut second = Window::new(&ctx, ViewportId::from_hash_of(1), &config, lifetime).unwrap();
    assert_eq!(second.tabs.iter().count(), 1);
    let other = &mut second.tabs.current_mut().unwrap().session;
    assert_eq!(
        other.directory().unwrap().canonicalize().unwrap(),
        std::env::home_dir().unwrap().canonicalize().unwrap()
    );
    other.resize(Size::new(85, 17, 8, 16)).unwrap();
    other.write(b"unset HISTFILE; stty size\r").unwrap();
    wait_for(other, "17 85");
    drop(first);
    other.write(b"echo alive-$((2+3))\r").unwrap();
    wait_for(other, "alive-5");
    other.write(b"exit\r").unwrap();
    let deadline = Instant::now() + Duration::from_secs(8);
    while !second.empty() {
        assert!(Instant::now() < deadline);
        second.reap();
        std::thread::sleep(Duration::from_millis(20));
    }
}
