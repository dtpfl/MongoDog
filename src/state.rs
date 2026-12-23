#![allow(unsafe_op_in_unsafe_fn)]

use crate::cat::CatConfig;
use crate::font::{push_bytes, push_i32, push_u64};
use crate::net::{DEFAULT_PORT, format_ipv4, parse_ipv4};
use crate::win32::*;
use core::ptr;

#[derive(Clone, Copy)]
pub struct State {
    pub window_x: i32,
    pub window_y: i32,
    pub image_x: i32,
    pub image_y: i32,
    pub frame: i32,
    pub key_count: u32,
    pub left_click_count: u32,
    pub right_click_count: u32,
    pub wheel_count: u32,
    pub input_count: u64,
    pub cat: CatConfig,
    pub mp_port: u16,
    pub mp_layout: u8, // 0 = horizontal row, 1 = 2x2 grid
    pub player_name: [u8; 8],
    pub host_ip: [u8; 4], // optional manual public/VPN host IPv4 (0.0.0.0 = auto UPnP/LAN)
}

impl Default for State {
    fn default() -> Self {
        Self {
            window_x: 120,
            window_y: 120,
            image_x: 50,
            image_y: 50,
            frame: 0,
            key_count: 0,
            left_click_count: 0,
            right_click_count: 0,
            wheel_count: 0,
            input_count: 0,
            cat: CatConfig::default(),
            mp_port: DEFAULT_PORT,
            mp_layout: 0,
            player_name: *b"ME\0\0\0\0\0\0",
            host_ip: [0; 4],
        }
    }
}

impl State {
    pub fn name_slice(&self) -> &[u8] {
        let mut n = 0;
        while n < self.player_name.len() && self.player_name[n] != 0 {
            n += 1;
        }
        &self.player_name[..n]
    }
}

fn sanitize_name(src: &[u8]) -> [u8; 8] {
    let mut out = [0u8; 8];
    let mut j = 0usize;
    for &b in src {
        if j >= 8 {
            break;
        }
        let u = if b >= b'a' && b <= b'z' { b - 32 } else { b };
        if (u >= b'A' && u <= b'Z') || (u >= b'0' && u <= b'9') || u == b'-' || u == b'_' {
            out[j] = u;
            j += 1;
        }
    }
    if j == 0 {
        out[0] = b'M';
        out[1] = b'E';
    }
    out
}

fn parse_i32(s: &[u8]) -> Option<i32> {
    if s.is_empty() {
        return None;
    }
    let mut neg = false;
    let mut idx = 0;
    if s[0] == b'-' {
        neg = true;
        idx = 1;
    }
    if idx >= s.len() {
        return None;
    }
    let mut acc: i64 = 0;
    while idx < s.len() {
        let b = s[idx];
        if b < b'0' || b > b'9' {
            return None;
        }
        acc = acc.saturating_mul(10).saturating_add((b - b'0') as i64);
        idx += 1;
    }
    if neg {
        Some((-acc).clamp(i32::MIN as i64, i32::MAX as i64) as i32)
    } else {
        Some(acc.clamp(i32::MIN as i64, i32::MAX as i64) as i32)
    }
}

fn parse_u64(s: &[u8]) -> Option<u64> {
    if s.is_empty() {
        return None;
    }
    let mut acc: u64 = 0;
    for &b in s {
        if b < b'0' || b > b'9' {
            return None;
        }
        acc = acc.saturating_mul(10).saturating_add((b - b'0') as u64);
    }
    Some(acc)
}

fn trim_ascii(mut s: &[u8]) -> &[u8] {
    while !s.is_empty() && (s[0] == b' ' || s[0] == b'\r' || s[0] == b'\n' || s[0] == b'\t') {
        s = &s[1..];
    }
    while !s.is_empty() {
        let last = s[s.len() - 1];
        if last == b' ' || last == b'\r' || last == b'\n' || last == b'\t' {
            s = &s[..s.len() - 1];
        } else {
            break;
        }
    }
    s
}

fn nth_csv_field<'a>(line: &'a [u8], target: usize) -> Option<&'a [u8]> {
    let mut idx = 0usize;
    let mut start = 0usize;
    let mut i = 0usize;
    while i <= line.len() {
        if i == line.len() || line[i] == b',' {
            if idx == target {
                return Some(trim_ascii(&line[start..i]));
            }
            idx += 1;
            start = i + 1;
        }
        i += 1;
    }
    None
}

fn next_line<'a>(data: &'a [u8], offset: &mut usize) -> Option<&'a [u8]> {
    if *offset >= data.len() {
        return None;
    }
    let start = *offset;
    let mut i = start;
    while i < data.len() && data[i] != b'\n' {
        i += 1;
    }
    *offset = if i < data.len() { i + 1 } else { i };
    Some(trim_ascii(&data[start..i]))
}

pub fn parse_state(data: &[u8]) -> State {
    let mut st = State::default();
    if data.is_empty() {
        return st;
    }

    let mut off = 0usize;
    if let Some(line1) = next_line(data, &mut off) {
        if !line1.is_empty() {
            if let Some(v) = nth_csv_field(line1, 0).and_then(parse_i32) {
                st.window_x = v;
            }
            if let Some(v) = nth_csv_field(line1, 1).and_then(parse_i32) {
                st.window_y = v;
            }
            if let Some(v) = nth_csv_field(line1, 2).and_then(parse_i32) {
                st.image_x = v;
            }
            if let Some(v) = nth_csv_field(line1, 3).and_then(parse_i32) {
                st.image_y = v;
            }
            if let Some(v) = nth_csv_field(line1, 4).and_then(parse_i32) {
                st.frame = v;
            }
            if let Some(v) = nth_csv_field(line1, 5).and_then(parse_u64) {
                st.key_count = v as u32;
            }
            if let Some(v) = nth_csv_field(line1, 6).and_then(parse_u64) {
                st.left_click_count = v as u32;
            }
            if let Some(v) = nth_csv_field(line1, 7).and_then(parse_u64) {
                st.right_click_count = v as u32;
            }
            if let Some(v) = nth_csv_field(line1, 8).and_then(parse_u64) {
                st.wheel_count = v as u32;
            }
            if let Some(v) = nth_csv_field(line1, 9).and_then(parse_u64) {
                st.input_count = v;
            }
        }
    }

    while let Some(line) = next_line(data, &mut off) {
        if nth_csv_field(line, 0) == Some(b"cat") {
            let mut c = st.cat;
            if let Some(v) = nth_csv_field(line, 1).and_then(parse_u64) {
                c.pattern = v as u8;
            }
            if let Some(v) = nth_csv_field(line, 2).and_then(parse_u64) {
                c.fur_color = v as u8;
            }
            if let Some(v) = nth_csv_field(line, 3).and_then(parse_u64) {
                c.accent_color = v as u8;
            }
            if let Some(v) = nth_csv_field(line, 4).and_then(parse_u64) {
                c.eye_style = v as u8;
            }
            if let Some(v) = nth_csv_field(line, 5).and_then(parse_u64) {
                c.eye_color = v as u8;
            }
            if let Some(v) = nth_csv_field(line, 6).and_then(parse_u64) {
                c.mouth_style = v as u8;
            }
            if let Some(v) = nth_csv_field(line, 7).and_then(parse_u64) {
                c.blush = v as u8;
            }
            if let Some(v) = nth_csv_field(line, 8).and_then(parse_u64) {
                c.hat = v as u8;
            }
            if let Some(v) = nth_csv_field(line, 9).and_then(parse_u64) {
                c.glasses = v as u8;
            }
            if let Some(v) = nth_csv_field(line, 10).and_then(parse_u64) {
                c.collar = v as u8;
            }
            if let Some(v) = nth_csv_field(line, 11).and_then(parse_u64) {
                c.prop = v as u8;
            }
            if let Some(v) = nth_csv_field(line, 12).and_then(parse_u64) {
                c.counter_mode = v as u8;
            }
            if let Some(v) = nth_csv_field(line, 13).and_then(parse_u64) {
                c.scale = v as u8;
            }
            if let Some(v) = nth_csv_field(line, 14).and_then(parse_u64) {
                c.flags = v as u8;
            }
            if let Some(v) = nth_csv_field(line, 15).and_then(parse_u64) {
                c.seed = v as u16;
            }
            c.sanitize();
            st.cat = c;
        } else if nth_csv_field(line, 0) == Some(b"mp") {
            if let Some(v) = nth_csv_field(line, 1).and_then(parse_u64) {
                if v > 0 && v <= 65535 {
                    st.mp_port = v as u16;
                }
            }
            if let Some(v) = nth_csv_field(line, 2).and_then(parse_u64) {
                st.mp_layout = (v as u8) % 2;
            }
            if let Some(name) = nth_csv_field(line, 3) {
                if !name.is_empty() {
                    st.player_name = sanitize_name(name);
                }
            }
            if let Some(ip_str) = nth_csv_field(line, 4) {
                if let Some(ip) = parse_ipv4(ip_str) {
                    st.host_ip = ip;
                }
            }
        }
    }

    st
}

pub fn serialize_state(st: &State, out: &mut [u8; 512]) -> usize {
    let mut pos = 0usize;
    push_i32(st.window_x, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_i32(st.window_y, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_i32(st.image_x, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_i32(st.image_y, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_i32(st.frame, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(st.key_count as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(st.left_click_count as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(st.right_click_count as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(st.wheel_count as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(st.input_count, out, &mut pos);
    push_bytes(b"\n", out, &mut pos);

    let c = st.cat;
    push_bytes(b"cat,", out, &mut pos);
    push_u64(c.pattern as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(c.fur_color as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(c.accent_color as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(c.eye_style as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(c.eye_color as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(c.mouth_style as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(c.blush as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(c.hat as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(c.glasses as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(c.collar as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(c.prop as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(c.counter_mode as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(c.scale as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(c.flags as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(c.seed as u64, out, &mut pos);
    push_bytes(b"\n", out, &mut pos);

    push_bytes(b"mp,", out, &mut pos);
    push_u64(st.mp_port as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_u64(st.mp_layout as u64, out, &mut pos);
    push_bytes(b",", out, &mut pos);
    push_bytes(st.name_slice(), out, &mut pos);
    push_bytes(b",", out, &mut pos);
    if st.host_ip != [0; 4] {
        format_ipv4(st.host_ip, out, &mut pos);
    }
    push_bytes(b"\n", out, &mut pos);
    pos
}

unsafe fn detect_windows_username() -> [u8; 8] {
    const ENV_USER: [u16; 9] = [
        b'U' as u16,
        b'S' as u16,
        b'E' as u16,
        b'R' as u16,
        b'N' as u16,
        b'A' as u16,
        b'M' as u16,
        b'E' as u16,
        0,
    ];
    let mut w = [0u16; 32];
    let len = GetEnvironmentVariableW(ENV_USER.as_ptr(), w.as_mut_ptr(), 32) as usize;
    let mut ascii = [0u8; 32];
    let n = len.min(32);
    let mut i = 0;
    while i < n {
        ascii[i] = (w[i] & 0x7F) as u8;
        i += 1;
    }
    sanitize_name(&ascii[..n])
}

unsafe fn build_state_path(buf: &mut [u16; 320], create_dir: bool) -> bool {
    const ENV_APPDATA: [u16; 8] = [
        b'A' as u16,
        b'P' as u16,
        b'P' as u16,
        b'D' as u16,
        b'A' as u16,
        b'T' as u16,
        b'A' as u16,
        0,
    ];
    let len = GetEnvironmentVariableW(ENV_APPDATA.as_ptr(), buf.as_mut_ptr(), 260) as usize;
    if len == 0 || len >= 260 {
        return false;
    }

    const DIR_SUFFIX: &[u8] = b"\\MongoDog";
    const FILE_SUFFIX: &[u8] = b"\\state.txt";

    let mut p = len;
    for &b in DIR_SUFFIX {
        buf[p] = b as u16;
        p += 1;
    }
    buf[p] = 0;

    if create_dir {
        let _ = CreateDirectoryW(buf.as_ptr(), ptr::null_mut());
    }

    for &b in FILE_SUFFIX {
        buf[p] = b as u16;
        p += 1;
    }
    buf[p] = 0;
    true
}

impl State {
    pub fn load() -> Self {
        unsafe {
            let mut st = Self::default();
            st.player_name = detect_windows_username();

            let mut path = [0u16; 320];
            if !build_state_path(&mut path, false) {
                return st;
            }
            let h = CreateFileW(
                path.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ,
                ptr::null_mut(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            );
            if h == INVALID_HANDLE_VALUE || h.is_null() {
                return st;
            }
            let mut raw = [0u8; 512];
            let mut read: u32 = 0;
            let ok = ReadFile(h, raw.as_mut_ptr(), raw.len() as u32, &mut read, ptr::null_mut());
            CloseHandle(h);
            if ok == 0 || read == 0 {
                return st;
            }
            let mut parsed = parse_state(&raw[..(read as usize).min(raw.len())]);
            if parsed.name_slice() == b"ME" {
                parsed.player_name = st.player_name;
            }
            parsed.clamp_to_virtual_screen();
            parsed
        }
    }

    pub fn save(&self) {
        unsafe {
            let mut path = [0u16; 320];
            if !build_state_path(&mut path, true) {
                return;
            }
            let h = CreateFileW(
                path.as_ptr(),
                GENERIC_WRITE,
                0,
                ptr::null_mut(),
                CREATE_ALWAYS,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            );
            if h == INVALID_HANDLE_VALUE || h.is_null() {
                return;
            }
            let mut raw = [0u8; 512];
            let len = serialize_state(self, &mut raw);
            let mut written: u32 = 0;
            let _ = WriteFile(h, raw.as_ptr(), len as u32, &mut written, ptr::null_mut());
            CloseHandle(h);
        }
    }

    pub fn clamp_to_virtual_screen(&mut self) {
        unsafe {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            if vw > 100 && vh > 100 {
                let min_x = vx - 80;
                let max_x = vx + vw - 80;
                let min_y = vy - 40;
                let max_y = vy + vh - 60;
                if self.window_x < min_x || self.window_x > max_x {
                    self.window_x = vx + vw - 280;
                }
                if self.window_y < min_y || self.window_y > max_y {
                    self.window_y = vy + vh - 220;
                }
            }
        }
    }
}
