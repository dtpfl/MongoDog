#![allow(unsafe_op_in_unsafe_fn)]

use crate::input::process_raw_input;
use crate::state::State;
use std::{mem, ptr, time::Instant};

const WM_DESTROY: u32 = 0x0002;
const WM_PAINT: u32 = 0x000F;
const WM_MOVE: u32 = 0x0003;
const WM_INPUT: u32 = 0x00FF;
const WM_TIMER: u32 = 0x0113;
const WM_NCHITTEST: u32 = 0x0084;
const SAVE_INTERVAL_MS: u32 = 10000;
const TIMER_ID: usize = 1;

#[link(name = "user32")]
#[link(name = "gdi32")]
unsafe extern "system" {
    fn GetModuleHandleW(lpModuleName: *const u16) -> *mut std::ffi::c_void;
    fn RegisterClassW(lpWndClass: *const WNDCLASSW) -> u16;
    fn GetLastError() -> u32;
    fn CreateWindowExW(
        dwExStyle: u32,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        hWndParent: *mut std::ffi::c_void,
        hMenu: *mut std::ffi::c_void,
        hInstance: *mut std::ffi::c_void,
        lpParam: *const std::ffi::c_void,
    ) -> *mut std::ffi::c_void;
    fn DefWindowProcW(hwnd: *mut std::ffi::c_void, msg: u32, wparam: usize, lparam: isize)
        -> isize;
    fn GetMessageW(
        lpMsg: *mut MSG,
        hwnd: *mut std::ffi::c_void,
        wMsgFilterMin: u32,
        wMsgFilterMax: u32,
    ) -> i32;
    fn TranslateMessage(lpMsg: *const MSG) -> i32;
    fn DispatchMessageW(lpMsg: *const MSG) -> isize;
    fn ShowWindow(hwnd: *mut std::ffi::c_void, nCmdShow: i32) -> i32;
    fn PostQuitMessage(nExitCode: i32);
    fn BeginPaint(hwnd: *mut std::ffi::c_void, lpPaint: *mut PAINTSTRUCT) -> *mut std::ffi::c_void;
    fn EndPaint(hwnd: *mut std::ffi::c_void, lpPaint: *const PAINTSTRUCT) -> i32;
    fn SetTimer(
        hwnd: *mut std::ffi::c_void,
        nIDEvent: usize,
        uElapse: u32,
        lpTimerFunc: Option<unsafe extern "system" fn() -> ()>,
    ) -> usize;
    fn KillTimer(hwnd: *mut std::ffi::c_void, uIDEvent: usize) -> i32;
    fn InvalidateRect(
        hwnd: *mut std::ffi::c_void,
        lpRect: *const std::ffi::c_void,
        bErase: i32,
    ) -> i32;
    fn CreateFontW(
        cHeight: i32,
        cWidth: i32,
        cEscapement: i32,
        cOrientation: i32,
        cWeight: i32,
        bItalic: u32,
        bUnderline: u32,
        bStrikeOut: u32,
        iCharSet: u32,
        iOutPrecision: u32,
        iClipPrecision: u32,
        iQuality: u32,
        iPitchAndFamily: u32,
        lpszFace: *const u16,
    ) -> *mut std::ffi::c_void;
    fn DeleteObject(hObject: *mut std::ffi::c_void) -> i32;
    fn SelectObject(
        hdc: *mut std::ffi::c_void,
        hObject: *mut std::ffi::c_void,
    ) -> *mut std::ffi::c_void;
    fn SetBkMode(hdc: *mut std::ffi::c_void, iBkMode: i32) -> i32;
    fn SetTextColor(hdc: *mut std::ffi::c_void, crColor: u32) -> i32;
    fn DrawTextW(
        hdc: *mut std::ffi::c_void,
        lpchText: *mut u16,
        cchText: i32,
        lprc: *mut std::ffi::c_void,
        format: u32,
    ) -> i32;
    fn RegisterRawInputDevices(
        pRawInputDevices: *const RAWINPUTDEVICE,
        uiNumDevices: u32,
        cbSize: u32,
    ) -> i32;
    fn SetWindowsHookExW(
        idHook: i32,
        lpfn: HOOKPROC,
        hmod: *mut std::ffi::c_void,
        dwThreadId: u32,
    ) -> *mut std::ffi::c_void;
    fn UnhookWindowsHookEx(hhk: *mut std::ffi::c_void) -> i32;
    fn CallNextHookEx(
        hhk: *mut std::ffi::c_void,
        nCode: i32,
        wparam: isize,
        lparam: isize,
    ) -> isize;
    fn GetWindowLongW(hwnd: *mut std::ffi::c_void, nIndex: i32) -> isize;
    fn SetWindowLongW(hwnd: *mut std::ffi::c_void, nIndex: i32, dwNewLong: isize) -> i32;
    fn SetLayeredWindowAttributes(
        hwnd: *mut std::ffi::c_void,
        crKey: u32,
        bAlpha: u8,
        dwFlags: u32,
    ) -> i32;
    fn CreateSolidBrush(crColor: u32) -> *mut std::ffi::c_void;
    fn FillRect(
        hdc: *mut std::ffi::c_void,
        lprc: *const std::ffi::c_void,
        hbr: *mut std::ffi::c_void,
    ) -> i32;
}

#[repr(C)]
struct WNDCLASSW {
    style: u32,
    lpfnWndProc:
        Option<unsafe extern "system" fn(*mut std::ffi::c_void, u32, usize, isize) -> isize>,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: *mut std::ffi::c_void,
    hIcon: *mut std::ffi::c_void,
    hCursor: *mut std::ffi::c_void,
    hbrBackground: *mut std::ffi::c_void,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
}

#[repr(C)]
struct MSG {
    hwnd: *mut std::ffi::c_void,
    message: u32,
    wParam: usize,
    lParam: isize,
    time: u32,
    pt_x: i32,
    pt_y: i32,
}

#[repr(C)]
struct RAWINPUTDEVICE {
    usUsagePage: u16,
    usUsage: u16,
    dwFlags: u32,
    hwndTarget: *mut std::ffi::c_void,
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: *mut std::ffi::c_void,
    fErase: i32,
    rcPaint_left: i32,
    rcPaint_top: i32,
    rcPaint_right: i32,
    rcPaint_bottom: i32,
    fRestore: i32,
    fIncUpdate: i32,
    rgbReserved: [u8; 32],
}

fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (b as u32) | ((g as u32) << 8) | ((r as u32) << 16)
}

const CLASS_NAME: &[u16] = &[
    'I' as u16, 'n' as u16, 'p' as u16, 'u' as u16, 't' as u16, 'C' as u16, 'n' as u16, 't' as u16,
    0,
];
const TITLE_STR: &[u16] = &[
    'I' as u16, 'n' as u16, 'p' as u16, 'u' as u16, 't' as u16, ' ' as u16, 'C' as u16, 'o' as u16,
    'u' as u16, 'n' as u16, 't' as u16, 'e' as u16, 'r' as u16, 0,
];

static mut APP_STATE: *mut State = ptr::null_mut();
static mut LAST_SAVE: *mut Instant = ptr::null_mut();

const WH_KEYBOARD_LL: i32 = 13;
const WH_MOUSE_LL: i32 = 14;

type HOOKPROC = unsafe extern "system" fn(i32, isize, isize) -> isize;

static mut MOUSE_HOOK: *mut std::ffi::c_void = ptr::null_mut();
static mut KEYBOARD_HOOK: *mut std::ffi::c_void = ptr::null_mut();
static mut WINDOW_HANDLE: *mut std::ffi::c_void = ptr::null_mut();
static mut HELD_KEYS: [bool; 256] = [false; 256];

const GWL_EXSTYLE: i32 = -20;
const WS_EX_LAYERED: u32 = 0x00080000;

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: isize, lparam: isize) -> isize {
    if code >= 0 {
        if !APP_STATE.is_null() {
            match wparam {
                0x0201 => {
                    (*APP_STATE).left_click_count += 1;
                    (*APP_STATE).input_count += 1;
                    if !WINDOW_HANDLE.is_null() {
                        let _ = InvalidateRect(WINDOW_HANDLE, ptr::null(), 0);
                    }
                }
                0x0204 => {
                    (*APP_STATE).right_click_count += 1;
                    (*APP_STATE).input_count += 1;
                    if !WINDOW_HANDLE.is_null() {
                        let _ = InvalidateRect(WINDOW_HANDLE, ptr::null(), 0);
                    }
                }
                _ => {}
            }
        }
    }
    CallNextHookEx(MOUSE_HOOK, code, wparam, lparam)
}

unsafe extern "system" fn keyboard_hook_proc(code: i32, wparam: isize, lparam: isize) -> isize {
    if code >= 0 {
        let vk = ((lparam >> 16) & 0xFF) as usize;
        if wparam == 0x100 || wparam == 0x104 {
            if !HELD_KEYS[vk] {
                if !APP_STATE.is_null() {
                    (*APP_STATE).key_count += 1;
                    (*APP_STATE).input_count += 1;
                    if !WINDOW_HANDLE.is_null() {
                        let _ = InvalidateRect(WINDOW_HANDLE, ptr::null(), 0);
                    }
                }
                HELD_KEYS[vk] = true;
            }
        } else if wparam == 0x101 || wparam == 0x105 {
            HELD_KEYS[vk] = false;
        }
    }
    CallNextHookEx(KEYBOARD_HOOK, code, wparam, lparam)
}

fn try_save_state() {
    unsafe {
        if LAST_SAVE.is_null() {
            LAST_SAVE = Box::into_raw(Box::new(Instant::now()));
        } else {
            let elapsed = (*LAST_SAVE).elapsed().as_millis();
            if elapsed >= SAVE_INTERVAL_MS as u128 {
                if !APP_STATE.is_null() {
                    (*APP_STATE).save();
                }
                let _ = Box::from_raw(LAST_SAVE);
                LAST_SAVE = Box::into_raw(Box::new(Instant::now()));
            }
        }
    }
}

fn draw(hwnd: *mut std::ffi::c_void) {
    unsafe {
        if APP_STATE.is_null() {
            return;
        }
        let s = &*APP_STATE;

        let text = format!("Inputs: {}", s.input_count);
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);

        let mut ps: PAINTSTRUCT = mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);

        let brush = CreateSolidBrush(rgb(30, 30, 30));
        let bg_rect = [0i32, 0, 400, 200];
        FillRect(hdc, &bg_rect as *const _ as _, brush);

        let font = CreateFontW(
            48,
            0,
            0,
            0,
            700,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            "Arial\0".as_ptr() as _,
        );
        if !font.is_null() {
            SelectObject(hdc, font);
        }
        SetBkMode(hdc, 1);
        SetTextColor(hdc, rgb(0, 255, 0));

        let mut text_rect = [10i32, 10, 400, 100];
        DrawTextW(hdc, wide.as_mut_ptr(), -1, &mut text_rect as *mut _ as _, 0);

        let alt_f4 = "Alt+F4\0".encode_utf16().collect::<Vec<u16>>();
        let mut alt_rect = [280i32, 10, 400, 40];
        DrawTextW(
            hdc,
            alt_f4.as_ptr() as *mut u16,
            -1,
            &mut alt_rect as *mut _ as _,
            0,
        );

        DeleteObject(brush);
        EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: *mut std::ffi::c_void,
    msg: u32,
    _wp: usize,
    lp: isize,
) -> isize {
    match msg {
        WM_DESTROY => {
            if !APP_STATE.is_null() {
                (*APP_STATE).save();
            }
            let _ = KillTimer(hwnd, TIMER_ID);
            PostQuitMessage(0);
            0
        }
        WM_PAINT => {
            draw(hwnd);
            0
        }
        WM_NCHITTEST => 2,
        WM_MOVE => {
            if !APP_STATE.is_null() {
                (*APP_STATE).window_x = (lp & 0xFFFF) as i32;
                (*APP_STATE).window_y = ((lp >> 16) & 0xFFFF) as i32;
            }
            DefWindowProcW(hwnd, msg, _wp, lp)
        }
        WM_TIMER => {
            try_save_state();
            0
        }
        WM_INPUT => {
            if !APP_STATE.is_null() {
                let before = (*APP_STATE).input_count;
                process_raw_input(lp, &mut *APP_STATE);
                if (*APP_STATE).input_count != before {
                    let _ = InvalidateRect(hwnd, ptr::null(), 0);
                    try_save_state();
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, _wp, lp),
    }
}

pub fn run() {
    println!("Starting...");

    unsafe {
        let inst = GetModuleHandleW(ptr::null());

        let wc = WNDCLASSW {
            style: 3,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: ptr::null_mut(),
            hCursor: ptr::null_mut(),
            hbrBackground: ptr::null_mut(),
            lpszMenuName: ptr::null(),
            lpszClassName: CLASS_NAME.as_ptr(),
        };

        if RegisterClassW(&wc) == 0 {
            let err = GetLastError();
            println!("RegisterClassW failed! Error: {}", err);
            return;
        }

        let state = State::load();
        let saved_x = state.window_x;
        let saved_y = state.window_y;

        let hwnd = CreateWindowExW(
            0,
            CLASS_NAME.as_ptr(),
            TITLE_STR.as_ptr(),
            0x80000000 | 0x00000000,
            saved_x,
            saved_y,
            400,
            200,
            ptr::null_mut(),
            ptr::null_mut(),
            inst,
            ptr::null(),
        );

        if hwnd.is_null() {
            let err = GetLastError();
            println!("CreateWindowExW failed! Error: {}", err);
            return;
        }

        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style | WS_EX_LAYERED as isize);
        SetLayeredWindowAttributes(hwnd, 0, 220, 2);

        APP_STATE = Box::into_raw(Box::new(state));
        WINDOW_HANDLE = hwnd;

        MOUSE_HOOK = SetWindowsHookExW(WH_MOUSE_LL, mouse_hook_proc, inst, 0);
        KEYBOARD_HOOK = SetWindowsHookExW(WH_KEYBOARD_LL, keyboard_hook_proc, inst, 0);

        let dev = RAWINPUTDEVICE {
            usUsagePage: 0x01,
            usUsage: 0x02,
            dwFlags: 0x100,
            hwndTarget: hwnd,
        };
        RegisterRawInputDevices(&dev, 1, mem::size_of::<RAWINPUTDEVICE>() as u32);

        let mut dev2 = dev;
        dev2.usUsage = 0x06;
        RegisterRawInputDevices(&dev2, 1, mem::size_of::<RAWINPUTDEVICE>() as u32);

        ShowWindow(hwnd, 1);
        SetTimer(hwnd, TIMER_ID, 100, None);

        let mut msg: MSG = mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = Box::from_raw(APP_STATE);
        if !LAST_SAVE.is_null() {
            let _ = Box::from_raw(LAST_SAVE);
        }
        if !MOUSE_HOOK.is_null() {
            UnhookWindowsHookEx(MOUSE_HOOK);
        }
        if !KEYBOARD_HOOK.is_null() {
            UnhookWindowsHookEx(KEYBOARD_HOOK);
        }
    }

    println!("Exited");
}
