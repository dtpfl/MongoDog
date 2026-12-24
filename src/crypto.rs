#![allow(unsafe_op_in_unsafe_fn)]

//! Ultra-minimal Windows CNG (`bcrypt.dll`) cryptography for MongoDog multiplayer:
//! - Hardware-accelerated AES-256-GCM AEAD (NIST SP 800-38D, 96-bit nonce, 128-bit tag)
//! - HMAC-SHA256 KDF (RFC 2104)
//! - OS CSPRNG (`BCryptGenRandom`)
//!
//! Loaded strictly from `System32` (`LOAD_LIBRARY_SEARCH_SYSTEM32`) on-demand only while
//! a multiplayer lobby is active — 0 bytes of crypto code & 0 bytes of `bcrypt.dll` RAM when solo!

use crate::win32::{FreeLibrary, GetProcAddress, HINSTANCE, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExA};
use core::ffi::c_void;
use core::mem;
use core::ptr;

type BcryptHandle = *mut c_void;

const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
const BCRYPT_ALG_HANDLE_HMAC_FLAG: u32 = 0x0000_0008;

const ALG_AES: [u16; 4] = [b'A' as u16, b'E' as u16, b'S' as u16, 0];
const ALG_SHA256: [u16; 7] = [
    b'S' as u16, b'H' as u16, b'A' as u16, b'2' as u16, b'5' as u16, b'6' as u16, 0,
];
const PROP_CHAINING_MODE: [u16; 13] = [
    b'C' as u16, b'h' as u16, b'a' as u16, b'i' as u16, b'n' as u16, b'i' as u16,
    b'n' as u16, b'g' as u16, b'M' as u16, b'o' as u16, b'd' as u16, b'e' as u16, 0,
];
const MODE_GCM: [u16; 16] = [
    b'C' as u16, b'h' as u16, b'a' as u16, b'i' as u16, b'n' as u16, b'i' as u16,
    b'n' as u16, b'g' as u16, b'M' as u16, b'o' as u16, b'd' as u16, b'e' as u16,
    b'G' as u16, b'C' as u16, b'M' as u16, 0,
];

#[repr(C)]
struct BcryptAuthModeInfo {
    cb_size: u32,
    dw_info_version: u32,
    pb_nonce: *mut u8,
    cb_nonce: u32,
    pb_auth_data: *mut u8,
    cb_auth_data: u32,
    pb_tag: *mut u8,
    cb_tag: u32,
    pb_mac_context: *mut u8,
    cb_mac_context: u32,
    cb_aad: u32,
    cb_data: u64,
    dw_flags: u32,
}

type FnOpenAlg = unsafe extern "system" fn(*mut BcryptHandle, *const u16, *const u16, u32) -> i32;
type FnCloseAlg = unsafe extern "system" fn(BcryptHandle, u32) -> i32;
type FnSetProp = unsafe extern "system" fn(BcryptHandle, *const u16, *const u8, u32, u32) -> i32;
type FnGenKey = unsafe extern "system" fn(BcryptHandle, *mut BcryptHandle, *mut u8, u32, *const u8, u32, u32) -> i32;
type FnDestroyKey = unsafe extern "system" fn(BcryptHandle) -> i32;
type FnCrypt = unsafe extern "system" fn(BcryptHandle, *const u8, u32, *mut c_void, *mut u8, u32, *mut u8, u32, *mut u32, u32) -> i32;
type FnCreateHash = unsafe extern "system" fn(BcryptHandle, *mut BcryptHandle, *mut u8, u32, *const u8, u32, u32) -> i32;
type FnHashData = unsafe extern "system" fn(BcryptHandle, *const u8, u32, u32) -> i32;
type FnFinishHash = unsafe extern "system" fn(BcryptHandle, *mut u8, u32, u32) -> i32;
type FnDestroyHash = unsafe extern "system" fn(BcryptHandle) -> i32;
type FnGenRandom = unsafe extern "system" fn(BcryptHandle, *mut u8, u32, u32) -> i32;

pub struct CngCrypto {
    dll: HINSTANCE,
    aes_alg: BcryptHandle,
    hmac_alg: BcryptHandle,
    close_alg: Option<FnCloseAlg>,
    gen_key: Option<FnGenKey>,
    destroy_key: Option<FnDestroyKey>,
    encrypt: Option<FnCrypt>,
    decrypt: Option<FnCrypt>,
    create_hash: Option<FnCreateHash>,
    hash_data: Option<FnHashData>,
    finish_hash: Option<FnFinishHash>,
    destroy_hash: Option<FnDestroyHash>,
    gen_random: Option<FnGenRandom>,
}

impl CngCrypto {
    pub const fn empty() -> Self {
        Self {
            dll: ptr::null_mut(),
            aes_alg: ptr::null_mut(),
            hmac_alg: ptr::null_mut(),
            close_alg: None,
            gen_key: None,
            destroy_key: None,
            encrypt: None,
            decrypt: None,
            create_hash: None,
            hash_data: None,
            finish_hash: None,
            destroy_hash: None,
            gen_random: None,
        }
    }

    pub unsafe fn init(&mut self) -> bool {
        if !self.dll.is_null() {
            return true;
        }
        let dll = LoadLibraryExA(b"bcrypt.dll\0".as_ptr(), ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if dll.is_null() {
            return false;
        }

        macro_rules! load_fn {
            ($name:literal, $ty:ty) => {{
                let p = GetProcAddress(dll, $name.as_ptr());
                if p.is_null() {
                    FreeLibrary(dll);
                    return false;
                }
                mem::transmute::<*const c_void, $ty>(p)
            }};
        }

        let open_alg: FnOpenAlg = load_fn!(b"BCryptOpenAlgorithmProvider\0", FnOpenAlg);
        let close_alg: FnCloseAlg = load_fn!(b"BCryptCloseAlgorithmProvider\0", FnCloseAlg);
        let set_prop: FnSetProp = load_fn!(b"BCryptSetProperty\0", FnSetProp);
        let gen_key: FnGenKey = load_fn!(b"BCryptGenerateSymmetricKey\0", FnGenKey);
        let destroy_key: FnDestroyKey = load_fn!(b"BCryptDestroyKey\0", FnDestroyKey);
        let encrypt: FnCrypt = load_fn!(b"BCryptEncrypt\0", FnCrypt);
        let decrypt: FnCrypt = load_fn!(b"BCryptDecrypt\0", FnCrypt);
        let create_hash: FnCreateHash = load_fn!(b"BCryptCreateHash\0", FnCreateHash);
        let hash_data: FnHashData = load_fn!(b"BCryptHashData\0", FnHashData);
        let finish_hash: FnFinishHash = load_fn!(b"BCryptFinishHash\0", FnFinishHash);
        let destroy_hash: FnDestroyHash = load_fn!(b"BCryptDestroyHash\0", FnDestroyHash);
        let gen_random: FnGenRandom = load_fn!(b"BCryptGenRandom\0", FnGenRandom);

        let mut aes_alg: BcryptHandle = ptr::null_mut();
        let mut hmac_alg: BcryptHandle = ptr::null_mut();
        if open_alg(&mut aes_alg, ALG_AES.as_ptr(), ptr::null(), 0) != 0 {
            FreeLibrary(dll);
            return false;
        }
        if set_prop(
            aes_alg,
            PROP_CHAINING_MODE.as_ptr(),
            MODE_GCM.as_ptr() as *const u8,
            (MODE_GCM.len() * 2) as u32,
            0,
        ) != 0
            || open_alg(&mut hmac_alg, ALG_SHA256.as_ptr(), ptr::null(), BCRYPT_ALG_HANDLE_HMAC_FLAG) != 0
        {
            close_alg(aes_alg, 0);
            FreeLibrary(dll);
            return false;
        }

        self.dll = dll;
        self.aes_alg = aes_alg;
        self.hmac_alg = hmac_alg;
        self.close_alg = Some(close_alg);
        self.gen_key = Some(gen_key);
        self.destroy_key = Some(destroy_key);
        self.encrypt = Some(encrypt);
        self.decrypt = Some(decrypt);
        self.create_hash = Some(create_hash);
        self.hash_data = Some(hash_data);
        self.finish_hash = Some(finish_hash);
        self.destroy_hash = Some(destroy_hash);
        self.gen_random = Some(gen_random);
        true
    }

    pub unsafe fn shutdown(&mut self) {
        if let Some(close_alg) = self.close_alg {
            if !self.aes_alg.is_null() {
                close_alg(self.aes_alg, 0);
            }
            if !self.hmac_alg.is_null() {
                close_alg(self.hmac_alg, 0);
            }
        }
        if !self.dll.is_null() {
            FreeLibrary(self.dll);
        }
        *self = Self::empty();
    }

    pub unsafe fn fill_random(&self, buf: &mut [u8]) -> bool {
        let Some(f) = self.gen_random else {
            return false;
        };
        f(ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) == 0
    }

    pub unsafe fn hmac_sha256(&self, key: &[u8], parts: &[&[u8]]) -> Option<[u8; 32]> {
        let (create, data, finish, destroy) = (
            self.create_hash?,
            self.hash_data?,
            self.finish_hash?,
            self.destroy_hash?,
        );
        let mut h: BcryptHandle = ptr::null_mut();
        if create(self.hmac_alg, &mut h, ptr::null_mut(), 0, key.as_ptr(), key.len() as u32, 0) != 0 {
            return None;
        }
        let mut ok = true;
        for &p in parts {
            if !p.is_empty() && data(h, p.as_ptr(), p.len() as u32, 0) != 0 {
                ok = false;
                break;
            }
        }
        let mut out = [0u8; 32];
        if ok && finish(h, out.as_mut_ptr(), 32, 0) != 0 {
            ok = false;
        }
        destroy(h);
        if ok { Some(out) } else { None }
    }

    unsafe fn aead_crypt(
        &self,
        is_encrypt: bool,
        key: &[u8; 32],
        nonce: &[u8; 12],
        aad: &[u8],
        src: &[u8],
        dst: &mut [u8],
        tag: &mut [u8; 16],
    ) -> bool {
        let (Some(gen_key), Some(destroy_key)) = (self.gen_key, self.destroy_key) else {
            return false;
        };
        let crypt = if is_encrypt { self.encrypt } else { self.decrypt };
        let Some(crypt) = crypt else {
            return false;
        };
        if dst.len() < src.len() {
            return false;
        }
        let mut hkey: BcryptHandle = ptr::null_mut();
        if gen_key(self.aes_alg, &mut hkey, ptr::null_mut(), 0, key.as_ptr(), 32, 0) != 0 {
            return false;
        }
        let mut info = BcryptAuthModeInfo {
            cb_size: mem::size_of::<BcryptAuthModeInfo>() as u32,
            dw_info_version: 1,
            pb_nonce: nonce.as_ptr() as *mut u8,
            cb_nonce: 12,
            pb_auth_data: if aad.is_empty() { ptr::null_mut() } else { aad.as_ptr() as *mut u8 },
            cb_auth_data: aad.len() as u32,
            pb_tag: tag.as_mut_ptr(),
            cb_tag: 16,
            pb_mac_context: ptr::null_mut(),
            cb_mac_context: 0,
            cb_aad: 0,
            cb_data: 0,
            dw_flags: 0,
        };
        let mut written: u32 = 0;
        let st = crypt(
            hkey,
            src.as_ptr(),
            src.len() as u32,
            &mut info as *mut BcryptAuthModeInfo as *mut c_void,
            ptr::null_mut(),
            0,
            dst.as_mut_ptr(),
            src.len() as u32,
            &mut written,
            0,
        );
        destroy_key(hkey);
        st == 0 && written as usize == src.len()
    }

    pub unsafe fn aead_seal(
        &self,
        key: &[u8; 32],
        nonce: &[u8; 12],
        aad: &[u8],
        pt: &[u8],
        ct_out: &mut [u8],
        tag_out: &mut [u8; 16],
    ) -> bool {
        self.aead_crypt(true, key, nonce, aad, pt, ct_out, tag_out)
    }

    pub unsafe fn aead_open(
        &self,
        key: &[u8; 32],
        nonce: &[u8; 12],
        aad: &[u8],
        ct: &[u8],
        tag: &[u8; 16],
        pt_out: &mut [u8],
    ) -> bool {
        let mut tag_copy = *tag;
        self.aead_crypt(false, key, nonce, aad, ct, pt_out, &mut tag_copy)
    }
}
