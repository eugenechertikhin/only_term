//! Блокировка определяет владельца. Локальный канал только активирует его окно.
use interprocess::{
    ConnectWaitMode,
    local_socket::{ConnectOptions, ListenerNonblockingMode, ListenerOptions, Name, prelude::*},
};
use std::{
    fs::{self, File, TryLockError},
    io::{self, ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const SHOW: &[u8] = b"show\n";
const ACK: &[u8] = b"ok\n";
const RETRY: Duration = Duration::from_millis(40);

pub fn directory() -> io::Result<PathBuf> {
    std::env::home_dir()
        .map(|home| home.join(".oterm"))
        .ok_or_else(|| {
            io::Error::new(
                ErrorKind::NotFound,
                "Домашний каталог не найден / Home directory unavailable",
            )
        })
}

fn lock(dir: &Path) -> io::Result<Option<File>> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if !dir.symlink_metadata()?.is_dir() {
            return Err(io::Error::other(
                "Ожидался каталог .oterm / Expected .oterm directory",
            ));
        }
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }
    let file = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join("oterm.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

#[cfg(unix)]
fn address(dir: &Path) -> io::Result<Name<'static>> {
    dir.join("oterm.sock")
        .to_fs_name::<interprocess::local_socket::GenericFilePath>()
}

#[cfg(windows)]
fn address(dir: &Path) -> io::Result<Name<'static>> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let user = std::env::var_os("USERNAME")
        .ok_or_else(|| io::Error::other("Нет имени пользователя / Missing USERNAME"))?;
    let mut hash = DefaultHasher::new();
    dir.hash(&mut hash);
    format!("oterm-{}-{:016x}", user.to_string_lossy(), hash.finish())
        .to_ns_name::<interprocess::local_socket::GenericNamespaced>()
}

fn bind(dir: &Path, name: Name<'_>) -> io::Result<LocalSocketListener> {
    #[cfg(unix)]
    let path = dir.join("oterm.sock");
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        match path.symlink_metadata() {
            Ok(meta) if meta.file_type().is_socket() => fs::remove_file(&path)?,
            Ok(_) => {
                return Err(io::Error::new(
                    ErrorKind::AlreadyExists,
                    "oterm.sock не сокет / oterm.sock is not a socket",
                ));
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    #[cfg(windows)]
    let _ = dir;
    let listener = ListenerOptions::new()
        .name(name)
        .reclaim_name(true)
        .nonblocking(ListenerNonblockingMode::Stream)
        .create_sync()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(listener)
}

fn connect(name: &Name<'_>) -> io::Result<LocalSocketStream> {
    ConnectOptions::new()
        .name(name.borrow())
        .wait_mode(ConnectWaitMode::Timeout(RETRY))
        .nonblocking_stream(true)
        .connect_sync()
}

// Windows не поддерживает set_recv_timeout для именованных каналов.
// Ограничиваем время ожидания целого сообщения, включая частичные записи.
fn receive(stream: &mut LocalSocketStream, expected: &[u8]) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut buffer = [0; SHOW.len()];
    let mut offset = 0;
    while offset < expected.len() {
        if Instant::now() >= deadline {
            return Err(ErrorKind::TimedOut.into());
        }
        match stream.read(&mut buffer[offset..]) {
            Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
            Ok(n) => {
                offset += n;
                if !expected.starts_with(&buffer[..offset]) {
                    return Err(ErrorKind::InvalidData.into());
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e)
                if e.kind() == ErrorKind::WouldBlock
                    || (cfg!(windows) && e.raw_os_error() == Some(232)) =>
            {
                thread::sleep(Duration::from_millis(3))
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn notify(name: &Name<'_>) -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut stream = loop {
        match connect(name) {
            Ok(stream) => break stream,
            Err(e) if Instant::now() >= deadline => return Err(e),
            Err(_) => thread::sleep(RETRY),
        }
    };
    stream.write_all(SHOW)?;
    receive(&mut stream, ACK)
}

pub struct Instance {
    name: Name<'static>,
    stopping: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Instance {
    /// None означает, что основной процесс уже принял команду show.
    pub fn start(dir: &Path, show: impl Fn() + Send + 'static) -> io::Result<Option<Self>> {
        let owner = lock(dir)?;
        let name = address(dir)?;
        let Some(owner) = owner else {
            notify(&name)?;
            return Ok(None);
        };
        let listener = bind(dir, name.borrow())?;
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        let worker = thread::Builder::new()
            .name("oterm IPC".into())
            .spawn(move || {
                while !stop.load(Ordering::Acquire) {
                    let mut stream = match listener.accept() {
                        Ok(stream) => stream,
                        Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                        Err(e) => {
                            eprintln!("Ошибка канала / IPC error: {e}");
                            thread::sleep(RETRY);
                            continue;
                        }
                    };
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    if receive(&mut stream, SHOW).is_ok() {
                        show();
                        let _ = stream.write_all(ACK);
                    }
                }
                // Сначала освобождаем имя канала, затем разрешаем новый запуск.
                drop(listener);
                drop(owner);
            })?;
        Ok(Some(Self {
            name,
            stopping,
            worker: Some(worker),
        }))
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        // Разблокируем accept без служебных команд и периодического опроса.
        if let Ok(_wake) = connect(&self.name)
            && let Some(worker) = self.worker.take()
        {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
#[path = "instance_tests.rs"]
mod tests;
