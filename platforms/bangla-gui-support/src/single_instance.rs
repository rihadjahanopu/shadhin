use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(windows)]
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Commands delivered from secondary `shadhin` launches to the active primary tray instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceCommand {
    Ping,
    OpenSettings,
    ShowTopBar,
}

impl InstanceCommand {
    fn as_wire(self) -> &'static [u8] {
        match self {
            Self::Ping => b"PING\n",
            Self::OpenSettings => b"OPEN_SETTINGS\n",
            Self::ShowTopBar => b"SHOW_TOPBAR\n",
        }
    }

    fn from_wire(line: &str) -> Option<Self> {
        match line.trim() {
            "PING" => Some(Self::Ping),
            "OPEN_SETTINGS" => Some(Self::OpenSettings),
            "SHOW_TOPBAR" => Some(Self::ShowTopBar),
            _ => None,
        }
    }
}

/// Result of attempting to become the sole tray/GUI host for this user session.
pub enum InstanceAcquisition {
    Primary(SingleInstanceGuard),
    AlreadyRunningNotified,
}

/// Holds an exclusive OS file lock + local IPC listener for the lifetime of the primary GUI host.
pub struct SingleInstanceGuard {
    _lock_file: File,
    lock_path: PathBuf,
    #[cfg(unix)]
    sock_path: PathBuf,
    #[cfg(unix)]
    listener: UnixListener,
    #[cfg(windows)]
    port_path: PathBuf,
    #[cfg(windows)]
    listener: TcpListener,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        #[cfg(unix)]
        let _ = fs::remove_file(&self.sock_path);
        #[cfg(windows)]
        let _ = fs::remove_file(&self.port_path);
        let _ = fs::remove_file(&self.lock_path);
    }
}

impl SingleInstanceGuard {
    /// Resolves the per-user runtime directory for Shadhin GUI single-instance coordination.
    pub fn default_runtime_dir() -> PathBuf {
        #[cfg(windows)]
        {
            std::env::var_os("LOCALAPPDATA")
                .filter(|v| !v.is_empty())
                .map(|p| PathBuf::from(p).join("Shadhin").join("runtime"))
                .unwrap_or_else(|| std::env::temp_dir().join("shadhin-runtime"))
        }
        #[cfg(not(windows))]
        {
            if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
                return PathBuf::from(rt).join("shadhin");
            }
            let user = std::env::var("USER").unwrap_or_else(|_| "user".to_owned());
            std::env::temp_dir().join(format!("shadhin-runtime-{user}"))
        }
    }

    /// Acquires exclusive ownership in [`Self::default_runtime_dir`], or forwards `cmd_if_running`.
    pub fn acquire_default(cmd_if_running: InstanceCommand) -> Result<InstanceAcquisition, String> {
        let dir = Self::default_runtime_dir();
        Self::acquire_in_dir(&dir, cmd_if_running)
    }

    /// Acquires exclusive ownership in an explicit directory, forwarding `cmd_if_running` if held.
    pub fn acquire_in_dir(
        dir: &Path,
        cmd_if_running: InstanceCommand,
    ) -> Result<InstanceAcquisition, String> {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));

        let lock_path = dir.join("gui.lock");
        let lock_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|e| e.to_string())?;

        match lock_file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                notify_existing_instance(dir, cmd_if_running);
                return Ok(InstanceAcquisition::AlreadyRunningNotified);
            }
            Err(TryLockError::Error(err)) => return Err(err.to_string()),
        }

        #[cfg(unix)]
        {
            let sock_path = dir.join("gui.sock");
            let _ = fs::remove_file(&sock_path);
            let listener = UnixListener::bind(&sock_path).map_err(|e| e.to_string())?;
            let _ = fs::set_permissions(&sock_path, fs::Permissions::from_mode(0o600));
            listener.set_nonblocking(true).map_err(|e| e.to_string())?;
            Ok(InstanceAcquisition::Primary(Self {
                _lock_file: lock_file,
                lock_path,
                sock_path,
                listener,
            }))
        }

        #[cfg(windows)]
        {
            let port_path = dir.join("gui.port");
            let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
            let port = listener.local_addr().map_err(|e| e.to_string())?.port();
            fs::write(&port_path, port.to_string()).map_err(|e| e.to_string())?;
            listener.set_nonblocking(true).map_err(|e| e.to_string())?;
            Ok(InstanceAcquisition::Primary(Self {
                _lock_file: lock_file,
                lock_path,
                port_path,
                listener,
            }))
        }
    }

    /// Non-blocking drain of inbound commands sent by secondary invocations.
    pub fn poll_commands(&self) -> Vec<InstanceCommand> {
        let mut cmds = Vec::new();
        loop {
            match self.listener.accept() {
                Ok((mut stream, _)) => {
                    let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
                    let mut buf = [0u8; 64];
                    if let Ok(n) = stream.read(&mut buf)
                        && let Ok(text) = std::str::from_utf8(&buf[..n])
                    {
                        for line in text.lines() {
                            if let Some(cmd) = InstanceCommand::from_wire(line) {
                                cmds.push(cmd);
                            }
                        }
                    }
                }
                Err(ref err) if err.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
        cmds
    }
}

fn notify_existing_instance(dir: &Path, cmd: InstanceCommand) {
    #[cfg(unix)]
    {
        let sock_path = dir.join("gui.sock");
        for _ in 0..10 {
            if let Ok(mut stream) = UnixStream::connect(&sock_path) {
                let _ = stream.write_all(cmd.as_wire());
                let _ = stream.flush();
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    #[cfg(windows)]
    {
        let port_path = dir.join("gui.port");
        for _ in 0..10 {
            if let Ok(raw) = fs::read_to_string(&port_path)
                && let Ok(port) = raw.trim().parse::<u16>()
                && let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port))
            {
                let _ = stream.write_all(cmd.as_wire());
                let _ = stream.flush();
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn single_instance_blocks_second_tray_and_forwards_commands() {
        let dir = std::env::temp_dir().join(format!(
            "shadhin_single_inst_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));

        let primary = match SingleInstanceGuard::acquire_in_dir(&dir, InstanceCommand::Ping)
            .expect("primary acquire")
        {
            InstanceAcquisition::Primary(g) => g,
            InstanceAcquisition::AlreadyRunningNotified => panic!("expected primary"),
        };

        let second = SingleInstanceGuard::acquire_in_dir(&dir, InstanceCommand::OpenSettings)
            .expect("second acquire");
        assert!(matches!(second, InstanceAcquisition::AlreadyRunningNotified));

        let cmds = primary.poll_commands();
        assert_eq!(cmds, vec![InstanceCommand::OpenSettings]);

        drop(primary);
        let _ = fs::remove_dir_all(&dir);
    }
}
