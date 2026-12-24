#![allow(unsafe_op_in_unsafe_fn, dead_code)]

//! Lean 4-player P2P UDP Lobby networking (0 external crates, 0 background threads).
//! - Windows CNG `bcrypt.dll` AES-256-GCM AEAD + HMAC-SHA256 KDF + `BCryptGenRandom` (loaded on demand only!).
//! - 128-bit OS CSPRNG lobby keys, single-use challenge-response join handshake, per-peer directional keys.
//! - Event-driven `WSAAsyncSelect` (0% idle CPU).

use crate::cat::CatConfig;
use crate::crypto::CngCrypto;
use crate::font::{push_bytes, push_u64};
use crate::input::InputAnim;
use crate::win32::*;
use core::mem;

pub const DEFAULT_PORT: u16 = 42771;
pub const MAX_REMOTE_PEERS: usize = 3; // Host + 3 guests = 4 pets total
pub const PKT_LEN: usize = 76; // 16-byte AAD header + 44-byte AES-GCM ciphertext + 16-byte GCM tag
pub const PEER_TIMEOUT_MS: u64 = 15_000;
pub const KEEPALIVE_MS: u64 = 2_500;
pub const SEND_MIN_GAP_MS: u64 = 33;
const PENDING_JOIN_TTL_MS: u64 = 8_000;

pub const PKT_JOIN: u8 = 1;
pub const PKT_WELCOME: u8 = 2;
pub const PKT_STATE: u8 = 3;
pub const PKT_LEAVE: u8 = 4;
pub const PKT_CHALLENGE: u8 = 5;
pub const PKT_JOIN_ACK: u8 = 6;

const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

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
    pub rx_key: [u8; 32],
    pub tx_key: [u8; 32],
    pub tx_salt: [u8; 8],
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
            addr: SOCKADDR_IN { sin_family: 0, sin_port: 0, sin_addr: [0; 4], sin_zero: [0; 8] },
            cat: CatConfig {
                pattern: 0, fur_color: 0, accent_color: 1, eye_style: 0, eye_color: 0,
                mouth_style: 0, blush: 0, hat: 0, glasses: 0, collar: 0, prop: 0,
                counter_mode: 0, scale: 1, flags: 0x0A, seed: 42,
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
            addr: SOCKADDR_IN { sin_family: 0, sin_port: 0, sin_addr: [0; 4], sin_zero: [0; 8] },
            client_nonce: [0; 8],
            server_challenge: [0; 8],
            expires_tick: 0,
        }
    }
}

pub struct NetSession {
    pub wsa_ready: bool,
    pub crypto: CngCrypto,
    pub sock: SOCKET,
    pub mode: NetMode,
    pub my_slot: u8,
    pub port: u16,
    pub key: [u8; 16],
    pub handshake_key: [u8; 32],
    pub lobby_code_str: [u8; 64],
    pub lobby_code_len: usize,
    pub has_ext_ip: bool,
    pub status_msg: [u8; 32],
    pub status_len: usize,
    pub status_until_tick: u64,

    pub host_ext_addr: SOCKADDR_IN,
    pub host_local_addr: SOCKADDR_IN,
    pub host_locked_addr: SOCKADDR_IN,
    pub host_locked: bool,
    pub join_stage: u8,
    pub join_stage_tick: u64,
    pub join_nonce: [u8; 8],
    pub server_challenge: [u8; 8],
    pub host_rx_key: [u8; 32],
    pub host_tx_key: [u8; 32],
    pub tx_salt: [u8; 8],

    pub peers: [RemotePeer; MAX_REMOTE_PEERS],
    pending_joins: [PendingJoin; 4],
    used_join_nonces: [[u8; 8]; 8],
    used_join_nonce_idx: usize,
    pub tx_seq: u32,
    pub host_last_rx_seq: u32,
    pub has_host_rx_seq: bool,
    pub last_tx_tick: u64,
    pub last_host_rx_tick: u64,
}

impl NetSession {
    pub const fn new() -> Self {
        let zero_addr = SOCKADDR_IN { sin_family: 0, sin_port: 0, sin_addr: [0; 4], sin_zero: [0; 8] };
        Self {
            wsa_ready: false,
            crypto: CngCrypto::empty(),
            sock: INVALID_SOCKET,
            mode: NetMode::Solo,
            my_slot: 0,
            port: DEFAULT_PORT,
            key: [0; 16],
            handshake_key: [0; 32],
            lobby_code_str: [0; 64],
            lobby_code_len: 0,
            has_ext_ip: false,
            status_msg: [0; 32],
            status_len: 0,
            status_until_tick: 0,
            host_ext_addr: zero_addr,
            host_local_addr: zero_addr,
            host_locked_addr: zero_addr,
            host_locked: false,
            join_stage: 0,
            join_stage_tick: 0,
            join_nonce: [0; 8],
            server_challenge: [0; 8],
            host_rx_key: [0; 32],
            host_tx_key: [0; 32],
            tx_salt: [0; 8],
            peers: [RemotePeer::empty(), RemotePeer::empty(), RemotePeer::empty()],
            pending_joins: [PendingJoin::empty(); 4],
            used_join_nonces: [[0; 8]; 8],
            used_join_nonce_idx: 0,
            tx_seq: 0,
            host_last_rx_seq: 0,
            has_host_rx_seq: false,
            last_tx_tick: 0,
            last_host_rx_tick: 0,
        }
    }

    pub fn is_active(&self) -> bool { self.mode != NetMode::Solo }

    pub fn remote_count(&self) -> usize {
        self.peers.iter().filter(|p| p.active).count()
    }

    pub fn total_cats(&self) -> usize { 1 + self.remote_count() }

    pub fn lobby_code(&self) -> &[u8] { &self.lobby_code_str[..self.lobby_code_len] }

    pub fn set_status(&mut self, text: &[u8], now: u64, duration_ms: u64) {
        let n = text.len().min(self.status_msg.len());
        self.status_msg[..n].copy_from_slice(&text[..n]);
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

    unsafe fn ensure_net_ready(&mut self) -> bool {
        if !self.wsa_ready {
            let mut data = WSADATA { raw: [0; 408] };
            if WSAStartup(0x0202, &mut data) != 0 {
                return false;
            }
            self.wsa_ready = true;
        }
        self.crypto.init()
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
        if build_wire_packet(
            &self.crypto,
            &mut pkt,
            pkt_type,
            wire_slot,
            seq,
            &self.peers[slot_idx].tx_salt,
            &self.peers[slot_idx].tx_key,
            payload,
        ) {
            sendto(self.sock, pkt.as_ptr(), PKT_LEN as i32, 0, &self.peers[slot_idx].addr, mem::size_of::<SOCKADDR_IN>() as i32);
        }
    }

    unsafe fn broadcast_to_guests(&mut self, pkt_type: u8, wire_slot: u8, payload: &[u8; 44], skip_idx: Option<usize>) {
        for i in 0..MAX_REMOTE_PEERS {
            if self.peers[i].active && skip_idx != Some(i) {
                self.send_to_guest(i, pkt_type, wire_slot, payload);
            }
        }
    }

    unsafe fn send_to_host_session(&mut self, pkt_type: u8, payload: &[u8; 44]) {
        if self.sock == INVALID_SOCKET || !self.host_locked || self.tx_seq == u32::MAX {
            return;
        }
        self.tx_seq += 1;
        let mut pkt = [0u8; PKT_LEN];
        if build_wire_packet(&self.crypto, &mut pkt, pkt_type, self.my_slot, self.tx_seq, &self.tx_salt, &self.host_tx_key, payload) {
            sendto(self.sock, pkt.as_ptr(), PKT_LEN as i32, 0, &self.host_locked_addr, mem::size_of::<SOCKADDR_IN>() as i32);
        }
    }

    pub unsafe fn leave(&mut self) {
        if self.sock != INVALID_SOCKET && self.mode != NetMode::Solo {
            if self.mode == NetMode::Hosting {
                self.broadcast_to_guests(PKT_LEAVE, 0, &[0u8; 44], None);
            } else if self.mode == NetMode::Joined && self.host_locked {
                self.send_to_host_session(PKT_LEAVE, &[0u8; 44]);
            }
        }
        if self.sock != INVALID_SOCKET {
            closesocket(self.sock);
            self.sock = INVALID_SOCKET;
        }
        self.crypto.shutdown(); // Release bcrypt.dll RAM when returning to solo!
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
        self.has_ext_ip = false;
        self.host_locked = false;
        self.has_host_rx_seq = false;
        self.host_last_rx_seq = 0;
        self.tx_seq = 0;
        self.lobby_code_len = 0;
        for p in self.peers.iter_mut() { *p = RemotePeer::empty(); }
        for pj in self.pending_joins.iter_mut() { *pj = PendingJoin::empty(); }
        self.used_join_nonces = [[0; 8]; 8];
        self.used_join_nonce_idx = 0;
    }

    /// Create a P2P Host lobby (instant, 0 UPnP/HTTP overhead) and copy `MDOG-...` code to clipboard.
    pub unsafe fn create_lobby(&mut self, hwnd: HWND, desired_port: u16, ext_ip: [u8; 4], now: u64) -> bool {
        self.leave();
        if !self.ensure_net_ready() {
            self.set_status(b"NET/CRYPTO FAILED", now, 4000);
            return false;
        }
        let mut key = [0u8; 16];
        if !self.crypto.fill_random(&mut key) {
            self.leave();
            self.set_status(b"CSPRNG FAILED", now, 4000);
            return false;
        }
        let Some(hs_key) = derive_handshake_key(&self.crypto, &key) else {
            self.leave();
            self.set_status(b"CRYPTO FAILED", now, 4000);
            return false;
        };

        let s = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
        if s == INVALID_SOCKET {
            self.leave();
            self.set_status(b"SOCKET FAILED", now, 4000);
            return false;
        }
        let _ = disable_udp_connreset(s);

        let port = if desired_port == 0 { DEFAULT_PORT } else { desired_port };
        let mut bind_addr = make_sockaddr([0, 0, 0, 0], port);
        if bind(s, &bind_addr, mem::size_of::<SOCKADDR_IN>() as i32) == SOCKET_ERROR {
            bind_addr.sin_port = 0;
            if bind(s, &bind_addr, mem::size_of::<SOCKADDR_IN>() as i32) == SOCKET_ERROR {
                closesocket(s);
                self.leave();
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

        let (lan_ip, vpn_ip) = detect_local_ipv4s();
        let best_local = if vpn_ip != [0; 4] { vpn_ip } else { lan_ip };

        let code = LobbyCode { ext_ip, port: actual_port, local_ip: best_local, key };
        self.lobby_code_len = encode_lobby_code(code, &mut self.lobby_code_str);
        self.sock = s;
        self.mode = NetMode::Hosting;
        self.my_slot = 0;
        self.port = actual_port;
        self.key = key;
        self.handshake_key = hs_key;
        self.has_ext_ip = ext_ip != [0; 4];
        self.last_tx_tick = now;

        copy_ascii_to_clipboard(hwnd, self.lobby_code());
        self.set_status(
            if self.has_ext_ip { b"CODE COPIED (EXT IP)" } else { b"CODE COPIED (LAN/VPN)" },
            now,
            4500,
        );
        true
    }

    pub unsafe fn join_from_clipboard(&mut self, hwnd: HWND, now: u64) -> bool {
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
        if !self.ensure_net_ready() {
            self.set_status(b"NET/CRYPTO FAILED", now, 4000);
            return false;
        }
        let mut join_nonce = [0u8; 8];
        let mut tx_salt = [0u8; 8];
        let Some(hs_key) = derive_handshake_key(&self.crypto, &code.key) else {
            self.leave();
            self.set_status(b"CRYPTO FAILED", now, 4000);
            return false;
        };
        if !self.crypto.fill_random(&mut join_nonce) || !self.crypto.fill_random(&mut tx_salt) {
            self.leave();
            self.set_status(b"CSPRNG FAILED", now, 4000);
            return false;
        }

        let s = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
        if s == INVALID_SOCKET {
            self.leave();
            self.set_status(b"SOCKET FAILED", now, 4000);
            return false;
        }
        let _ = disable_udp_connreset(s);
        let bind_addr = make_sockaddr([0, 0, 0, 0], 0);
        if bind(s, &bind_addr, mem::size_of::<SOCKADDR_IN>() as i32) == SOCKET_ERROR {
            closesocket(s);
            self.leave();
            self.set_status(b"BIND FAILED", now, 4000);
            return false;
        }
        let mut nonblock: u32 = 1;
        ioctlsocket(s, FIONBIO, &mut nonblock);
        WSAAsyncSelect(s, hwnd, WM_APP_NET, FD_READ);

        self.sock = s;
        self.mode = NetMode::Joining;
        self.port = code.port;
        self.key = code.key;
        self.handshake_key = hs_key;
        self.join_stage_tick = now;
        self.join_nonce = join_nonce;
        self.tx_salt = tx_salt;
        self.host_ext_addr = make_sockaddr(code.ext_ip, code.port);
        self.host_local_addr = make_sockaddr(code.local_ip, code.port);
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
        if self.join_stage == 1 && now.saturating_sub(self.join_stage_tick) >= 3_600 {
            let mut fresh = [0u8; 8];
            if self.crypto.fill_random(&mut fresh) {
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
        if !self.crypto.fill_random(&mut nonce_hi) || self.tx_seq == u32::MAX {
            return;
        }
        self.tx_seq += 1;
        let mut pkt = [0u8; PKT_LEN];
        if !build_wire_packet(&self.crypto, &mut pkt, PKT_JOIN, 0, self.tx_seq, &nonce_hi, &self.handshake_key, &payload) {
            return;
        }
        if self.host_ext_addr.sin_addr != [0; 4] {
            sendto(self.sock, pkt.as_ptr(), PKT_LEN as i32, 0, &self.host_ext_addr, mem::size_of::<SOCKADDR_IN>() as i32);
        }
        if self.host_local_addr.sin_addr != [0; 4] && self.host_local_addr.sin_addr != self.host_ext_addr.sin_addr {
            sendto(self.sock, pkt.as_ptr(), PKT_LEN as i32, 0, &self.host_local_addr, mem::size_of::<SOCKADDR_IN>() as i32);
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
        if !self.crypto.fill_random(&mut nonce_hi) {
            return;
        }
        self.tx_seq += 1;
        let mut pkt = [0u8; PKT_LEN];
        if build_wire_packet(&self.crypto, &mut pkt, PKT_JOIN_ACK, 0, self.tx_seq, &nonce_hi, &self.handshake_key, &payload) {
            sendto(self.sock, pkt.as_ptr(), PKT_LEN as i32, 0, &self.host_locked_addr, mem::size_of::<SOCKADDR_IN>() as i32);
        }
        self.last_tx_tick = now;
    }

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
            let n = recvfrom(self.sock, pkt.as_mut_ptr(), PKT_LEN as i32, 0, &mut from, &mut from_len);
            if n == SOCKET_ERROR {
                let err = WSAGetLastError();
                if err == WSAECONNRESET || err == WSAEMSGSIZE {
                    count += 1;
                    continue;
                }
                break;
            }
            count += 1;
            if n != PKT_LEN as i32 || pkt[0] != b'M' || pkt[1] != b'3' {
                continue;
            }
            changed |= match self.mode {
                NetMode::Hosting => self.handle_host_packet(&pkt, from, local_cat, local_name, local_count, local_anim, now),
                NetMode::Joining | NetMode::Joined => self.handle_guest_packet(&pkt, from, local_cat, local_name, local_count, local_anim, now),
                NetMode::Solo => false,
            };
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

        if pkt_type == PKT_JOIN {
            let Some((_, _, _, payload)) = parse_wire_packet(&self.crypto, pkt, &self.handshake_key) else {
                return false;
            };
            let mut client_nonce = [0u8; 8];
            client_nonce.copy_from_slice(&payload[0..8]);
            if client_nonce == [0; 8] || self.used_join_nonces.iter().any(|n| *n == client_nonce) {
                return false;
            }
            let mut server_challenge = [0u8; 8];
            let mut nonce_hi = [0u8; 8];
            if !self.crypto.fill_random(&mut server_challenge) || !self.crypto.fill_random(&mut nonce_hi) {
                return false;
            }

            let target = self.pending_joins.iter().position(|p| p.active && addr_eq(&p.addr, &from))
                .or_else(|| self.pending_joins.iter().position(|p| !p.active || now > p.expires_tick))
                .unwrap_or(0);
            self.pending_joins[target] = PendingJoin {
                active: true,
                addr: from,
                client_nonce,
                server_challenge,
                expires_tick: now.saturating_add(PENDING_JOIN_TTL_MS),
            };

            let mut chal = [0u8; 44];
            chal[0..8].copy_from_slice(&client_nonce);
            chal[8..16].copy_from_slice(&server_challenge);
            if self.tx_seq == u32::MAX {
                return false;
            }
            self.tx_seq += 1;
            let mut resp = [0u8; PKT_LEN];
            if build_wire_packet(&self.crypto, &mut resp, PKT_CHALLENGE, 0, self.tx_seq, &nonce_hi, &self.handshake_key, &chal) {
                sendto(self.sock, resp.as_ptr(), PKT_LEN as i32, 0, &from, mem::size_of::<SOCKADDR_IN>() as i32);
            }
            return false;
        }

        if pkt_type == PKT_JOIN_ACK {
            let Some((_, _, _, payload)) = parse_wire_packet(&self.crypto, pkt, &self.handshake_key) else {
                return false;
            };
            let mut client_nonce = [0u8; 8];
            let mut server_challenge = [0u8; 8];
            client_nonce.copy_from_slice(&payload[0..8]);
            server_challenge.copy_from_slice(&payload[8..16]);

            let Some(pi) = self.pending_joins.iter().position(|p| {
                p.active && now <= p.expires_tick && addr_eq(&p.addr, &from)
                    && p.client_nonce == client_nonce && p.server_challenge == server_challenge
            }) else {
                return false;
            };
            self.pending_joins[pi] = PendingJoin::empty();
            self.used_join_nonces[self.used_join_nonce_idx] = client_nonce;
            self.used_join_nonce_idx = (self.used_join_nonce_idx + 1) % self.used_join_nonces.len();

            let Some(slot_idx) = self.peers.iter().position(|p| p.active && addr_eq(&p.addr, &from))
                .or_else(|| self.peers.iter().position(|p| !p.active)) else {
                return false;
            };
            let wire_slot = (slot_idx + 1) as u8;
            let mut tx_salt = [0u8; 8];
            let (Some(rx_key), Some(tx_key)) = (
                derive_session_key(&self.crypto, &self.key, b"C2S", &client_nonce, &server_challenge, wire_slot),
                derive_session_key(&self.crypto, &self.key, b"S2C", &client_nonce, &server_challenge, wire_slot),
            ) else {
                return false;
            };
            if !self.crypto.fill_random(&mut tx_salt) {
                return false;
            }

            self.peers[slot_idx] = RemotePeer::empty();
            self.peers[slot_idx].active = true;
            self.peers[slot_idx].slot = wire_slot;
            self.peers[slot_idx].addr = from;
            self.peers[slot_idx].rx_key = rx_key;
            self.peers[slot_idx].tx_key = tx_key;
            self.peers[slot_idx].tx_salt = tx_salt;
            self.peers[slot_idx].last_rx_tick = now;

            let host_pay = pack_state_payload(local_cat, local_name, local_count, local_anim, now, self.total_cats() as u8);
            self.send_to_guest(slot_idx, PKT_WELCOME, wire_slot, &host_pay);

            for k in 0..MAX_REMOTE_PEERS {
                if k != slot_idx && self.peers[k].active {
                    let p_pay = pack_state_payload(
                        self.peers[k].cat, &self.peers[k].name, self.peers[k].input_count,
                        &self.peers[k].anim, now, self.total_cats() as u8,
                    );
                    self.send_to_guest(slot_idx, PKT_STATE, (k + 1) as u8, &p_pay);
                }
            }
            return true;
        }

        let Some(slot_idx) = self.peers.iter().position(|p| p.active && addr_eq(&p.addr, &from)) else {
            return false;
        };
        let rx_key = self.peers[slot_idx].rx_key;
        let Some((pt, _, seq, payload)) = parse_wire_packet(&self.crypto, pkt, &rx_key) else {
            return false;
        };
        if self.peers[slot_idx].has_rx_seq && !seq_is_newer(seq, self.peers[slot_idx].last_rx_seq) {
            return false;
        }
        self.peers[slot_idx].last_rx_seq = seq;
        self.peers[slot_idx].has_rx_seq = true;

        if pt == PKT_LEAVE {
            self.peers[slot_idx] = RemotePeer::empty();
            self.broadcast_to_guests(PKT_LEAVE, (slot_idx + 1) as u8, &[0u8; 44], None);
            return true;
        }
        if pt == PKT_STATE {
            let changed = apply_payload_to_peer(&mut self.peers[slot_idx], &payload, now);
            self.broadcast_to_guests(PKT_STATE, (slot_idx + 1) as u8, &payload, Some(slot_idx));
            return changed;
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
            if !self.is_configured_host(&from) {
                return false;
            }
            if pkt_type == PKT_CHALLENGE && self.join_stage == 0 {
                let Some((_, _, _, payload)) = parse_wire_packet(&self.crypto, pkt, &self.handshake_key) else {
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
                let (Some(rx_key), Some(tx_key)) = (
                    derive_session_key(&self.crypto, &self.key, b"S2C", &self.join_nonce, &self.server_challenge, wire_slot),
                    derive_session_key(&self.crypto, &self.key, b"C2S", &self.join_nonce, &self.server_challenge, wire_slot),
                ) else {
                    return false;
                };
                let Some((_, _, seq, payload)) = parse_wire_packet(&self.crypto, pkt, &rx_key) else {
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
                self.send_local_state(local_cat, local_name, local_count, local_anim, now, true);
                return true;
            }
            return false;
        }

        if self.mode != NetMode::Joined || !self.host_locked || !addr_eq(&from, &self.host_locked_addr) {
            return false;
        }
        if pkt_type != PKT_STATE && pkt_type != PKT_LEAVE {
            return false;
        }
        let Some((pt, slot, seq, payload)) = parse_wire_packet(&self.crypto, pkt, &self.host_rx_key) else {
            return false;
        };
        if self.has_host_rx_seq && !seq_is_newer(seq, self.host_last_rx_seq) {
            return false;
        }
        self.host_last_rx_seq = seq;
        self.has_host_rx_seq = true;
        self.last_host_rx_tick = now;

        if pt == PKT_LEAVE {
            if slot == 0 {
                self.leave();
                self.set_status(b"HOST CLOSED LOBBY", now, 4000);
                return true;
            }
            if let Some(p) = self.peers.iter_mut().find(|p| p.active && p.slot == slot) {
                *p = RemotePeer::empty();
                return true;
            }
            return false;
        }

        if pt == PKT_STATE && slot != self.my_slot {
            let target_idx = if slot == 0 {
                0
            } else if let Some(i) = self.peers[1..].iter().position(|p| p.active && p.slot == slot) {
                1 + i
            } else if let Some(i) = self.peers[1..].iter().position(|p| !p.active) {
                1 + i
            } else {
                return false;
            };
            let added = !self.peers[target_idx].active;
            self.peers[target_idx].active = true;
            self.peers[target_idx].slot = slot;
            return apply_payload_to_peer(&mut self.peers[target_idx], &payload, now) || added;
        }
        false
    }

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
        for pj in self.pending_joins.iter_mut() {
            if pj.active && now > pj.expires_tick {
                *pj = PendingJoin::empty();
            }
        }
        for i in 0..MAX_REMOTE_PEERS {
            if self.peers[i].active && now.saturating_sub(self.peers[i].last_rx_tick) > PEER_TIMEOUT_MS {
                let expired_slot = self.peers[i].slot;
                self.peers[i] = RemotePeer::empty();
                changed = true;
                if self.mode == NetMode::Hosting {
                    self.broadcast_to_guests(PKT_LEAVE, expired_slot, &[0u8; 44], None);
                }
            }
        }
        if now.saturating_sub(self.last_tx_tick) >= KEEPALIVE_MS {
            self.send_local_state(cat, name, input_count, anim, now, true);
        }
        changed
    }

    pub fn tick_remote_anims(&mut self, dt_ms: u16) -> (bool, bool) {
        let mut any_changed = false;
        let mut any_active = false;
        for p in self.peers.iter_mut() {
            if p.active {
                let (c, a) = p.anim.tick(dt_ms);
                any_changed |= c;
                any_active |= a;
            }
        }
        (any_changed, any_active)
    }
}

#[inline]
fn addr_eq(a: &SOCKADDR_IN, b: &SOCKADDR_IN) -> bool {
    a.sin_addr == b.sin_addr && a.sin_port == b.sin_port
}

fn make_sockaddr(ip: [u8; 4], port: u16) -> SOCKADDR_IN {
    SOCKADDR_IN { sin_family: AF_INET as u16, sin_port: port.to_be(), sin_addr: ip, sin_zero: [0; 8] }
}

fn pack_state_payload(cat: CatConfig, name: &[u8; 8], input_count: u64, anim: &InputAnim, now: u64, peer_count: u8) -> [u8; 44] {
    let mut p = [0u8; 44];
    p[0] = cat.pattern; p[1] = cat.fur_color; p[2] = cat.accent_color; p[3] = cat.eye_style;
    p[4] = cat.eye_color; p[5] = cat.mouth_style; p[6] = cat.blush; p[7] = cat.hat;
    p[8] = cat.glasses; p[9] = cat.collar; p[10] = cat.prop; p[11] = cat.counter_mode;
    p[12] = cat.scale; p[13] = cat.flags;
    p[14..16].copy_from_slice(&cat.seed.to_le_bytes());
    p[16..24].copy_from_slice(name);
    p[24..32].copy_from_slice(&input_count.to_le_bytes());
    let mut flags = 0u8;
    if anim.left_key_held || anim.mouse_left_held { flags |= 1; }
    if anim.right_key_held || anim.mouse_right_held { flags |= 2; }
    if anim.is_excited() { flags |= 4; }
    if anim.is_blinking() { flags |= 8; }
    if anim.is_sleepy(now) { flags |= 16; }
    p[32] = flags;
    p[33] = anim.slap_l_seq;
    p[34] = anim.slap_r_seq;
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
        pattern: p[0], fur_color: p[1], accent_color: p[2], eye_style: p[3], eye_color: p[4],
        mouth_style: p[5], blush: p[6], hat: p[7], glasses: p[8], collar: p[9], prop: p[10],
        counter_mode: p[11], scale: p[12], flags: p[13], seed: u16::from_le_bytes([p[14], p[15]]),
    };
    new_cat.sanitize();
    if peer.cat != new_cat { peer.cat = new_cat; changed = true; }

    for i in 0..8 {
        let mut ch = p[16 + i];
        if ch != 0 && (ch < 0x20 || ch > 0x7E) { ch = 0; }
        if peer.name[i] != ch { peer.name[i] = ch; changed = true; }
    }

    let count = u64::from_le_bytes([p[24], p[25], p[26], p[27], p[28], p[29], p[30], p[31]]);
    if peer.input_count != count { peer.input_count = count; changed = true; }

    let f = p[32];
    if peer.anim.left_key_held != ((f & 1) != 0) { peer.anim.left_key_held = (f & 1) != 0; changed = true; }
    if peer.anim.right_key_held != ((f & 2) != 0) { peer.anim.right_key_held = (f & 2) != 0; changed = true; }
    if (f & 4) != 0 && peer.anim.combo_energy < 520 { peer.anim.combo_energy = 550; changed = true; }
    if (f & 8) != 0 && peer.anim.blink_ms == 0 { peer.anim.blink_ms = 140; changed = true; }
    if (f & 16) != 0 {
        peer.anim.last_input_tick = now.saturating_sub(60_000);
    } else if peer.anim.last_input_tick == 0 {
        peer.anim.last_input_tick = now;
    }

    let (slap_l, slap_r, key_slot, mouse_btn) = (p[33], p[34], p[35], p[36]);
    if !peer.has_synced_slap {
        peer.last_slap_l = slap_l;
        peer.last_slap_r = slap_r;
        peer.has_synced_slap = true;
        changed = true;
    } else {
        if slap_l != peer.last_slap_l { peer.last_slap_l = slap_l; peer.anim.trigger_remote_left(key_slot, now); changed = true; }
        if slap_r != peer.last_slap_r { peer.last_slap_r = slap_r; peer.anim.trigger_remote_right(mouse_btn, key_slot, now); changed = true; }
    }

    let ex = (p[37] as i8) as f32 * 0.01;
    let ey = (p[38] as i8) as f32 * 0.01;
    if crate::math::absf(ex - peer.anim.eye_target_x) > 0.05 || crate::math::absf(ey - peer.anim.eye_target_y) > 0.05 {
        peer.anim.eye_target_x = ex;
        peer.anim.eye_target_y = ey;
        changed = true;
    }
    changed
}

// --- Windows CNG AES-256-GCM AEAD & HMAC-SHA256 Session Key Derivation ---

pub unsafe fn derive_handshake_key(crypto: &CngCrypto, lobby_key: &[u8; 16]) -> Option<[u8; 32]> {
    crypto.hmac_sha256(lobby_key, &[b"MDOG-V3-HS"])
}

pub unsafe fn derive_session_key(
    crypto: &CngCrypto,
    lobby_key: &[u8; 16],
    dir: &[u8],
    client_nonce: &[u8; 8],
    server_challenge: &[u8; 8],
    slot: u8,
) -> Option<[u8; 32]> {
    crypto.hmac_sha256(lobby_key, &[b"MDOG-V3-SESS", dir, client_nonce, server_challenge, &[slot]])
}

pub unsafe fn build_wire_packet(
    crypto: &CngCrypto,
    out: &mut [u8; PKT_LEN],
    pkt_type: u8,
    slot: u8,
    seq: u32,
    nonce_hi: &[u8; 8],
    key: &[u8; 32],
    payload: &[u8; 44],
) -> bool {
    out[0] = b'M';
    out[1] = b'3';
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
    let mut tag = [0u8; 16];
    if !crypto.aead_seal(key, &nonce, &aad, payload, &mut out[16..60], &mut tag) {
        return false;
    }
    out[60..76].copy_from_slice(&tag);
    true
}

#[inline]
pub fn seq_is_newer(seq: u32, prev: u32) -> bool { seq > prev }

pub unsafe fn parse_wire_packet(crypto: &CngCrypto, pkt: &[u8; PKT_LEN], key: &[u8; 32]) -> Option<(u8, u8, u32, [u8; 44])> {
    if pkt[0] != b'M' || pkt[1] != b'3' {
        return None;
    }
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&pkt[4..16]);
    let mut tag = [0u8; 16];
    tag.copy_from_slice(&pkt[60..76]);
    let mut payload = [0u8; 44];
    if !crypto.aead_open(key, &nonce, &pkt[0..16], &pkt[16..60], &tag, &mut payload) {
        return None;
    }
    Some((pkt[2], pkt[3], u32::from_le_bytes([pkt[4], pkt[5], pkt[6], pkt[7]]), payload))
}

// --- Lobby Code Base32 Encoding / Decoding (128-bit Key) ---

fn code_checksum(raw26: &[u8; 26]) -> u8 {
    let mut acc = 0x5Au8;
    for &b in raw26 { acc = acc.wrapping_add(b).rotate_left(3) ^ 0xA7; }
    acc
}

pub fn encode_lobby_code(code: LobbyCode, out: &mut [u8; 64]) -> usize {
    let mut raw = [0u8; 27];
    raw[0..4].copy_from_slice(&code.ext_ip);
    raw[4..6].copy_from_slice(&code.port.to_be_bytes());
    raw[6..10].copy_from_slice(&code.local_ip);
    raw[10..26].copy_from_slice(&code.key);
    let mut first26 = [0u8; 26];
    first26.copy_from_slice(&raw[..26]);
    raw[26] = code_checksum(&first26);

    let mut pos = 0usize;
    push_bytes(b"MDOG", out, &mut pos);
    let (mut bit_buf, mut bits, mut bi) = (0u32, 0u32, 0usize);
    for ci in 0..44 {
        if bits < 5 {
            let b = if bi < 27 { let v = raw[bi]; bi += 1; v as u32 } else { 0 };
            bit_buf = (bit_buf << 8) | b;
            bits += 8;
        }
        if ci % 4 == 0 && pos < out.len() { out[pos] = b'-'; pos += 1; }
        bits -= 5;
        if pos < out.len() { out[pos] = BASE32[((bit_buf >> bits) & 0x1F) as usize]; pos += 1; }
    }
    pos
}

pub fn decode_lobby_code(text: &[u8]) -> Option<LobbyCode> {
    let mut clean = [0u8; 56];
    let mut clen = 0usize;
    for &b in text {
        let u = if b >= b'a' && b <= b'z' { b - 32 } else { b };
        if ((u >= b'A' && u <= b'Z') || (u >= b'2' && u <= b'7')) && clen < clean.len() {
            clean[clen] = u;
            clen += 1;
        }
    }
    let slice = if clen >= 48 && &clean[..4] == b"MDOG" { &clean[4..48] } else if clen == 44 { &clean[..44] } else { return None };

    let mut raw = [0u8; 28];
    let (mut out_idx, mut bit_buf, mut bits) = (0usize, 0u32, 0u32);
    for &ch in slice {
        let val = if ch >= b'A' && ch <= b'Z' { (ch - b'A') as u32 } else if ch >= b'2' && ch <= b'7' { (ch - b'2' + 26) as u32 } else { return None };
        bit_buf = (bit_buf << 5) | val;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            if out_idx < raw.len() { raw[out_idx] = ((bit_buf >> bits) & 0xFF) as u8; out_idx += 1; }
        }
    }
    if out_idx < 27 || (bits > 0 && (bit_buf & ((1u32 << bits) - 1)) != 0) { return None; }
    let mut first26 = [0u8; 26];
    first26.copy_from_slice(&raw[..26]);
    if code_checksum(&first26) != raw[26] { return None; }

    let ext_ip = [raw[0], raw[1], raw[2], raw[3]];
    let port = u16::from_be_bytes([raw[4], raw[5]]);
    let local_ip = [raw[6], raw[7], raw[8], raw[9]];
    let mut key = [0u8; 16];
    key.copy_from_slice(&raw[10..26]);
    if port == 0 || (ext_ip == [0; 4] && local_ip == [0; 4]) { return None; }
    Some(LobbyCode { ext_ip, port, local_ip, key })
}

pub fn parse_ipv4(text: &[u8]) -> Option<[u8; 4]> {
    let mut ip = [0u8; 4];
    let mut i = 0usize;
    while i < text.len() && matches!(text[i], b' ' | b'\r' | b'\n' | b'\t') { i += 1; }
    for oct in 0..4 {
        let (mut val, mut digits) = (0u32, 0usize);
        while i < text.len() && text[i] >= b'0' && text[i] <= b'9' {
            val = val * 10 + (text[i] - b'0') as u32;
            if val > 255 { return None; }
            digits += 1;
            i += 1;
        }
        if digits == 0 { return None; }
        ip[oct] = val as u8;
        if oct < 3 {
            if i >= text.len() || text[i] != b'.' { return None; }
            i += 1;
        }
    }
    Some(ip)
}

pub fn format_ipv4(ip: [u8; 4], out: &mut [u8], pos: &mut usize) {
    for i in 0..4 {
        if i > 0 { push_bytes(b".", out, pos); }
        push_u64(ip[i] as u64, out, pos);
    }
}

pub unsafe fn disable_udp_connreset(s: SOCKET) -> bool {
    let disable: u32 = 0;
    let mut bytes_returned: u32 = 0;
    WSAIoctl(s, SIO_UDP_CONNRESET, &disable as *const u32 as *const core::ffi::c_void, 4, core::ptr::null_mut(), 0, &mut bytes_returned, core::ptr::null_mut(), core::ptr::null()) == 0
}

fn is_private_lan_ip(ip: [u8; 4]) -> bool {
    ip[0] == 10 || (ip[0] == 192 && ip[1] == 168) || (ip[0] == 172 && ip[1] >= 16 && ip[1] <= 31) || (ip[0] == 169 && ip[1] == 254)
}

fn is_vpn_overlay_ip(ip: [u8; 4]) -> bool {
    (ip[0] == 100 && ip[1] >= 64 && ip[1] <= 127) || ip[0] == 26
}

unsafe fn detect_local_ipv4s() -> ([u8; 4], [u8; 4]) {
    let (mut lan, mut fallback, mut vpn) = ([0u8; 4], [0u8; 4], [0u8; 4]);
    let rs = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
    if rs != INVALID_SOCKET {
        let probe = make_sockaddr([192, 0, 2, 1], 9);
        if connect(rs, &probe, mem::size_of::<SOCKADDR_IN>() as i32) == 0 {
            let mut local = SOCKADDR_IN::default();
            let mut len = mem::size_of::<SOCKADDR_IN>() as i32;
            if getsockname(rs, &mut local, &mut len) == 0 && local.sin_addr[0] != 127 && local.sin_addr != [0; 4] {
                if is_vpn_overlay_ip(local.sin_addr) { vpn = local.sin_addr; }
                else if is_private_lan_ip(local.sin_addr) { lan = local.sin_addr; }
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
                    if is_vpn_overlay_ip(ip) && vpn == [0; 4] { vpn = ip; }
                    else if is_private_lan_ip(ip) && lan == [0; 4] {
                        if (ip[0] == 192 && ip[1] == 168) || ip[0] == 10 { lan = ip; }
                        else if fallback == [0; 4] { fallback = ip; }
                    }
                }
                list = list.add(1);
            }
        }
    }
    if lan == [0; 4] { lan = fallback; }
    (lan, vpn)
}
