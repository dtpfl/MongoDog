#![allow(non_snake_case, dead_code, unsafe_op_in_unsafe_fn)]

use core::ffi::c_void;

pub type HWND = *mut c_void;
pub type HDC = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type HBITMAP = *mut c_void;
pub type HGDIOBJ = *mut c_void;
pub type HHOOK = *mut c_void;
pub type HMENU = *mut c_void;
pub type HCURSOR = *mut c_void;
pub type HANDLE = *mut c_void;
pub type HGLOBAL = *mut c_void;
pub type HMONITOR = *mut c_void;
pub type HICON = *mut c_void;
pub type SOCKET = usize;

pub const INVALID_SOCKET: SOCKET = usize::MAX;
pub const SOCKET_ERROR: i32 = -1;

pub type WNDPROC = unsafe extern "system" fn(HWND, u32, usize, isize) -> isize;
pub type HOOKPROC = unsafe extern "system" fn(i32, usize, isize) -> isize;

pub const WM_NULL: u32 = 0x0000;
pub const WM_DESTROY: u32 = 0x0002;
pub const WM_MOVE: u32 = 0x0003;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_QUERYENDSESSION: u32 = 0x0011;
pub const WM_ENDSESSION: u32 = 0x0016;
pub const WM_SETTINGCHANGE: u32 = 0x001A;
pub const WM_CONTEXTMENU: u32 = 0x007B;
pub const WM_DISPLAYCHANGE: u32 = 0x007E;
pub const WM_SETICON: u32 = 0x0080;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_MBUTTONDOWN: u32 = 0x0207;
pub const WM_MBUTTONUP: u32 = 0x0208;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_XBUTTONDOWN: u32 = 0x020B;
pub const WM_XBUTTONUP: u32 = 0x020C;
pub const WM_MOUSEHWHEEL: u32 = 0x020E;
pub const WM_CAPTURECHANGED: u32 = 0x0215;
pub const WM_DPICHANGED: u32 = 0x02E0;
pub const WM_APP_INPUT: u32 = 0x8001;
pub const WM_APP_NET: u32 = 0x8002;
pub const WM_APP_TRAY: u32 = 0x8003;
pub const WM_APP_ACTIVATE: u32 = 0x8004;

pub const ICON_SMALL: usize = 0;
pub const ICON_BIG: usize = 1;
pub const ERROR_ALREADY_EXISTS: u32 = 183;

pub const NIM_ADD: u32 = 0x0000_0000;
pub const NIM_MODIFY: u32 = 0x0000_0001;
pub const NIM_DELETE: u32 = 0x0000_0002;
pub const NIF_MESSAGE: u32 = 0x0000_0001;
pub const NIF_ICON: u32 = 0x0000_0002;
pub const NIF_TIP: u32 = 0x0000_0004;

pub const SPI_SETWORKAREA: usize = 0x002F;
pub const MONITOR_DEFAULTTONEAREST: u32 = 2;

pub const CS_DBLCLKS: u32 = 0x0008;
pub const WS_POPUP: u32 = 0x8000_0000;
pub const WS_VISIBLE: u32 = 0x1000_0000;

pub const WS_EX_TOPMOST: u32 = 0x0000_0008;
pub const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub const WS_EX_LAYERED: u32 = 0x0008_0000;

pub const HWND_TOPMOST: HWND = -1isize as HWND;
pub const HWND_NOTOPMOST: HWND = -2isize as HWND;

pub const SW_HIDE: i32 = 0;
pub const SW_SHOW: i32 = 5;
pub const SWP_NOSIZE: u32 = 0x0001;
pub const SWP_NOMOVE: u32 = 0x0002;
pub const SWP_NOZORDER: u32 = 0x0004;
pub const SWP_NOACTIVATE: u32 = 0x0010;

pub const WH_KEYBOARD_LL: i32 = 13;
pub const WH_MOUSE_LL: i32 = 14;

pub const ULW_ALPHA: u32 = 0x0000_0002;
pub const AC_SRC_OVER: u8 = 0x00;
pub const AC_SRC_ALPHA: u8 = 0x01;
pub const BI_RGB: u32 = 0;
pub const DIB_RGB_COLORS: u32 = 0;

pub const IDC_ARROW: *const u16 = 32512usize as *const u16;
pub const IDC_HAND: *const u16 = 32649usize as *const u16;

pub const SM_XVIRTUALSCREEN: i32 = 76;
pub const SM_YVIRTUALSCREEN: i32 = 77;
pub const SM_CXVIRTUALSCREEN: i32 = 78;
pub const SM_CYVIRTUALSCREEN: i32 = 79;

pub const MF_STRING: u32 = 0x0000;
pub const MF_GRAYED: u32 = 0x0001;
pub const MF_DISABLED: u32 = 0x0002;
pub const MF_CHECKED: u32 = 0x0008;
pub const MF_POPUP: u32 = 0x0010;
pub const MF_SEPARATOR: u32 = 0x0800;

pub const TPM_RIGHTBUTTON: u32 = 0x0002;
pub const TPM_NONOTIFY: u32 = 0x0080;
pub const TPM_RETURNCMD: u32 = 0x0100;

pub const GENERIC_READ: u32 = 0x8000_0000;
pub const GENERIC_WRITE: u32 = 0x4000_0000;
pub const FILE_SHARE_READ: u32 = 0x0000_0001;
pub const OPEN_EXISTING: u32 = 3;
pub const CREATE_ALWAYS: u32 = 2;
pub const FILE_ATTRIBUTE_NORMAL: u32 = 0x0000_0080;
pub const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;

pub const CF_TEXT: u32 = 1;
pub const GMEM_MOVEABLE: u32 = 0x0002;

pub const AF_INET: i32 = 2;
pub const SOCK_STREAM: i32 = 1;
pub const SOCK_DGRAM: i32 = 2;
pub const IPPROTO_IP: i32 = 0;
pub const IPPROTO_TCP: i32 = 6;
pub const IPPROTO_UDP: i32 = 17;
pub const IP_MULTICAST_IF: i32 = 9;
pub const SOL_SOCKET: i32 = 0xFFFF;
pub const SO_RCVTIMEO: i32 = 0x1006;
pub const SO_SNDTIMEO: i32 = 0x1005;
pub const FIONBIO: i32 = -2147195266i32; // 0x8004667E
pub const SIO_UDP_CONNRESET: u32 = 0x9800_000C;
pub const WSAEWOULDBLOCK: i32 = 10035;
pub const WSAEMSGSIZE: i32 = 10040;
pub const WSAECONNRESET: i32 = 10054;
pub const FD_READ: i32 = 1;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SIZE {
    pub cx: i32,
    pub cy: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct MONITORINFO {
    pub cbSize: u32,
    pub rcMonitor: RECT,
    pub rcWork: RECT,
    pub dwFlags: u32,
}

#[repr(C)]
pub struct WNDCLASSEXW {
    pub cbSize: u32,
    pub style: u32,
    pub lpfnWndProc: Option<WNDPROC>,
    pub cbClsExtra: i32,
    pub cbWndExtra: i32,
    pub hInstance: HINSTANCE,
    pub hIcon: HGDIOBJ,
    pub hCursor: HCURSOR,
    pub hbrBackground: HGDIOBJ,
    pub lpszMenuName: *const u16,
    pub lpszClassName: *const u16,
    pub hIconSm: HGDIOBJ,
}

#[repr(C)]
pub struct MSG {
    pub hwnd: HWND,
    pub message: u32,
    pub wParam: usize,
    pub lParam: isize,
    pub time: u32,
    pub pt: POINT,
}

#[repr(C)]
pub struct KBDLLHOOKSTRUCT {
    pub vkCode: u32,
    pub scanCode: u32,
    pub flags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
pub struct MSLLHOOKSTRUCT {
    pub pt: POINT,
    pub mouseData: u32,
    pub flags: u32,
    pub time: u32,
    pub dwExtraInfo: usize,
}

#[repr(C)]
pub struct BITMAPINFOHEADER {
    pub biSize: u32,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: u32,
    pub biSizeImage: u32,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: u32,
    pub biClrImportant: u32,
}

#[repr(C)]
pub struct BITMAPINFO {
    pub bmiHeader: BITMAPINFOHEADER,
    pub bmiColors: [u32; 1],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct BLENDFUNCTION {
    pub BlendOp: u8,
    pub BlendFlags: u8,
    pub SourceConstantAlpha: u8,
    pub AlphaFormat: u8,
}

#[repr(C)]
pub struct ICONINFO {
    pub fIcon: i32,
    pub xHotspot: u32,
    pub yHotspot: u32,
    pub hbmMask: HBITMAP,
    pub hbmColor: HBITMAP,
}

/// Windows NOTIFYICONDATAW (V1 layout, 168 bytes on x64; universally supported on Win95–Win11).
#[repr(C)]
pub struct NOTIFYICONDATAW {
    pub cbSize: u32,
    pub hWnd: HWND,
    pub uID: u32,
    pub uFlags: u32,
    pub uCallbackMessage: u32,
    pub hIcon: HICON,
    pub szTip: [u16; 64],
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct SOCKADDR_IN {
    pub sin_family: u16,
    pub sin_port: u16,
    pub sin_addr: [u8; 4],
    pub sin_zero: [u8; 8],
}

#[repr(C, align(8))]
pub struct WSADATA {
    pub raw: [u8; 408],
}

#[repr(C)]
pub struct HOSTENT {
    pub h_name: *const u8,
    pub h_aliases: *const *const u8,
    pub h_addrtype: i16,
    pub h_length: i16,
    pub h_addr_list: *const *const u8,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn ExitProcess(uExitCode: u32) -> !;
    pub fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
    pub fn GetTickCount64() -> u64;
    pub fn GetEnvironmentVariableW(lpName: *const u16, lpBuffer: *mut u16, nSize: u32) -> u32;
    pub fn CreateDirectoryW(lpPathName: *const u16, lpSecurityAttributes: *mut c_void) -> i32;
    pub fn CreateFileW(
        lpFileName: *const u16,
        dwDesiredAccess: u32,
        dwShareMode: u32,
        lpSecurityAttributes: *mut c_void,
        dwCreationDisposition: u32,
        dwFlagsAndAttributes: u32,
        hTemplateFile: HANDLE,
    ) -> HANDLE;
    pub fn ReadFile(
        hFile: HANDLE,
        lpBuffer: *mut u8,
        nNumberOfBytesToRead: u32,
        lpNumberOfBytesRead: *mut u32,
        lpOverlapped: *mut c_void,
    ) -> i32;
    pub fn WriteFile(
        hFile: HANDLE,
        lpBuffer: *const u8,
        nNumberOfBytesToWrite: u32,
        lpNumberOfBytesWritten: *mut u32,
        lpOverlapped: *mut c_void,
    ) -> i32;
    pub fn CloseHandle(hObject: HANDLE) -> i32;
    pub fn GetCurrentProcess() -> HANDLE;
    pub fn SetProcessWorkingSetSize(
        hProcess: HANDLE,
        dwMinimumWorkingSetSize: usize,
        dwMaximumWorkingSetSize: usize,
    ) -> i32;
    pub fn GlobalAlloc(uFlags: u32, dwBytes: usize) -> HGLOBAL;
    pub fn GlobalSize(hMem: HGLOBAL) -> usize;
    pub fn GlobalLock(hMem: HGLOBAL) -> *mut c_void;
    pub fn GlobalUnlock(hMem: HGLOBAL) -> i32;
    pub fn GlobalFree(hMem: HGLOBAL) -> HGLOBAL;
    pub fn LoadLibraryA(lpLibFileName: *const u8) -> HINSTANCE;
    pub fn FreeLibrary(hLibModule: HINSTANCE) -> i32;
    pub fn GetProcAddress(hModule: HINSTANCE, lpProcName: *const u8) -> *const c_void;
    pub fn GetModuleHandleA(lpModuleName: *const u8) -> HINSTANCE;
    pub fn GetCurrentProcessId() -> u32;
    pub fn CreateMutexW(
        lpMutexAttributes: *mut c_void,
        bInitialOwner: i32,
        lpName: *const u16,
    ) -> HANDLE;
    pub fn GetLastError() -> u32;
}

#[link(name = "user32")]
unsafe extern "system" {
    pub fn RegisterClassExW(lpwcx: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(
        dwExStyle: u32,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: u32,
        x: i32,
        y: i32,
        nWidth: i32,
        nHeight: i32,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: *const c_void,
    ) -> HWND;
    pub fn DestroyWindow(hWnd: HWND) -> i32;
    pub fn DefWindowProcW(hWnd: HWND, msg: u32, wParam: usize, lParam: isize) -> isize;
    pub fn GetMessageW(lpMsg: *mut MSG, hWnd: HWND, wMsgFilterMin: u32, wMsgFilterMax: u32) -> i32;
    pub fn TranslateMessage(lpMsg: *const MSG) -> i32;
    pub fn DispatchMessageW(lpMsg: *const MSG) -> isize;
    pub fn PostMessageW(hWnd: HWND, msg: u32, wParam: usize, lParam: isize) -> i32;
    pub fn SendMessageW(hWnd: HWND, msg: u32, wParam: usize, lParam: isize) -> isize;
    pub fn PostQuitMessage(nExitCode: i32);
    pub fn FindWindowW(lpClassName: *const u16, lpWindowName: *const u16) -> HWND;
    pub fn RegisterWindowMessageW(lpString: *const u16) -> u32;
    pub fn CreateIconIndirect(piconinfo: *const ICONINFO) -> HICON;
    pub fn DestroyIcon(hIcon: HICON) -> i32;
    pub fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> i32;
    pub fn SetWindowPos(
        hWnd: HWND,
        hWndInsertAfter: HWND,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        uFlags: u32,
    ) -> i32;
    pub fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> i32;
    pub fn SetTimer(
        hWnd: HWND,
        nIDEvent: usize,
        uElapse: u32,
        lpTimerFunc: Option<unsafe extern "system" fn()>,
    ) -> usize;
    pub fn KillTimer(hWnd: HWND, uIDEvent: usize) -> i32;
    pub fn SetWindowsHookExW(
        idHook: i32,
        lpfn: HOOKPROC,
        hmod: HINSTANCE,
        dwThreadId: u32,
    ) -> HHOOK;
    pub fn UnhookWindowsHookEx(hhk: HHOOK) -> i32;
    pub fn CallNextHookEx(hhk: HHOOK, nCode: i32, wParam: usize, lParam: isize) -> isize;
    pub fn UpdateLayeredWindow(
        hWnd: HWND,
        hdcDst: HDC,
        pptDst: *const POINT,
        psize: *const SIZE,
        hdcSrc: HDC,
        pptSrc: *const POINT,
        crKey: u32,
        pblend: *const BLENDFUNCTION,
        dwFlags: u32,
    ) -> i32;
    pub fn GetDC(hWnd: HWND) -> HDC;
    pub fn ReleaseDC(hWnd: HWND, hDC: HDC) -> i32;
    pub fn GetCursorPos(lpPoint: *mut POINT) -> i32;
    pub fn GetSystemMetrics(nIndex: i32) -> i32;
    pub fn LoadCursorW(hInstance: HINSTANCE, lpCursorName: *const u16) -> HCURSOR;
    pub fn SetCursor(hCursor: HCURSOR) -> HCURSOR;
    pub fn SetCapture(hWnd: HWND) -> HWND;
    pub fn ReleaseCapture() -> i32;
    pub fn SetForegroundWindow(hWnd: HWND) -> i32;
    pub fn CreatePopupMenu() -> HMENU;
    pub fn AppendMenuW(hMenu: HMENU, uFlags: u32, uIDNewItem: usize, lpNewItem: *const u16) -> i32;
    pub fn TrackPopupMenuEx(
        hMenu: HMENU,
        uFlags: u32,
        x: i32,
        y: i32,
        hWnd: HWND,
        lptpm: *const c_void,
    ) -> i32;
    pub fn DestroyMenu(hMenu: HMENU) -> i32;
    pub fn OpenClipboard(hWndNewOwner: HWND) -> i32;
    pub fn EmptyClipboard() -> i32;
    pub fn SetClipboardData(uFormat: u32, hMem: HANDLE) -> HANDLE;
    pub fn GetClipboardData(uFormat: u32) -> HANDLE;
    pub fn CloseClipboard() -> i32;
    pub fn MonitorFromRect(lprc: *const RECT, dwFlags: u32) -> HMONITOR;
    pub fn MonitorFromPoint(pt: POINT, dwFlags: u32) -> HMONITOR;
    pub fn GetMonitorInfoW(hMonitor: HMONITOR, lpmi: *mut MONITORINFO) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    pub fn CreateCompatibleDC(hdc: HDC) -> HDC;
    pub fn DeleteDC(hdc: HDC) -> i32;
    pub fn CreateDIBSection(
        hdc: HDC,
        lpbmi: *const BITMAPINFO,
        usage: u32,
        ppvBits: *mut *mut c_void,
        hSection: HANDLE,
        offset: u32,
    ) -> HBITMAP;
    pub fn CreateBitmap(
        nWidth: i32,
        nHeight: i32,
        nPlanes: u32,
        nBitCount: u32,
        lpBits: *const c_void,
    ) -> HBITMAP;
    pub fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
    pub fn DeleteObject(ho: HGDIOBJ) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    pub fn Shell_NotifyIconW(dwMessage: u32, lpData: *const NOTIFYICONDATAW) -> i32;
}

#[link(name = "imm32")]
unsafe extern "system" {
    pub fn ImmDisableIME(idThread: u32) -> i32;
}

#[link(name = "ws2_32")]
unsafe extern "system" {
    pub fn WSAStartup(wVersionRequested: u16, lpWSAData: *mut WSADATA) -> i32;
    pub fn WSACleanup() -> i32;
    pub fn socket(af: i32, sock_type: i32, protocol: i32) -> SOCKET;
    pub fn closesocket(s: SOCKET) -> i32;
    pub fn bind(s: SOCKET, name: *const SOCKADDR_IN, namelen: i32) -> i32;
    pub fn connect(s: SOCKET, name: *const SOCKADDR_IN, namelen: i32) -> i32;
    pub fn send(s: SOCKET, buf: *const u8, len: i32, flags: i32) -> i32;
    pub fn recv(s: SOCKET, buf: *mut u8, len: i32, flags: i32) -> i32;
    pub fn sendto(
        s: SOCKET,
        buf: *const u8,
        len: i32,
        flags: i32,
        to: *const SOCKADDR_IN,
        tolen: i32,
    ) -> i32;
    pub fn recvfrom(
        s: SOCKET,
        buf: *mut u8,
        len: i32,
        flags: i32,
        from: *mut SOCKADDR_IN,
        fromlen: *mut i32,
    ) -> i32;
    pub fn setsockopt(
        s: SOCKET,
        level: i32,
        optname: i32,
        optval: *const u8,
        optlen: i32,
    ) -> i32;
    pub fn ioctlsocket(s: SOCKET, cmd: i32, argp: *mut u32) -> i32;
    pub fn WSAIoctl(
        s: SOCKET,
        dwIoControlCode: u32,
        lpvInBuffer: *const c_void,
        cbInBuffer: u32,
        lpvOutBuffer: *mut c_void,
        cbOutBuffer: u32,
        lpcbBytesReturned: *mut u32,
        lpOverlapped: *mut c_void,
        lpCompletionRoutine: *const c_void,
    ) -> i32;
    pub fn WSAGetLastError() -> i32;
    pub fn WSAAsyncSelect(s: SOCKET, hWnd: HWND, wMsg: u32, lEvent: i32) -> i32;
    pub fn getsockname(s: SOCKET, name: *mut SOCKADDR_IN, namelen: *mut i32) -> i32;
    pub fn gethostname(name: *mut u8, namelen: i32) -> i32;
    pub fn gethostbyname(name: *const u8) -> *const HOSTENT;
}

pub unsafe fn copy_ascii_to_clipboard(hwnd: HWND, text: &[u8]) -> bool {
    if OpenClipboard(hwnd) == 0 {
        return false;
    }
    EmptyClipboard();
    let hmem = GlobalAlloc(GMEM_MOVEABLE, text.len() + 1);
    if hmem.is_null() {
        CloseClipboard();
        return false;
    }
    let ptr = GlobalLock(hmem) as *mut u8;
    if ptr.is_null() {
        GlobalFree(hmem);
        CloseClipboard();
        return false;
    }
    let mut i = 0;
    while i < text.len() {
        *ptr.add(i) = text[i];
        i += 1;
    }
    *ptr.add(text.len()) = 0;
    GlobalUnlock(hmem);
    if SetClipboardData(CF_TEXT, hmem).is_null() {
        GlobalFree(hmem);
        CloseClipboard();
        return false;
    }
    CloseClipboard();
    true
}

pub unsafe fn read_ascii_from_clipboard(hwnd: HWND, out: &mut [u8]) -> usize {
    if OpenClipboard(hwnd) == 0 {
        return 0;
    }
    let hmem = GetClipboardData(CF_TEXT);
    if hmem.is_null() {
        CloseClipboard();
        return 0;
    }
    let alloc_size = GlobalSize(hmem);
    if alloc_size == 0 {
        CloseClipboard();
        return 0;
    }
    let ptr = GlobalLock(hmem) as *const u8;
    if ptr.is_null() {
        CloseClipboard();
        return 0;
    }
    let max_len = out.len().min(alloc_size);
    let mut len = 0usize;
    while len < max_len {
        let b = *ptr.add(len);
        if b == 0 {
            break;
        }
        out[len] = b;
        len += 1;
    }
    GlobalUnlock(hmem);
    CloseClipboard();
    len
}

/// Enable Per-Monitor DPI Aware v2 dynamically (0 extra DLLs, safe fallback on older Windows).
pub unsafe fn enable_per_monitor_dpi_v2() {
    let u32_mod = GetModuleHandleA(b"user32.dll\0".as_ptr());
    if u32_mod.is_null() {
        return;
    }
    let p = GetProcAddress(u32_mod, b"SetProcessDpiAwarenessContext\0".as_ptr());
    if !p.is_null() {
        let f: unsafe extern "system" fn(*mut c_void) -> i32 = core::mem::transmute(p);
        let _ = f((-4isize) as *mut c_void); // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
    } else {
        let p2 = GetProcAddress(u32_mod, b"SetProcessDPIAware\0".as_ptr());
        if !p2.is_null() {
            let f2: unsafe extern "system" fn() -> i32 = core::mem::transmute(p2);
            let _ = f2();
        }
    }
}

pub unsafe fn get_window_dpi(hwnd: HWND) -> u32 {
    let u32_mod = GetModuleHandleA(b"user32.dll\0".as_ptr());
    if !u32_mod.is_null() {
        let p = GetProcAddress(u32_mod, b"GetDpiForWindow\0".as_ptr());
        if !p.is_null() {
            let f: unsafe extern "system" fn(HWND) -> u32 = core::mem::transmute(p);
            let d = f(hwnd);
            if d >= 72 && d <= 480 {
                return d;
            }
        }
    }
    96
}

/// Clamp `(x, y)` of a `w x h` window strictly inside the nearest physical monitor's work area.
/// Handles L-shaped multi-monitor setups, resolution changes, monitor unplugs, and taskbar bounds.
pub unsafe fn clamp_to_nearest_monitor(x: &mut i32, y: &mut i32, w: i32, h: i32) -> bool {
    let rc = RECT {
        left: *x,
        top: *y,
        right: *x + w,
        bottom: *y + h,
    };
    let mon = MonitorFromRect(&rc, MONITOR_DEFAULTTONEAREST);
    if mon.is_null() {
        return false;
    }
    let mut mi = MONITORINFO {
        cbSize: core::mem::size_of::<MONITORINFO>() as u32,
        rcMonitor: RECT::default(),
        rcWork: RECT::default(),
        dwFlags: 0,
    };
    if GetMonitorInfoW(mon, &mut mi) == 0 {
        return false;
    }
    let wr = mi.rcWork;
    let max_x = (wr.right - w).max(wr.left);
    let max_y = (wr.bottom - h).max(wr.top);
    let nx = (*x).clamp(wr.left, max_x);
    let ny = (*y).clamp(wr.top, max_y);
    let changed = nx != *x || ny != *y;
    *x = nx;
    *y = ny;
    changed
}

/// Center a `w x h` window inside the work area of the monitor currently containing the cursor.
pub unsafe fn center_on_cursor_monitor(x: &mut i32, y: &mut i32, w: i32, h: i32) {
    let mut pt = POINT::default();
    let mon = if GetCursorPos(&mut pt) != 0 {
        MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)
    } else {
        let rc = RECT { left: 0, top: 0, right: 1, bottom: 1 };
        MonitorFromRect(&rc, MONITOR_DEFAULTTONEAREST)
    };
    if mon.is_null() {
        return;
    }
    let mut mi = MONITORINFO {
        cbSize: core::mem::size_of::<MONITORINFO>() as u32,
        rcMonitor: RECT::default(),
        rcWork: RECT::default(),
        dwFlags: 0,
    };
    if GetMonitorInfoW(mon, &mut mi) == 0 {
        return;
    }
    let wr = mi.rcWork;
    let max_x = (wr.right - w).max(wr.left);
    let max_y = (wr.bottom - h).max(wr.top);
    *x = (wr.left + ((wr.right - wr.left) - w) / 2).clamp(wr.left, max_x);
    *y = (wr.top + ((wr.bottom - wr.top) - h) / 2).clamp(wr.top, max_y);
}

/// Build an alpha-blended Win32 `HICON` directly in a GDI DIB section (0 stack buffer, 0 embedded resources).
/// `draw` writes premultiplied BGRA pixels into the slice; this helper un-premultiplies them in-place.
pub unsafe fn create_rgba_icon(w: i32, h: i32, draw: &mut dyn FnMut(&mut [u32])) -> HICON {
    if w <= 0 || h <= 0 {
        return core::ptr::null_mut();
    }
    let count = (w as usize) * (h as usize);
    let screen_dc = GetDC(core::ptr::null_mut());
    if screen_dc.is_null() {
        return core::ptr::null_mut();
    }
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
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
    let mut bits_ptr: *mut c_void = core::ptr::null_mut();
    let color_bmp = CreateDIBSection(
        screen_dc,
        &bmi,
        DIB_RGB_COLORS,
        &mut bits_ptr,
        core::ptr::null_mut(),
        0,
    );
    ReleaseDC(core::ptr::null_mut(), screen_dc);
    if color_bmp.is_null() || bits_ptr.is_null() {
        if !color_bmp.is_null() {
            DeleteObject(color_bmp);
        }
        return core::ptr::null_mut();
    }

    let pixels = core::slice::from_raw_parts_mut(bits_ptr as *mut u32, count);
    draw(pixels);

    // Un-premultiply in-place to straight BGRA so anti-aliased edges stay crisp on light & dark taskbars.
    let mut i = 0;
    while i < count {
        let p = pixels[i];
        let a = (p >> 24) & 0xFF;
        if a > 0 && a < 255 {
            let r = ((((p >> 16) & 0xFF) * 255 + (a >> 1)) / a).min(255);
            let g = ((((p >> 8) & 0xFF) * 255 + (a >> 1)) / a).min(255);
            let b = (((p & 0xFF) * 255 + (a >> 1)) / a).min(255);
            pixels[i] = (a << 24) | (r << 16) | (g << 8) | b;
        }
        i += 1;
    }

    let mask_bmp = CreateBitmap(w, h, 1, 1, core::ptr::null());
    if mask_bmp.is_null() {
        DeleteObject(color_bmp);
        return core::ptr::null_mut();
    }
    let ii = ICONINFO {
        fIcon: 1,
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask_bmp,
        hbmColor: color_bmp,
    };
    let icon = CreateIconIndirect(&ii);
    DeleteObject(mask_bmp);
    DeleteObject(color_bmp);
    icon
}

/// Fill `buf` using Windows OS CSPRNG (`bcrypt!BCryptGenRandom`, with `advapi32!SystemFunction036` fallback).
/// Loaded on-demand only when networking runs (0 extra startup RAM / DLL imports when solo!).
pub unsafe fn fill_csprng(buf: &mut [u8]) -> bool {
    if buf.is_empty() {
        return true;
    }
    let bcr = LoadLibraryA(b"bcrypt.dll\0".as_ptr());
    if !bcr.is_null() {
        let p = GetProcAddress(bcr, b"BCryptGenRandom\0".as_ptr());
        let ok = if !p.is_null() {
            let f: unsafe extern "system" fn(*mut c_void, *mut u8, u32, u32) -> i32 =
                core::mem::transmute(p);
            f(core::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32, 0x0000_0002) == 0
        } else {
            false
        };
        FreeLibrary(bcr);
        if ok {
            return true;
        }
    }

    let adv = LoadLibraryA(b"advapi32.dll\0".as_ptr());
    if adv.is_null() {
        return false;
    }
    let mut ok = false;
    let p = GetProcAddress(adv, b"SystemFunction036\0".as_ptr());
    if !p.is_null() {
        let f: unsafe extern "system" fn(*mut u8, u32) -> u8 = core::mem::transmute(p);
        ok = f(buf.as_mut_ptr(), buf.len() as u32) != 0;
    }
    FreeLibrary(adv);
    ok
}

/// Query the Windows routing table (`iphlpapi!GetBestRoute`) for the default IPv4 gateway (0 external packets!).
/// Used to strictly pin local UPnP SSDP discovery & HTTP requests to the actual router gateway (anti-SSRF).
pub unsafe fn detect_default_gateway_ipv4() -> [u8; 4] {
    let iph = LoadLibraryA(b"iphlpapi.dll\0".as_ptr());
    if iph.is_null() {
        return [0; 4];
    }
    let mut gw = [0u8; 4];
    let p = GetProcAddress(iph, b"GetBestRoute\0".as_ptr());
    if !p.is_null() {
        let f: unsafe extern "system" fn(u32, u32, *mut [u32; 14]) -> u32 = core::mem::transmute(p);
        let dest = u32::from_ne_bytes([192, 0, 2, 1]); // RFC 5737 TEST-NET-1 -> default route
        let mut row = [0u32; 14];
        if f(dest, 0, &mut row) == 0 {
            let candidate = row[3].to_ne_bytes(); // MIB_IPFORWARDROW.dwForwardNextHop
            if candidate != [0; 4]
                && candidate[0] != 127
                && !(candidate[0] == 169 && candidate[1] == 254)
            {
                gw = candidate;
            }
        }
    }
    FreeLibrary(iph);
    gw
}
