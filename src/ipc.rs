use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
pub struct IpcInbox {
    pub paths: Mutex<Vec<PathBuf>>,
    pub focus_requested: AtomicBool,
}

pub fn sanitize_instance_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect();
    if cleaned.is_empty() {
        "default".to_string()
    } else {
        cleaned
    }
}

fn ipc_dir() -> PathBuf {
    #[cfg(unix)]
    let base = dirs::runtime_dir()
        .or_else(dirs::config_dir)
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(unix))]
    let base = dirs::config_dir().unwrap_or_else(std::env::temp_dir);
    let dir = base.join("rubedopdf");
    let _ = std::fs::create_dir_all(&dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    dir
}

#[cfg(unix)]
fn socket_path(instance: &str) -> PathBuf {
    ipc_dir().join(format!("ipc-{}.sock", sanitize_instance_name(instance)))
}

#[cfg(unix)]
pub fn try_forward_to_existing(instance: &str, paths: &[PathBuf]) -> bool {
    use std::os::unix::net::UnixStream;
    let sock = socket_path(instance);
    let Ok(mut stream) = UnixStream::connect(&sock) else {
        return false;
    };
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    if paths.is_empty() {
        let _ = writeln!(stream, "FOCUS");
    } else {
        for p in paths {
            let _ = writeln!(stream, "OPEN\t{}", p.to_string_lossy());
        }
    }
    let _ = stream.flush();
    true
}

#[cfg(unix)]
pub fn start_server(instance: &str) -> Option<Arc<IpcInbox>> {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;

    let sock = socket_path(instance);
    if sock.exists() {
        let _ = std::fs::remove_file(&sock);
    }
    let listener = UnixListener::bind(&sock).ok()?;
    let _ = std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600));

    let inbox = Arc::new(IpcInbox::default());
    let inbox_clone = inbox.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let reader = BufReader::new(stream);
            for line in reader.lines().take(64).flatten() {
                if line.len() > 4096 {
                    continue;
                }
                if line == "FOCUS" {
                    inbox_clone.focus_requested.store(true, Ordering::SeqCst);
                } else if let Some(path_str) = line.strip_prefix("OPEN\t") {
                    if !path_str.is_empty() {
                        if let Ok(mut q) = inbox_clone.paths.lock() {
                            q.push(PathBuf::from(path_str));
                        }
                    }
                }
            }
        }
    });
    Some(inbox)
}

#[cfg(not(unix))]
fn info_path(instance: &str) -> PathBuf {
    ipc_dir().join(format!("ipc-{}.info", sanitize_instance_name(instance)))
}

#[cfg(not(unix))]
pub fn try_forward_to_existing(instance: &str, paths: &[PathBuf]) -> bool {
    use std::net::TcpStream;
    let Ok(content) = std::fs::read_to_string(info_path(instance)) else {
        return false;
    };
    let mut lines = content.lines();
    let Some(port_str) = lines.next() else {
        return false;
    };
    let Some(token) = lines.next() else {
        return false;
    };
    let Ok(port) = port_str.trim().parse::<u16>() else {
        return false;
    };
    let Ok(mut stream) = TcpStream::connect(("127.0.0.1", port)) else {
        return false;
    };
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    let _ = writeln!(stream, "{}", token.trim());
    if paths.is_empty() {
        let _ = writeln!(stream, "FOCUS");
    } else {
        for p in paths {
            let _ = writeln!(stream, "OPEN\t{}", p.to_string_lossy());
        }
    }
    let _ = stream.flush();
    true
}

#[cfg(not(unix))]
pub fn start_server(instance: &str) -> Option<Arc<IpcInbox>> {
    use std::net::TcpListener;
    let listener = TcpListener::bind(("127.0.0.1", 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let token = format!("{:x}-{:x}", std::process::id(), nanos);
    let _ = std::fs::write(info_path(instance), format!("{}\n{}\n", port, token));

    let inbox = Arc::new(IpcInbox::default());
    let inbox_clone = inbox.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut lines = BufReader::new(stream).lines();
            let Some(Ok(first)) = lines.next() else {
                continue;
            };
            if first.trim() != token {
                continue;
            }
            for line in lines.take(64).flatten() {
                if line.len() > 4096 {
                    continue;
                }
                if line == "FOCUS" {
                    inbox_clone.focus_requested.store(true, Ordering::SeqCst);
                } else if let Some(path_str) = line.strip_prefix("OPEN\t") {
                    if !path_str.is_empty() {
                        if let Ok(mut q) = inbox_clone.paths.lock() {
                            q.push(PathBuf::from(path_str));
                        }
                    }
                }
            }
        }
    });
    Some(inbox)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_instance_name_strips_path_traversal() {
        assert_eq!(sanitize_instance_name("../evil/../../x"), "evilx");
        assert_eq!(sanitize_instance_name(""), "default");
        assert_eq!(sanitize_instance_name("my_work-1"), "my_work-1");
    }

    #[test]
    fn ipc_round_trip_forwards_paths_and_focus() {
        let inst = format!("test-{}", std::process::id());
        let inbox = start_server(&inst).expect("server should bind");
        assert!(try_forward_to_existing(&inst, &[PathBuf::from("/tmp/a.pdf")]));
        assert!(try_forward_to_existing(&inst, &[]));

        for _ in 0..20 {
            let has_path = inbox.paths.lock().map(|q| !q.is_empty()).unwrap_or(false);
            let has_focus = inbox.focus_requested.load(Ordering::SeqCst);
            if has_path && has_focus {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        let paths = inbox.paths.lock().unwrap();
        assert_eq!(paths.as_slice(), &[PathBuf::from("/tmp/a.pdf")]);
        assert!(inbox.focus_requested.load(Ordering::SeqCst));

        #[cfg(unix)]
        let _ = std::fs::remove_file(socket_path(&inst));
        #[cfg(not(unix))]
        let _ = std::fs::remove_file(info_path(&inst));
    }
}
