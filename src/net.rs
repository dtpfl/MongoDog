#![allow(unsafe_op_in_unsafe_fn, dead_code, static_mut_refs)]

//! Zero-third-party 4-player UDP Lobby networking.
//!
//! Strictly ZERO external servers (no Google, no Cloudflare, no third-party STUN/relays):
//! - Optionally queries only your own OS-verified default-gateway LAN router via UPnP (anti-SSRF).
//! - Direct RFC 8439 ChaCha20-Poly1305 AEAD UDP strictly between Host and up to 3 Guests:
//!   - 128-bit OS CSPRNG lobby key (`BCryptGenRandom`), fail-closed (no weak PRNG fallback).
//!   - 2-step single-use CSPRNG challenge-response join handshake (anti capture-replay / slot exhaustion).
//!   - Per-peer directional 256-bit session keys (`HMAC-SHA256` KDF) with strict source & sequence validation.
//! - Uses `WSAAsyncSelect` so incoming packets wake our existing Win32 message loop (0 extra threads, 0% idle CPU).

use crate::cat::CatConfig;
use crate::crypto::{aead_open, aead_seal, hmac_sha256};
use crate::font::{push_bytes, push_u64};
use crate::input::InputAnim;
use crate::win32::*;
use core::mem;

pub const DEFAULT_PORT: u16 = 42771;
pub const MAX_REMOTE_PEERS: usize = 3; // Host + 3 guests = 4 cats total
pub const PKT_LEN: usize = 76; // 16-byte AAD header + 44-byte ciphertext + 16-byte Poly1305 tag
pub const PEER_TIMEOUT_MS: u64 = 15_000;
pub const KEEPALIVE_MS: u64 = 2_500;
pub const SEND_MIN_GAP_MS: u64 = 28;
const PENDING_JOIN_TTL_MS: u64 = 8_000;

pub const PKT_JOIN: u8 = 1;
pub const PKT_WELCOME: u8 = 2;
pub const PKT_STATE: u8 = 3;
pub const PKT_LEAVE: u8 = 4;
pub const PKT_CHALLENGE: u8 = 5;
pub const PKT_JOIN_ACK: u8 = 6;

const BASE32_ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum NetMode {
    Solo,
    Hosting,
    Joining,
    Joined,
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct LobbyCode {
    pub ext_ip: [u8; 4],
    pub port: u16,
    pub local_ip: [u8; 4],
    pub key: [u8; 16],
}

pub struct RemotePeer {
    pub active: bool,
    pub slot: u8,
    pub addr: SOCKADDR_IN,
    pub cat: CatConfig,
    pub name: [u8; 8],
    pub input_count: u64,
    pub anim: InputAnim,
    pub last_slap_l: u8,
    pub last_slap_r: u8,
    pub has_synced_slap: bool,
    pub rx_key: [u8; 32], // Per-peer Guest->Host ChaCha20-Poly1305 key (C2S)
    pub tx_key: [u8; 32], // Per-peer Host->Guest ChaCha20-Poly1305 key (S2C)
    pub tx_salt: [u8; 8], // Per-peer CSPRNG nonce salt
    pub tx_seq: u32,
    pub last_rx_seq: u32,
    pub has_rx_seq: bool,
    pub last_rx_tick: u64,
}

impl RemotePeer {
    pub const fn empty() -> Self {
        Self {
            active: false,
            slot: 0,
            addr: SOCKADDR_IN {
                sin_family: 0,
                sin_port: 0,
                sin_addr: [0; 4],
                sin_zero: [0; 8],
            },
            cat: CatConfig {
                pattern: 0,
                fur_color: 0,
                accent_color: 1,
                eye_style: 0,
                eye_color: 0,
                mouth_style: 0,
                blush: 0,
                hat: 0,
                glasses: 0,
                collar: 0,
                prop: 0,
                counter_mode: 0,
                scale: 1,
                flags: 0x0A,
                seed: 42,
            },
            name: [0; 8],
            input_count: 0,
            anim: InputAnim::new(),
            last_slap_l: 0,
            last_slap_r: 0,
            has_synced_slap: false,
            rx_key: [0; 32],
            tx_key: [0; 32],
            tx_salt: [0; 8],
            tx_seq: 0,
            last_rx_seq: 0,
            has_rx_seq: false,
            last_rx_tick: 0,
        }
    }

    pub fn name_slice(&self) -> &[u8] {
        let mut n = 0;
        while n < self.name.len() && self.name[n] != 0 {
            n += 1;
        }
        &self.name[..n]
    }
}

#[derive(Clone, Copy)]
struct PendingJoin {
    active: bool,
    addr: SOCKADDR_IN,
    client_nonce: [u8; 8],
    server_challenge: [u8; 8],
    expires_tick: u64,
}

impl PendingJoin {
    const fn empty() -> Self {
        Self {
            active: false,
            addr: SOCKADDR_IN {
                sin_family: 0,
                sin_port: 0,
                sin_addr: [0; 4],
                sin_zero: [0; 8],
            },
            client_nonce: [0; 8],
            server_challenge: [0; 8],
            expires_tick: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct UpnpMapping {
    active: bool,
    router_ip: [u8; 4],
    router_port: u16,
    ctrl_path: [u8; 128],
    ctrl_len: usize,
    is_ppp: bool,
    service_ver: u8,
    mapped_port: u16,
}

impl UpnpMapping {
    const fn empty() -> Self {
        Self {
            active: false,
            router_ip: [0; 4],
            router_port: 0,
            ctrl_path: [0; 128],
            ctrl_len: 0,
            is_ppp: false,
            service_ver: 1,
            mapped_port: 0,
        }
    }

    fn service_urn(&self) -> &'static [u8] {
        if self.is_ppp {
            b"urn:schemas-upnp-org:service:WANPPPConnection:1"
        } else if self.service_ver == 2 {
            b"urn:schemas-upnp-org:service:WANIPConnection:2"
        } else {
            b"urn:schemas-upnp-org:service:WANIPConnection:1"
        }
    }
}

struct UpnpResult {
    mapping: Option<UpnpMapping>,
    ext_ip: [u8; 4],
    cgnat: bool,
}

pub struct NetSession {
    pub wsa_ready: bool,
    pub sock: SOCKET,
    pub mode: NetMode,
    pub my_slot: u8, // 0 when host, 1..=3 when guest
    pub port: u16,
    pub key: [u8; 16],
    pub handshake_key: [u8; 32],
    pub lobby_code_str: [u8; 64],
    pub lobby_code_len: usize,
    pub upnp_ok: bool,
    pub has_ext_ip: bool,
    pub status_msg: [u8; 32],
    pub status_len: usize,
    pub status_until_tick: u64,

    // Guest endpoints & handshake/session state
    pub host_ext_addr: SOCKADDR_IN,
    pub host_local_addr: SOCKADDR_IN,
    pub host_locked_addr: SOCKADDR_IN,
    pub host_locked: bool,
    pub join_stage: u8, // 0 = awaiting CHALLENGE, 1 = awaiting WELCOME
    pub join_stage_tick: u64,
    pub join_nonce: [u8; 8],
    pub server_challenge: [u8; 8],
    pub host_rx_key: [u8; 32], // Host->Guest ChaCha20-Poly1305 key (S2C)
    pub host_tx_key: [u8; 32], // Guest->Host ChaCha20-Poly1305 key (C2S)
    pub tx_salt: [u8; 8],

    pub peers: [RemotePeer; MAX_REMOTE_PEERS],
    pending_joins: [PendingJoin; 4],
    used_join_nonces: [[u8; 8]; 16],
    used_join_nonce_idx: usize,
    pub tx_seq: u32,
    pub host_last_rx_seq: u32,
    pub has_host_rx_seq: bool,
    pub last_tx_tick: u64,
    pub last_host_rx_tick: u64,
    upnp: UpnpMapping,
}

impl NetSession {
    pub const fn new() -> Self {
        Self {
            wsa_ready: false,
            sock: INVALID_SOCKET,
            mode: NetMode::Solo,
            my_slot: 0,
            port: DEFAULT_PORT,
            key: [0; 16],
            handshake_key: [0; 32],
            lobby_code_str: [0; 64],
            lobby_code_len: 0,
            upnp_ok: false,
            has_ext_ip: false,
            status_msg: [0; 32],
            status_len: 0,
            status_until_tick: 0,
            host_ext_addr: SOCKADDR_IN {
                sin_family: 0,
                sin_port: 0,
                sin_addr: [0; 4],
                sin_zero: [0; 8],
            },
            host_local_addr: SOCKADDR_IN {
                sin_family: 0,
                sin_port: 0,
                sin_addr: [0; 4],
                sin_zero: [0; 8],
            },
            host_locked_addr: SOCKADDR_IN {
                sin_family: 0,
                sin_port: 0,
                sin_addr: [0; 4],
                sin_zero: [0; 8],
            },
            host_locked: false,
            join_stage: 0,
            join_stage_tick: 0,
            join_nonce: [0; 8],
            server_challenge: [0; 8],
            host_rx_key: [0; 32],
            host_tx_key: [0; 32],
            tx_salt: [0; 8],
            peers: [RemotePeer::empty(), RemotePeer::empty(), RemotePeer::empty()],
            pending_joins: [
                PendingJoin::empty(),
                PendingJoin::empty(),
                PendingJoin::empty(),
                PendingJoin::empty(),
            ],
            used_join_nonces: [[0; 8]; 16],
            used_join_nonce_idx: 0,
            tx_seq: 0,
            host_last_rx_seq: 0,
            has_host_rx_seq: false,
            last_tx_tick: 0,
            last_host_rx_tick: 0,
            upnp: UpnpMapping::empty(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.mode != NetMode::Solo
    }

    pub fn remote_count(&self) -> usize {
        let mut c = 0;
        let mut i = 0;
        while i < MAX_REMOTE_PEERS {
            if self.peers[i].active {
                c += 1;
            }
            i += 1;
        }
        c
    }

    pub fn total_cats(&self) -> usize {
        1 + self.remote_count()
    }

    pub fn lobby_code(&self) -> &[u8] {
        &self.lobby_code_str[..self.lobby_code_len]
    }

    pub fn set_status(&mut self, text: &[u8], now: u64, duration_ms: u64) {
        let n = text.len().min(self.status_msg.len());
        let mut i = 0;
        while i < n {
            self.status_msg[i] = text[i];
            i += 1;
        }
        self.status_len = n;
        self.status_until_tick = now.saturating_add(duration_ms);
    }

    pub fn active_toast(&self, now: u64) -> Option<&[u8]> {
        if self.status_len > 0 && now < self.status_until_tick {
            Some(&self.status_msg[..self.status_len])
        } else {
            None
        }
    }

    unsafe fn ensure_wsa(&mut self) -> bool {
        if self.wsa_ready {
            return true;
        }
        let mut data = WSADATA { raw: [0; 408] };
        if WSAStartup(0x0202, &mut data) == 0 {
            self.wsa_ready = true;
            true
        } else {
            false
        }
    }

    pub unsafe fn shutdown_all(&mut self) {
        self.leave();
        if self.wsa_ready {
            WSACleanup();
            self.wsa_ready = false;
        }
    }

    unsafe fn send_to_guest(&mut self, slot_idx: usize, pkt_type: u8, wire_slot: u8, payload: &[u8; 44]) {
        if self.sock == INVALID_SOCKET || slot_idx >= MAX_REMOTE_PEERS || !self.peers[slot_idx].active {
            return;
        }
        if self.peers[slot_idx].tx_seq == u32::MAX {
            return;
        }
        self.peers[slot_idx].tx_seq += 1;
        let seq = self.peers[slot_idx].tx_seq;
        let mut pkt = [0u8; PKT_LEN];
        build_wire_packet(
            &mut pkt,
            pkt_type,
            wire_slot,
            seq,
            &self.peers[slot_idx].tx_salt,
            &self.peers[slot_idx].tx_key,
            payload,
        );
        sendto(
            self.sock,
            pkt.as_ptr(),
            PKT_LEN as i32,
            0,
            &self.peers[slot_idx].addr,
            mem::size_of::<SOCKADDR_IN>() as i32,
        );
    }

    unsafe fn broadcast_to_guests(&mut self, pkt_type: u8, wire_slot: u8, payload: &[u8; 44], skip_idx: Option<usize>) {
        let mut i = 0;
        while i < MAX_REMOTE_PEERS {
            if self.peers[i].active && skip_idx != Some(i) {
                self.send_to_guest(i, pkt_type, wire_slot, payload);
            }
            i += 1;
        }
    }

    unsafe fn send_to_host_session(&mut self, pkt_type: u8, payload: &[u8; 44]) {
        if self.sock == INVALID_SOCKET || !self.host_locked || self.tx_seq == u32::MAX {
            return;
        }
        self.tx_seq += 1;
        let mut pkt = [0u8; PKT_LEN];
        build_wire_packet(
            &mut pkt,
            pkt_type,
            self.my_slot,
            self.tx_seq,
            &self.tx_salt,
            &self.host_tx_key,
            payload,
        );
        sendto(
            self.sock,
            pkt.as_ptr(),
            PKT_LEN as i32,
            0,
            &self.host_locked_addr,
            mem::size_of::<SOCKADDR_IN>() as i32,
        );
    }

    pub unsafe fn leave(&mut self) {
        if self.sock != INVALID_SOCKET && self.mode != NetMode::Solo {
            // Best-effort graceful leave notification encrypted with per-peer session key
            if self.mode == NetMode::Hosting {
                self.broadcast_to_guests(PKT_LEAVE, 0, &[0u8; 44], None);
            } else if self.mode == NetMode::Joined && self.host_locked {
                self.send_to_host_session(PKT_LEAVE, &[0u8; 44]);
            }
        }

        if self.upnp.active {
            upnp_delete_mapping(&self.upnp);
            self.upnp = UpnpMapping::empty();
        }
        if self.sock != INVALID_SOCKET {
            closesocket(self.sock);
            self.sock = INVALID_SOCKET;
        }
        self.mode = NetMode::Solo;
        self.my_slot = 0;
        self.key = [0; 16];
        self.handshake_key = [0; 32];
        self.host_rx_key = [0; 32];
        self.host_tx_key = [0; 32];
        self.tx_salt = [0; 8];
        self.join_stage = 0;
        self.join_stage_tick = 0;
        self.join_nonce = [0; 8];
        self.server_challenge = [0; 8];
        self.upnp_ok = false;
        self.has_ext_ip = false;
        self.host_locked = false;
        self.has_host_rx_seq = false;
        self.host_last_rx_seq = 0;
        self.tx_seq = 0;
        self.lobby_code_len = 0;
        let mut i = 0;
        while i < MAX_REMOTE_PEERS {
            self.peers[i] = RemotePeer::empty();
            i += 1;
        }
        let mut j = 0;
        while j < self.pending_joins.len() {
            self.pending_joins[j] = PendingJoin::empty();
            j += 1;
        }
        self.used_join_nonces = [[0; 8]; 16];
        self.used_join_nonce_idx = 0;
    }

    /// Create a zero-third-party Host lobby, bind UDP, attempt gateway-pinned UPnP, copy `MDOG-...` code to clipboard!
    pub unsafe fn create_lobby(
        &mut self,
        hwnd: HWND,
        desired_port: u16,
        explicit_ext_ip: [u8; 4],
        prefer_explicit_ip: bool,
        now: u64,
    ) -> bool {
        self.leave();
        if !self.ensure_wsa() {
            self.set_status(b"NET INIT FAILED", now, 4000);
            return false;
        }

        // Generate 128-bit cryptographically secure random lobby key via OS CSPRNG (fail closed!)
        let mut key = [0u8; 16];
        if !fill_csprng(&mut key) {
            self.set_status(b"CSPRNG FAILED", now, 4000);
            return false;
        }

        let s = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
        if s == INVALID_SOCKET {
            self.set_status(b"SOCKET FAILED", now, 4000);
            return false;
        }
        let _ = disable_udp_connreset(s);

        let port = if desired_port == 0 { DEFAULT_PORT } else { desired_port };
        let mut bind_addr = make_sockaddr([0, 0, 0, 0], port);
        if bind(s, &bind_addr, mem::size_of::<SOCKADDR_IN>() as i32) == SOCKET_ERROR {
            // Fallback to OS-assigned port if desired port is busy
            bind_addr.sin_port = 0;
            if bind(s, &bind_addr, mem::size_of::<SOCKADDR_IN>() as i32) == SOCKET_ERROR {
                closesocket(s);
                self.set_status(b"PORT BIND FAILED", now, 4000);
                return false;
            }
        }

        let mut actual_addr = SOCKADDR_IN::default();
        let mut addr_len = mem::size_of::<SOCKADDR_IN>() as i32;
        getsockname(s, &mut actual_addr, &mut addr_len);
        let actual_port = u16::from_be(actual_addr.sin_port);

        let mut nonblock: u32 = 1;
        ioctlsocket(s, FIONBIO, &mut nonblock);
        WSAAsyncSelect(s, hwnd, WM_APP_NET, FD_READ);

        // Local adapter discovery (strictly local Windows query — zero external packets!)
        let (lan_ip, vpn_ip) = detect_local_ipv4s();
        let best_local = if vpn_ip != [0; 4] { vpn_ip } else { lan_ip };

        // Strictly gateway-pinned local LAN UPnP attempt (zero third-party servers, anti-SSRF!)
        let upnp_res = upnp_try_map(lan_ip, actual_port);
        let mut upnp_ok = false;
        if let Some(mapping) = upnp_res.mapping {
            self.upnp = mapping;
            upnp_ok = true;
        }

        let mut ext_ip = if prefer_explicit_ip { explicit_ext_ip } else { [0; 4] };
        if ext_ip == [0; 4] && upnp_res.ext_ip != [0; 4] {
            ext_ip = upnp_res.ext_ip;
        } else if ext_ip == [0; 4] && !upnp_res.cgnat && explicit_ext_ip != [0; 4] {
            ext_ip = explicit_ext_ip;
        }

        let code = LobbyCode {
            ext_ip,
            port: actual_port,
            local_ip: best_local,
            key,
        };
        self.lobby_code_len = encode_lobby_code(code, &mut self.lobby_code_str);

        self.sock = s;
        self.mode = NetMode::Hosting;
        self.my_slot = 0;
        self.port = actual_port;
        self.key = key;
        self.handshake_key = derive_handshake_key(&key);
        self.upnp_ok = upnp_ok;
        self.has_ext_ip = ext_ip != [0; 4];
        self.last_tx_tick = now;

        copy_ascii_to_clipboard(hwnd, self.lobby_code());

        if upnp_ok && self.has_ext_ip {
            self.set_status(b"CODE COPIED (UPNP OK)", now, 5000);
        } else if upnp_res.cgnat && vpn_ip == [0; 4] && !self.has_ext_ip {
            self.set_status(b"CGNAT! USE VPN/LAN", now, 5500);
        } else if self.has_ext_ip {
            self.set_status(b"CODE COPIED (NO UPNP)", now, 5000);
        } else {
            self.set_status(b"CODE COPIED (LAN/VPN)", now, 5000);
        }
        true
    }

    /// Join an existing lobby by decoding `MDOG-...` directly from the clipboard (0 external servers!).
    pub unsafe fn join_from_clipboard(
        &mut self,
        hwnd: HWND,
        _cat: CatConfig,
        _name: &[u8; 8],
        _input_count: u64,
        _anim: &InputAnim,
        now: u64,
    ) -> bool {
        let mut clip = [0u8; 128];
        let len = read_ascii_from_clipboard(hwnd, &mut clip);
        if len == 0 {
            self.set_status(b"CLIPBOARD EMPTY", now, 3500);
            return false;
        }
        let Some(code) = decode_lobby_code(&clip[..len]) else {
            self.set_status(b"INVALID LOBBY CODE", now, 3500);
            return false;
        };

        self.leave();
        if !self.ensure_wsa() {
            self.set_status(b"NET INIT FAILED", now, 4000);
            return false;
        }

        let mut join_nonce = [0u8; 8];
        let mut tx_salt = [0u8; 8];
        if !fill_csprng(&mut join_nonce) || !fill_csprng(&mut tx_salt) {
            self.set_status(b"CSPRNG FAILED", now, 4000);
            return false;
        }

        let s = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
        if s == INVALID_SOCKET {
            self.set_status(b"SOCKET FAILED", now, 4000);
            return false;
        }
        let _ = disable_udp_connreset(s);

        let bind_addr = make_sockaddr([0, 0, 0, 0], 0);
        if bind(s, &bind_addr, mem::size_of::<SOCKADDR_IN>() as i32) == SOCKET_ERROR {
            closesocket(s);
            self.set_status(b"BIND FAILED", now, 4000);
            return false;
        }
        let mut nonblock: u32 = 1;
        ioctlsocket(s, FIONBIO, &mut nonblock);
        WSAAsyncSelect(s, hwnd, WM_APP_NET, FD_READ);

        self.sock = s;
        self.mode = NetMode::Joining;
        self.my_slot = 0;
        self.port = code.port;
        self.key = code.key;
        self.handshake_key = derive_handshake_key(&code.key);
        self.join_stage = 0;
        self.join_stage_tick = now;
        self.join_nonce = join_nonce;
        self.server_challenge = [0; 8];
        self.tx_salt = tx_salt;
        self.tx_seq = 0;
        self.host_ext_addr = make_sockaddr(code.ext_ip, code.port);
        self.host_local_addr = make_sockaddr(code.local_ip, code.port);
        self.host_locked = false;
        self.last_host_rx_tick = now;
        self.lobby_code_len = encode_lobby_code(code, &mut self.lobby_code_str);

        self.send_join_probe(now);
        self.set_status(b"JOINING LOBBY...", now, 4000);
        true
    }

    unsafe fn send_join_probe(&mut self, now: u64) {
        if self.sock == INVALID_SOCKET {
            return;
        }
        // If challenge-ack timed out (e.g. lost WELCOME), restart with a fresh client nonce.
        if self.join_stage == 1 && now.saturating_sub(self.join_stage_tick) >= 3_600 {
            let mut fresh = [0u8; 8];
            if fill_csprng(&mut fresh) {
                self.join_nonce = fresh;
            }
            self.join_stage = 0;
            self.host_locked = false;
            self.join_stage_tick = now;
        }

        if self.join_stage == 1 && self.host_locked {
            self.send_join_ack(now);
            return;
        }

        let mut payload = [0u8; 44];
        payload[0..8].copy_from_slice(&self.join_nonce);
        let mut nonce_hi = [0u8; 8];
        if !fill_csprng(&mut nonce_hi) {
            return;
        }
        if self.tx_seq == u32::MAX {
            return;
        }
        self.tx_seq += 1;
        let mut pkt = [0u8; PKT_LEN];
        build_wire_packet(&mut pkt, PKT_JOIN, 0, self.tx_seq, &nonce_hi, &self.handshake_key, &payload);

        if self.host_ext_addr.sin_addr != [0; 4] {
            sendto(
                self.sock,
                pkt.as_ptr(),
                PKT_LEN as i32,
                0,
                &self.host_ext_addr,
                mem::size_of::<SOCKADDR_IN>() as i32,
            );
        }
        if self.host_local_addr.sin_addr != [0; 4]
            && self.host_local_addr.sin_addr != self.host_ext_addr.sin_addr
        {
            sendto(
                self.sock,
                pkt.as_ptr(),
                PKT_LEN as i32,
                0,
                &self.host_local_addr,
                mem::size_of::<SOCKADDR_IN>() as i32,
            );
        }
        self.last_tx_tick = now;
    }

    unsafe fn send_join_ack(&mut self, now: u64) {
        if self.sock == INVALID_SOCKET || !self.host_locked || self.tx_seq == u32::MAX {
            return;
        }
        let mut payload = [0u8; 44];
        payload[0..8].copy_from_slice(&self.join_nonce);
        payload[8..16].copy_from_slice(&self.server_challenge);
        let mut nonce_hi = [0u8; 8];
        if !fill_csprng(&mut nonce_hi) {
            return;
        }
        self.tx_seq += 1;
        let mut pkt = [0u8; PKT_LEN];
        build_wire_packet(&mut pkt, PKT_JOIN_ACK, 0, self.tx_seq, &nonce_hi, &self.handshake_key, &payload);
        sendto(
            self.sock,
            pkt.as_ptr(),
            PKT_LEN as i32,
            0,
            &self.host_locked_addr,
            mem::size_of::<SOCKADDR_IN>() as i32,
        );
        self.last_tx_tick = now;
    }

    /// Send local player's state snapshot (throttled unless `force == true`).
    pub unsafe fn send_local_state(
        &mut self,
        cat: CatConfig,
        name: &[u8; 8],
        input_count: u64,
        anim: &InputAnim,
        now: u64,
        force: bool,
    ) {
        if self.sock == INVALID_SOCKET || self.mode == NetMode::Solo {
            return;
        }
        if !force && now.saturating_sub(self.last_tx_tick) < SEND_MIN_GAP_MS {
            return;
        }
        if self.mode == NetMode::Joining {
            self.send_join_probe(now);
            return;
        }

        let payload = pack_state_payload(cat, name, input_count, anim, now, self.total_cats() as u8);
        if self.mode == NetMode::Hosting {
            self.broadcast_to_guests(PKT_STATE, 0, &payload, None);
        } else if self.mode == NetMode::Joined && self.host_locked {
            self.send_to_host_session(PKT_STATE, &payload);
        }
        self.last_tx_tick = now;
    }

    /// Drain all queued UDP packets from Winsock (called on `WM_APP_NET`). Returns `true` if visuals changed.
    pub unsafe fn poll_incoming(
        &mut self,
        local_cat: CatConfig,
        local_name: &[u8; 8],
        local_count: u64,
        local_anim: &InputAnim,
        now: u64,
    ) -> bool {
        if self.sock == INVALID_SOCKET || self.mode == NetMode::Solo {
            return false;
        }

        let mut changed = false;
        let mut pkt = [0u8; PKT_LEN];
        let mut from = SOCKADDR_IN::default();
        let mut count = 0;

        while count < 32 {
            let mut from_len = mem::size_of::<SOCKADDR_IN>() as i32;
            let n = recvfrom(
                self.sock,
                pkt.as_mut_ptr(),
                PKT_LEN as i32,
                0,
                &mut from,
                &mut from_len,
            );
            if n == SOCKET_ERROR {
                let err = WSAGetLastError();
                if err == WSAECONNRESET || err == WSAEMSGSIZE {
                    count += 1;
                    continue;
                }
                break;
            }
            count += 1;
            if n != PKT_LEN as i32 || pkt[0] != b'M' || pkt[1] != b'2' {
                continue;
            }

            match self.mode {
                NetMode::Hosting => {
                    if self.handle_host_packet(
                        &pkt,
                        from,
                        local_cat,
                        local_name,
                        local_count,
                        local_anim,
                        now,
                    ) {
                        changed = true;
                    }
                }
                NetMode::Joining | NetMode::Joined => {
                    if self.handle_guest_packet(
                        &pkt,
                        from,
                        local_cat,
                        local_name,
                        local_count,
                        local_anim,
                        now,
                    ) {
                        changed = true;
                    }
                }
                NetMode::Solo => {}
            }
        }
        changed
    }

    fn is_configured_host(&self, from: &SOCKADDR_IN) -> bool {
        (self.host_ext_addr.sin_addr != [0; 4] && addr_eq(from, &self.host_ext_addr))
            || (self.host_local_addr.sin_addr != [0; 4] && addr_eq(from, &self.host_local_addr))
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn handle_host_packet(
        &mut self,
        pkt: &[u8; PKT_LEN],
        from: SOCKADDR_IN,
        local_cat: CatConfig,
        local_name: &[u8; 8],
        local_count: u64,
        local_anim: &InputAnim,
        now: u64,
    ) -> bool {
        let pkt_type = pkt[2];

        // 1. Handshake Step 1: PKT_JOIN -> issue single-use CSPRNG challenge (NEVER allocates peer slot!)
        if pkt_type == PKT_JOIN {
            let Some((_, _, _, payload)) = parse_wire_packet(pkt, &self.handshake_key) else {
                return false;
            };
            let mut client_nonce = [0u8; 8];
            client_nonce.copy_from_slice(&payload[0..8]);
            if client_nonce == [0; 8] {
                return false;
            }
            // Reject already-consumed client nonces so replayed JOIN packets cannot even touch pending_joins
            let mut u = 0;
            while u < self.used_join_nonces.len() {
                if self.used_join_nonces[u] == client_nonce {
                    return false;
                }
                u += 1;
            }
            let mut server_challenge = [0u8; 8];
            if !fill_csprng(&mut server_challenge) {
                return false;
            }
            let mut nonce_hi = [0u8; 8];
            if !fill_csprng(&mut nonce_hi) {
                return false;
            }

            // Reuse existing pending slot for same `from`, else first expired/free slot, else oldest
            let mut target = 0usize;
            let mut found = false;
            let mut i = 0;
            while i < self.pending_joins.len() {
                if self.pending_joins[i].active && addr_eq(&self.pending_joins[i].addr, &from) {
                    target = i;
                    found = true;
                    break;
                }
                i += 1;
            }
            if !found {
                let mut oldest_exp = u64::MAX;
                let mut j = 0;
                while j < self.pending_joins.len() {
                    if !self.pending_joins[j].active || now > self.pending_joins[j].expires_tick {
                        target = j;
                        break;
                    }
                    if self.pending_joins[j].expires_tick < oldest_exp {
                        oldest_exp = self.pending_joins[j].expires_tick;
                        target = j;
                    }
                    j += 1;
                }
            }

            self.pending_joins[target] = PendingJoin {
                active: true,
                addr: from,
                client_nonce,
                server_challenge,
                expires_tick: now.saturating_add(PENDING_JOIN_TTL_MS),
            };

            let mut chal_pay = [0u8; 44];
            chal_pay[0..8].copy_from_slice(&client_nonce);
            chal_pay[8..16].copy_from_slice(&server_challenge);
            if self.tx_seq == u32::MAX {
                return false;
            }
            self.tx_seq += 1;
            let mut resp = [0u8; PKT_LEN];
            build_wire_packet(
                &mut resp,
                PKT_CHALLENGE,
                0,
                self.tx_seq,
                &nonce_hi,
                &self.handshake_key,
                &chal_pay,
            );
            sendto(
                self.sock,
                resp.as_ptr(),
                PKT_LEN as i32,
                0,
                &from,
                mem::size_of::<SOCKADDR_IN>() as i32,
            );
            return false;
        }

        // 2. Handshake Step 2: PKT_JOIN_ACK -> verify & consume single-use challenge, allocate peer + session keys!
        if pkt_type == PKT_JOIN_ACK {
            let Some((_, _, _, payload)) = parse_wire_packet(pkt, &self.handshake_key) else {
                return false;
            };
            let mut client_nonce = [0u8; 8];
            let mut server_challenge = [0u8; 8];
            client_nonce.copy_from_slice(&payload[0..8]);
            server_challenge.copy_from_slice(&payload[8..16]);

            let mut match_idx: Option<usize> = None;
            let mut i = 0;
            while i < self.pending_joins.len() {
                let p = self.pending_joins[i];
                if p.active
                    && now <= p.expires_tick
                    && addr_eq(&p.addr, &from)
                    && p.client_nonce == client_nonce
                    && p.server_challenge == server_challenge
                {
                    match_idx = Some(i);
                    break;
                }
                i += 1;
            }
            let Some(pi) = match_idx else {
                return false; // Invalid, expired, wrong source, or replayed JOIN_ACK!
            };
            // Single-use: consume challenge & remember client_nonce so replays are rejected immediately
            self.pending_joins[pi] = PendingJoin::empty();
            self.used_join_nonces[self.used_join_nonce_idx] = client_nonce;
            self.used_join_nonce_idx = (self.used_join_nonce_idx + 1) % self.used_join_nonces.len();

            // Reuse existing slot if same source re-joined, else allocate first free slot
            let mut slot_opt: Option<usize> = None;
            let mut j = 0;
            while j < MAX_REMOTE_PEERS {
                if self.peers[j].active && addr_eq(&self.peers[j].addr, &from) {
                    slot_opt = Some(j);
                    break;
                }
                j += 1;
            }
            if slot_opt.is_none() {
                let mut k = 0;
                while k < MAX_REMOTE_PEERS {
                    if !self.peers[k].active {
                        slot_opt = Some(k);
                        break;
                    }
                    k += 1;
                }
            }
            let Some(slot_idx) = slot_opt else {
                return false; // Lobby full (4/4)
            };

            let mut tx_salt = [0u8; 8];
            if !fill_csprng(&mut tx_salt) {
                return false;
            }

            let wire_slot = (slot_idx + 1) as u8;
            let rx_key = derive_session_key(&self.key, b"C2S", &client_nonce, &server_challenge, wire_slot);
            let tx_key = derive_session_key(&self.key, b"S2C", &client_nonce, &server_challenge, wire_slot);

            self.peers[slot_idx] = RemotePeer::empty();
            self.peers[slot_idx].active = true;
            self.peers[slot_idx].slot = wire_slot;
            self.peers[slot_idx].addr = from;
            self.peers[slot_idx].rx_key = rx_key;
            self.peers[slot_idx].tx_key = tx_key;
            self.peers[slot_idx].tx_salt = tx_salt;
            self.peers[slot_idx].tx_seq = 0;
            self.peers[slot_idx].has_rx_seq = false;
            self.peers[slot_idx].last_rx_tick = now;

            // Send WELCOME encrypted under this guest's unique S2C session key
            let host_payload = pack_state_payload(
                local_cat,
                local_name,
                local_count,
                local_anim,
                now,
                self.total_cats() as u8,
            );
            self.send_to_guest(slot_idx, PKT_WELCOME, wire_slot, &host_payload);

            // Also send all other already-connected guests' current cats to the newcomer
            let mut k = 0;
            while k < MAX_REMOTE_PEERS {
                if k != slot_idx && self.peers[k].active {
                    let p_pay = pack_state_payload(
                        self.peers[k].cat,
                        &self.peers[k].name,
                        self.peers[k].input_count,
                        &self.peers[k].anim,
                        now,
                        self.total_cats() as u8,
                    );
                    self.send_to_guest(slot_idx, PKT_STATE, (k + 1) as u8, &p_pay);
                }
                k += 1;
            }
            return true;
        }

        // 3. Session packets (PKT_STATE / PKT_LEAVE): MUST come from an authenticated existing peer!
        let mut idx: Option<usize> = None;
        let mut i = 0;
        while i < MAX_REMOTE_PEERS {
            if self.peers[i].active && addr_eq(&self.peers[i].addr, &from) {
                idx = Some(i);
                break;
            }
            i += 1;
        }
        let Some(slot_idx) = idx else {
            return false; // Unknown sender can NEVER allocate slots or inject state
        };

        let rx_key = self.peers[slot_idx].rx_key;
        let Some((pt, _, seq, payload)) = parse_wire_packet(pkt, &rx_key) else {
            return false;
        };

        // Strict monotonic replay protection (never skipped for established peers!)
        if self.peers[slot_idx].has_rx_seq && !seq_is_newer(seq, self.peers[slot_idx].last_rx_seq) {
            return false;
        }
        self.peers[slot_idx].last_rx_seq = seq;
        self.peers[slot_idx].has_rx_seq = true;

        if pt == PKT_LEAVE {
            let left_slot = (slot_idx + 1) as u8;
            self.peers[slot_idx] = RemotePeer::empty();
            self.broadcast_to_guests(PKT_LEAVE, left_slot, &[0u8; 44], None);
            return true;
        }

        if pt == PKT_STATE {
            let wire_slot = (slot_idx + 1) as u8;
            let visual_changed = apply_payload_to_peer(&mut self.peers[slot_idx], &payload, now);
            self.broadcast_to_guests(PKT_STATE, wire_slot, &payload, Some(slot_idx));
            return visual_changed;
        }

        false
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn handle_guest_packet(
        &mut self,
        pkt: &[u8; PKT_LEN],
        from: SOCKADDR_IN,
        local_cat: CatConfig,
        local_name: &[u8; 8],
        local_count: u64,
        local_anim: &InputAnim,
        now: u64,
    ) -> bool {
        let pkt_type = pkt[2];

        if self.mode == NetMode::Joining {
            // Origin check: while joining, accept packets strictly from configured host endpoints!
            if !self.is_configured_host(&from) {
                return false;
            }

            if pkt_type == PKT_CHALLENGE && self.join_stage == 0 {
                let Some((_, _, _, payload)) = parse_wire_packet(pkt, &self.handshake_key) else {
                    return false;
                };
                if payload[0..8] != self.join_nonce {
                    return false;
                }
                self.server_challenge.copy_from_slice(&payload[8..16]);
                self.host_locked_addr = from;
                self.host_locked = true;
                self.join_stage = 1;
                self.join_stage_tick = now;
                self.last_host_rx_tick = now;
                self.send_join_ack(now);
                return false;
            }

            if pkt_type == PKT_WELCOME && self.join_stage == 1 && self.host_locked && addr_eq(&from, &self.host_locked_addr) {
                let wire_slot = pkt[3];
                if wire_slot < 1 || wire_slot > MAX_REMOTE_PEERS as u8 {
                    return false;
                }
                let rx_key = derive_session_key(&self.key, b"S2C", &self.join_nonce, &self.server_challenge, wire_slot);
                let tx_key = derive_session_key(&self.key, b"C2S", &self.join_nonce, &self.server_challenge, wire_slot);
                let Some((_, _, seq, payload)) = parse_wire_packet(pkt, &rx_key) else {
                    return false;
                };
                self.host_rx_key = rx_key;
                self.host_tx_key = tx_key;
                self.host_last_rx_seq = seq;
                self.has_host_rx_seq = true;
                self.last_host_rx_tick = now;
                self.tx_seq = 0;
                self.my_slot = wire_slot;
                self.mode = NetMode::Joined;
                self.set_status(b"JOINED LOBBY!", now, 3000);
                self.peers[0].active = true;
                self.peers[0].slot = 0;
                apply_payload_to_peer(&mut self.peers[0], &payload, now);

                // Immediately push our cat/name/count to host under our newly established C2S session key
                self.send_local_state(local_cat, local_name, local_count, local_anim, now, true);
                return true;
            }

            return false;
        }

        if self.mode != NetMode::Joined {
            return false;
        }

        // Strict origin validation: after joining, ONLY accept packets from the locked host endpoint!
        if !self.host_locked || !addr_eq(&from, &self.host_locked_addr) {
            return false;
        }
        // Never accept handshake/WELCOME packets after already joined!
        if pkt_type != PKT_STATE && pkt_type != PKT_LEAVE {
            return false;
        }

        let Some((pt, slot, seq, payload)) = parse_wire_packet(pkt, &self.host_rx_key) else {
            return false;
        };

        // Strict monotonic replay protection against replayed/out-of-order host packets
        if self.has_host_rx_seq && !seq_is_newer(seq, self.host_last_rx_seq) {
            return false;
        }
        self.host_last_rx_seq = seq;
        self.has_host_rx_seq = true;
        self.last_host_rx_tick = now;

        if pt == PKT_LEAVE {
            if slot == 0 {
                // Host closed the lobby!
                self.leave();
                self.set_status(b"HOST CLOSED LOBBY", now, 4000);
                return true;
            }
            // Remove that specific remote peer slot
            let mut i = 0;
            while i < MAX_REMOTE_PEERS {
                if self.peers[i].active && self.peers[i].slot == slot {
                    self.peers[i] = RemotePeer::empty();
                    return true;
                }
                i += 1;
            }
            return false;
        }

        if pt == PKT_STATE && slot != self.my_slot {
            // Map wire slot (0 = host, other 1..=3 = other guests) into our 3 remote slots
            let target_idx = if slot == 0 {
                0
            } else {
                let mut found = None;
                let mut i = 1;
                while i < MAX_REMOTE_PEERS {
                    if self.peers[i].active && self.peers[i].slot == slot {
                        found = Some(i);
                        break;
                    }
                    i += 1;
                }
                match found {
                    Some(idx) => idx,
                    None => {
                        let mut free = None;
                        let mut j = 1;
                        while j < MAX_REMOTE_PEERS {
                            if !self.peers[j].active {
                                free = Some(j);
                                break;
                            }
                            j += 1;
                        }
                        match free {
                            Some(f) => f,
                            None => return false,
                        }
                    }
                }
            };
            let newly_added = !self.peers[target_idx].active;
            self.peers[target_idx].active = true;
            self.peers[target_idx].slot = slot;
            let ch = apply_payload_to_peer(&mut self.peers[target_idx], &payload, now);
            return ch || newly_added;
        }

        false
    }

    /// Periodic maintenance (keepalives, join retries, peer timeouts). Returns `true` if visuals changed.
    pub unsafe fn slow_tick(
        &mut self,
        cat: CatConfig,
        name: &[u8; 8],
        input_count: u64,
        anim: &InputAnim,
        now: u64,
    ) -> bool {
        if self.mode == NetMode::Solo {
            return false;
        }
        let mut changed = false;

        if self.mode == NetMode::Joining {
            if now.saturating_sub(self.last_host_rx_tick) > 12_000 {
                self.leave();
                self.set_status(b"COULD NOT REACH HOST", now, 4500);
                return true;
            }
            if now.saturating_sub(self.last_tx_tick) >= 1_200 {
                self.send_join_probe(now);
            }
            return false;
        }

        if self.mode == NetMode::Joined && now.saturating_sub(self.last_host_rx_tick) > PEER_TIMEOUT_MS {
            self.leave();
            self.set_status(b"LOST HOST CONNECTION", now, 4500);
            return true;
        }

        // Expire stale pending challenges
        let mut p = 0;
        while p < self.pending_joins.len() {
            if self.pending_joins[p].active && now > self.pending_joins[p].expires_tick {
                self.pending_joins[p] = PendingJoin::empty();
            }
            p += 1;
        }

        // Expire stale peers
        let mut i = 0;
        while i < MAX_REMOTE_PEERS {
            if self.peers[i].active && now.saturating_sub(self.peers[i].last_rx_tick) > PEER_TIMEOUT_MS {
                let expired_slot = self.peers[i].slot;
                self.peers[i] = RemotePeer::empty();
                changed = true;
                if self.mode == NetMode::Hosting {
                    self.broadcast_to_guests(PKT_LEAVE, expired_slot, &[0u8; 44], None);
                }
            }
            i += 1;
        }

        // Keepalive / sync heartbeat
        if now.saturating_sub(self.last_tx_tick) >= KEEPALIVE_MS {
            self.send_local_state(cat, name, input_count, anim, now, true);
        }

        changed
    }

    /// Tick remote peers' animations cleanly alongside local `anim.tick`.
    pub fn tick_remote_anims(&mut self, dt_ms: u16) -> (bool, bool) {
        let mut any_changed = false;
        let mut any_active = false;
        let mut i = 0;
        while i < MAX_REMOTE_PEERS {
            if self.peers[i].active {
                let (c, a) = self.peers[i].anim.tick(dt_ms);
                any_changed |= c;
                any_active |= a;
            }
            i += 1;
        }
        (any_changed, any_active)
    }
}

#[inline]
fn addr_eq(a: &SOCKADDR_IN, b: &SOCKADDR_IN) -> bool {
    a.sin_addr == b.sin_addr && a.sin_port == b.sin_port
}

fn make_sockaddr(ip: [u8; 4], port: u16) -> SOCKADDR_IN {
    SOCKADDR_IN {
        sin_family: AF_INET as u16,
        sin_port: port.to_be(),
        sin_addr: ip,
        sin_zero: [0; 8],
    }
}

fn pack_state_payload(
    cat: CatConfig,
    name: &[u8; 8],
    input_count: u64,
    anim: &InputAnim,
    now: u64,
    peer_count: u8,
) -> [u8; 44] {
    let mut p = [0u8; 44];
    p[0] = cat.pattern;
    p[1] = cat.fur_color;
    p[2] = cat.accent_color;
    p[3] = cat.eye_style;
    p[4] = cat.eye_color;
    p[5] = cat.mouth_style;
    p[6] = cat.blush;
    p[7] = cat.hat;
    p[8] = cat.glasses;
    p[9] = cat.collar;
    p[10] = cat.prop;
    p[11] = cat.counter_mode;
    p[12] = cat.scale;
    p[13] = cat.flags;
    let sb = cat.seed.to_le_bytes();
    p[14] = sb[0];
    p[15] = sb[1];

    let mut i = 0;
    while i < 8 {
        p[16 + i] = name[i];
        i += 1;
    }

    let cb = input_count.to_le_bytes();
    let mut j = 0;
    while j < 8 {
        p[24 + j] = cb[j];
        j += 1;
    }

    let mut flags = 0u8;
    if anim.left_key_held || anim.mouse_left_held {
        flags |= 1 << 0;
    }
    if anim.right_key_held || anim.mouse_right_held {
        flags |= 1 << 1;
    }
    if anim.is_excited() {
        flags |= 1 << 2;
    }
    if anim.is_blinking() {
        flags |= 1 << 3;
    }
    if anim.is_sleepy(now) {
        flags |= 1 << 4;
    }
    p[32] = flags;
    p[33] = anim.slap_l_seq;
    p[34] = anim.slap_r_seq;
    // Privacy: derive cosmetic keyboard/piano LED slot from slap counters (zero virtual-key bits sent!)
    p[35] = anim.slap_l_seq.wrapping_mul(5).wrapping_add(anim.slap_r_seq.wrapping_mul(3)) % 14;
    p[36] = anim.mouse_btn_flash;
    p[37] = (anim.eye_x * 100.0).clamp(-100.0, 100.0) as i8 as u8;
    p[38] = (anim.eye_y * 100.0).clamp(-100.0, 100.0) as i8 as u8;
    p[39] = peer_count;
    p
}

fn apply_payload_to_peer(peer: &mut RemotePeer, p: &[u8; 44], now: u64) -> bool {
    let mut changed = false;
    peer.last_rx_tick = now;

    let mut new_cat = CatConfig {
        pattern: p[0],
        fur_color: p[1],
        accent_color: p[2],
        eye_style: p[3],
        eye_color: p[4],
        mouth_style: p[5],
        blush: p[6],
        hat: p[7],
        glasses: p[8],
        collar: p[9],
        prop: p[10],
        counter_mode: p[11],
        scale: p[12],
        flags: p[13],
        seed: u16::from_le_bytes([p[14], p[15]]),
    };
    new_cat.sanitize();
    if peer.cat != new_cat {
        peer.cat = new_cat;
        changed = true;
    }

    let mut i = 0;
    while i < 8 {
        let mut ch = p[16 + i];
        if ch != 0 && (ch < 0x20 || ch > 0x7E) {
            ch = 0;
        }
        if peer.name[i] != ch {
            peer.name[i] = ch;
            changed = true;
        }
        i += 1;
    }

    let count = u64::from_le_bytes([p[24], p[25], p[26], p[27], p[28], p[29], p[30], p[31]]);
    if peer.input_count != count {
        peer.input_count = count;
        changed = true;
    }

    let flags = p[32];
    let l_held = (flags & 1) != 0;
    let r_held = (flags & 2) != 0;
    let excited = (flags & 4) != 0;
    let blinking = (flags & 8) != 0;
    let sleepy = (flags & 16) != 0;

    if peer.anim.left_key_held != l_held {
        peer.anim.left_key_held = l_held;
        changed = true;
    }
    if peer.anim.right_key_held != r_held {
        peer.anim.right_key_held = r_held;
        changed = true;
    }
    if excited && peer.anim.combo_energy < 520 {
        peer.anim.combo_energy = 550;
        changed = true;
    }
    if blinking && peer.anim.blink_ms == 0 {
        peer.anim.blink_ms = 140;
        changed = true;
    }
    if sleepy {
        peer.anim.last_input_tick = now.saturating_sub(60_000);
    } else if peer.anim.last_input_tick == 0 {
        peer.anim.last_input_tick = now;
    }

    let slap_l = p[33];
    let slap_r = p[34];
    let key_slot = p[35];
    let mouse_btn = p[36];

    if !peer.has_synced_slap {
        peer.last_slap_l = slap_l;
        peer.last_slap_r = slap_r;
        peer.has_synced_slap = true;
        changed = true;
    } else {
        if slap_l != peer.last_slap_l {
            peer.last_slap_l = slap_l;
            peer.anim.trigger_remote_left(key_slot, now);
            changed = true;
        }
        if slap_r != peer.last_slap_r {
            peer.last_slap_r = slap_r;
            peer.anim.trigger_remote_right(mouse_btn, key_slot, now);
            changed = true;
        }
    }

    let ex = (p[37] as i8) as f32 * 0.01;
    let ey = (p[38] as i8) as f32 * 0.01;
    if crate::math::absf(ex - peer.anim.eye_target_x) > 0.03
        || crate::math::absf(ey - peer.anim.eye_target_y) > 0.03
    {
        peer.anim.eye_target_x = ex;
        peer.anim.eye_target_y = ey;
        changed = true;
    }

    changed
}

// --- RFC 8439 ChaCha20-Poly1305 AEAD & HMAC-SHA256 Session Key Derivation ---

pub fn derive_handshake_key(lobby_key: &[u8; 16]) -> [u8; 32] {
    hmac_sha256(lobby_key, &[b"MDOG-V2-HS"])
}

pub fn derive_session_key(
    lobby_key: &[u8; 16],
    dir: &[u8],
    client_nonce: &[u8; 8],
    server_challenge: &[u8; 8],
    slot: u8,
) -> [u8; 32] {
    hmac_sha256(lobby_key, &[b"MDOG-V2-SESS", dir, client_nonce, server_challenge, &[slot]])
}

pub fn build_wire_packet(
    out: &mut [u8; PKT_LEN],
    pkt_type: u8,
    slot: u8,
    seq: u32,
    nonce_hi: &[u8; 8],
    key: &[u8; 32],
    payload: &[u8; 44],
) {
    out[0] = b'M';
    out[1] = b'2';
    out[2] = pkt_type;
    out[3] = slot;
    let sb = seq.to_le_bytes();
    out[4..8].copy_from_slice(&sb);
    out[8..16].copy_from_slice(nonce_hi);

    let mut nonce = [0u8; 12];
    nonce[0..4].copy_from_slice(&sb);
    nonce[4..12].copy_from_slice(nonce_hi);

    let mut aad = [0u8; 16];
    aad.copy_from_slice(&out[0..16]);

    let tag = aead_seal(key, &nonce, &aad, payload, &mut out[16..60]);
    out[60..76].copy_from_slice(&tag);
}

/// Strictly increasing sequence check for non-wrapping per-session counters.
#[inline]
pub fn seq_is_newer(seq: u32, prev: u32) -> bool {
    seq > prev
}

pub fn parse_wire_packet(pkt: &[u8; PKT_LEN], key: &[u8; 32]) -> Option<(u8, u8, u32, [u8; 44])> {
    if pkt[0] != b'M' || pkt[1] != b'2' {
        return None;
    }
    let mut nonce = [0u8; 12];
    nonce[0..12].copy_from_slice(&pkt[4..16]);

    let mut tag = [0u8; 16];
    tag.copy_from_slice(&pkt[60..76]);

    let mut payload = [0u8; 44];
    if !aead_open(key, &nonce, &pkt[0..16], &pkt[16..60], &tag, &mut payload) {
        return None;
    }

    let pkt_type = pkt[2];
    let slot = pkt[3];
    let seq = u32::from_le_bytes([pkt[4], pkt[5], pkt[6], pkt[7]]);
    Some((pkt_type, slot, seq, payload))
}

// --- Lobby Code Base32 Encoding / Decoding (Zero Server Lookup, 128-bit Key!) ---

fn code_checksum(raw26: &[u8; 26]) -> u8 {
    let mut acc = 0x5Au8;
    for &b in raw26 {
        acc = acc.wrapping_add(b).rotate_left(3) ^ 0xA7;
    }
    acc
}

pub fn encode_lobby_code(code: LobbyCode, out: &mut [u8; 64]) -> usize {
    let mut raw = [0u8; 27];
    raw[0..4].copy_from_slice(&code.ext_ip);
    let pb = code.port.to_be_bytes();
    raw[4] = pb[0];
    raw[5] = pb[1];
    raw[6..10].copy_from_slice(&code.local_ip);
    raw[10..26].copy_from_slice(&code.key);
    let mut first26 = [0u8; 26];
    first26.copy_from_slice(&raw[..26]);
    raw[26] = code_checksum(&first26);

    let mut pos = 0usize;
    push_bytes(b"MDOG", out, &mut pos);

    // 27 bytes = 216 bits -> 44 base32 chars (11 groups of 4, 4 trailing zero bits)
    let mut bit_buf: u32 = 0;
    let mut bits: u32 = 0;
    let mut char_idx = 0usize;
    let mut byte_idx = 0usize;

    while char_idx < 44 {
        if bits < 5 {
            let next_b = if byte_idx < 27 {
                let b = raw[byte_idx];
                byte_idx += 1;
                b as u32
            } else {
                0
            };
            bit_buf = (bit_buf << 8) | next_b;
            bits += 8;
        }
        if char_idx % 4 == 0 && pos < out.len() {
            out[pos] = b'-';
            pos += 1;
        }
        bits -= 5;
        let idx = ((bit_buf >> bits) & 0x1F) as usize;
        if pos < out.len() {
            out[pos] = BASE32_ALPHABET[idx];
            pos += 1;
        }
        char_idx += 1;
    }
    pos
}

pub fn decode_lobby_code(text: &[u8]) -> Option<LobbyCode> {
    // Strip whitespace/punctuation and skip optional "MDOG" prefix
    let mut clean = [0u8; 56];
    let mut clen = 0usize;
    for &b in text {
        let u = if b >= b'a' && b <= b'z' { b - 32 } else { b };
        if (u >= b'A' && u <= b'Z') || (u >= b'2' && u <= b'7') {
            if clen < clean.len() {
                clean[clen] = u;
                clen += 1;
            }
        }
    }
    let slice = if clen >= 48 && &clean[..4] == b"MDOG" {
        &clean[4..48]
    } else if clen == 44 {
        &clean[..44]
    } else {
        return None;
    };

    let mut raw = [0u8; 28];
    let mut out_idx = 0usize;
    let mut bit_buf: u32 = 0;
    let mut bits: u32 = 0;

    for &ch in slice {
        let val: u32 = if ch >= b'A' && ch <= b'Z' {
            (ch - b'A') as u32
        } else if ch >= b'2' && ch <= b'7' {
            (ch - b'2' + 26) as u32
        } else {
            return None;
        };
        bit_buf = (bit_buf << 5) | val;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            if out_idx < raw.len() {
                raw[out_idx] = ((bit_buf >> bits) & 0xFF) as u8;
                out_idx += 1;
            }
        }
    }
    if out_idx < 27 || (bits > 0 && (bit_buf & ((1u32 << bits) - 1)) != 0) {
        return None;
    }

    let mut first26 = [0u8; 26];
    first26.copy_from_slice(&raw[..26]);
    if code_checksum(&first26) != raw[26] {
        return None;
    }

    let ext_ip = [raw[0], raw[1], raw[2], raw[3]];
    let port = u16::from_be_bytes([raw[4], raw[5]]);
    let local_ip = [raw[6], raw[7], raw[8], raw[9]];
    let mut key = [0u8; 16];
    key.copy_from_slice(&raw[10..26]);
    if port == 0 || (ext_ip == [0; 4] && local_ip == [0; 4]) {
        return None;
    }

    Some(LobbyCode {
        ext_ip,
        port,
        local_ip,
        key,
    })
}

pub fn parse_ipv4(text: &[u8]) -> Option<[u8; 4]> {
    let mut ip = [0u8; 4];
    let mut oct = 0usize;
    let mut i = 0usize;
    while i < text.len() && (text[i] == b' ' || text[i] == b'\r' || text[i] == b'\n' || text[i] == b'\t') {
        i += 1;
    }
    while oct < 4 {
        let mut val = 0u32;
        let mut digits = 0;
        while i < text.len() && text[i] >= b'0' && text[i] <= b'9' {
            val = val * 10 + (text[i] - b'0') as u32;
            if val > 255 {
                return None;
            }
            digits += 1;
            i += 1;
        }
        if digits == 0 {
            return None;
        }
        ip[oct] = val as u8;
        oct += 1;
        if oct < 4 {
            if i >= text.len() || text[i] != b'.' {
                return None;
            }
            i += 1;
        }
    }
    Some(ip)
}

pub fn format_ipv4(ip: [u8; 4], out: &mut [u8], pos: &mut usize) {
    push_u64(ip[0] as u64, out, pos);
    push_bytes(b".", out, pos);
    push_u64(ip[1] as u64, out, pos);
    push_bytes(b".", out, pos);
    push_u64(ip[2] as u64, out, pos);
    push_bytes(b".", out, pos);
    push_u64(ip[3] as u64, out, pos);
}

/// Disable Winsock `WSAECONNRESET` on UDP sockets so ICMP Port Unreachable from one peer
/// (e.g. a guest probing an unreachable LAN IP) never aborts `recvfrom()` for other packets.
pub unsafe fn disable_udp_connreset(s: SOCKET) -> bool {
    let disable: u32 = 0;
    let mut bytes_returned: u32 = 0;
    WSAIoctl(
        s,
        SIO_UDP_CONNRESET,
        &disable as *const u32 as *const core::ffi::c_void,
        4,
        core::ptr::null_mut(),
        0,
        &mut bytes_returned,
        core::ptr::null_mut(),
        core::ptr::null(),
    ) == 0
}

/// Strict RFC 1918 private LAN check (excludes loopback `127/8` and link-local `169.254/16`).
fn is_strict_router_lan_ip(ip: [u8; 4]) -> bool {
    ip[0] == 10 || (ip[0] == 192 && ip[1] == 168) || (ip[0] == 172 && ip[1] >= 16 && ip[1] <= 31)
}

fn is_private_lan_ip(ip: [u8; 4]) -> bool {
    is_strict_router_lan_ip(ip) || (ip[0] == 169 && ip[1] == 254)
}

fn is_cgnat_ip(ip: [u8; 4]) -> bool {
    ip[0] == 100 && ip[1] >= 64 && ip[1] <= 127
}

fn is_vpn_overlay_ip(ip: [u8; 4]) -> bool {
    // Tailscale (100.64.0.0/10) or Radmin VPN (26.0.0.0/8)
    is_cgnat_ip(ip) || ip[0] == 26
}

fn is_preferred_lan_ip(ip: [u8; 4]) -> bool {
    (ip[0] == 192 && ip[1] == 168) || ip[0] == 10
}

/// Strictly local Windows interface IPv4 lookup (ZERO external packets sent!).
unsafe fn detect_local_ipv4s() -> ([u8; 4], [u8; 4]) {
    let mut lan = [0u8; 4];
    let mut fallback_lan = [0u8; 4];
    let mut vpn = [0u8; 4];

    // Query the Windows kernel default-route interface without transmitting any packet.
    // UDP connect() only performs a local routing-table lookup and ignores Hyper-V/WSL vSwitches.
    let rs = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
    if rs != INVALID_SOCKET {
        let probe = make_sockaddr([192, 0, 2, 1], 9);
        if connect(rs, &probe, mem::size_of::<SOCKADDR_IN>() as i32) == 0 {
            let mut local = SOCKADDR_IN::default();
            let mut len = mem::size_of::<SOCKADDR_IN>() as i32;
            if getsockname(rs, &mut local, &mut len) == 0
                && local.sin_addr[0] != 127
                && local.sin_addr != [0; 4]
            {
                if is_vpn_overlay_ip(local.sin_addr) {
                    vpn = local.sin_addr;
                } else if is_private_lan_ip(local.sin_addr) {
                    lan = local.sin_addr;
                }
            }
        }
        closesocket(rs);
    }

    let mut host = [0u8; 128];
    if gethostname(host.as_mut_ptr(), host.len() as i32) == 0 {
        let he = gethostbyname(host.as_ptr());
        if !he.is_null() {
            let mut list = (*he).h_addr_list;
            while !list.is_null() && !(*list).is_null() {
                let p = *list;
                let ip = [*p, *p.add(1), *p.add(2), *p.add(3)];
                if ip[0] != 127 && ip != [0; 4] {
                    if is_vpn_overlay_ip(ip) && vpn == [0; 4] {
                        vpn = ip;
                    } else if is_private_lan_ip(ip) && lan == [0; 4] {
                        if is_preferred_lan_ip(ip) {
                            lan = ip;
                        } else if fallback_lan == [0; 4] {
                            fallback_lan = ip;
                        }
                    }
                }
                list = list.add(1);
            }
        }
    }
    if lan == [0; 4] {
        lan = fallback_lan;
    }
    (lan, vpn)
}

// --- Strictly Gateway-Pinned Local-LAN UPnP IGD (Anti-SSRF + Bounded Deadline!) ---

static mut UPNP_IO_BUF: [u8; 16384] = [0; 16384];
static mut UPNP_REQ_BUF: [u8; 2048] = [0; 2048];
static mut UPNP_SSDP_BUF: [u8; 1024] = [0; 1024];

fn find_bytes_ci(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    let mut i = 0;
    while i + needle.len() <= hay.len() {
        let mut ok = true;
        let mut j = 0;
        while j < needle.len() {
            let a = hay[i + j];
            let b = needle[j];
            let al = if a >= b'A' && a <= b'Z' { a + 32 } else { a };
            let bl = if b >= b'A' && b <= b'Z' { b + 32 } else { b };
            if al != bl {
                ok = false;
                break;
            }
            j += 1;
        }
        if ok {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn rfind_bytes_ci(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    let mut i = hay.len() - needle.len() + 1;
    while i > 0 {
        i -= 1;
        let mut ok = true;
        let mut j = 0;
        while j < needle.len() {
            let a = hay[i + j];
            let b = needle[j];
            let al = if a >= b'A' && a <= b'Z' { a + 32 } else { a };
            let bl = if b >= b'A' && b <= b'Z' { b + 32 } else { b };
            if al != bl {
                ok = false;
                break;
            }
            j += 1;
        }
        if ok {
            return Some(i);
        }
    }
    None
}

fn starts_with_ci(hay: &[u8], prefix: &[u8]) -> bool {
    if prefix.len() > hay.len() {
        return false;
    }
    let mut i = 0;
    while i < prefix.len() {
        let a = hay[i];
        let b = prefix[i];
        let al = if a >= b'A' && a <= b'Z' { a + 32 } else { a };
        let bl = if b >= b'A' && b <= b'Z' { b + 32 } else { b };
        if al != bl {
            return false;
        }
        i += 1;
    }
    true
}

fn trim_ws(mut s: &[u8]) -> &[u8] {
    while !s.is_empty() && (s[0] == b' ' || s[0] == b'\t' || s[0] == b'\r' || s[0] == b'\n') {
        s = &s[1..];
    }
    while !s.is_empty() {
        let last = s[s.len() - 1];
        if last == b' ' || last == b'\t' || last == b'\r' || last == b'\n' {
            s = &s[..s.len() - 1];
        } else {
            break;
        }
    }
    s
}

fn is_safe_http_path(path: &[u8]) -> bool {
    if path.is_empty() || path[0] != b'/' || path.len() > 128 {
        return false;
    }
    let mut i = 0;
    while i < path.len() {
        let b = path[i];
        if b <= 0x20 || b > 0x7E {
            return false;
        }
        if i + 1 < path.len() && b == b'.' && path[i + 1] == b'.' {
            return false;
        }
        i += 1;
    }
    true
}

pub fn http_status_is_200(resp: &[u8]) -> bool {
    let mut line_end = 0usize;
    while line_end < resp.len() && resp[line_end] != b'\r' && resp[line_end] != b'\n' {
        line_end += 1;
    }
    let line = &resp[..line_end];
    if !starts_with_ci(line, b"http/1.") {
        return false;
    }
    let mut i = 7usize;
    while i < line.len() && line[i] != b' ' {
        i += 1;
    }
    while i < line.len() && line[i] == b' ' {
        i += 1;
    }
    i + 3 <= line.len()
        && line[i] == b'2'
        && line[i + 1] == b'0'
        && line[i + 2] == b'0'
        && (i + 3 == line.len() || line[i + 3] == b' ')
}

/// Parse SSDP `LOCATION` strictly requiring the host IP to match `expected_gateway` (anti-SSRF).
pub fn parse_ssdp_location(resp: &[u8], expected_gateway: [u8; 4]) -> Option<([u8; 4], u16, [u8; 128], usize)> {
    if !is_strict_router_lan_ip(expected_gateway) {
        return None;
    }
    let mut pos = 0usize;
    while pos < resp.len() {
        let start = pos;
        while pos < resp.len() && resp[pos] != b'\n' {
            pos += 1;
        }
        let line = trim_ws(&resp[start..pos]);
        if pos < resp.len() {
            pos += 1;
        }
        if !starts_with_ci(line, b"location:") {
            continue;
        }
        let val = trim_ws(&line[9..]);
        if !starts_with_ci(val, b"http://") {
            continue;
        }
        let url = &val[7..];
        let router_ip = parse_ipv4(url)?;
        if router_ip != expected_gateway {
            return None;
        }
        let mut idx = 0usize;
        while idx < url.len() && (url[idx] == b'.' || (url[idx] >= b'0' && url[idx] <= b'9')) {
            idx += 1;
        }
        let mut router_port = 80u16;
        if idx < url.len() && url[idx] == b':' {
            idx += 1;
            let mut p = 0u32;
            while idx < url.len() && url[idx] >= b'0' && url[idx] <= b'9' {
                p = p * 10 + (url[idx] - b'0') as u32;
                idx += 1;
            }
            if p == 0 || p > 65535 {
                return None;
            }
            router_port = p as u16;
        }
        let path_raw = trim_ws(&url[idx..]);
        let mut desc_path = [0u8; 128];
        let desc_len = if path_raw.is_empty() {
            desc_path[0] = b'/';
            1
        } else {
            if !is_safe_http_path(path_raw) {
                return None;
            }
            let n = path_raw.len();
            desc_path[..n].copy_from_slice(path_raw);
            n
        };
        return Some((router_ip, router_port, desc_path, desc_len));
    }
    None
}

/// Parse router XML description for WANIPConnection/WANPPPConnection, enforcing same-origin `<controlURL>`.
pub fn parse_upnp_service(
    xml: &[u8],
    expected_ip: [u8; 4],
    expected_port: u16,
) -> Option<([u8; 128], usize, bool, u8)> {
    let (svc_pos, is_ppp, ver) = if let Some(p) = find_bytes_ci(xml, b"wanipconnection:1") {
        (p, false, 1u8)
    } else if let Some(p) = find_bytes_ci(xml, b"wanpppconnection:1") {
        (p, true, 1u8)
    } else if let Some(p) = find_bytes_ci(xml, b"wanipconnection:2") {
        (p, false, 2u8)
    } else {
        return None;
    };

    let blk_start = rfind_bytes_ci(&xml[..svc_pos], b"<service>").unwrap_or(svc_pos);
    let blk_end = find_bytes_ci(&xml[svc_pos..], b"</service>")
        .map(|off| svc_pos + off)
        .unwrap_or(xml.len());
    let blk = &xml[blk_start..blk_end];

    let cu_start = find_bytes_ci(blk, b"<controlurl>")? + 12;
    let cu_rest = &blk[cu_start..];
    let cu_end = find_bytes_ci(cu_rest, b"</controlurl>")?;
    let mut raw_url = trim_ws(&cu_rest[..cu_end]);
    if raw_url.is_empty() {
        return None;
    }

    // If absolute http:// URL, strictly enforce same-origin (expected_ip:expected_port)
    if starts_with_ci(raw_url, b"http://") {
        let after = &raw_url[7..];
        let ip = parse_ipv4(after)?;
        if ip != expected_ip {
            return None;
        }
        let mut idx = 0usize;
        while idx < after.len() && (after[idx] == b'.' || (after[idx] >= b'0' && after[idx] <= b'9')) {
            idx += 1;
        }
        let mut port = 80u16;
        if idx < after.len() && after[idx] == b':' {
            idx += 1;
            let mut p = 0u32;
            while idx < after.len() && after[idx] >= b'0' && after[idx] <= b'9' {
                p = p * 10 + (after[idx] - b'0') as u32;
                idx += 1;
            }
            if p == 0 || p > 65535 {
                return None;
            }
            port = p as u16;
        }
        if port != expected_port {
            return None;
        }
        raw_url = if idx < after.len() { &after[idx..] } else { b"/" };
    }

    let mut ctrl_path = [0u8; 128];
    let ctrl_len = if raw_url[0] != b'/' {
        if raw_url.len() + 1 > ctrl_path.len() {
            return None;
        }
        ctrl_path[0] = b'/';
        ctrl_path[1..1 + raw_url.len()].copy_from_slice(raw_url);
        1 + raw_url.len()
    } else {
        if raw_url.len() > ctrl_path.len() {
            return None;
        }
        ctrl_path[..raw_url.len()].copy_from_slice(raw_url);
        raw_url.len()
    };
    if !is_safe_http_path(&ctrl_path[..ctrl_len]) {
        return None;
    }
    Some((ctrl_path, ctrl_len, is_ppp, ver))
}

pub fn build_upnp_add_body(
    svc: &[u8],
    lan_ip: [u8; 4],
    port: u16,
    lease_secs: u32,
    out: &mut [u8; 768],
) -> usize {
    let mut bp = 0usize;
    push_bytes(
        b"<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:AddPortMapping xmlns:u=\"",
        out,
        &mut bp,
    );
    push_bytes(svc, out, &mut bp);
    push_bytes(b"\"><NewRemoteHost></NewRemoteHost><NewExternalPort>", out, &mut bp);
    push_u64(port as u64, out, &mut bp);
    push_bytes(b"</NewExternalPort><NewProtocol>UDP</NewProtocol><NewInternalPort>", out, &mut bp);
    push_u64(port as u64, out, &mut bp);
    push_bytes(b"</NewInternalPort><NewInternalClient>", out, &mut bp);
    format_ipv4(lan_ip, out, &mut bp);
    push_bytes(
        b"</NewInternalClient><NewEnabled>1</NewEnabled><NewPortMappingDescription>MongoDog</NewPortMappingDescription><NewLeaseDuration>",
        out,
        &mut bp,
    );
    push_u64(lease_secs as u64, out, &mut bp);
    push_bytes(b"</NewLeaseDuration></u:AddPortMapping></s:Body></s:Envelope>", out, &mut bp);
    bp
}

pub fn parse_upnp_ext_ip_response(resp: &[u8]) -> Option<[u8; 4]> {
    if !http_status_is_200(resp) {
        return None;
    }
    let tag = find_bytes_ci(resp, b"<newexternalipaddress>")? + 22;
    parse_ipv4(&resp[tag..])
}

fn path_hash32(ip: [u8; 4], port: u16, path: &[u8]) -> u32 {
    let mut h = 0x811C_9DC5u32 ^ u32::from_le_bytes(ip) ^ ((port as u32) << 7);
    for &b in path {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// Local gateway HTTP exchange with strict wall-clock deadline & read cap (prevents trickle DoS!).
unsafe fn local_http_exchange(ip: [u8; 4], port: u16, req: &[u8], overall_deadline: u64) -> usize {
    // Safety invariant: NEVER open a TCP connection to non-RFC1918 / link-local / loopback / public IPs!
    if !is_strict_router_lan_ip(ip) {
        return 0;
    }
    let now0 = GetTickCount64();
    if now0 >= overall_deadline {
        return 0;
    }
    let deadline = now0.saturating_add(650).min(overall_deadline);

    let s = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
    if s == INVALID_SOCKET {
        return 0;
    }
    let init_timeout = (deadline.saturating_sub(now0) as u32).clamp(1, 500);
    setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, &init_timeout as *const u32 as *const u8, 4);
    setsockopt(s, SOL_SOCKET, SO_SNDTIMEO, &init_timeout as *const u32 as *const u8, 4);

    let addr = make_sockaddr(ip, port);
    if connect(s, &addr, mem::size_of::<SOCKADDR_IN>() as i32) == SOCKET_ERROR {
        closesocket(s);
        return 0;
    }
    if send(s, req.as_ptr(), req.len() as i32, 0) <= 0 {
        closesocket(s);
        return 0;
    }

    let mut total = 0usize;
    let mut reads = 0usize;
    while total < UPNP_IO_BUF.len() && reads < 64 {
        let now = GetTickCount64();
        if now >= deadline {
            break;
        }
        let rem = (deadline - now).min(450) as u32;
        if rem == 0 {
            break;
        }
        setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, &rem as *const u32 as *const u8, 4);
        let n = recv(
            s,
            UPNP_IO_BUF.as_mut_ptr().add(total),
            (UPNP_IO_BUF.len() - total) as i32,
            0,
        );
        if n <= 0 {
            break;
        }
        total += n as usize;
        reads += 1;
    }
    closesocket(s);
    total
}

unsafe fn upnp_try_map(lan_ip: [u8; 4], port: u16) -> UpnpResult {
    let mut result = UpnpResult {
        mapping: None,
        ext_ip: [0; 4],
        cgnat: false,
    };
    if !is_strict_router_lan_ip(lan_ip) {
        return result;
    }

    // Anti-SSRF: query the OS routing table for our real default gateway and refuse all other LAN hosts!
    let gateway_ip = detect_default_gateway_ipv4();
    if !is_strict_router_lan_ip(gateway_ip) {
        return result;
    }

    let s = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
    if s == INVALID_SOCKET {
        return result;
    }
    // Bind and route SSDP multicast strictly on the primary LAN interface (avoids Hyper-V/WSL NICs)
    let local_bind = make_sockaddr(lan_ip, 0);
    let _ = bind(s, &local_bind, mem::size_of::<SOCKADDR_IN>() as i32);
    let _ = setsockopt(s, IPPROTO_IP, IP_MULTICAST_IF, lan_ip.as_ptr(), 4);

    let msearch_v1 = b"M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: urn:schemas-upnp-org:device:InternetGatewayDevice:1\r\n\r\n";
    let msearch_v2 = b"M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: urn:schemas-upnp-org:device:InternetGatewayDevice:2\r\n\r\n";
    let mcast = make_sockaddr([239, 255, 255, 250], 1900);
    sendto(s, msearch_v1.as_ptr(), msearch_v1.len() as i32, 0, &mcast, mem::size_of::<SOCKADDR_IN>() as i32);
    sendto(s, msearch_v2.as_ptr(), msearch_v2.len() as i32, 0, &mcast, mem::size_of::<SOCKADDR_IN>() as i32);

    let deadline = GetTickCount64().saturating_add(1_350);
    let mut seen = [0u32; 8];
    let mut seen_cnt = 0usize;
    let mut tries = 0usize;

    while tries < 12 {
        let now = GetTickCount64();
        if now >= deadline {
            break;
        }
        let rem = (deadline - now).min(400) as u32;
        setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, &rem as *const u32 as *const u8, 4);

        tries += 1;
        let mut from = SOCKADDR_IN::default();
        let mut from_len = mem::size_of::<SOCKADDR_IN>() as i32;
        let n = recvfrom(
            s,
            UPNP_SSDP_BUF.as_mut_ptr(),
            UPNP_SSDP_BUF.len() as i32,
            0,
            &mut from,
            &mut from_len,
        );
        if n <= 0 {
            break;
        }

        // Anti-SSRF: ignore SSDP replies from any LAN host other than the OS default gateway!
        if from.sin_addr != gateway_ip {
            continue;
        }

        let Some((router_ip, router_port, desc_path, desc_len)) =
            parse_ssdp_location(&UPNP_SSDP_BUF[..n as usize], gateway_ip)
        else {
            continue;
        };

        let h = path_hash32(router_ip, router_port, &desc_path[..desc_len]);
        let mut dup = false;
        let mut i = 0;
        while i < seen_cnt {
            if seen[i] == h {
                dup = true;
                break;
            }
            i += 1;
        }
        if dup {
            continue;
        }
        if seen_cnt < seen.len() {
            seen[seen_cnt] = h;
            seen_cnt += 1;
        }

        // Fetch router XML description from the verified gateway only
        let mut rp = 0usize;
        push_bytes(b"GET ", &mut UPNP_REQ_BUF, &mut rp);
        push_bytes(&desc_path[..desc_len], &mut UPNP_REQ_BUF, &mut rp);
        push_bytes(b" HTTP/1.1\r\nHost: ", &mut UPNP_REQ_BUF, &mut rp);
        format_ipv4(router_ip, &mut UPNP_REQ_BUF, &mut rp);
        push_bytes(b":", &mut UPNP_REQ_BUF, &mut rp);
        push_u64(router_port as u64, &mut UPNP_REQ_BUF, &mut rp);
        push_bytes(b"\r\nConnection: close\r\n\r\n", &mut UPNP_REQ_BUF, &mut rp);

        let xml_len = local_http_exchange(router_ip, router_port, &UPNP_REQ_BUF[..rp], deadline);
        if xml_len == 0 {
            continue;
        }
        let Some((ctrl_path, ctrl_len, is_ppp, service_ver)) =
            parse_upnp_service(&UPNP_IO_BUF[..xml_len], router_ip, router_port)
        else {
            continue;
        };

        let mut mapping = UpnpMapping::empty();
        mapping.router_ip = router_ip;
        mapping.router_port = router_port;
        mapping.ctrl_path = ctrl_path;
        mapping.ctrl_len = ctrl_len;
        mapping.is_ppp = is_ppp;
        mapping.service_ver = service_ver;
        mapping.mapped_port = port;

        // 1. Read external WAN IP directly from our own router (works even if UPnP mapping is disabled!)
        if let Some(wan_ip) = upnp_soap_get_ext_ip(&mapping, deadline) {
            if is_cgnat_ip(wan_ip) {
                result.cgnat = true;
            } else if wan_ip != [0; 4] && !is_private_lan_ip(wan_ip) {
                result.ext_ip = wan_ip;
            }
        }

        // 2. AddPortMapping (UDP port -> lan_ip:port); tries 3600s lease first, then 0s (permanent) fallback
        if upnp_soap_add(&mapping, lan_ip, port, deadline) {
            mapping.active = true;
            result.mapping = Some(mapping);
            break;
        }
    }

    closesocket(s);
    result
}

unsafe fn send_upnp_soap(m: &UpnpMapping, action: &[u8], body: &[u8], deadline: u64) -> usize {
    let svc = m.service_urn();
    let mut rp = 0usize;
    push_bytes(b"POST ", &mut UPNP_REQ_BUF, &mut rp);
    push_bytes(&m.ctrl_path[..m.ctrl_len], &mut UPNP_REQ_BUF, &mut rp);
    push_bytes(b" HTTP/1.1\r\nHost: ", &mut UPNP_REQ_BUF, &mut rp);
    format_ipv4(m.router_ip, &mut UPNP_REQ_BUF, &mut rp);
    push_bytes(b":", &mut UPNP_REQ_BUF, &mut rp);
    push_u64(m.router_port as u64, &mut UPNP_REQ_BUF, &mut rp);
    push_bytes(b"\r\nContent-Type: text/xml; charset=\"utf-8\"\r\nSOAPAction: \"", &mut UPNP_REQ_BUF, &mut rp);
    push_bytes(svc, &mut UPNP_REQ_BUF, &mut rp);
    push_bytes(b"#", &mut UPNP_REQ_BUF, &mut rp);
    push_bytes(action, &mut UPNP_REQ_BUF, &mut rp);
    push_bytes(b"\"\r\nContent-Length: ", &mut UPNP_REQ_BUF, &mut rp);
    push_u64(body.len() as u64, &mut UPNP_REQ_BUF, &mut rp);
    push_bytes(b"\r\nConnection: close\r\n\r\n", &mut UPNP_REQ_BUF, &mut rp);
    push_bytes(body, &mut UPNP_REQ_BUF, &mut rp);

    local_http_exchange(m.router_ip, m.router_port, &UPNP_REQ_BUF[..rp], deadline)
}

unsafe fn upnp_soap_add(m: &UpnpMapping, lan_ip: [u8; 4], port: u16, deadline: u64) -> bool {
    let svc = m.service_urn();
    let mut body = [0u8; 768];
    let bp = build_upnp_add_body(svc, lan_ip, port, 3600, &mut body);
    let n = send_upnp_soap(m, b"AddPortMapping", &body[..bp], deadline);
    if n > 0 && http_status_is_200(&UPNP_IO_BUF[..n]) {
        return true;
    }
    // Fallback for strict IGDv1 routers that only allow permanent lease duration (0)
    if m.service_ver == 1 {
        let bp0 = build_upnp_add_body(svc, lan_ip, port, 0, &mut body);
        let n0 = send_upnp_soap(m, b"AddPortMapping", &body[..bp0], deadline);
        return n0 > 0 && http_status_is_200(&UPNP_IO_BUF[..n0]);
    }
    false
}

unsafe fn upnp_soap_get_ext_ip(m: &UpnpMapping, deadline: u64) -> Option<[u8; 4]> {
    let svc = m.service_urn();
    let mut body = [0u8; 384];
    let mut bp = 0usize;
    push_bytes(
        b"<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:GetExternalIPAddress xmlns:u=\"",
        &mut body,
        &mut bp,
    );
    push_bytes(svc, &mut body, &mut bp);
    push_bytes(b"\"/></s:Body></s:Envelope>", &mut body, &mut bp);

    let n = send_upnp_soap(m, b"GetExternalIPAddress", &body[..bp], deadline);
    if n == 0 {
        return None;
    }
    parse_upnp_ext_ip_response(&UPNP_IO_BUF[..n])
}

unsafe fn upnp_delete_mapping(m: &UpnpMapping) {
    let svc = m.service_urn();
    let mut body = [0u8; 512];
    let mut bp = 0usize;
    push_bytes(
        b"<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:DeletePortMapping xmlns:u=\"",
        &mut body,
        &mut bp,
    );
    push_bytes(svc, &mut body, &mut bp);
    push_bytes(b"\"><NewRemoteHost></NewRemoteHost><NewExternalPort>", &mut body, &mut bp);
    push_u64(m.mapped_port as u64, &mut body, &mut bp);
    push_bytes(b"</NewExternalPort><NewProtocol>UDP</NewProtocol></u:DeletePortMapping></s:Body></s:Envelope>", &mut body, &mut bp);
    let deadline = GetTickCount64().saturating_add(500);
    let _ = send_upnp_soap(m, b"DeletePortMapping", &body[..bp], deadline);
}
