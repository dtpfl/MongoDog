#![allow(unsafe_op_in_unsafe_fn)]

use crate::state::State;
use std::{mem, ptr};

const RIM_TYPEMOUSE: u32 = 0;
const RIM_TYPEKEYBOARD: u32 = 1;
const RI_MOUSE_LEFT_DOWN: u16 = 0x0001;
const RI_MOUSE_RIGHT_DOWN: u16 = 0x0010;
const RI_MOUSE_WHEEL: u16 = 0x0400;
const RID_INPUT: u32 = 0x10000003;

#[repr(C)]
struct RAWINPUTHEADER {
    dw_type: u32,
    dw_size: u32,
    h_device: usize,
    w_param: usize,
}

#[repr(C)]
union RAWDATA {
    keyboard: mem::ManuallyDrop<RAWKEYBOARD>,
    mouse: mem::ManuallyDrop<RAWMOUSE>,
}

#[repr(C)]
struct RAWKEYBOARD {
    make_code: u16,
    flags: u16,
    reserved: u16,
    v_key: u16,
    message: u32,
    extra_info: usize,
}

#[repr(C)]
struct RAWMOUSE {
    us_flags: u16,
    button_flags: u16,
    button_data: u16,
    raw_buttons: u32,
    last_x: i32,
    last_y: i32,
    extra_info: usize,
}

#[repr(C)]
struct RAWINPUT {
    header: RAWINPUTHEADER,
    data: RAWDATA,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetRawInputData(
        h_raw: *mut std::ffi::c_void,
        cmd: u32,
        data: *mut std::ffi::c_void,
        size: *mut u32,
        hdr_size: u32,
    ) -> i32;
    fn GetCurrentProcess() -> *mut std::ffi::c_void;
    fn DuplicateHandle(
        hSourceProcessHandle: *mut std::ffi::c_void,
        hSourceHandle: *mut std::ffi::c_void,
        hTargetProcessHandle: *mut std::ffi::c_void,
        lpTargetHandle: *mut *mut std::ffi::c_void,
        dwDesiredAccess: u32,
        bInheritHandle: i32,
        dwOptions: u32,
    ) -> i32;
    fn CloseHandle(hObject: *mut std::ffi::c_void) -> i32;
}

const DUPLICATE_SAME_ACCESS: u32 = 2;

pub fn process_raw_input(lparam: isize, state: &mut State) {
    let raw_handle = (lparam as usize) as *mut std::ffi::c_void;

    unsafe {
        let mut dup_handle: *mut std::ffi::c_void = ptr::null_mut();
        if DuplicateHandle(
            GetCurrentProcess(),
            raw_handle,
            GetCurrentProcess(),
            &mut dup_handle,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        ) == 0
        {
            return;
        }

        let mut size: u32 = 0;
        GetRawInputData(
            dup_handle,
            RID_INPUT,
            ptr::null_mut(),
            &mut size,
            mem::size_of::<RAWINPUTHEADER>() as u32,
        );

        if size < mem::size_of::<RAWINPUT>() as u32 || size == 0 {
            let _ = CloseHandle(dup_handle);
            return;
        }

        let mut buf = vec![0u8; size as usize];
        let bytes = GetRawInputData(
            dup_handle,
            RID_INPUT,
            buf.as_mut_ptr() as _,
            &mut size,
            mem::size_of::<RAWINPUTHEADER>() as u32,
        );

        let _ = CloseHandle(dup_handle);

        if bytes == -1 || bytes == 0 {
            return;
        }

        let raw = &*(buf.as_ptr() as *const RAWINPUT);

        match raw.header.dw_type {
            RIM_TYPEMOUSE => {
                let m = &raw.data.mouse;
                if m.button_flags & RI_MOUSE_LEFT_DOWN != 0 {
                    state.left_click_count += 1;
                    state.input_count += 1;
                    state.frame = (state.frame + 1) % 4;
                }
                if m.button_flags & RI_MOUSE_RIGHT_DOWN != 0 {
                    state.right_click_count += 1;
                    state.input_count += 1;
                    state.frame = if state.frame == 0 { 3 } else { state.frame - 1 };
                }
                if m.button_flags & RI_MOUSE_WHEEL != 0 {
                    state.wheel_count += 1;
                    state.input_count += 1;
                    state.image_y += (m.button_data as i16) as i32 / 120 * 10;
                }
            }
            RIM_TYPEKEYBOARD => {
                let k = &raw.data.keyboard;
                let vk = k.v_key;

                println!("Key pressed: 0x{:02X} ({})", vk, vk);

                state.key_count += 1;
                state.input_count += 1;

                match vk {
                    0x25 => state.image_x -= 10,
                    0x27 => state.image_x += 10,
                    0x26 => state.image_y -= 10,
                    0x28 => state.image_y += 10,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
