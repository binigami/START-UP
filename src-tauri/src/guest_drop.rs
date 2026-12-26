//! One opt-in, short-lived LAN listener, independent of pairing state.
use crate::phone_bridge::{
    gallery_store, pairing::fill_os_random, protocol::constant_time_eq, qr, unix_now,
};
use std::{
    io::{self, Read, Write},
    net::TcpListener,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use tempfile::NamedTempFile;

const MAX: usize = 100 * 1024 * 1024;
const PAGE: &str = r#"<!doctype html><meta name="viewport" content="width=device-width, initial-scale=1"><title>Guest Web-Drop</title><link rel="stylesheet" href="STYLE"><main><small>START UP / LOCAL TRANSFER</small><h1>Send to File Shelf</h1><p>Up to 10 files · 100 MiB each · 256 MiB per session</p><label>Choose or drop files<input type=file multiple></label><p role=status></p></main><script src="SCRIPT"></script>"#;
const CSS:&str="body{color:white;background:radial-gradient(ellipse at top,#286568,#141831 75%);min-height:100svh;display:grid;place-items:center;margin:0;font:16px system-ui}main{padding:2rem;background:#ffffff14;border:1px solid #ffffff42;border-radius:2rem;backdrop-filter:blur(24px);max-width:75vw}label{display:block;position:relative;padding:2rem;text-align:center;border:1px dashed #8affdf;border-radius:1rem;background:#ffffff14}input{position:absolute;inset:0;width:100%;height:100%;opacity:0}small{color:#8affdf}";
const SCRIPT: &str = r#"const input=document.querySelector('input'),statusLine=document.querySelector('[role=status]');
input.onchange=async()=>{input.disabled=true;try{for(const file of input.files){
statusLine.textContent='Sending '+file.name;
if(file.size>104857600)throw Error('File exceeds 100 MiB');
const r=await fetch(location.pathname+'/upload',{method:'POST',headers:{'X-Filename':encodeURIComponent(file.name)},body:file});
if(!r.ok)throw Error(r.status===429?'Session limit reached':r.status===507?'Shelf capacity reached. Previously saved files are kept.':'Upload failed. Check the session.');
statusLine.textContent='Saved '+file.name;
}}catch(e){statusLine.textContent=e.message}finally{input.value='';input.disabled=false}}"#;

#[derive(Default)]
pub struct Guest(Mutex<Option<Session>>);
struct Session {
    qr: String,
    cancel: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        if let Some(j) = self.worker.take() {
            let _ = j.join();
        }
    }
}
impl Session {
    fn cancel_now(mut self) {
        // Privacy toggle need not wait for a disk flush or a serialized Shelf admission.
        // The worker observes cancellation and cannot accept another request.
        self.cancel.store(true, Ordering::Release);
        drop(self.worker.take());
    }
}
pub fn stop(app: &AppHandle) {
    if let Some(g) = app.try_state::<Guest>() {
        let session = g.0.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(session) = session {
            if crate::safe_mode::active() {
                session.cancel_now();
            } else {
                // On application shutdown, retain the existing bounded socket cancellation
                // and join so no completed Shelf commit is interrupted by explicit Quit.
                drop(session);
            }
        }
    }
}
#[tauri::command]
pub fn guest_drop(
    app: AppHandle,
    window: tauri::WebviewWindow,
    action: String,
) -> Result<String, String> {
    crate::preferences::settings_only(&window)?;
    let state = app.state::<Guest>();
    let mut slot = state.0.lock().map_err(|_| "Guest session unavailable")?;
    if action == "stop" || crate::safe_mode::active() {
        if let Some(session) = slot.take() {
            session.cancel_now();
        }
        if action == "start" {
            return Err("Enable File Shelf outside safe mode first".into());
        }
        return Ok(String::new());
    }
    if slot.as_ref().is_some_and(|s| {
        s.worker
            .as_ref()
            .is_none_or(thread::JoinHandle::is_finished)
    }) {
        *slot = None;
    }
    if action == "start" && slot.is_none() {
        if !crate::shelf::config(&app).shelf_enabled || crate::safe_mode::active() {
            return Err("Enable File Shelf outside safe mode first".into());
        }
        let ip = crate::phone_bridge::host_ips()
            .into_iter()
            .filter_map(|s| s.parse::<std::net::Ipv4Addr>().ok())
            .find(|a| a.is_private())
            .ok_or("Connect to a private Wi-Fi or Ethernet network")?;
        let dir = app
            .path()
            .app_config_dir()
            .map_err(crate::shelf::error)?
            .join("phone_gallery");
        let dest = dir.clone();
        let handle = app.clone();
        let batch = crate::shelf::GuestBatch::begin(&app)?;
        *slot = Some(start(
            TcpListener::bind((ip, 0)).map_err(crate::shelf::error)?,
            dir,
            Duration::from_secs(600),
            move |temp, name, cancel| {
                let _lock = crate::phone_bridge::session::ADMISSION
                    .lock()
                    .map_err(|_| "Shelf busy")?;
                let cfg = crate::shelf::config(&handle);
                if !cfg.shelf_enabled || cancel.load(Ordering::Acquire) || crate::safe_mode::active() {
                    return Err("Guest session ended or Shelf disabled".into());
                }
                crate::shelf::prepare_phone_admission(&handle)?;
                let result = gallery_store::deliver_received_file_to_disk(
                    |path| {
                        if cancel.load(Ordering::Acquire) || crate::safe_mode::active() {
                            return Err("Guest session ended".into());
                        }
                        match batch.stage(path)? {
                            crate::shelf::StageOutcome::Staged(_) => Ok(()),
                            crate::shelf::StageOutcome::Skipped(reason) => Err(reason),
                        }
                    },
                    &dest,
                    temp,
                    name,
                    unix_now(),
                    cfg.phone_save_to_folder_enabled,
                    &cfg.phone_save_folder_path,
                )?;
                crate::usage_receipt::add(&handle, crate::usage_receipt::Metric::Beamed, 1);
                let message = if result.folder_warning.is_some() {
                    "Saved to Shelf, folder copy failed"
                } else if result.folder_path.is_some() {
                    "Saved to Shelf + Folder"
                } else {
                    "Saved to File Shelf"
                };
                if !cancel.load(Ordering::Acquire) && !crate::safe_mode::active() {
                    let _=handle.emit_to("notch","phone:toast",serde_json::json!({"title":"Guest Web-Drop","text":message,"source":"phone","timestamp":unix_now()}));
                }
                Ok(())
            },
        )?);
    }
    if crate::safe_mode::active() {
        if let Some(session) = slot.take() {
            session.cancel_now();
        }
        return Ok(String::new());
    }
    Ok(slot.as_ref().map(|s| s.qr.clone()).unwrap_or_default())
}

struct Server<F> {
    dir: PathBuf,
    path: String,
    host: String,
    until: Instant,
    cancel: Arc<AtomicBool>,
    count: u8,
    accepted_bytes: u64,
    save: F,
}
fn start<F: Fn(NamedTempFile, &str, &AtomicBool) -> Result<(), String> + Send + 'static>(
    listener: TcpListener,
    dir: PathBuf,
    ttl: Duration,
    save: F,
) -> Result<Session, String> {
    let mut secret = [0; 16];
    fill_os_random(&mut secret)?;
    let path = format!("/drop/{:032x}", u128::from_be_bytes(secret));
    let host = listener
        .local_addr()
        .map_err(crate::shelf::error)?
        .to_string();
    let qr = qr::render_svg(&format!("http://{host}{path}"))?;
    let cancel = Arc::new(AtomicBool::new(false));
    listener
        .set_nonblocking(true)
        .map_err(crate::shelf::error)?;
    let mut server = Server {
        dir: dir.join(".staging"),
        path,
        host,
        until: Instant::now() + ttl,
        cancel: cancel.clone(),
        count: 0,
        accepted_bytes: 0,
        save,
    };
    let worker = thread::Builder::new()
        .name("guest-drop".into())
        .spawn(move || server.run(listener))
        .map_err(crate::shelf::error)?;
    Ok(Session {
        worker: Some(worker),
        qr,
        cancel,
    })
}
impl<F: Fn(NamedTempFile, &str, &AtomicBool) -> Result<(), String>> Server<F> {
    fn run(&mut self, listener: TcpListener) {
        while self.active() {
            match listener.accept() {
                Ok((mut socket, _)) => {
                    let timeout = Some(Duration::from_millis(300));
                    if socket
                        .set_nonblocking(false)
                        .and_then(|_| socket.set_read_timeout(timeout))
                        .and_then(|_| socket.set_write_timeout(timeout))
                        .is_err()
                    {
                        continue;
                    }
                    let (code, mime, body) = self
                        .request(&mut socket)
                        .unwrap_or_else(|n| (n, "text/plain", n.to_string()));
                    let response = format!(
                        "HTTP/1.1 {code} Response\r\n\
                         Connection: close\r\n\
                         Cache-Control: no-store\r\n\
                         Referrer-Policy: no-referrer\r\n\
                         X-Content-Type-Options: nosniff\r\n\
                         Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\n\
                         Content-Type: {mime}; charset=utf-8\r\n\
                         Content-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(response.as_bytes());
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(30))
                }
                Err(_) => break,
            }
        }
    }
    fn active(&self) -> bool {
        !self.cancel.load(Ordering::Acquire) && Instant::now() < self.until
    }
    fn request(&mut self, mut reader: impl Read) -> Result<(u16, &'static str, String), u16> {
        let mut reader = io::BufReader::new(&mut reader);
        let mut headers = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !headers.ends_with(b"\r\n\r\n") {
            if !self.active() || Instant::now() > deadline || headers.len() >= 8192 {
                return Err(400);
            }
            let mut b = [0];
            match reader.read(&mut b) {
                Ok(0) => return Err(400),
                Ok(_) => headers.push(b[0]),
                Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => continue,
                Err(_) => return Err(400),
            }
        }
        let mut lines = std::str::from_utf8(&headers).map_err(|_| 400u16)?.lines();
        let mut parts = lines.next().unwrap_or_default().split_whitespace();
        let method = parts.next().unwrap_or_default();
        let route = parts.next().unwrap_or_default();
        let (path, suffix) = route.split_at_checked(self.path.len()).ok_or(404u16)?;
        if !constant_time_eq(path.as_bytes(), self.path.as_bytes()) {
            return Err(404);
        }
        let mut fields = std::collections::HashMap::new();
        for line in lines.filter(|l| !l.is_empty()) {
            let (key, value) = line.split_once(':').ok_or(400u16)?;
            if fields
                .insert(key.trim().to_ascii_lowercase(), value.trim())
                .is_some()
            {
                return Err(400);
            }
        }
        if fields.get("host").copied() != Some(self.host.as_str())
            || fields.contains_key("transfer-encoding")
            || fields
                .get("origin")
                .is_some_and(|v| *v != format!("http://{}", self.host))
        {
            return Err(403);
        }
        match (method, suffix) {
            ("GET", "") => {
                return Ok((
                    200,
                    "text/html",
                    PAGE.replace("STYLE", &format!("{path}/css"))
                        .replace("SCRIPT", &format!("{path}/js")),
                ))
            }
            ("GET", "/css") => return Ok((200, "text/css", CSS.into())),
            ("GET", "/js") => return Ok((200, "text/javascript", SCRIPT.into())),
            ("POST", "/upload") => {}
            _ => return Err(404),
        }
        if self.count >= 10 {
            return Err(429);
        }
        let mut left = fields
            .get("content-length")
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or(411u16)?;
        if left > MAX {
            return Err(413);
        }
        let incoming = left as u64;
        if !batch_fits(self.accepted_bytes, incoming) {
            return Err(507);
        }
        let encoded = fields.get("x-filename").ok_or(400u16)?;
        let mut decoded = vec![];
        let mut chars = encoded.bytes();
        while let Some(b) = chars.next() {
            decoded.push(if b == b'%' {
                let mut digit = || {
                    chars
                        .next()
                        .and_then(|c| (c as char).to_digit(16))
                        .ok_or(400u16)
                };
                (digit()? * 16 + digit()?) as u8
            } else {
                b
            })
        }
        let name = String::from_utf8(decoded).map_err(|_| 400u16)?;
        if let Some(parent) = self.dir.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|_| 500u16)?;
            let meta = std::fs::symlink_metadata(parent).map_err(|_| 500u16)?;
            if !meta.is_dir() || crate::platform::storage::linked(&meta) {
                return Err(500);
            }
        }
        std::fs::create_dir_all(&self.dir).map_err(|_| 500u16)?;
        let meta = std::fs::symlink_metadata(&self.dir).map_err(|_| 500u16)?;
        if !meta.is_dir() || crate::platform::storage::linked(&meta) {
            return Err(500);
        }
        let mut file = NamedTempFile::new_in(&self.dir).map_err(|_| 500u16)?;
        let mut buf = [0; 32768];
        let mut idle = Instant::now();
        while left > 0 {
            if !self.active() || idle.elapsed() > Duration::from_secs(10) {
                return Err(408);
            }
            match reader.read(&mut buf[..left.min(32768)]) {
                Ok(0) => return Err(400),
                Ok(n) => {
                    file.write_all(&buf[..n]).map_err(|_| 500u16)?;
                    left -= n;
                    idle = Instant::now();
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                    ) =>
                {
                    continue
                }
                Err(_) => return Err(400),
            }
        }
        if !self.active() {
            return Err(408);
        }
        file.as_file().sync_all().map_err(|_| 500u16)?;
        if !self.active() {
            return Err(408);
        }
        (self.save)(file, &name, &self.cancel).map_err(|reason| {
            if reason.starts_with("Gallery cache full") || reason.starts_with("Shelf full")
                || reason.starts_with("Gallery cleanup pending") || reason.starts_with("Guest batch")
            {
                507u16
            } else {
                500u16
            }
        })?;
        self.count += 1;
        self.accepted_bytes += incoming;
        Ok((201, "text/plain", "Saved".into()))
    }
}

fn batch_fits(accepted: u64, incoming: u64) -> bool {
    accepted.checked_add(incoming).is_some_and(|total| total <= gallery_store::MAX_GALLERY_DISK_BYTES)
}

#[test]
fn requests() {
    let tmp = tempfile::tempdir().unwrap();
    let mut server = Server {
        dir: tmp.path().join(".staging"),
        path: "/drop/token".into(),
        host: "test".into(),
        until: Instant::now() + Duration::from_secs(5),
        cancel: Arc::default(),
        count: 0,
        accepted_bytes: 0,
        save: |file: NamedTempFile, name: &str, _: &AtomicBool| {
            gallery_store::deliver_received_file_to_disk(
                |_| Ok(()),
                tmp.path(),
                file,
                name,
                42,
                false,
                "",
            )
            .map(|_| ())
        },
    };
    for route in ["/", "/drop/wrong"] {
        assert_eq!(
            server.request(format!("GET {route} HTTP/1.1\r\n\r\n").as_bytes()),
            Err(404)
        );
    }
    let post = |n| {
        format!(
            "POST /drop/token/upload HTTP/1.1\r\nHost: test\r\nContent-Length: {n}\r\nX-Filename: ..%2FCON.txt\r\n\r\nabc"
        )
    };
    assert_eq!(server.request(post(MAX + 1).as_bytes()), Err(413));
    for _ in 0..10 {
        assert_eq!(server.request(post(3).as_bytes()).unwrap().0, 201);
    }
    assert_eq!(server.request(post(3).as_bytes()), Err(429));
    assert_eq!(
        std::fs::read(tmp.path().join("phone_file_42.txt")).unwrap(),
        b"abc"
    );
    assert!(tmp.path().join("phone_file_42 (1).txt").exists());
}
#[test]
fn stop_and_expire() {
    for ttl in [Duration::ZERO, Duration::from_secs(600)] {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        let mut session = start(l, PathBuf::new(), ttl, |_, _, _| Ok(())).unwrap();
        if ttl.is_zero() {
            session.worker.take().unwrap().join().unwrap();
        }
        drop(session);
        assert!(TcpListener::bind(addr).is_ok());
    }
}

#[test]
fn http_loopback() {
    use std::net::TcpStream;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let mut server = Server {
        dir: PathBuf::new(),
        path: "/drop/test".into(),
        host: addr.to_string(),
        until: Instant::now() + Duration::from_secs(10),
        cancel: cancel.clone(),
        count: 0,
        accepted_bytes: 0,
        save: |_: NamedTempFile, _: &str, _: &AtomicBool| Ok(()),
    };
    let worker = thread::spawn(move || server.run(listener));
    for (route, expected) in [
        ("/drop/bad", "404"),
        ("/drop/test", "200"),
        ("/drop/test/js", "200"),
        ("/drop/test/css", "200"),
    ] {
        let mut socket = TcpStream::connect(addr).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        write!(socket, "GET {route} HTTP/1.1\r\nHost: {addr}\r\n\r\n").unwrap();
        let mut response = String::new();
        socket.read_to_string(&mut response).unwrap();
        assert!(response.starts_with(&format!("HTTP/1.1 {expected} ")));
        assert!(response.contains("Cache-Control: no-store\r\n"));
        if route == "/drop/test" {
            assert!(response.contains("src=\"/drop/test/js\""));
        }
    }
    cancel.store(true, Ordering::Release);
    worker.join().unwrap();
}

#[test]
fn batch_quota_is_checked_before_reading_another_body() {
    let mut server = Server {
        dir: PathBuf::new(),
        path: "/drop/test".into(),
        host: "test".into(),
        until: Instant::now() + Duration::from_secs(5),
        cancel: Arc::default(),
        count: 2,
        accepted_bytes: (2 * MAX) as u64,
        save: |_: NamedTempFile, _: &str, _: &AtomicBool| -> Result<(), String> {
            panic!("over-cap upload must never be written")
        },
    };
    let post = format!(
        "POST /drop/test/upload HTTP/1.1\r\nHost: test\r\nContent-Length: {MAX}\r\nX-Filename: third.bin\r\n\r\n"
    );
    assert_eq!(server.request(post.as_bytes()), Err(507));
    assert_eq!(server.count, 2);
    assert!(batch_fits((2 * MAX) as u64, 56 * 1024 * 1024));
    assert!(!batch_fits(u64::MAX, 1));
}

#[test]
fn headers_survive_socket_read_timeouts_until_deadline() {
    struct SlowHeader {
        bytes: std::io::Cursor<Vec<u8>>,
        timeout: bool,
    }
    impl Read for SlowHeader {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.timeout = !self.timeout;
            if self.timeout {
                return Err(io::ErrorKind::TimedOut.into());
            }
            self.bytes.read(&mut buf[..1])
        }
    }
    let mut server = Server {
        dir: PathBuf::new(),
        path: "/drop/test".into(),
        host: "test".into(),
        until: Instant::now() + Duration::from_secs(5),
        cancel: Arc::default(),
        count: 0,
        accepted_bytes: 0,
        save: |_: NamedTempFile, _: &str, _: &AtomicBool| Ok(()),
    };
    let request = SlowHeader {
        bytes: std::io::Cursor::new(b"GET /drop/test HTTP/1.1\r\nHost: test\r\n\r\n".to_vec()),
        timeout: false,
    };
    assert_eq!(server.request(request).unwrap().0, 200);
}
