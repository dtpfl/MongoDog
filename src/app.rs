#![allow(unsafe_op_in_unsafe_fn, static_mut_refs)]

use crate::cat::*;
use crate::font::{push_bytes, push_u64};
use crate::input::InputAnim;
use crate::math::Canvas;
use crate::net::{DEFAULT_PORT, NetSession, parse_ipv4};
use crate::render::{DrawerHit, hit_test_ui, render_frame, render_tray_icon, window_pixel_size};
use crate::state::State;
use crate::win32::*;
use core::ffi::c_void;
use core::mem;
use core::ptr;

const TIMER_ANIM: usize = 1;
const TIMER_SLOW: usize = 2;
const SAVE_INTERVAL_MS: u64 = 10_000;
const BLINK_INTERVAL_MS: u64 = 4_800;
const IDLE_TRIM_MS: u64 = 12_000;

// Context menu command IDs
const CMD_CUSTOMIZE: u32 = 1001;
const CMD_RANDOM: u32 = 1002;
const CMD_FLIP: u32 = 1003;
const CMD_WHISKERS: u32 = 1004;
const CMD_TOPMOST: u32 = 1005;
const CMD_LOCK: u32 = 1006;
const CMD_RESET_COUNT: u32 = 1007;
const CMD_QUIT: u32 = 1008;
const CMD_CENTER_CAT: u32 = 1009;
const CMD_TOGGLE_HIDE: u32 = 1010;

const TRAY_ICON_ID: u32 = 1;

const CMD_MP_CREATE: u32 = 1020;
const CMD_MP_CREATE_CLIP_IP: u32 = 1021;
const CMD_MP_JOIN: u32 = 1022;
const CMD_MP_COPY_CODE: u32 = 1023;
const CMD_MP_LAYOUT_ROW: u32 = 1024;
const CMD_MP_LAYOUT_GRID: u32 = 1025;
const CMD_MP_LEAVE: u32 = 1026;

const CMD_PRESET_BASE: u32 = 1100;
const CMD_BREED_BASE: u32 = 1150;
const CMD_PROP_BASE: u32 = 1200;
const CMD_SCALE_BASE: u32 = 1300;
const CMD_COUNTER_BASE: u32 = 1400;

const CLASS_NAME: [u16; 12] = [
    b'M' as u16,
    b'o' as u16,
    b'n' as u16,
    b'g' as u16,
    b'o' as u16,
    b'D' as u16,
    b'o' as u16,
    b'g' as u16,
    b'C' as u16,
    b'a' as u16,
    b't' as u16,
    0,
];

const WINDOW_TITLE: [u16; 9] = [
    b'M' as u16,
    b'o' as u16,
    b'n' as u16,
    b'g' as u16,
    b'o' as u16,
    b'D' as u16,
    b'o' as u16,
    b'g' as u16,
    0,
];

const MUTEX_NAME: [u16; 34] = [
    b'L' as u16, b'o' as u16, b'c' as u16, b'a' as u16, b'l' as u16, b'\\' as u16,
    b'M' as u16, b'o' as u16, b'n' as u16, b'g' as u16, b'o' as u16, b'D' as u16,
    b'o' as u16, b'g' as u16, b'S' as u16, b'i' as u16, b'n' as u16, b'g' as u16,
    b'l' as u16, b'e' as u16, b'I' as u16, b'n' as u16, b's' as u16, b't' as u16,
    b'a' as u16, b'n' as u16, b'c' as u16, b'e' as u16, b'M' as u16, b'u' as u16,
    b't' as u16, b'e' as u16, b'x' as u16, 0,
];

const TASKBAR_CREATED_MSG: [u16; 15] = [
    b'T' as u16, b'a' as u16, b's' as u16, b'k' as u16, b'b' as u16, b'a' as u16,
    b'r' as u16, b'C' as u16, b'r' as u16, b'e' as u16, b'a' as u16, b't' as u16,
    b'e' as u16, b'd' as u16, 0,
];

struct App {
    hwnd: HWND,
    mem_dc: HDC,
    dib: HBITMAP,
    old_bmp: HGDIOBJ,
    bits: *mut u32,
    dib_w: i32,
    dib_h: i32,
    dpi: u32,

    kb_hook: HHOOK,
    mouse_hook: HHOOK,
    instance_mutex: HANDLE,
    tray_icon: HICON,
    tray_icon_key: u32,
    tray_added: bool,
    msg_taskbar_created: u32,
    hidden: bool,

    state: State,
    anim: InputAnim,
    net: NetSession,

    drawer_open: bool,
    hover_hit: DrawerHit,
    dragging: bool,
    drag_start_cursor: POINT,
    drag_start_win: POINT,

    anim_timer_on: bool,
    input_posted: bool,
    frame_dirty: bool,
    toast_visible: bool,
    last_anim_tick: u64,
    last_present_tick: u64,
    last_save_tick: u64,
    rng_counter: u32,
}

impl App {
    const fn new() -> Self {
        Self {
            hwnd: ptr::null_mut(),
            mem_dc: ptr::null_mut(),
            dib: ptr::null_mut(),
            old_bmp: ptr::null_mut(),
            bits: ptr::null_mut(),
            dib_w: 0,
            dib_h: 0,
            dpi: 96,
            kb_hook: ptr::null_mut(),
            mouse_hook: ptr::null_mut(),
            instance_mutex: ptr::null_mut(),
            tray_icon: ptr::null_mut(),
            tray_icon_key: u32::MAX,
            tray_added: false,
            msg_taskbar_created: 0,
            hidden: false,
            state: State {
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
                cat: PRESETS[0].config,
                mp_port: DEFAULT_PORT,
                mp_layout: 0,
                player_name: *b"ME\0\0\0\0\0\0",
                host_ip: [0; 4],
            },
            anim: InputAnim::new(),
            net: NetSession::new(),
            drawer_open: false,
            hover_hit: DrawerHit::None,
            dragging: false,
            drag_start_cursor: POINT { x: 0, y: 0 },
            drag_start_win: POINT { x: 0, y: 0 },
            anim_timer_on: false,
            input_posted: false,
            frame_dirty: false,
            toast_visible: false,
            last_anim_tick: 0,
            last_present_tick: 0,
            last_save_tick: 0,
            rng_counter: 1,
        }
    }

    unsafe fn ensure_dib(&mut self, w: i32, h: i32) -> bool {
        if self.dib_w == w && self.dib_h == h && !self.bits.is_null() {
            return true;
        }
        self.free_dib();

        let screen_dc = GetDC(ptr::null_mut());
        if screen_dc.is_null() {
            return false;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_null() {
            ReleaseDC(ptr::null_mut(), screen_dc);
            return false;
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [0],
        };

        let mut bits_ptr: *mut c_void = ptr::null_mut();
        let dib = CreateDIBSection(
            screen_dc,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            ptr::null_mut(),
            0,
        );
        ReleaseDC(ptr::null_mut(), screen_dc);

        if dib.is_null() || bits_ptr.is_null() {
            DeleteDC(mem_dc);
            return false;
        }

        let old_bmp = SelectObject(mem_dc, dib);
        self.mem_dc = mem_dc;
        self.dib = dib;
        self.old_bmp = old_bmp;
        self.bits = bits_ptr as *mut u32;
        self.dib_w = w;
        self.dib_h = h;
        true
    }

    unsafe fn free_dib(&mut self) {
        if !self.mem_dc.is_null() {
            if !self.old_bmp.is_null() {
                SelectObject(self.mem_dc, self.old_bmp);
                self.old_bmp = ptr::null_mut();
            }
            if !self.dib.is_null() {
                DeleteObject(self.dib);
                self.dib = ptr::null_mut();
            }
            DeleteDC(self.mem_dc);
            self.mem_dc = ptr::null_mut();
        }
        self.bits = ptr::null_mut();
        self.dib_w = 0;
        self.dib_h = 0;
    }

    unsafe fn tray_nid(&self, flags: u32) -> NOTIFYICONDATAW {
        let mut tip = [0u16; 64];
        let mut i = 0;
        while i < WINDOW_TITLE.len() {
            tip[i] = WINDOW_TITLE[i];
            i += 1;
        }
        NOTIFYICONDATAW {
            cbSize: mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ICON_ID,
            uFlags: flags,
            uCallbackMessage: WM_APP_TRAY,
            hIcon: self.tray_icon,
            szTip: tip,
        }
    }

    unsafe fn refresh_tray_icon(&mut self) {
        let c = self.state.cat;
        let key = (c.fur_color as u32)
            | ((c.accent_color as u32) << 8)
            | ((c.eye_color as u32) << 16)
            | ((c.pattern as u32) << 24)
            ^ ((c.breed() as u32) << 28)
            ^ ((c.mouth_style as u32) << 20);
        if key == self.tray_icon_key && !self.tray_icon.is_null() {
            return;
        }
        let new_icon = create_rgba_icon(32, 32, &mut |pixels| {
            let mut canvas = Canvas {
                pixels,
                width: 32,
                height: 32,
            };
            render_tray_icon(&mut canvas, c);
        });
        if new_icon.is_null() {
            return;
        }
        let old = self.tray_icon;
        self.tray_icon = new_icon;
        self.tray_icon_key = key;
        if !self.hwnd.is_null() {
            SendMessageW(self.hwnd, WM_SETICON, ICON_SMALL, new_icon as isize);
            SendMessageW(self.hwnd, WM_SETICON, ICON_BIG, new_icon as isize);
        }
        if self.tray_added {
            let nid = self.tray_nid(NIF_ICON);
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
        if !old.is_null() {
            DestroyIcon(old);
        }
    }

    unsafe fn add_tray_icon(&mut self) {
        if self.hwnd.is_null() {
            return;
        }
        self.refresh_tray_icon();
        let nid = self.tray_nid(NIF_MESSAGE | NIF_ICON | NIF_TIP);
        if Shell_NotifyIconW(NIM_ADD, &nid) != 0 {
            self.tray_added = true;
        }
    }

    unsafe fn remove_tray_icon(&mut self) {
        if self.tray_added && !self.hwnd.is_null() {
            let nid = self.tray_nid(0);
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            self.tray_added = false;
        }
    }

    unsafe fn reveal_cat(&mut self, center_on_cursor: bool, toast: Option<&[u8]>) {
        if self.hwnd.is_null() {
            return;
        }
        let now = GetTickCount64();
        if let Some(msg) = toast {
            self.net.set_status(msg, now, 2000);
        }
        let was_hidden = self.hidden;
        if self.hidden {
            self.hidden = false;
        }
        if center_on_cursor {
            let show_top = self.net.is_active() || self.net.active_toast(now).is_some();
            let (w, h) = window_pixel_size(
                self.state.cat.scale,
                self.dpi,
                self.net.total_cats(),
                self.state.mp_layout,
                show_top,
                self.drawer_open,
            );
            center_on_cursor_monitor(&mut self.state.window_x, &mut self.state.window_y, w, h);
            self.anim.state_dirty = true;
        }
        self.anim.left_paw_ms = 160;
        self.anim.right_paw_ms = 160;
        self.anim.bounce_ms = 180;
        self.present();
        if was_hidden {
            ShowWindow(self.hwnd, SW_SHOW);
        }
        // Temporarily lift above normal windows even when Always on Top is disabled
        SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        if !self.state.cat.always_on_top() {
            SetWindowPos(self.hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
        }
        SetForegroundWindow(self.hwnd);
        let new_dpi = get_window_dpi(self.hwnd);
        if new_dpi != self.dpi {
            self.dpi = new_dpi;
            self.present();
        }
        self.start_anim_timer();
        if center_on_cursor {
            self.state.save();
            self.anim.state_dirty = false;
            self.last_save_tick = now;
        }
    }

    unsafe fn present(&mut self) {
        if self.hwnd.is_null() {
            return;
        }
        self.refresh_tray_icon();
        if self.hidden {
            return;
        }
        let now = GetTickCount64();
        self.last_present_tick = now;
        self.frame_dirty = false;
        let show_top = self.net.is_active() || self.net.active_toast(now).is_some();
        self.toast_visible = self.net.active_toast(now).is_some();
        let (w, h) = window_pixel_size(
            self.state.cat.scale,
            self.dpi,
            self.net.total_cats(),
            self.state.mp_layout,
            show_top,
            self.drawer_open,
        );
        // Keep window cleanly visible inside the nearest monitor's work area (unless actively dragging)
        if !self.dragging {
            let _ = clamp_to_nearest_monitor(&mut self.state.window_x, &mut self.state.window_y, w, h);
        }
        if !self.ensure_dib(w, h) {
            return;
        }

        let count = (w as usize) * (h as usize);
        let slice = core::slice::from_raw_parts_mut(self.bits, count);
        let mut canvas = Canvas {
            pixels: slice,
            width: w,
            height: h,
        };
        render_frame(
            &mut canvas,
            &self.state,
            &self.anim,
            &self.net,
            self.dpi,
            now,
            self.drawer_open,
            self.hover_hit,
        );

        let pt_dst = POINT {
            x: self.state.window_x,
            y: self.state.window_y,
        };
        let pt_src = POINT { x: 0, y: 0 };
        let sz = SIZE { cx: w, cy: h };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA,
        };

        let screen_dc = GetDC(ptr::null_mut());
        if !screen_dc.is_null() {
            UpdateLayeredWindow(
                self.hwnd,
                screen_dc,
                &pt_dst,
                &sz,
                self.mem_dc,
                &pt_src,
                0,
                &blend,
                ULW_ALPHA,
            );
            ReleaseDC(ptr::null_mut(), screen_dc);
        }
    }

    unsafe fn request_present(&mut self, now: u64) {
        if now.saturating_sub(self.last_present_tick) >= 32 {
            self.present();
        } else {
            self.frame_dirty = true;
            self.start_anim_timer();
        }
    }

    unsafe fn start_anim_timer(&mut self) {
        if !self.anim_timer_on && !self.hwnd.is_null() && !self.hidden {
            SetTimer(self.hwnd, TIMER_ANIM, 33, None);
            self.anim_timer_on = true;
            self.last_anim_tick = GetTickCount64();
        }
    }

    unsafe fn stop_anim_timer(&mut self) {
        if self.anim_timer_on && !self.hwnd.is_null() {
            KillTimer(self.hwnd, TIMER_ANIM);
            self.anim_timer_on = false;
        }
    }

    unsafe fn notify_input(&mut self) {
        if !self.input_posted && !self.hwnd.is_null() {
            self.input_posted = true;
            PostMessageW(self.hwnd, WM_APP_INPUT, 0, 0);
        }
    }

    unsafe fn broadcast_cat_now(&mut self) {
        let now = GetTickCount64();
        self.net.send_local_state(
            self.state.cat,
            &self.state.player_name,
            self.state.input_count,
            &self.anim,
            now,
            true,
        );
    }

    unsafe fn apply_topmost(&mut self) {
        if self.hwnd.is_null() {
            return;
        }
        let z = if self.state.cat.always_on_top() {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        SetWindowPos(
            self.hwnd,
            z,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }

    unsafe fn trim_working_set() {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }

    unsafe fn randomize_cat(&mut self) {
        let now = GetTickCount64();
        self.rng_counter = self.rng_counter.wrapping_add(1);
        let seed = (now as u32)
            ^ (self.rng_counter.wrapping_mul(0x9E37_79B9))
            ^ (self.state.input_count as u32);
        self.state.cat = generate_random_cat(seed, self.state.cat);
        self.anim.left_paw_ms = 130;
        self.anim.right_paw_ms = 130;
        self.anim.left_impact_ms = 150;
        self.anim.right_impact_ms = 150;
        self.anim.bounce_ms = 140;
        self.anim.state_dirty = true;
        self.broadcast_cat_now();
        self.start_anim_timer();
        self.present();
    }

    unsafe fn handle_ui_click(&mut self, hit: DrawerHit) -> bool {
        if hit == DrawerHit::LobbyBadge {
            if self.net.is_active() && !self.net.lobby_code().is_empty() {
                let now = GetTickCount64();
                copy_ascii_to_clipboard(self.hwnd, self.net.lobby_code());
                self.net.set_status(b"LOBBY CODE COPIED!", now, 2500);
                self.present();
            }
            return true;
        }

        let step = |val: &mut u8, count: u8, delta: i8| {
            let v = *val as i32 + delta as i32;
            *val = if v < 0 {
                count - 1
            } else if v >= count as i32 {
                0
            } else {
                v as u8
            };
        };

        let mut changed = true;
        match hit {
            DrawerHit::RowPrev(row) | DrawerHit::RowNext(row) => {
                let delta: i8 = if matches!(hit, DrawerHit::RowNext(_)) { 1 } else { -1 };
                match row {
                    0 => {
                        let cur = self.state.cat.matching_preset().unwrap_or(0) as i32;
                        let next = (cur + delta as i32 + PRESET_COUNT as i32) as usize % PRESET_COUNT;
                        self.state.cat.apply_preset(next);
                    }
                    1 => {
                        let mut b = self.state.cat.breed();
                        step(&mut b, BREED_COUNT, delta);
                        self.state.cat.set_breed(b);
                    }
                    2 => step(&mut self.state.cat.pattern, PATTERN_COUNT, delta),
                    3 => step(&mut self.state.cat.fur_color, FUR_COUNT, delta),
                    4 => step(&mut self.state.cat.accent_color, FUR_COUNT, delta),
                    5 => step(&mut self.state.cat.eye_style, EYE_STYLE_COUNT, delta),
                    6 => step(&mut self.state.cat.eye_color, EYE_COLOR_COUNT, delta),
                    7 => step(&mut self.state.cat.mouth_style, MOUTH_COUNT, delta),
                    8 => step(&mut self.state.cat.hat, HAT_COUNT, delta),
                    9 => step(&mut self.state.cat.glasses, GLASSES_COUNT, delta),
                    10 => step(&mut self.state.cat.collar, COLLAR_COUNT, delta),
                    11 => step(&mut self.state.cat.prop, PROP_COUNT, delta),
                    12 => step(&mut self.state.cat.counter_mode, COUNTER_MODE_COUNT, delta),
                    13 => step(&mut self.state.cat.scale, SCALE_COUNT, delta),
                    _ => changed = false,
                }
            }
            DrawerHit::Random => {
                self.randomize_cat();
                return true;
            }
            DrawerHit::Flip => {
                self.state.cat.flags ^= FLAG_FLIPPED;
            }
            DrawerHit::Done => {
                self.drawer_open = false;
                self.hover_hit = DrawerHit::None;
                self.state.save();
                self.anim.state_dirty = false;
                self.last_save_tick = GetTickCount64();
                self.present();
                Self::trim_working_set();
                return true;
            }
            DrawerHit::PanelBg => return true,
            DrawerHit::None | DrawerHit::LobbyBadge => return false,
        }

        if changed {
            self.state.cat.sanitize();
            self.anim.state_dirty = true;
            self.anim.bounce_ms = 90;
            self.broadcast_cat_now();
            self.start_anim_timer();
            self.present();
        }
        true
    }

    unsafe fn show_context_menu(&mut self) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }

        let append_ascii = |m: HMENU, flags: u32, id: usize, text: &[u8]| {
            let mut w = [0u16; 96];
            let len = text.len().min(w.len() - 1);
            let mut i = 0;
            while i < len {
                w[i] = text[i] as u16;
                i += 1;
            }
            w[len] = 0;
            AppendMenuW(m, flags, id, w.as_ptr());
        };

        append_ascii(
            menu,
            MF_STRING | if self.drawer_open { MF_CHECKED } else { 0 },
            CMD_CUSTOMIZE as usize,
            b"Customize Pet...",
        );
        append_ascii(menu, MF_STRING, CMD_RANDOM as usize, b"Generate Random Pet  (R)");
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());

        // Multiplayer submenu (lean direct P2P UDP Lobby!)
        let sub_mp = CreatePopupMenu();
        append_ascii(sub_mp, MF_STRING, CMD_MP_CREATE as usize, b"Create Lobby (Saved / LAN IP)");
        append_ascii(
            sub_mp,
            MF_STRING,
            CMD_MP_CREATE_CLIP_IP as usize,
            b"Create Lobby (Use Clipboard IP)",
        );
        append_ascii(sub_mp, MF_STRING, CMD_MP_JOIN as usize, b"Join Lobby (From Clipboard)");
        AppendMenuW(sub_mp, MF_SEPARATOR, 0, ptr::null());
        let mp_on = self.net.is_active();
        append_ascii(
            sub_mp,
            MF_STRING | if !mp_on { MF_GRAYED | MF_DISABLED } else { 0 },
            CMD_MP_COPY_CODE as usize,
            b"Copy Lobby Code",
        );
        append_ascii(
            sub_mp,
            MF_STRING | if self.state.mp_layout == 0 { MF_CHECKED } else { 0 },
            CMD_MP_LAYOUT_ROW as usize,
            b"Layout: Horizontal Row",
        );
        append_ascii(
            sub_mp,
            MF_STRING | if self.state.mp_layout == 1 { MF_CHECKED } else { 0 },
            CMD_MP_LAYOUT_GRID as usize,
            b"Layout: 2x2 Grid",
        );
        AppendMenuW(sub_mp, MF_SEPARATOR, 0, ptr::null());
        append_ascii(
            sub_mp,
            MF_STRING | if !mp_on { MF_GRAYED | MF_DISABLED } else { 0 },
            CMD_MP_LEAVE as usize,
            b"Leave Lobby",
        );
        append_ascii(menu, MF_POPUP, sub_mp as usize, b"Multiplayer (4P P2P)");

        // Breed submenu (5 MongoDog breeds + Cat)
        let sub_breeds = CreatePopupMenu();
        let cur_breed = self.state.cat.breed();
        let mut br = 0u8;
        while br < BREED_COUNT {
            let chk = if cur_breed == br { MF_CHECKED } else { 0 };
            append_ascii(
                sub_breeds,
                MF_STRING | chk,
                (CMD_BREED_BASE + br as u32) as usize,
                BREED_NAMES[br as usize],
            );
            br += 1;
        }
        append_ascii(menu, MF_POPUP, sub_breeds as usize, b"Breed (Dogs & Cat)");

        // Presets submenu
        let sub_presets = CreatePopupMenu();
        let active_preset = self.state.cat.matching_preset();
        let mut i = 0usize;
        while i < PRESET_COUNT {
            let chk = if active_preset == Some(i) { MF_CHECKED } else { 0 };
            append_ascii(
                sub_presets,
                MF_STRING | chk,
                (CMD_PRESET_BASE + i as u32) as usize,
                PRESETS[i].name,
            );
            i += 1;
        }
        append_ascii(menu, MF_POPUP, sub_presets as usize, b"Presets");

        // Desk / Instrument submenu
        let sub_props = CreatePopupMenu();
        let mut p = 0u8;
        while p < PROP_COUNT {
            let chk = if self.state.cat.prop == p { MF_CHECKED } else { 0 };
            append_ascii(
                sub_props,
                MF_STRING | chk,
                (CMD_PROP_BASE + p as u32) as usize,
                PROP_NAMES[p as usize],
            );
            p += 1;
        }
        append_ascii(menu, MF_POPUP, sub_props as usize, b"Desk / Instrument");

        // Size submenu
        let sub_size = CreatePopupMenu();
        let mut sc = 0u8;
        while sc < SCALE_COUNT {
            let chk = if self.state.cat.scale == sc { MF_CHECKED } else { 0 };
            append_ascii(
                sub_size,
                MF_STRING | chk,
                (CMD_SCALE_BASE + sc as u32) as usize,
                SCALE_NAMES[sc as usize],
            );
            sc += 1;
        }
        append_ascii(menu, MF_POPUP, sub_size as usize, b"Size");

        // Counter submenu
        let sub_cnt = CreatePopupMenu();
        let mut cm = 0u8;
        while cm < COUNTER_MODE_COUNT {
            let chk = if self.state.cat.counter_mode == cm { MF_CHECKED } else { 0 };
            append_ascii(
                sub_cnt,
                MF_STRING | chk,
                (CMD_COUNTER_BASE + cm as u32) as usize,
                COUNTER_NAMES[cm as usize],
            );
            cm += 1;
        }
        AppendMenuW(sub_cnt, MF_SEPARATOR, 0, ptr::null());
        append_ascii(sub_cnt, MF_STRING, CMD_RESET_COUNT as usize, b"Reset Counter");
        append_ascii(menu, MF_POPUP, sub_cnt as usize, b"Counter");

        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        append_ascii(
            menu,
            MF_STRING | if self.state.cat.flipped() { MF_CHECKED } else { 0 },
            CMD_FLIP as usize,
            b"Flip Horizontal",
        );
        append_ascii(
            menu,
            MF_STRING | if self.state.cat.whiskers() { MF_CHECKED } else { 0 },
            CMD_WHISKERS as usize,
            b"Show Brows / Whiskers",
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        append_ascii(
            menu,
            MF_STRING,
            CMD_CENTER_CAT as usize,
            b"Center Pet on This Monitor",
        );
        append_ascii(
            menu,
            MF_STRING,
            CMD_TOGGLE_HIDE as usize,
            if self.hidden { b"Show Pet" } else { b"Hide Pet to Tray" },
        );
        append_ascii(
            menu,
            MF_STRING | if self.state.cat.always_on_top() { MF_CHECKED } else { 0 },
            CMD_TOPMOST as usize,
            b"Always on Top",
        );
        append_ascii(
            menu,
            MF_STRING | if self.state.cat.locked() { MF_CHECKED } else { 0 },
            CMD_LOCK as usize,
            b"Lock Position",
        );

        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        let mut stats = [0u8; 88];
        let mut sp = 0usize;
        push_bytes(b"Keys:", &mut stats, &mut sp);
        push_u64(self.state.key_count as u64, &mut stats, &mut sp);
        push_bytes(b"  L:", &mut stats, &mut sp);
        push_u64(self.state.left_click_count as u64, &mut stats, &mut sp);
        push_bytes(b"  R:", &mut stats, &mut sp);
        push_u64(self.state.right_click_count as u64, &mut stats, &mut sp);
        push_bytes(b"  Whl:", &mut stats, &mut sp);
        push_u64(self.state.wheel_count as u64, &mut stats, &mut sp);
        append_ascii(menu, MF_STRING | MF_GRAYED | MF_DISABLED, 0, &stats[..sp]);

        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        append_ascii(menu, MF_STRING, CMD_QUIT as usize, b"Quit (Alt+F4)");

        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        SetForegroundWindow(self.hwnd);
        let cmd = TrackPopupMenuEx(
            menu,
            TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_RETURNCMD,
            pt.x,
            pt.y,
            self.hwnd,
            ptr::null(),
        ) as u32;
        PostMessageW(self.hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);

        let now = GetTickCount64();
        match cmd {
            0 => {}
            CMD_CUSTOMIZE => {
                if self.hidden {
                    self.hidden = false;
                    ShowWindow(self.hwnd, SW_SHOW);
                }
                self.drawer_open = !self.drawer_open;
                self.hover_hit = DrawerHit::None;
                self.present();
            }
            CMD_CENTER_CAT => {
                self.reveal_cat(true, None);
            }
            CMD_TOGGLE_HIDE => {
                if self.hidden {
                    self.reveal_cat(false, None);
                } else {
                    self.hidden = true;
                    self.drawer_open = false;
                    self.stop_anim_timer();
                    ShowWindow(self.hwnd, SW_HIDE);
                    self.free_dib();
                    Self::trim_working_set();
                }
            }
            CMD_RANDOM => {
                self.randomize_cat();
            }
            CMD_MP_CREATE => {
                self.net.create_lobby(self.hwnd, self.state.mp_port, self.state.host_ip, now);
                self.present();
            }
            CMD_MP_CREATE_CLIP_IP => {
                let mut clip = [0u8; 64];
                let len = read_ascii_from_clipboard(self.hwnd, &mut clip);
                if let Some(ip) = parse_ipv4(&clip[..len]) {
                    self.state.host_ip = ip;
                    self.state.save();
                    self.net.create_lobby(self.hwnd, self.state.mp_port, ip, now);
                } else {
                    self.net.set_status(b"NO IPV4 IN CLIPBOARD", now, 3500);
                }
                self.present();
            }
            CMD_MP_JOIN => {
                self.net.join_from_clipboard(self.hwnd, now);
                self.present();
            }
            CMD_MP_COPY_CODE => {
                if !self.net.lobby_code().is_empty() {
                    copy_ascii_to_clipboard(self.hwnd, self.net.lobby_code());
                    self.net.set_status(b"LOBBY CODE COPIED!", now, 2500);
                    self.present();
                }
            }
            CMD_MP_LAYOUT_ROW => {
                self.state.mp_layout = 0;
                self.anim.state_dirty = true;
                self.present();
            }
            CMD_MP_LAYOUT_GRID => {
                self.state.mp_layout = 1;
                self.anim.state_dirty = true;
                self.present();
            }
            CMD_MP_LEAVE => {
                self.net.leave();
                self.net.set_status(b"LEFT LOBBY", now, 2200);
                self.present();
                Self::trim_working_set();
            }
            CMD_FLIP => {
                self.state.cat.flags ^= FLAG_FLIPPED;
                self.anim.state_dirty = true;
                self.broadcast_cat_now();
                self.present();
            }
            CMD_WHISKERS => {
                self.state.cat.flags ^= FLAG_WHISKERS;
                self.anim.state_dirty = true;
                self.broadcast_cat_now();
                self.present();
            }
            CMD_TOPMOST => {
                self.state.cat.flags ^= FLAG_TOPMOST;
                self.apply_topmost();
                self.anim.state_dirty = true;
            }
            CMD_LOCK => {
                self.state.cat.flags ^= FLAG_LOCKED;
                self.anim.state_dirty = true;
            }
            CMD_RESET_COUNT => {
                self.state.key_count = 0;
                self.state.left_click_count = 0;
                self.state.right_click_count = 0;
                self.state.wheel_count = 0;
                self.state.input_count = 0;
                self.state.save();
                self.anim.state_dirty = false;
                self.broadcast_cat_now();
                self.present();
            }
            CMD_QUIT => {
                DestroyWindow(self.hwnd);
            }
            c if c >= CMD_PRESET_BASE && c < CMD_PRESET_BASE + PRESET_COUNT as u32 => {
                self.state.cat.apply_preset((c - CMD_PRESET_BASE) as usize);
                self.anim.state_dirty = true;
                self.anim.bounce_ms = 110;
                self.broadcast_cat_now();
                self.start_anim_timer();
                self.present();
            }
            c if c >= CMD_BREED_BASE && c < CMD_BREED_BASE + BREED_COUNT as u32 => {
                self.state.cat.set_breed((c - CMD_BREED_BASE) as u8);
                self.anim.state_dirty = true;
                self.anim.bounce_ms = 110;
                self.broadcast_cat_now();
                self.start_anim_timer();
                self.present();
            }
            c if c >= CMD_PROP_BASE && c < CMD_PROP_BASE + PROP_COUNT as u32 => {
                self.state.cat.prop = (c - CMD_PROP_BASE) as u8;
                self.anim.state_dirty = true;
                self.broadcast_cat_now();
                self.present();
            }
            c if c >= CMD_SCALE_BASE && c < CMD_SCALE_BASE + SCALE_COUNT as u32 => {
                self.state.cat.scale = (c - CMD_SCALE_BASE) as u8;
                self.anim.state_dirty = true;
                self.present();
            }
            c if c >= CMD_COUNTER_BASE && c < CMD_COUNTER_BASE + COUNTER_MODE_COUNT as u32 => {
                self.state.cat.counter_mode = (c - CMD_COUNTER_BASE) as u8;
                self.anim.state_dirty = true;
                self.present();
            }
            _ => {}
        }
    }
}

static mut APP: App = App::new();

unsafe extern "system" fn keyboard_hook_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0 && lparam != 0 {
        let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
        let msg = wparam as u32;
        if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
            let now = GetTickCount64();
            if APP.anim.on_key_down(kb.vkCode, &mut APP.state, now) {
                APP.notify_input();
            }
        } else if msg == WM_KEYUP || msg == WM_SYSKEYUP {
            if APP.anim.on_key_up(kb.vkCode, APP.state.cat.prop) {
                APP.notify_input();
            }
        }
    }
    CallNextHookEx(APP.kb_hook, code, wparam, lparam)
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0 && lparam != 0 {
        let ms = &*(lparam as *const MSLLHOOKSTRUCT);
        let msg = wparam as u32;
        if msg == WM_MOUSEMOVE {
            let cx = APP.state.window_x + APP.dib_w / 2;
            let cy = APP.state.window_y + (APP.dib_h / 2).min(120);
            if APP.anim.update_cursor(ms.pt.x, ms.pt.y, cx, cy) {
                APP.notify_input();
            }
        } else {
            let now = GetTickCount64();
            if APP.anim.on_mouse_event(msg, &mut APP.state, now) {
                APP.notify_input();
            }
        }
    }
    CallNextHookEx(APP.mouse_hook, code, wparam, lparam)
}

#[inline(always)]
fn lo_i16(lp: isize) -> i32 {
    (lp & 0xFFFF) as u16 as i16 as i32
}

#[inline(always)]
fn hi_i16(lp: isize) -> i32 {
    ((lp >> 16) & 0xFFFF) as u16 as i16 as i32
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_APP_INPUT => {
            APP.input_posted = false;
            let now = GetTickCount64();
            APP.net.send_local_state(
                APP.state.cat,
                &APP.state.player_name,
                APP.state.input_count,
                &APP.anim,
                now,
                false,
            );
            APP.start_anim_timer();
            APP.request_present(now);
            0
        }
        WM_APP_NET => {
            let now = GetTickCount64();
            if APP.net.poll_incoming(
                APP.state.cat,
                &APP.state.player_name,
                APP.state.input_count,
                &APP.anim,
                now,
            ) {
                APP.start_anim_timer();
                APP.request_present(now);
            }
            0
        }
        WM_TIMER => {
            if wp == TIMER_ANIM {
                let now = GetTickCount64();
                let dt = now.saturating_sub(APP.last_anim_tick).clamp(16, 80) as u16;
                APP.last_anim_tick = now;
                let (c1, a1) = APP.anim.tick(dt);
                let (c2, a2) = APP.net.tick_remote_anims(dt);
                if c1 || c2 || APP.frame_dirty {
                    APP.present();
                }
                if !a1 && !a2 && !APP.frame_dirty {
                    APP.stop_anim_timer();
                }
            } else if wp == TIMER_SLOW {
                let now = GetTickCount64();
                let mut need_redraw = false;

                if APP.anim.combo_energy > 0 && APP.anim.combo_energy <= 420 {
                    APP.anim.combo_energy = APP.anim.combo_energy.saturating_sub(250);
                }
                if APP.toast_visible && APP.net.active_toast(now).is_none() {
                    need_redraw = true;
                }
                if APP.net.slow_tick(
                    APP.state.cat,
                    &APP.state.player_name,
                    APP.state.input_count,
                    &APP.anim,
                    now,
                ) {
                    need_redraw = true;
                }
                if APP.anim.state_dirty && now.saturating_sub(APP.last_save_tick) >= SAVE_INTERVAL_MS {
                    APP.state.save();
                    APP.anim.state_dirty = false;
                    APP.last_save_tick = now;
                }
                if !APP.anim_timer_on
                    && !APP.anim.left_paw_down()
                    && !APP.anim.right_paw_down()
                    && !APP.anim.is_sleepy(now)
                    && now.saturating_sub(APP.anim.last_blink_tick) >= BLINK_INTERVAL_MS
                {
                    APP.anim.trigger_blink(now);
                    APP.start_anim_timer();
                    need_redraw = true;
                }
                if need_redraw {
                    APP.present();
                }
                if !APP.anim.idle_trimmed
                    && !APP.drawer_open
                    && !APP.anim_timer_on
                    && now.saturating_sub(APP.anim.last_input_tick) >= IDLE_TRIM_MS
                {
                    APP.anim.idle_trimmed = true;
                    App::trim_working_set();
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let x = lo_i16(lp);
            let y = hi_i16(lp);
            let now = GetTickCount64();
            let show_top = APP.net.is_active() || APP.net.active_toast(now).is_some();
            let hit = hit_test_ui(
                x,
                y,
                APP.dib_w,
                APP.state.cat.scale,
                APP.dpi,
                APP.net.total_cats(),
                APP.state.mp_layout,
                show_top,
                APP.drawer_open,
            );
            if hit != DrawerHit::None {
                APP.handle_ui_click(hit);
                return 0;
            }
            if !APP.state.cat.locked() {
                let mut cur = POINT::default();
                GetCursorPos(&mut cur);
                APP.dragging = true;
                APP.drag_start_cursor = cur;
                APP.drag_start_win = POINT {
                    x: APP.state.window_x,
                    y: APP.state.window_y,
                };
                SetCapture(hwnd);
            }
            0
        }
        WM_LBUTTONDBLCLK => {
            let x = lo_i16(lp);
            let y = hi_i16(lp);
            let now = GetTickCount64();
            let show_top = APP.net.is_active() || APP.net.active_toast(now).is_some();
            let hit = hit_test_ui(
                x,
                y,
                APP.dib_w,
                APP.state.cat.scale,
                APP.dpi,
                APP.net.total_cats(),
                APP.state.mp_layout,
                show_top,
                APP.drawer_open,
            );
            if hit == DrawerHit::None {
                APP.drawer_open = !APP.drawer_open;
                APP.hover_hit = DrawerHit::None;
                APP.present();
                if !APP.drawer_open {
                    App::trim_working_set();
                }
            } else {
                APP.handle_ui_click(hit);
            }
            0
        }
        WM_MOUSEMOVE => {
            if APP.dragging {
                let mut cur = POINT::default();
                GetCursorPos(&mut cur);
                APP.state.window_x = APP.drag_start_win.x + (cur.x - APP.drag_start_cursor.x);
                APP.state.window_y = APP.drag_start_win.y + (cur.y - APP.drag_start_cursor.y);
                APP.anim.state_dirty = true;
                SetWindowPos(
                    hwnd,
                    ptr::null_mut(),
                    APP.state.window_x,
                    APP.state.window_y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                );
            } else if APP.drawer_open || APP.net.is_active() {
                let x = lo_i16(lp);
                let y = hi_i16(lp);
                let now = GetTickCount64();
                let show_top = APP.net.is_active() || APP.net.active_toast(now).is_some();
                let hit = hit_test_ui(
                    x,
                    y,
                    APP.dib_w,
                    APP.state.cat.scale,
                    APP.dpi,
                    APP.net.total_cats(),
                    APP.state.mp_layout,
                    show_top,
                    APP.drawer_open,
                );
                let interactive = !matches!(hit, DrawerHit::None | DrawerHit::PanelBg);
                SetCursor(LoadCursorW(
                    ptr::null_mut(),
                    if interactive { IDC_HAND } else { IDC_ARROW },
                ));
                if hit != APP.hover_hit {
                    APP.hover_hit = hit;
                    APP.present();
                }
            }
            0
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if APP.dragging {
                APP.dragging = false;
                if msg == WM_LBUTTONUP {
                    ReleaseCapture();
                }
                APP.dpi = get_window_dpi(hwnd);
                APP.present(); // Clamps cleanly onto nearest physical monitor work area!
                APP.state.save();
                APP.anim.state_dirty = false;
                APP.last_save_tick = GetTickCount64();
            }
            0
        }
        WM_DISPLAYCHANGE => {
            APP.dpi = get_window_dpi(hwnd);
            APP.present();
            APP.state.save();
            0
        }
        WM_SETTINGCHANGE => {
            if wp == SPI_SETWORKAREA {
                APP.present();
            }
            0
        }
        WM_DPICHANGED => {
            let new_dpi = (wp & 0xFFFF) as u32;
            if new_dpi >= 72 && new_dpi <= 480 {
                APP.dpi = new_dpi;
            }
            if !APP.dragging && lp != 0 {
                let suggested = &*(lp as *const RECT);
                APP.state.window_x = suggested.left;
                APP.state.window_y = suggested.top;
            }
            APP.present();
            0
        }
        WM_RBUTTONUP => {
            APP.show_context_menu();
            0
        }
        WM_KEYDOWN => {
            match wp as u32 {
                0x1B => {
                    if APP.drawer_open {
                        APP.drawer_open = false;
                        APP.hover_hit = DrawerHit::None;
                        APP.present();
                        App::trim_working_set();
                    }
                }
                0x52 => APP.randomize_cat(),
                0x43 => {
                    APP.drawer_open = !APP.drawer_open;
                    APP.hover_hit = DrawerHit::None;
                    APP.present();
                }
                _ => {}
            }
            0
        }
        WM_APP_TRAY => {
            let ev = (lp & 0xFFFF) as u32;
            match ev {
                WM_LBUTTONUP => APP.reveal_cat(false, None),
                WM_LBUTTONDBLCLK => APP.reveal_cat(true, None),
                WM_RBUTTONUP | WM_CONTEXTMENU => APP.show_context_menu(),
                _ => {}
            }
            0
        }
        WM_APP_ACTIVATE => {
            APP.reveal_cat(false, Some(b"HERE I AM!"));
            0
        }
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if wp != 0 {
                APP.remove_tray_icon();
                APP.net.shutdown_all();
                APP.state.save();
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            APP.remove_tray_icon();
            APP.net.shutdown_all();
            APP.state.save();
            APP.stop_anim_timer();
            KillTimer(hwnd, TIMER_SLOW);
            if !APP.kb_hook.is_null() {
                UnhookWindowsHookEx(APP.kb_hook);
                APP.kb_hook = ptr::null_mut();
            }
            if !APP.mouse_hook.is_null() {
                UnhookWindowsHookEx(APP.mouse_hook);
                APP.mouse_hook = ptr::null_mut();
            }
            if !APP.tray_icon.is_null() {
                DestroyIcon(APP.tray_icon);
                APP.tray_icon = ptr::null_mut();
            }
            APP.free_dib();
            PostQuitMessage(0);
            0
        }
        _ => {
            if APP.msg_taskbar_created != 0 && msg == APP.msg_taskbar_created {
                APP.tray_added = false;
                APP.add_tray_icon();
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

pub fn run() {
    unsafe {
        // Enforce single instance per Windows user session.
        let mutex = CreateMutexW(ptr::null_mut(), 0, MUTEX_NAME.as_ptr());
        if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let existing = FindWindowW(CLASS_NAME.as_ptr(), ptr::null());
            if !existing.is_null() {
                PostMessageW(existing, WM_APP_ACTIVATE, 0, 0);
            }
            CloseHandle(mutex);
            return;
        }
        APP.instance_mutex = mutex;

        enable_per_monitor_dpi_v2();
        let _ = ImmDisableIME(u32::MAX);
        APP.msg_taskbar_created = RegisterWindowMessageW(TASKBAR_CREATED_MSG.as_ptr());
        let inst = GetModuleHandleW(ptr::null());
        let wc = WNDCLASSEXW {
            cbSize: mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: ptr::null_mut(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            hbrBackground: ptr::null_mut(),
            lpszMenuName: ptr::null(),
            lpszClassName: CLASS_NAME.as_ptr(),
            hIconSm: ptr::null_mut(),
        };

        if RegisterClassExW(&wc) == 0 {
            if !APP.instance_mutex.is_null() {
                CloseHandle(APP.instance_mutex);
                APP.instance_mutex = ptr::null_mut();
            }
            return;
        }

        APP.state = State::load();
        let now = GetTickCount64();
        APP.last_save_tick = now;
        APP.anim.last_input_tick = now;
        APP.anim.last_blink_tick = now;

        let (init_w, init_h) = window_pixel_size(APP.state.cat.scale, 96, 1, 0, false, false);
        let mut ex_style = WS_EX_LAYERED | WS_EX_TOOLWINDOW;
        if APP.state.cat.always_on_top() {
            ex_style |= WS_EX_TOPMOST;
        }

        let hwnd = CreateWindowExW(
            ex_style,
            CLASS_NAME.as_ptr(),
            WINDOW_TITLE.as_ptr(),
            WS_POPUP | WS_VISIBLE,
            APP.state.window_x,
            APP.state.window_y,
            init_w,
            init_h,
            ptr::null_mut(),
            ptr::null_mut(),
            inst,
            ptr::null(),
        );
        if hwnd.is_null() {
            if !APP.instance_mutex.is_null() {
                CloseHandle(APP.instance_mutex);
                APP.instance_mutex = ptr::null_mut();
            }
            return;
        }
        APP.hwnd = hwnd;
        APP.dpi = get_window_dpi(hwnd);

        APP.kb_hook = SetWindowsHookExW(WH_KEYBOARD_LL, keyboard_hook_proc, inst, 0);
        APP.mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, mouse_hook_proc, inst, 0);

        APP.add_tray_icon();
        APP.present();
        ShowWindow(hwnd, SW_SHOW);
        SetTimer(hwnd, TIMER_SLOW, 1200, None);
        App::trim_working_set();

        let mut msg: MSG = mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !APP.instance_mutex.is_null() {
            CloseHandle(APP.instance_mutex);
            APP.instance_mutex = ptr::null_mut();
        }
    }
}
