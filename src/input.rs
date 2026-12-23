use crate::math::{absf, clampf, lerpf};
use crate::state::State;
use crate::win32::*;

/// Compact zero-allocation real-time input + animation state (~80 bytes total!).
pub struct InputAnim {
    pub held_keys: [u8; 32],
    pub left_key_held: bool,
    pub right_key_held: bool,
    pub mouse_left_held: bool,
    pub mouse_right_held: bool,

    pub left_paw_ms: u16,
    pub right_paw_ms: u16,
    pub left_impact_ms: u16,
    pub right_impact_ms: u16,
    pub bounce_ms: u16,
    pub combo_energy: u16,
    pub blink_ms: u16,

    pub last_paw_right: bool,
    pub slap_l_seq: u8,
    pub slap_r_seq: u8,
    pub key_flash_slot: u8,
    pub key_flash_ms: u16,
    pub mouse_btn_flash: u8, // 1=LMB, 2=RMB, 3=Wheel
    pub mouse_flash_ms: u16,
    pub turntable_step: u16,

    pub eye_target_x: f32,
    pub eye_target_y: f32,
    pub eye_x: f32,
    pub eye_y: f32,

    pub last_input_tick: u64,
    pub last_blink_tick: u64,
    pub idle_trimmed: bool,
    pub state_dirty: bool,
}

impl InputAnim {
    pub const fn new() -> Self {
        Self {
            held_keys: [0; 32],
            left_key_held: false,
            right_key_held: false,
            mouse_left_held: false,
            mouse_right_held: false,
            left_paw_ms: 0,
            right_paw_ms: 0,
            left_impact_ms: 0,
            right_impact_ms: 0,
            bounce_ms: 0,
            combo_energy: 0,
            blink_ms: 0,
            last_paw_right: false,
            slap_l_seq: 0,
            slap_r_seq: 0,
            key_flash_slot: 0,
            key_flash_ms: 0,
            mouse_btn_flash: 0,
            mouse_flash_ms: 0,
            turntable_step: 0,
            eye_target_x: 0.0,
            eye_target_y: 0.0,
            eye_x: 0.0,
            eye_y: 0.0,
            last_input_tick: 0,
            last_blink_tick: 0,
            idle_trimmed: false,
            state_dirty: false,
        }
    }

    #[inline]
    pub fn left_paw_down(&self) -> bool {
        self.left_paw_ms > 0 || self.left_key_held || self.mouse_left_held
    }

    #[inline]
    pub fn right_paw_down(&self) -> bool {
        self.right_paw_ms > 0 || self.right_key_held || self.mouse_right_held
    }

    /// Squash-and-stretch offset in logical pixels (0.0 .. 3.0) on input impact.
    #[inline]
    pub fn bounce_offset(&self) -> f32 {
        if self.bounce_ms == 0 {
            return 0.0;
        }
        let t = (self.bounce_ms as f32) / 130.0;
        t * t * 3.0
    }

    #[inline]
    pub fn is_excited(&self) -> bool {
        self.combo_energy > 420
    }

    #[inline]
    pub fn is_blinking(&self) -> bool {
        self.blink_ms > 0
    }

    #[inline]
    pub fn is_sleepy(&self, now: u64) -> bool {
        self.last_input_tick != 0 && now.saturating_sub(self.last_input_tick) > 45_000
    }

    fn key_is_held(&self, vk: usize) -> bool {
        (self.held_keys[vk >> 3] & (1u8 << (vk & 7))) != 0
    }

    fn set_key_held(&mut self, vk: usize, held: bool) {
        let mask = 1u8 << (vk & 7);
        if held {
            self.held_keys[vk >> 3] |= mask;
        } else {
            self.held_keys[vk >> 3] &= !mask;
        }
    }

    fn recompute_key_hands(&mut self, prop: u8) {
        let mut l = false;
        let mut r = false;
        let mut vk = 0usize;
        while vk < 256 {
            if self.key_is_held(vk) {
                if prop == 1 {
                    // Keyboard & Mouse desk: all keyboard keys use left paw on keyboard!
                    l = true;
                } else if vk == 0x20 {
                    // Spacebar doesn't pin permanently after tap
                } else if is_left_hand_vk(vk as u32) {
                    l = true;
                } else {
                    r = true;
                }
            }
            vk += 1;
        }
        self.left_key_held = l;
        self.right_key_held = r;
    }

    fn trigger_left(&mut self, now: u64) {
        self.slap_l_seq = self.slap_l_seq.wrapping_add(1);
        self.left_paw_ms = 115;
        self.left_impact_ms = 150;
        self.bounce_ms = 130;
        self.combo_energy = self.combo_energy.saturating_add(165).min(1000);
        self.turntable_step = self.turntable_step.wrapping_add(1);
        self.last_input_tick = now;
        self.idle_trimmed = false;
        self.state_dirty = true;
    }

    fn trigger_right(&mut self, now: u64) {
        self.slap_r_seq = self.slap_r_seq.wrapping_add(1);
        self.right_paw_ms = 115;
        self.right_impact_ms = 150;
        self.bounce_ms = 130;
        self.combo_energy = self.combo_energy.saturating_add(165).min(1000);
        self.turntable_step = self.turntable_step.wrapping_add(1);
        self.last_input_tick = now;
        self.idle_trimmed = false;
        self.state_dirty = true;
    }

    pub fn trigger_remote_left(&mut self, key_slot: u8, now: u64) {
        self.key_flash_slot = key_slot % 14;
        self.key_flash_ms = 145;
        self.trigger_left(now);
    }

    pub fn trigger_remote_right(&mut self, mouse_btn: u8, key_slot: u8, now: u64) {
        self.key_flash_slot = key_slot % 14;
        self.key_flash_ms = 145;
        if mouse_btn > 0 {
            self.mouse_btn_flash = mouse_btn;
            self.mouse_flash_ms = 140;
        }
        self.trigger_right(now);
    }

    pub fn on_key_down(&mut self, vk: u32, state: &mut State, now: u64) -> bool {
        let v = (vk & 0xFF) as usize;
        if self.key_is_held(v) {
            return false; // Ignore OS auto-repeat
        }
        self.set_key_held(v, true);
        state.key_count = state.key_count.saturating_add(1);
        state.input_count = state.input_count.saturating_add(1);
        self.key_flash_slot = (vk % 14) as u8;
        self.key_flash_ms = 145;

        if state.cat.prop == 1 {
            // Keyboard & Mouse desk: left paw slaps the mini keyboard!
            self.trigger_left(now);
        } else if vk == 0x20 {
            // Spacebar alternates paws cleanly
            self.last_paw_right = !self.last_paw_right;
            if self.last_paw_right {
                self.trigger_right(now);
            } else {
                self.trigger_left(now);
            }
        } else if is_left_hand_vk(vk) {
            self.last_paw_right = false;
            self.trigger_left(now);
        } else {
            self.last_paw_right = true;
            self.trigger_right(now);
        }
        self.recompute_key_hands(state.cat.prop);
        true
    }

    pub fn on_key_up(&mut self, vk: u32, prop: u8) -> bool {
        let v = (vk & 0xFF) as usize;
        if !self.key_is_held(v) {
            return false;
        }
        let before_l = self.left_key_held;
        let before_r = self.right_key_held;
        self.set_key_held(v, false);
        self.recompute_key_hands(prop);
        before_l != self.left_key_held || before_r != self.right_key_held
    }

    pub fn on_mouse_event(&mut self, msg: u32, state: &mut State, now: u64) -> bool {
        let kb_mouse_prop = state.cat.prop == 1;
        match msg {
            WM_LBUTTONDOWN => {
                state.left_click_count = state.left_click_count.saturating_add(1);
                state.input_count = state.input_count.saturating_add(1);
                self.mouse_btn_flash = 1;
                self.mouse_flash_ms = 140;
                if kb_mouse_prop {
                    self.mouse_right_held = true;
                    self.trigger_right(now);
                } else {
                    self.mouse_left_held = true;
                    self.trigger_left(now);
                }
                true
            }
            WM_LBUTTONUP => {
                let changed = self.mouse_left_held || (kb_mouse_prop && self.mouse_right_held);
                if kb_mouse_prop {
                    self.mouse_right_held = false;
                } else {
                    self.mouse_left_held = false;
                }
                changed
            }
            WM_RBUTTONDOWN => {
                state.right_click_count = state.right_click_count.saturating_add(1);
                state.input_count = state.input_count.saturating_add(1);
                self.mouse_btn_flash = 2;
                self.mouse_flash_ms = 140;
                self.mouse_right_held = true;
                self.trigger_right(now);
                true
            }
            WM_RBUTTONUP => {
                let changed = self.mouse_right_held;
                self.mouse_right_held = false;
                changed
            }
            WM_MBUTTONDOWN => {
                state.input_count = state.input_count.saturating_add(1);
                self.mouse_btn_flash = 3;
                self.mouse_flash_ms = 160;
                self.trigger_left(now);
                self.trigger_right(now);
                true
            }
            WM_XBUTTONDOWN => {
                state.input_count = state.input_count.saturating_add(1);
                self.mouse_btn_flash = 2;
                self.mouse_flash_ms = 140;
                self.trigger_right(now);
                true
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                state.wheel_count = state.wheel_count.saturating_add(1);
                state.input_count = state.input_count.saturating_add(1);
                self.mouse_btn_flash = 3;
                self.mouse_flash_ms = 130;
                if kb_mouse_prop {
                    self.trigger_right(now);
                } else {
                    self.last_paw_right = !self.last_paw_right;
                    if self.last_paw_right {
                        self.trigger_right(now);
                    } else {
                        self.trigger_left(now);
                    }
                }
                true
            }
            _ => false,
        }
    }

    pub fn update_cursor(&mut self, cur_x: i32, cur_y: i32, win_cx: i32, win_cy: i32) -> bool {
        let dx = (cur_x - win_cx) as f32 / 340.0;
        let dy = (cur_y - win_cy) as f32 / 260.0;
        let tx = clampf(dx, -1.0, 1.0);
        let ty = clampf(dy, -1.0, 1.0);
        if absf(tx - self.eye_target_x) > 0.045 || absf(ty - self.eye_target_y) > 0.045 {
            self.eye_target_x = tx;
            self.eye_target_y = ty;
            return true;
        }
        false
    }

    pub fn trigger_blink(&mut self, now: u64) {
        self.blink_ms = 145;
        self.last_blink_tick = now;
    }

    /// Advance animations by `dt_ms`. Returns `(needs_redraw, keep_anim_timer_running)`.
    pub fn tick(&mut self, dt_ms: u16) -> (bool, bool) {
        let mut changed = false;

        let sub = |v: &mut u16, d: u16, ch: &mut bool| {
            if *v > 0 {
                *v = v.saturating_sub(d);
                *ch = true;
            }
        };

        sub(&mut self.left_paw_ms, dt_ms, &mut changed);
        sub(&mut self.right_paw_ms, dt_ms, &mut changed);
        sub(&mut self.left_impact_ms, dt_ms, &mut changed);
        sub(&mut self.right_impact_ms, dt_ms, &mut changed);
        sub(&mut self.bounce_ms, dt_ms, &mut changed);
        sub(&mut self.key_flash_ms, dt_ms, &mut changed);
        sub(&mut self.mouse_flash_ms, dt_ms, &mut changed);
        sub(&mut self.blink_ms, dt_ms, &mut changed);

        if self.combo_energy > 0 {
            let decay = (dt_ms / 2).max(4);
            let was_exc = self.is_excited();
            self.combo_energy = self.combo_energy.saturating_sub(decay);
            if was_exc != self.is_excited() || self.combo_energy > 380 {
                changed = true;
            }
        }

        let ex_diff = absf(self.eye_target_x - self.eye_x);
        let ey_diff = absf(self.eye_target_y - self.eye_y);
        if ex_diff > 0.02 || ey_diff > 0.02 {
            self.eye_x = lerpf(self.eye_x, self.eye_target_x, 0.35);
            self.eye_y = lerpf(self.eye_y, self.eye_target_y, 0.35);
            changed = true;
        } else {
            self.eye_x = self.eye_target_x;
            self.eye_y = self.eye_target_y;
        }

        let active = self.left_paw_ms > 0
            || self.right_paw_ms > 0
            || self.left_impact_ms > 0
            || self.right_impact_ms > 0
            || self.bounce_ms > 0
            || self.key_flash_ms > 0
            || self.mouse_flash_ms > 0
            || self.blink_ms > 0
            || self.combo_energy > 0
            || absf(self.eye_target_x - self.eye_x) > 0.02
            || absf(self.eye_target_y - self.eye_y) > 0.02;

        (changed, active)
    }
}

/// Maps standard keyboard virtual keys into Left-Hand vs Right-Hand paws!
pub fn is_left_hand_vk(vk: u32) -> bool {
    if vk > 0xFF {
        return false;
    }
    match vk as u8 {
        // Esc, Tab, CapsLock, LShift, LCtrl, LAlt, LWin, `~
        0x1B | 0x09 | 0x14 | 0xA0 | 0xA2 | 0xA4 | 0x5B | 0xC0 => true,
        // 1..5
        0x31..=0x35 => true,
        // F1..F6
        0x70..=0x75 => true,
        // Q W E R T, A S D F G, Z X C V B
        b'Q' | b'W' | b'E' | b'R' | b'T'
        | b'A' | b'S' | b'D' | b'F' | b'G'
        | b'Z' | b'X' | b'C' | b'V' | b'B' => true,
        _ => false,
    }
}
