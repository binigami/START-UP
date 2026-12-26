//! Phone Bridge worker loop, active encrypted transport I/O, liveness, failover,
//! and side-effect dispatching.

use super::{
    continuity::{
        extract_handoff_domain, BeamWireStep, CallMediaCommand, CompletedIncomingBeam,
        FileBeamProgress,
    },
    emit_state,
    gallery_store::{
        copy_file_to_folder_noclobber, deliver_received_file_to_disk, validate_image_magic,
        write_gallery_noclobber,
    },
    host_bt_mac,
    pairing::{OtpAttemptOutcome, PairedDevice, OTP_LOCKOUT_COOLDOWN_SECS, STARTUP_SPP_UUID},
    probe_transport_readiness,
    protocol::{
        BridgeMessage, FramePoll, PhoneClipboardItem, PhoneNotification, TransportKind, WireFrame,
        DEFAULT_GALLERY_LIMIT,
    },
    session_crypto::{
        handshake_incoming_v2, EncryptedFrameReader, IncomingHandshakeV2, SessionCipher,
    },
    transport::{
        backoff_duration, discovery_reply_json, try_connect_failover, BridgeStream,
        ConnectionState, SystemConnector, ACTIVE_READ_TIMEOUT, ACTIVE_WRITE_TIMEOUT,
        DISCONNECTED_MESSAGE, DISCOVERY_PROBE, LIVENESS_TIMEOUT, PING_INTERVAL,
    },
    unix_now, InnerState,
};
use std::{
    fs,
    net::{TcpListener, UdpSocket},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Condvar, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};

#[derive(Debug)]
pub(crate) enum IncomingEffect {
    None,
    Updated,
    Clipboard {
        generation: u64,
        seq: u32,
        item: PhoneClipboardItem,
        auto_copy: bool,
        phone_name: String,
        op_id: Option<String>,
    },
    ClipboardImage {
        generation: u64,
        dib: Option<Arc<Vec<u8>>>,
        seq: u32,
        id: String,
        summary: String,
        source: String,
        width: u32,
        height: u32,
        thumb_data_url: String,
        bytes: Arc<Vec<u8>>,
        timestamp: u64,
        sensitive: bool,
        auto_copy: bool,
        phone_name: String,
        op_id: Option<String>,
    },
    ClipboardReplay {
        timestamp: u64,
        op_id: Option<String>,
    },
    ClipboardRejected {
        timestamp: u64,
        op_id: Option<String>,
    },
    Notification(PhoneNotification),
    SaveGalleryFile {
        photo_id: String,
        raw_name: String,
        ext: &'static str,
        bytes: Vec<u8>,
    },
    GallerySaveRejected {
        photo_id: String,
        reason: String,
    },
    BeamProgress(FileBeamProgress),
    IncomingBeamRejected {
        transfer_id: String,
        reason: String,
    },
    CompleteIncomingBeam {
        beam: CompletedIncomingBeam,
        phone_name: String,
    },
    HandoffOpen {
        removed: usize,
        op_id: String,
        url: String,
        title: Option<String>,
        source_app: Option<String>,
        timestamp_sec: Option<u64>,
        phone_name: String,
    },
    HandoffRejected {
        op_id: String,
        reason: String,
    },
    CallState {
        state: String,
        caller_name: Option<String>,
        number_hint: Option<String>,
        timestamp: u64,
    },
    Unpaired,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SessionExit {
    Shutdown,
    Unpaired,
    LinkLost,
}

fn validate_otp_from_state(
    inner: &Arc<Mutex<InnerState>>,
    gen_id: u64,
    verify: &dyn Fn(&str) -> bool,
) -> Option<String> {
    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
    let now = unix_now();
    if now < guard.otp_cooldown_until {
        return None;
    }
    if guard.config.paired.is_some() || guard.worker_generation != gen_id {
        return None;
    }
    let challenge = guard.active_otp.as_mut()?;
    let outcome = challenge.verify_attempt(verify, now);
    match outcome {
        OtpAttemptOutcome::Accepted => {
            guard.active_otp = None;
            guard.otp_cooldown_until = 0;
            let mut next = guard.config.clone();
            next.rotate_token();
            next.save_to(&guard.config_path).ok()?;
            guard.config = next;
            Some(guard.config.token.clone())
        }
        OtpAttemptOutcome::LockedOut => {
            guard.active_otp = None;
            guard.otp_cooldown_until = now.saturating_add(OTP_LOCKOUT_COOLDOWN_SECS);
            None
        }
        OtpAttemptOutcome::Expired => {
            guard.active_otp = None;
            None
        }
        OtpAttemptOutcome::Invalid { .. } => None,
    }
}

struct PreAuth<'a> {
    stream: &'a mut dyn BridgeStream,
    deadline: Instant,
}
impl PreAuth<'_> {
    fn limit(&self) -> std::io::Result<()> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left < Duration::from_millis(1) {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.stream.set_io_timeouts(left, left);
        Ok(())
    }
}
impl std::io::Read for PreAuth<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.limit()?;
        self.stream.read(buf)
    }
}
impl std::io::Write for PreAuth<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.limit()?;
        self.stream.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.limit()?;
        self.stream.flush()
    }
}

#[allow(clippy::too_many_arguments)]
fn accept_incoming_session(
    app: &AppHandle,
    inner: &Arc<Mutex<InnerState>>,
    shutdown: &Arc<AtomicBool>,
    gen_id: u64,
    transport: TransportKind,
    peer_ip: Option<String>,
    peer_bt_mac: Option<String>,
    expected_token: &str,
    pc_device_id: &str,
    pc_name: &str,
    mut stream: Box<dyn BridgeStream>,
) -> Option<SessionExit> {
    let mut limited = PreAuth {
        stream: &mut *stream,
        deadline: Instant::now() + Duration::from_secs(5),
    };
    let handshake =
        handshake_incoming_v2(&mut limited, expected_token, pc_device_id, pc_name, |otp| {
            validate_otp_from_state(inner, gen_id, otp)
        });
    let Ok(result) = handshake else {
        return None;
    };
    let used_existing_token = matches!(&result, IncomingHandshakeV2::Authenticated { .. });
    let (peer_id, phone_name, reported_mac, mut cipher) = match result {
        IncomingHandshakeV2::Authenticated {
            peer_id,
            phone_name,
            bt_mac,
            cipher,
        }
        | IncomingHandshakeV2::OtpPaired {
            peer_id,
            phone_name,
            bt_mac,
            cipher,
        } => (peer_id, phone_name, bt_mac, cipher),
    };
    cipher.peer_id.clone_from(&peer_id);
    let merged_bt_mac = reported_mac.or(peer_bt_mac);
    let session_gen = {
        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.worker_generation != gen_id || shutdown.load(Ordering::Acquire) {
            return None;
        }
        if (used_existing_token && guard.config.token != expected_token)
            || peer_id.trim().is_empty()
            || peer_id.len() > 256
            || guard
                .config
                .paired
                .as_ref()
                .is_some_and(|p| !p.peer_device_id.is_empty() && p.peer_device_id != peer_id)
        {
            return None;
        }
        let prev_mac = guard
            .config
            .paired
            .as_ref()
            .and_then(|p| p.phone_bt_mac.clone());
        let prev_ip = guard.config.paired.as_ref().and_then(|p| p.last_ip.clone());
        let prev_serial = guard
            .config
            .paired
            .as_ref()
            .and_then(|p| p.usb_serial.clone());
        let paired = PairedDevice {
            peer_device_id: peer_id,
            phone_name: phone_name.clone(),
            phone_bt_mac: merged_bt_mac.or(prev_mac),
            last_ip: peer_ip.or(prev_ip),
            usb_serial: prev_serial,
            paired_at: unix_now(),
        };
        let mut next = guard.config.clone();
        next.paired = Some(paired);
        next.save_to(&guard.config_path).ok()?;
        guard.config = next;
        guard.pairing_leases.clear();
        guard.active_otp = None;
        guard.session_generation = guard.session_generation.wrapping_add(1);
        let sgen = guard.session_generation;
        guard.connection = ConnectionState::Connected {
            transport,
            phone_name,
            battery_pct: None,
            charging: false,
        };
        guard.transports = probe_transport_readiness(Some(transport), false);
        if transport == TransportKind::Bluetooth {
            guard.bt_verified = true;
        }
        sgen
    };
    emit_state(app, inner);
    Some(serve_connected_stream(
        app,
        inner,
        shutdown,
        gen_id,
        session_gen,
        transport,
        stream,
        cipher,
    ))
}

fn discovery_route_allowed(peer: std::net::SocketAddr) -> bool {
    // Use the system route to the probe sender. UDP connect sends no datagram.
    let Ok(route) = UdpSocket::bind(("0.0.0.0", 0)) else {
        return false;
    };
    if route.connect(peer).is_err() {
        return false;
    }
    let Ok(local) = route.local_addr() else {
        return false;
    };
    super::host_ips().contains(&local.ip().to_string())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_bridge_worker(
    app: AppHandle,
    inner: Arc<Mutex<InnerState>>,
    wake: Arc<Condvar>,
    shutdown: Arc<AtomicBool>,
    gen_id: u64,
    port: u16,
    pc_name: String,
    device_id: String,
) {
    let tcp_listener = TcpListener::bind(("0.0.0.0", port)).ok();
    if let Some(ref l) = tcp_listener {
        let _ = l.set_nonblocking(true);
    }
    let udp_sock = UdpSocket::bind(("0.0.0.0", port)).ok();
    if let Some(ref u) = udp_sock {
        let _ = u.set_nonblocking(true);
    }
    #[cfg(windows)]
    let bt_listener =
        crate::platform::windows::bluetooth::RfcommListener::bind_and_register(STARTUP_SPP_UUID)
            .ok();

    let mut attempt: u32 = 0;

    loop {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        let (cfg_snapshot, is_paired, pairing_listening, otp_active) = {
            let guard = inner.lock().unwrap_or_else(|e| e.into_inner());
            if guard.worker_generation != gen_id {
                break;
            }
            let now = unix_now();
            let otp_live = guard
                .active_otp
                .as_ref()
                .is_some_and(|o| !o.is_expired(now));
            (
                guard.config.clone(),
                guard.config.paired.is_some(),
                !guard.pairing_leases.is_empty(),
                otp_live,
            )
        };

        // Service UDP LAN/hotspot discovery probes (zero-IP v2 beacon) without blocking.
        if let Some(ref u) = udp_sock {
            let mut buf = [0u8; 128];
            if let Ok((n, peer)) = u.recv_from(&mut buf) {
                if &buf[..n] == DISCOVERY_PROBE && discovery_route_allowed(peer) {
                    let bt_mac = host_bt_mac();
                    let reply = discovery_reply_json(
                        &pc_name,
                        &device_id,
                        port,
                        bt_mac.as_deref(),
                        pairing_listening || otp_active,
                    );
                    let _ = u.send_to(&reply, peer);
                }
            }
        }

        // Check for incoming TCP connection from phone (Wi-Fi / Hotspot / QR / OTP pair).
        if let Some(ref listener) = tcp_listener {
            if let Ok((stream, peer_addr)) = listener.accept() {
                let _ = stream.set_nonblocking(false);
                let started = Instant::now();
                if let Some(exit) = accept_incoming_session(
                    &app,
                    &inner,
                    &shutdown,
                    gen_id,
                    TransportKind::Wifi,
                    Some(peer_addr.ip().to_string()),
                    None,
                    &cfg_snapshot.token,
                    &device_id,
                    &pc_name,
                    Box::new(stream),
                ) {
                    if started.elapsed() >= Duration::from_secs(5) {
                        attempt = 0;
                    }
                    if exit != SessionExit::LinkLost {
                        continue;
                    }
                }
            }
        }

        // Check for incoming Windows Bluetooth RFCOMM connection (paired reconnect OR Bluetooth-only 6-digit OTP).
        #[cfg(windows)]
        if let Some(ref listener) = bt_listener {
            if let Some((stream, peer_mac)) = listener.accept_nonblocking() {
                let started = Instant::now();
                if let Some(exit) = accept_incoming_session(
                    &app,
                    &inner,
                    &shutdown,
                    gen_id,
                    TransportKind::Bluetooth,
                    None,
                    peer_mac,
                    &cfg_snapshot.token,
                    &device_id,
                    &pc_name,
                    Box::new(stream),
                ) {
                    if started.elapsed() >= Duration::from_secs(5) {
                        attempt = 0;
                    }
                    if exit != SessionExit::LinkLost {
                        continue;
                    }
                }
            }
        }

        // If paired, attempt active 3-tier outbound failover (Wi-Fi 2.5s -> BT 3s -> USB 2.5s).
        if let Some(paired) = cfg_snapshot.paired.as_ref() {
            {
                let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                if guard.worker_generation != gen_id {
                    break;
                }
                guard.connection = ConnectionState::Connecting {
                    attempt: attempt.saturating_add(1),
                };
                guard.transports.active = "none".into();
            }
            emit_state(&app, &inner);

            let connector = SystemConnector::new(pc_name.clone());
            match try_connect_failover(&connector, &cfg_snapshot, paired) {
                Ok((connected, _tried)) => {
                    let maybe_sgen = {
                        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                        let peer = &connected.cipher.peer_id;
                        if guard.worker_generation != gen_id
                            || guard.config != cfg_snapshot
                            || peer.trim().is_empty()
                            || peer.len() > 256
                            || (!paired.peer_device_id.is_empty() && paired.peer_device_id != *peer)
                        {
                            None
                        } else {
                            let mut next = cfg_snapshot.clone();
                            if let Some(device) = next.paired.as_mut() {
                                device.peer_device_id = peer.clone();
                                if let Some(serial) = connected.stream.usb_serial() {
                                    device.usb_serial = Some(serial.into());
                                }
                            }
                            if next != guard.config {
                                if let Err(err) = next.save_to(&guard.config_path) {
                                    eprintln!("Could not persist authenticated device: {err}");
                                    break;
                                }
                                guard.config = next;
                            }
                            guard.session_generation = guard.session_generation.wrapping_add(1);
                            let sgen = guard.session_generation;
                            guard.connection = ConnectionState::Connected {
                                transport: connected.transport,
                                phone_name: paired.phone_name.clone(),
                                battery_pct: None,
                                charging: false,
                            };
                            guard.transports =
                                probe_transport_readiness(Some(connected.transport), false);
                            if connected.transport == TransportKind::Bluetooth {
                                guard.bt_verified = true;
                            }
                            Some(sgen)
                        }
                    };
                    let Some(session_gen) = maybe_sgen else {
                        break;
                    };
                    emit_state(&app, &inner);
                    let started = Instant::now();
                    let exit = serve_connected_stream(
                        &app,
                        &inner,
                        &shutdown,
                        gen_id,
                        session_gen,
                        connected.transport,
                        connected.stream,
                        connected.cipher,
                    );
                    if started.elapsed() >= Duration::from_secs(5) {
                        attempt = 0;
                    }
                    if exit == SessionExit::Unpaired || exit == SessionExit::Shutdown {
                        continue;
                    }
                }
                Err(tried) => {
                    {
                        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.worker_generation != gen_id {
                            break;
                        }
                        guard.connection = ConnectionState::Disconnected {
                            reason: DISCONNECTED_MESSAGE.into(),
                            tried,
                        };
                        guard.transports = probe_transport_readiness(None, false);
                    }
                    emit_state(&app, &inner);
                }
            }
        } else if !pairing_listening {
            break;
        }

        let wait = if is_paired {
            let d = backoff_duration(attempt);
            attempt = attempt.saturating_add(1);
            d
        } else {
            Duration::from_millis(200)
        };

        let guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.worker_generation != gen_id || shutdown.load(Ordering::Acquire) {
            break;
        }
        let _ = wake.wait_timeout(guard, wait);
    }

    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
    if guard.worker_generation == gen_id {
        guard.worker_running = false;
        guard.pending_actions.clear();
        guard.outbound_tx = None;
        guard.clipboard.fail_all_pending_acks();
        guard.pending_gallery_fetches.clear_all();
    }
}

/// Core encrypted active-session liveness loop parameterized by ping/timeout intervals so unit tests
/// can exercise 7s heartbeat timeout and incremental slow transfers deterministically.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_session_loop<F>(
    stream: &mut Box<dyn BridgeStream>,
    cipher: &mut SessionCipher,
    rx: &mpsc::Receiver<BridgeMessage>,
    shutdown: &AtomicBool,
    ping_interval: Duration,
    liveness_timeout: Duration,
    should_continue: impl FnMut() -> bool,
    on_frame: F,
) -> SessionExit
where
    F: FnMut(WireFrame) -> Option<SessionExit>,
{
    run_session_loop_with_beam(
        stream,
        cipher,
        rx,
        shutdown,
        ping_interval,
        liveness_timeout,
        should_continue,
        || None,
        |_| {},
        on_frame,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_session_loop_with_beam<F, B, P>(
    stream: &mut Box<dyn BridgeStream>,
    cipher: &mut SessionCipher,
    rx: &mpsc::Receiver<BridgeMessage>,
    shutdown: &AtomicBool,
    ping_interval: Duration,
    liveness_timeout: Duration,
    mut should_continue: impl FnMut() -> bool,
    mut next_beam_step: B,
    mut on_beam_progress: P,
    mut on_frame: F,
) -> SessionExit
where
    F: FnMut(WireFrame) -> Option<SessionExit>,
    B: FnMut() -> Option<(BeamWireStep, bool)>,
    P: FnMut(FileBeamProgress),
{
    const STREAMING_READ_TIMEOUT: Duration = Duration::from_millis(20);
    stream.set_io_timeouts(ACTIVE_READ_TIMEOUT, ACTIVE_WRITE_TIMEOUT);
    let mut fast_read_mode = false;
    let mut reader = EncryptedFrameReader::new();
    let mut last_rx_at = Instant::now();
    let mut last_ping_at = Instant::now();

    loop {
        if shutdown.load(Ordering::Acquire) || !should_continue() {
            while let Ok(out_msg) = rx.try_recv() {
                if matches!(out_msg, BridgeMessage::Unpair) {
                    let _ = cipher.write_json_frame(stream, &out_msg);
                    break;
                }
            }
            return SessionExit::Shutdown;
        }

        // 1. Flush any queued PC -> Phone commands; any write error terminates the dead link immediately.
        while let Ok(out_msg) = rx.try_recv() {
            let is_unpair = matches!(out_msg, BridgeMessage::Unpair);
            let result = match &out_msg {
                BridgeMessage::LocalImage {
                    bytes,
                    width,
                    height,
                    seq,
                    timestamp,
                } => {
                    let header = serde_json::json!({
                        "type":"clipboard_image",
                        "mime":"image/png",
                        "width":width,
                        "height":height,
                        "source":"clipboard",
                        "op_id":format!("sync-{seq}"),
                        "timestamp":timestamp
                    });
                    cipher.write_binary_frame(stream, &header, bytes)
                }
                _ => cipher.write_json_frame(stream, &out_msg),
            };
            if result.is_err() {
                return SessionExit::LinkLost;
            }
            if is_unpair {
                return SessionExit::Unpaired;
            }
        }

        // 2. Send lightweight encrypted Ping every 3s to probe half-open sockets (interleaved with beams).
        if last_ping_at.elapsed() >= ping_interval {
            if cipher
                .write_json_frame(stream, &BridgeMessage::Ping { ts: unix_now() })
                .is_err()
            {
                return SessionExit::LinkLost;
            }
            last_ping_at = Instant::now();
        }

        // 2b. Pump at most ONE bounded file beam step (Start or <=256 KiB Chunk) per iteration
        // so large transfers never OOM and never starve Ping/Pong liveness.
        let mut more_beam_work = false;
        if let Some((step, has_more)) = next_beam_step() {
            if !should_continue() {
                continue;
            }
            more_beam_work = has_more;
            match step {
                BeamWireStep::Start { msg, progress } => {
                    if cipher.write_json_frame(stream, &msg).is_err() {
                        return SessionExit::LinkLost;
                    }
                    on_beam_progress(progress);
                }
                BeamWireStep::Chunk {
                    header,
                    payload,
                    progress,
                } => {
                    if cipher
                        .write_binary_frame(stream, &header, &payload)
                        .is_err()
                    {
                        return SessionExit::LinkLost;
                    }
                    on_beam_progress(progress);
                }
                BeamWireStep::Failed {
                    cancel_msg,
                    progress,
                } => {
                    if let Some(cm) = cancel_msg {
                        if cipher.write_json_frame(stream, &cm).is_err() {
                            return SessionExit::LinkLost;
                        }
                    }
                    on_beam_progress(progress);
                }
            }
        }
        if more_beam_work != fast_read_mode {
            fast_read_mode = more_beam_work;
            stream.set_io_timeouts(
                if fast_read_mode {
                    STREAMING_READ_TIMEOUT
                } else {
                    ACTIVE_READ_TIMEOUT
                },
                ACTIVE_WRITE_TIMEOUT,
            );
        }

        // 3. Enforce hard 7s liveness deadline with no incoming bytes/frame/pong.
        if last_rx_at.elapsed() >= liveness_timeout {
            return SessionExit::LinkLost;
        }

        // 4. Incrementally read & decrypt next frame (bounded by socket timeout, never restarts mid-frame).
        match reader.poll(stream, cipher) {
            Ok(FramePoll::Progress) => {
                last_rx_at = Instant::now();
                continue;
            }
            Ok(FramePoll::WouldBlock) => {
                if last_rx_at.elapsed() >= liveness_timeout {
                    return SessionExit::LinkLost;
                }
                continue;
            }
            Ok(FramePoll::Frame(WireFrame::Json(BridgeMessage::Ping { ts }))) => {
                last_rx_at = Instant::now();
                if cipher
                    .write_json_frame(stream, &BridgeMessage::Pong { ts })
                    .is_err()
                {
                    return SessionExit::LinkLost;
                }
            }
            Ok(FramePoll::Frame(WireFrame::Json(BridgeMessage::Pong { .. }))) => {
                last_rx_at = Instant::now();
            }
            Ok(FramePoll::Frame(WireFrame::Json(BridgeMessage::VerifyBtRequest))) => {
                last_rx_at = Instant::now();
                let mac = host_bt_mac();
                let reply = BridgeMessage::VerifyBtResponse {
                    bt_ready: mac.is_some(),
                    pc_bt_mac: mac,
                };
                if cipher.write_json_frame(stream, &reply).is_err() {
                    return SessionExit::LinkLost;
                }
            }
            Ok(FramePoll::Frame(frame)) => {
                last_rx_at = Instant::now();
                if let Some(exit) = on_frame(frame) {
                    return exit;
                }
            }
            Err(_) => return SessionExit::LinkLost,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn serve_connected_stream(
    app: &AppHandle,
    inner: &Arc<Mutex<InnerState>>,
    shutdown: &Arc<AtomicBool>,
    gen_id: u64,
    session_gen: u64,
    transport: TransportKind,
    mut stream: Box<dyn BridgeStream>,
    mut cipher: SessionCipher,
) -> SessionExit {
    let (tx, rx) = mpsc::channel::<BridgeMessage>();
    {
        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.worker_generation != gen_id || guard.session_generation != session_gen {
            return SessionExit::Shutdown;
        }
        guard.pending_actions.clear();
        guard.outbound_tx = Some(tx.clone());
    }

    // Request initial recent gallery thumbnails (24 per page) + verify BT readiness on connect.
    let _ = cipher.write_json_frame(
        &mut stream,
        &BridgeMessage::GalleryListRequest {
            offset: 0,
            limit: DEFAULT_GALLERY_LIMIT,
        },
    );
    let _ = cipher.write_json_frame(&mut stream, &BridgeMessage::VerifyBtRequest);

    let session_peer = cipher.peer_id.clone();
    let exit = run_session_loop_with_beam(
        &mut stream,
        &mut cipher,
        &rx,
        shutdown,
        PING_INTERVAL,
        LIVENESS_TIMEOUT,
        || {
            let guard = inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.worker_generation == gen_id && guard.session_generation == session_gen
        },
        || {
            let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
            if guard.worker_generation != gen_id || guard.session_generation != session_gen {
                return None;
            }
            let phone_name = guard.connected_phone_name();
            let peer = guard.config.paired.as_ref()?.peer_device_id.clone();
            let step = guard
                .file_beams
                .next_step(&phone_name, &peer, session_gen)?;
            let has_more = guard.file_beams.has_ready_work();
            Some((step, has_more))
        },
        |progress| {
            let _ = app.emit_to("notch", "phone:beam_progress", &progress);
        },
        |frame| match frame {
            WireFrame::Json(msg) => {
                let cfg = crate::shelf::config(app);
                if let BridgeMessage::FileBeamStart { transfer_id, .. } = &msg {
                    if !cfg.shelf_enabled {
                        let _ = tx.send(BridgeMessage::FileBeamAck {
                            transfer_id: transfer_id.clone(),
                            ok: false,
                            saved_path: None,
                            reason: Some("File Shelf disabled".into()),
                        });
                        return None;
                    }
                }
                let seq = super::clipboard_seq();
                let effect = {
                    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.worker_generation != gen_id || guard.session_generation != session_gen
                    {
                        return Some(SessionExit::Shutdown);
                    }
                    guard.apply_incoming_at(
                        session_gen,
                        msg,
                        transport,
                        cfg.phone_auto_clipboard,
                        cfg.phone_notifications_enabled,
                        seq,
                    )
                };
                let is_unpaired = matches!(effect, IncomingEffect::Unpaired);
                handle_effect(app, inner, effect);
                if is_unpaired {
                    Some(SessionExit::Unpaired)
                } else {
                    None
                }
            }
            WireFrame::Binary { header, payload } => {
                match header.get("type").and_then(|v| v.as_str()) {
                    Some("gallery_file") => {
                        let photo_id = header
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let name = header
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("photo")
                            .to_string();
                        let auto = crate::shelf::config(app).phone_auto_clipboard;
                        let seq = super::clipboard_seq();
                        let allowed = {
                            let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                            if guard.worker_generation != gen_id
                                || guard.session_generation != session_gen
                            {
                                return Some(SessionExit::Shutdown);
                            }
                            let valid = !photo_id.trim().is_empty()
                                && guard.pending_gallery_fetches.take(session_gen, &photo_id);
                            if valid
                                && guard
                                    .pending_gallery_fetches
                                    .take_clip(session_gen, &photo_id)
                            {
                                let effect = guard.apply_incoming_clipboard_image_at(
                                    &serde_json::json!({"source":"gallery"}),
                                    payload,
                                    auto,
                                    seq,
                                );
                                drop(guard);
                                handle_effect(app, inner, effect);
                                return None;
                            }
                            valid
                        };
                        if allowed {
                            let effect = match validate_image_magic(&payload) {
                                Some((_mime, ext)) => IncomingEffect::SaveGalleryFile {
                                    photo_id,
                                    raw_name: name,
                                    ext,
                                    bytes: payload,
                                },
                                None => IncomingEffect::GallerySaveRejected {
                                    photo_id,
                                    reason: "Unsupported or invalid image payload".into(),
                                },
                            };
                            handle_effect(app, inner, effect);
                        }
                    }
                    Some("clipboard_image") => {
                        let seq = super::clipboard_seq();
                        let cfg = crate::shelf::config(app);
                        let effect = {
                            let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                            if guard.worker_generation != gen_id
                                || guard.session_generation != session_gen
                            {
                                return Some(SessionExit::Shutdown);
                            }
                            guard.apply_incoming_clipboard_image_at(
                                &header,
                                payload,
                                cfg.phone_auto_clipboard,
                                seq,
                            )
                        };
                        handle_effect(app, inner, effect);
                    }
                    Some("file_beam_chunk") => {
                        let transfer_id = header
                            .get("transfer_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let index = header
                            .get("index")
                            .and_then(|v| v.as_u64())
                            .and_then(|v| u32::try_from(v).ok());
                        let effect = {
                            let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                            if guard.worker_generation != gen_id
                                || guard.session_generation != session_gen
                            {
                                return Some(SessionExit::Shutdown);
                            }
                            match index {
                                Some(idx) => {
                                    match guard.incoming_beams.push_chunk(
                                        &transfer_id,
                                        idx,
                                        &payload,
                                    ) {
                                        Ok(Some(beam)) => IncomingEffect::CompleteIncomingBeam {
                                            beam,
                                            phone_name: guard.connected_phone_name(),
                                        },
                                        Ok(None) => IncomingEffect::None,
                                        Err(reason) => IncomingEffect::IncomingBeamRejected {
                                            transfer_id,
                                            reason,
                                        },
                                    }
                                }
                                None => IncomingEffect::IncomingBeamRejected {
                                    transfer_id,
                                    reason: "Missing chunk index".into(),
                                },
                            }
                        };
                        if let IncomingEffect::CompleteIncomingBeam { beam, phone_name } = effect {
                            queue_delivery(
                                app,
                                inner,
                                &tx,
                                (gen_id, session_gen, &session_peer),
                                beam,
                                phone_name,
                            );
                        } else {
                            handle_effect(app, inner, effect);
                        }
                    }
                    _ => {}
                }
                None
            }
        },
    );

    drop(stream);
    let mut should_emit = false;
    let mut failed_beams = Vec::new();
    let mut call_disconnect_cleanup = None;
    {
        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.worker_generation == gen_id && guard.session_generation == session_gen {
            guard.pending_actions.clear();
            guard.outbound_tx = None;
            guard.pending_ring = None;
            guard.ringing = false;
            guard.clipboard.fail_all_pending_acks();
            guard.pending_gallery_fetches.clear_session(session_gen);
            guard.incoming_beams.clear_all();
            let phone_name = guard.connected_phone_name();
            failed_beams = guard.file_beams.fail_all("Phone disconnected", &phone_name);
            call_disconnect_cleanup = guard.call_tracker.on_disconnect(unix_now());
            guard.transports.active = "none".into();
            if exit == SessionExit::LinkLost && guard.config.paired.is_some() {
                guard.connection = ConnectionState::Connecting { attempt: 1 };
                should_emit = true;
            }
        }
    }
    for prog in failed_beams {
        let _ = app.emit_to("notch", "phone:beam_progress", &prog);
    }
    if let Some(info) = call_disconnect_cleanup {
        let _ = app.emit_to("notch", "phone:call_state", &info);
    }
    if should_emit {
        emit_state(app, inner);
    }
    exit
}

fn emit_gallery_save_result(app: &AppHandle, id: &str, ok: bool, reason: Option<&str>) {
    let payload = if let Some(r) = reason {
        serde_json::json!({ "id": id, "ok": ok, "reason": r })
    } else {
        serde_json::json!({ "id": id, "ok": ok })
    };
    let _ = app.emit_to("notch", "phone:gallery_save_result", payload);
}

fn send_outbound(inner: &Arc<Mutex<InnerState>>, msg: BridgeMessage) {
    let tx = {
        inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .outbound_tx
            .clone()
    };
    if let Some(tx) = tx {
        let _ = tx.send(msg);
    }
}

pub(crate) static ADMISSION: Mutex<()> = Mutex::new(());
type Delivery = Box<dyn FnOnce() + Send>;
fn delivery_queue() -> &'static mpsc::SyncSender<Delivery> {
    static QUEUE: std::sync::OnceLock<mpsc::SyncSender<Delivery>> = std::sync::OnceLock::new();
    QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Delivery>(4);
        let _ = std::thread::Builder::new()
            .name("beam-delivery".into())
            .spawn(move || {
                for job in rx {
                    job()
                }
            });
        tx
    })
}
fn queue_delivery(
    app: &AppHandle,
    inner: &Arc<Mutex<InnerState>>,
    tx: &mpsc::Sender<BridgeMessage>,
    (gen_id, session_gen, session_peer): (u64, u64, &str),
    beam: CompletedIncomingBeam,
    phone_name: String,
) {
    let app = app.clone();
    let state = inner.clone();
    let reply = tx.clone();
    let id = beam.transfer_id.clone();
    let peer = session_peer.to_owned();
    let job = move || {
        let active = || {
            let g = state.lock().unwrap_or_else(|e| e.into_inner());
            !peer.is_empty()
                && g.worker_generation == gen_id
                && g.session_generation == session_gen
                && g.outbound_tx.is_some()
                && g.config.paired.as_ref().map(|p| &p.peer_device_id) == Some(&peer)
        };
        let result = (|| -> Result<_, String> {
            if !active() {
                return Err("Session ended".into());
            }
            beam.temp
                .as_file()
                .sync_all()
                .map_err(|_| "File flush failed")?;
            let dir = state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .gallery_dir
                .clone();
            let _admission = ADMISSION.lock().unwrap_or_else(|e| e.into_inner());
            let cfg = crate::shelf::config(&app);
            if !cfg.shelf_enabled || !active() {
                return Err("Delivery cancelled".into());
            }
            if beam
                .temp
                .as_file()
                .metadata()
                .map_err(|_| "Staging unavailable")?
                .len()
                != beam.total_bytes
            {
                return Err("Incomplete transfer".into());
            }
            crate::shelf::prepare_phone_admission(&app)?;
            deliver_received_file_to_disk(
                |path| {
                    if !active() {
                        return Err("Session ended".into());
                    }
                    let stage =
                        crate::shelf::stage(&app, &[path.to_path_buf()], "phone", 0, false)?;
                    match stage {
                        crate::shelf::StageOutcome::Staged(_) => Ok(()),
                        crate::shelf::StageOutcome::Skipped(reason) => Err(reason),
                    }
                },
                &dir,
                beam.temp,
                &beam.raw_name,
                unix_now(),
                cfg.phone_save_to_folder_enabled,
                &cfg.phone_save_folder_path,
            )
        })();
        let (saved_path, reason) = match result {
            Ok(d) => {
                crate::usage_receipt::add(&app, crate::usage_receipt::Metric::Beamed, 1);
                let label = if d.folder_path.is_some() {
                    "Shelf + Folder"
                } else {
                    "Shelf"
                };
                let warning = d
                    .folder_warning
                    .map(|_| "Saved to Shelf, folder copy failed".to_string());
                let _ = app.emit_to(
                    "notch",
                    "phone:toast",
                    serde_json::json!({
                        "title": format!("Received from {phone_name}"),
                        "text": warning.as_deref().unwrap_or(label),
                        "source": "phone",
                        "timestamp": unix_now()
                    }),
                );
                (Some(label.to_string()), warning)
            }
            Err(_) => {
                crate::record_error("beam_delivery_failed");
                (None, Some("Shelf delivery failed".to_string()))
            }
        };
        if active() {
            let _ = reply.send(BridgeMessage::FileBeamAck {
                transfer_id: beam.transfer_id,
                ok: saved_path.is_some(),
                saved_path,
                reason,
            });
        }
    };
    if delivery_queue().try_send(Box::new(job)).is_err() {
        let _ = tx.send(BridgeMessage::FileBeamAck {
            transfer_id: id,
            ok: false,
            saved_path: None,
            reason: Some("Delivery busy".into()),
        });
    }
}
#[cfg(windows)]
fn mirror(
    app: &AppHandle,
    inner: &Arc<Mutex<InnerState>>,
    generation: u64,
    seq: u32,
    data: &[u8],
    dib: Option<&[u8]>,
    sensitive: bool,
) -> bool {
    let cfg = crate::shelf::config(app);
    if !cfg.phone_bridge_enabled || !cfg.phone_auto_clipboard {
        return false;
    }
    // Win32 calls and contention never run under bridge state lock. If the
    // paired session changes mid-write, do not update the replacement peer's sync state.
    if inner.lock().unwrap_or_else(|e| e.into_inner()).session_generation != generation { return false; }
    if let Ok(written) = crate::platform::windows::transfer::mirror(data, dib, Some(seq), sensitive) {
        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        if generation != guard.session_generation { return false; }
        guard
            .clipboard
            .sync
            .applied(crate::clipboard::hash(data), written);
        true
    } else {
        false
    }
}
fn handle_effect(app: &AppHandle, inner: &Arc<Mutex<InnerState>>, effect: IncomingEffect) {
    match effect {
        IncomingEffect::None => {}
        IncomingEffect::Updated | IncomingEffect::Unpaired => {
            emit_state(app, inner);
        }
        IncomingEffect::ClipboardReplay { timestamp, op_id } => send_outbound(
            inner,
            BridgeMessage::ClipboardAck {
                ok: true,
                timestamp,
                op_id,
                status: Some("stored_only".into()),
                preview: None,
            },
        ),
        IncomingEffect::ClipboardRejected { timestamp, op_id } => {
            send_outbound(
                inner,
                BridgeMessage::ClipboardAck {
                    ok: false,
                    timestamp,
                    op_id,
                    status: Some("rejected".into()),
                    preview: None,
                },
            );
        }
        IncomingEffect::Clipboard {
            generation,
            seq,
            item,
            auto_copy,
            phone_name,
            op_id,
        } => {
            if inner.lock().unwrap_or_else(|e| e.into_inner()).session_generation != generation { return; }
            let (ack_ok, ack_status, copied) = if auto_copy {
                #[cfg(windows)]
                {
                    let ok = mirror(app, inner, generation, seq, item.text.as_bytes(), None, item.sensitive);
                    if ok {
                        (true, "copied", true)
                    } else {
                        (false, "write_failed", false)
                    }
                }
                #[cfg(not(windows))]
                {
                    (false, "write_failed", false)
                }
            } else {
                (true, "stored_only", false)
            };

            if inner.lock().unwrap_or_else(|e| e.into_inner()).session_generation != generation { return; }
            let preview = item.preview();
            send_outbound(
                inner,
                BridgeMessage::ClipboardAck {
                    ok: ack_ok,
                    timestamp: item.timestamp,
                    op_id,
                    status: Some(ack_status.into()),
                    preview: if preview.is_empty() {
                        None
                    } else {
                        Some(preview)
                    },
                },
            );

            if !crate::safe_mode::active() {
            let _ = app.emit_to(
                "notch",
                "phone:clipboard",
                serde_json::json!({
                    "kind": "text",
                    "text": item.preview(),"id":item.id,"sensitive":item.sensitive,
                    "timestamp": item.timestamp,
                    "auto_copied": copied,
                    "status": ack_status,
                    "phone_name": phone_name,
                }),
            );
            }
            emit_state(app, inner);
        }
        IncomingEffect::ClipboardImage {
            generation,
            seq,
            dib,
            id,
            summary,
            source,
            width,
            height,
            thumb_data_url,
            bytes,
            timestamp,
            sensitive,
            auto_copy,
            phone_name,
            op_id,
        } => {
            if inner.lock().unwrap_or_else(|e| e.into_inner()).session_generation != generation { return; }
            let (ack_ok, ack_status, copied) = if auto_copy {
                #[cfg(windows)]
                {
                    if dib
                        .as_ref()
                        .is_some_and(|d| mirror(app, inner, generation, seq, &bytes, Some(d), sensitive))
                    {
                        (true, "copied", true)
                    } else {
                        (false, "write_failed", false)
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = &bytes;
                    (false, "write_failed", false)
                }
            } else {
                let _ = &bytes;
                (true, "stored_only", false)
            };

            if inner.lock().unwrap_or_else(|e| e.into_inner()).session_generation != generation { return; }
            send_outbound(
                inner,
                BridgeMessage::ClipboardAck {
                    ok: ack_ok,
                    timestamp,
                    op_id,
                    status: Some(ack_status.into()),
                    preview: Some(summary.clone()),
                },
            );

            if !crate::safe_mode::active() {
            let _ = app.emit_to(
                "notch",
                "phone:clipboard",
                serde_json::json!({
                    "kind": "image",
                    "id": id,
                    "text": summary,
                    "source": source,
                    "width": width,
                    "height": height,
                    "thumb_data_url": if sensitive { String::new() } else { thumb_data_url },
                    "sensitive": sensitive,
                    "timestamp": timestamp,
                    "auto_copied": copied,
                    "status": ack_status,
                    "phone_name": phone_name,
                }),
            );
            }
            emit_state(app, inner);
        }
        IncomingEffect::Notification(notif) => {
            #[cfg(windows)]
            crate::platform::windows::pc_notifications::record_phone_notification(
                &notif.app,
                &notif.title,
                &notif.text,
            );
            let living=crate::shelf::config(app).living;
            if !living.enabled || !living.quiet {
                let _ = app.emit_to("notch", "phone:notification", &notif);
                let _ = app.emit_to(
                    "notch",
                    "notch:notification",
                    serde_json::json!({
                        "id": notif.id,
                        "can_reply":notif.can_reply,
                        "action_revision":notif.action_revision,
                        "source": "phone",
                        "app": notif.app,
                        "title": notif.title,
                        "text": notif.text,
                        "timestamp": notif.timestamp,
                        "icon_b64": notif.icon_b64,
                        "accent_hex": notif.accent_hex,
                    }),
                );
            }
            emit_state(app, inner);
        }
        IncomingEffect::GallerySaveRejected { photo_id, reason } => {
            emit_gallery_save_result(app, &photo_id, false, Some(&reason));
        }
        IncomingEffect::BeamProgress(progress) => {
            if progress.state == "sent" {
                crate::usage_receipt::add(app, crate::usage_receipt::Metric::Beamed, 1)
            }
            let _ = app.emit_to("notch", "phone:beam_progress", &progress);
        }
        IncomingEffect::IncomingBeamRejected {
            transfer_id,
            reason,
        } => {
            send_outbound(
                inner,
                BridgeMessage::FileBeamAck {
                    transfer_id,
                    ok: false,
                    saved_path: None,
                    reason: Some(reason),
                },
            );
        }
        IncomingEffect::CompleteIncomingBeam { .. } => unreachable!("handled by session worker"),
        IncomingEffect::HandoffRejected { op_id, reason } => {
            send_outbound(
                inner,
                BridgeMessage::HandoffAck {
                    op_id,
                    ok: false,
                    reason: Some(reason),
                },
            );
        }
        IncomingEffect::HandoffOpen {
            removed,
            op_id,
            url,
            title,
            source_app,
            timestamp_sec,
            phone_name,
        } => {
            let cfg = crate::shelf::config(app);
            emit_state(app, inner);
            crate::usage_receipt::add(app, crate::usage_receipt::Metric::Links, 1);
            if removed > 0 {
                crate::usage_receipt::add(
                    app,
                    crate::usage_receipt::Metric::Stripped,
                    removed as u64,
                )
            }
            let domain = extract_handoff_domain(&url);
            if cfg.phone_auto_open_links {
                match crate::platform::launcher::open_url(&url) {
                    Ok(()) => {
                        send_outbound(
                            inner,
                            BridgeMessage::HandoffAck {
                                op_id: op_id.clone(),
                                ok: true,
                                reason: None,
                            },
                        );
                        let _ = app.emit_to(
                            "notch",
                            "phone:handoff",
                            serde_json::json!({
                                "op_id": op_id,
                                "url": url,
                                "title": title,
                                "source_app": source_app,
                                "domain": domain,
                                "timestamp_sec": timestamp_sec,
                                "phone_name": phone_name,
                                "auto_opened": true,
                                "timestamp": unix_now(),
                            }),
                        );
                    }
                    Err(err) => {
                        send_outbound(
                            inner,
                            BridgeMessage::HandoffAck {
                                op_id,
                                ok: false,
                                reason: Some(err),
                            },
                        );
                    }
                }
            } else {
                send_outbound(
                    inner,
                    BridgeMessage::HandoffAck {
                        op_id: op_id.clone(),
                        ok: true,
                        reason: None,
                    },
                );
                let _ = app.emit_to(
                    "notch",
                    "phone:handoff",
                    serde_json::json!({
                        "op_id": op_id,
                        "url": url,
                        "title": title,
                        "source_app": source_app,
                        "domain": domain,
                        "timestamp_sec": timestamp_sec,
                        "phone_name": phone_name,
                        "auto_opened": false,
                        "timestamp": unix_now(),
                    }),
                );
            }
        }
        IncomingEffect::CallState {
            state,
            caller_name,
            number_hint,
            timestamp,
        } => {
            let cfg = crate::shelf::config(app);
            let is_playing = crate::media_hud::is_playing(app);
            let transition = {
                let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                guard.call_tracker.on_call_state(
                    &state,
                    caller_name,
                    number_hint,
                    timestamp,
                    cfg.phone_call_autopause,
                    is_playing,
                )
            };
            if let Some((cmd, mut info)) = transition {
                match cmd {
                    CallMediaCommand::Pause => {
                        let paused_session = crate::media_hud::pause_for_call(app);
                        if paused_session.is_some() {
                            crate::usage_receipt::add(app, crate::usage_receipt::Metric::Paused, 1)
                        }
                        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                        guard.call_tracker.record_paused_session(paused_session);
                        info.media_paused = paused_session.is_some();
                    }
                    CallMediaCommand::Resume(session_id) => {
                        let _ = crate::media_hud::resume_from_call(app, session_id);
                    }
                    CallMediaCommand::None => {}
                }
                let _ = app.emit_to("notch", "phone:call_state", &info);
            }
        }
        IncomingEffect::SaveGalleryFile {
            photo_id,
            raw_name,
            ext,
            bytes,
        } => {
            let cfg = crate::shelf::config(app);
            if !cfg.shelf_enabled {
                emit_gallery_save_result(
                    app,
                    &photo_id,
                    false,
                    Some("File Shelf is disabled in Settings"),
                );
                return;
            }
            let dir = {
                inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .gallery_dir
                    .clone()
            };
            let _admission = ADMISSION.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(reason) = crate::shelf::prepare_phone_admission(app) {
                emit_gallery_save_result(app, &photo_id, false, Some(&reason));
                return;
            }
            // Write/flush/publish the incoming copy before any new eviction. Shelf::stage
            // plans victims and durably commits its index before unlinking old copies.
            match write_gallery_noclobber(&dir, &raw_name, ext, &bytes, unix_now()) {
                Ok(target) => {
                    match crate::shelf::stage(app, std::slice::from_ref(&target), "phone", 0, false)
                    {
                        Ok(crate::shelf::StageOutcome::Staged(id)) => {
                            debug_assert!(!id.is_empty());
                            if cfg.phone_save_to_folder_enabled
                                && !cfg.phone_save_folder_path.trim().is_empty()
                            {
                                let folder_name = format!(
                                    "{}.{ext}",
                                    target
                                        .file_stem()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or(&raw_name)
                                );
                                if let Err(err) = copy_file_to_folder_noclobber(
                                    &target,
                                    std::path::Path::new(cfg.phone_save_folder_path.trim()),
                                    &folder_name,
                                    unix_now(),
                                ) {
                                    let _ = app.emit_to(
                                        "notch",
                                        "phone:toast",
                                        serde_json::json!({
                                            "title": "Saved to File Shelf",
                                            "text": format!("Folder copy skipped: {err}"),
                                            "source": "phone",
                                            "timestamp": unix_now(),
                                        }),
                                    );
                                }
                            }
                            emit_gallery_save_result(app, &photo_id, true, None);
                        }
                        Ok(crate::shelf::StageOutcome::Skipped(reason)) | Err(reason) => {
                            let _ = fs::remove_file(&target);
                            emit_gallery_save_result(app, &photo_id, false, Some(&reason));
                        }
                    }
                }
                Err(reason) => {
                    emit_gallery_save_result(app, &photo_id, false, Some(&reason));
                }
            }
        }
    }
}

#[test]
fn partial_reads_then_liveness_timeout() {
    use super::session_crypto::{derive_session_keys, PeerRole};
    struct Paused(std::collections::VecDeque<u8>, bool);
    impl std::io::Read for Paused {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            self.1 = !self.1;
            if self.1 {
                if let Some(x) = self.0.pop_front() {
                    b[0] = x;
                    return Ok(1);
                }
            }
            std::thread::sleep(Duration::from_millis(1));
            Err(std::io::ErrorKind::TimedOut.into())
        }
    }
    impl std::io::Write for Paused {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl BridgeStream for Paused {}
    let keys = derive_session_keys(
        "test-token-256-bit-0123456789abcdef0123456789",
        &[1; 32],
        &[2; 32],
    )
    .unwrap();
    let mut data = Vec::new();
    SessionCipher::new(PeerRole::Phone, &keys)
        .write_json_frame(
            &mut data,
            &BridgeMessage::GalleryListRequest {
                offset: 0,
                limit: 1,
            },
        )
        .unwrap();
    let mut stream: Box<dyn BridgeStream> = Box::new(Paused(data.into(), false));
    let (_tx, rx) = mpsc::channel();
    let mut seen = None;
    assert_eq!(LIVENESS_TIMEOUT, Duration::from_secs(7));
    let exit = run_session_loop(
        &mut stream,
        &mut SessionCipher::new(PeerRole::Pc, &keys),
        &rx,
        &AtomicBool::new(false),
        PING_INTERVAL,
        LIVENESS_TIMEOUT,
        || true,
        |frame| {
            assert!(matches!(
                frame,
                WireFrame::Json(BridgeMessage::GalleryListRequest { limit: 1, .. })
            ));
            seen = Some(Instant::now());
            None
        },
    );
    assert_eq!(exit, SessionExit::LinkLost);
    assert!(seen.unwrap().elapsed() >= Duration::from_millis(6990));
}
