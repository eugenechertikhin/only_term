//! Отдельные процессы используют временный каталог и не запускают GUI.
use super::*;
use std::{
    path::PathBuf,
    process::{Child, Command},
    sync::{atomic::AtomicUsize, mpsc},
};

struct Sandbox(PathBuf);
impl Sandbox {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "oterm-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn spawn(&self, role: &str) -> Child {
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "instance::tests::concurrent_processes_choose_one_owner_and_send_show",
                "--nocapture",
            ])
            .env("OTERM_TEST_DIR", &self.0)
            .env("OTERM_TEST_ROLE", role)
            .spawn()
            .unwrap()
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn wait_for(path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !path.exists() {
        assert!(Instant::now() < deadline, "Таймаут ожидания {path:?}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn peer(path: PathBuf) {
    let role = std::env::var("OTERM_TEST_ROLE").unwrap();
    if role == "crash" {
        let _owner = Instance::start(&path, || {}).unwrap().unwrap();
        // Имитация аварийного завершения без выполнения Drop.
        std::process::exit(42);
    }
    fs::write(path.join(&role), []).unwrap();
    wait_for(&path.join("go"));
    let (tx, rx) = mpsc::channel();
    let instance = Instance::start(&path, move || {
        tx.send(()).unwrap();
    })
    .unwrap();
    if instance.is_some() {
        fs::write(path.join("owner"), role).unwrap();
        for _ in 0..3 {
            rx.recv_timeout(Duration::from_secs(5)).unwrap();
        }
    } else {
        fs::write(path.join(format!("sent-{role}")), []).unwrap();
    }
}

#[test]
fn concurrent_processes_choose_one_owner_and_send_show() {
    if let Some(path) = std::env::var_os("OTERM_TEST_DIR") {
        return peer(path.into());
    }
    let dir = Sandbox::new();
    let roles = ["a", "b", "c", "d"];
    let mut children = roles.map(|role| dir.spawn(role));
    for role in roles {
        wait_for(&dir.0.join(role));
    }
    fs::write(dir.0.join("go"), []).unwrap();
    for child in &mut children {
        assert!(child.wait().unwrap().success());
    }
    let owner = fs::read_to_string(dir.0.join("owner")).unwrap();
    for role in roles {
        assert_eq!(dir.0.join(format!("sent-{role}")).exists(), role != owner);
    }
    assert!(dir.0.join("oterm.lock").exists());
    #[cfg(unix)]
    assert!(!dir.0.join("oterm.sock").exists());
}

#[test]
fn restart_after_crash() {
    let dir = Sandbox::new();
    assert_eq!(dir.spawn("crash").wait().unwrap().code(), Some(42));
    #[cfg(unix)]
    assert!(dir.0.join("oterm.sock").exists());
    let (tx, rx) = mpsc::channel();
    let _owner = Instance::start(&dir.0, move || tx.send(()).unwrap())
        .unwrap()
        .unwrap();
    assert!(Instance::start(&dir.0, || {}).unwrap().is_none());
    rx.recv_timeout(Duration::from_secs(1)).unwrap();
}

#[test]
fn retries_before_listener_is_ready() {
    let dir = Sandbox::new();
    let _owner = lock(&dir.0).unwrap().unwrap();
    let path = dir.0.clone();
    let client = thread::spawn(move || Instance::start(&path, || {}).unwrap().is_none());
    thread::sleep(Duration::from_millis(120));
    let name = address(&dir.0).unwrap();
    let listener = bind(&dir.0, name).unwrap();
    listener
        .set_nonblocking(ListenerNonblockingMode::Both)
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut stream = loop {
        match listener.accept() {
            Ok(stream) => break stream,
            Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(5))
            }
            Err(e) => panic!("{e}"),
        }
    };
    receive(&mut stream, SHOW).unwrap();
    stream.write_all(ACK).unwrap();
    assert!(client.join().unwrap());
}

#[test]
fn rejects_unknown_commands_and_releases_lock() {
    let dir = Sandbox::new();
    let (tx, rx) = mpsc::channel();
    let owner = Instance::start(&dir.0, move || tx.send(()).unwrap())
        .unwrap()
        .unwrap();
    let name = address(&dir.0).unwrap();
    let mut stream = connect(&name).unwrap();
    stream.write_all(b"open\n").unwrap();
    drop(stream);
    notify(&name).unwrap();
    rx.recv_timeout(Duration::from_secs(1)).unwrap();
    drop(owner);
    assert!(rx.try_recv().is_err());
    assert!(lock(&dir.0).unwrap().is_some());
}

#[cfg(unix)]
#[test]
fn permissions_and_unrelated_files() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Sandbox::new();
    let path = dir.0.join("oterm.sock");
    let owner = Instance::start(&dir.0, || {}).unwrap().unwrap();
    assert_eq!(
        dir.0.metadata().unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    drop(owner);
    fs::write(&path, "keep").unwrap();
    assert!(Instance::start(&dir.0, || {}).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "keep");
}

#[test]
fn missing_listener_never_creates_a_second_owner() {
    let dir = Sandbox::new();
    let _owner = lock(&dir.0).unwrap().unwrap();
    #[cfg(unix)]
    let stale = {
        let path = dir.0.join("oterm.sock");
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
        path
    };
    assert!(Instance::start(&dir.0, || {}).is_err());
    #[cfg(unix)]
    assert!(stale.exists());
}
