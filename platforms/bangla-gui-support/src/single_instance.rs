use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read, Write};
#[cfg(windows)]
use std::net::{TcpListener, TcpStream};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;
#[cfg(windows)]
use std::time::{SystemTime, UNIX_EPOCH};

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
    #[cfg(windows)]
    auth_token: u64,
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
            let now_nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos() as u64);
            let auth_token =
                now_nanos ^ (u64::from(std::process::id()).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let tmp_path = dir.join(format!(
                ".gui.port.tmp.{}.{}",
                std::process::id(),
                now_nanos
            ));
            let payload = format!("{port}\t{auth_token}");
            if let Err(e) = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp_path)
                .and_then(|mut f| {
                    f.write_all(payload.as_bytes())?;
                    f.sync_all()
                })
            {
                let _ = fs::remove_file(&tmp_path);
                return Err(e.to_string());
            }
            if let Err(e) = fs::rename(&tmp_path, &port_path) {
                let _ = fs::remove_file(&tmp_path);
                return Err(e.to_string());
            }
            listener.set_nonblocking(true).map_err(|e| e.to_string())?;
            Ok(InstanceAcquisition::Primary(Self {
                _lock_file: lock_file,
                lock_path,
                port_path,
                listener,
                auth_token,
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
                    let text = read_bounded_stream_string(&mut stream, 512);
                    for line in text.lines() {
                        #[cfg(windows)]
                        let cmd_opt = line
                            .split_once('\t')
                            .and_then(|(tok, cmd)| {
                                (tok.trim().parse::<u64>().ok() == Some(self.auth_token))
                                    .then_some(cmd)
                            })
                            .and_then(InstanceCommand::from_wire);
                        #[cfg(not(windows))]
                        let cmd_opt = InstanceCommand::from_wire(line);
                        if let Some(cmd) = cmd_opt {
                            cmds.push(cmd);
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

fn read_bounded_stream_string(stream: &mut impl Read, max_bytes: usize) -> String {
    let mut raw = Vec::new();
    let mut chunk = [0u8; 128];
    while raw.len() < max_bytes {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let take = n.min(max_bytes - raw.len());
                raw.extend_from_slice(&chunk[..take]);
                if raw.contains(&b'\n') {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&raw).into_owned()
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
                && let Some((port_str, tok_str)) = raw.trim().split_once('\t')
                && let Ok(port) = port_str.parse::<u16>()
                && let Ok(token) = tok_str.parse::<u64>()
                && let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port))
            {
                let wire = std::str::from_utf8(cmd.as_wire()).unwrap_or("PING\n");
                let msg = format!("{token}\t{wire}");
                let _ = stream.write_all(msg.as_bytes());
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
        assert!(matches!(
            second,
            InstanceAcquisition::AlreadyRunningNotified
        ));

        let cmds = primary.poll_commands();
        assert_eq!(cmds, vec![InstanceCommand::OpenSettings]);

        // Verify chunked / partial stream writes parse cleanly without truncation.
        let mut cursor = std::io::Cursor::new(b"PING\nSHOW_TOPBAR\n");
        let parsed = read_bounded_stream_string(&mut cursor, 512);
        assert_eq!(
            parsed
                .lines()
                .filter_map(InstanceCommand::from_wire)
                .collect::<Vec<_>>(),
            vec![InstanceCommand::Ping, InstanceCommand::ShowTopBar]
        );

        drop(primary);
        let _ = fs::remove_dir_all(&dir);
    }
}
