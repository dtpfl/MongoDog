#![cfg_attr(not(test), no_std)]

pub mod app;
pub mod cat;
pub mod crypto;
pub mod font;
pub mod input;
pub mod math;
pub mod net;
pub mod render;
pub mod state;
pub mod win32;

#[cfg(test)]
mod tests {
    use crate::cat::*;
    use crate::input::InputAnim;
    use crate::math::Canvas;
    use crate::net::*;
    use crate::render::{DRAWER_ROW_COUNT, DrawerHit, hit_test_ui, render_frame, squad_area_size, window_pixel_size};
    use crate::state::{State, parse_state, serialize_state};

    #[test]
    fn legacy_mongodog_state_loads_cleanly() {
        let legacy = b"250,300,50,50,2,1000,250,75,40,1365";
        let st = parse_state(legacy);
        assert_eq!(st.window_x, 250);
        assert_eq!(st.window_y, 300);
        assert_eq!(st.key_count, 1000);
        assert_eq!(st.left_click_count, 250);
        assert_eq!(st.right_click_count, 75);
        assert_eq!(st.wheel_count, 40);
        assert_eq!(st.input_count, 1365);
        assert_eq!(st.cat, CatConfig::default());
        assert_eq!(st.mp_port, DEFAULT_PORT);
    }

    #[test]
    fn state_roundtrip_preserves_counts_cat_and_mp() {
        let mut st = State::default();
        st.window_x = -320;
        st.window_y = 440;
        st.key_count = 4242;
        st.left_click_count = 999;
        st.right_click_count = 111;
        st.wheel_count = 77;
        st.input_count = 5429;
        st.mp_port = 43210;
        st.mp_layout = 1;
        st.player_name = *b"DONE\0\0\0\0";
        st.host_ip = [84, 152, 91, 14];
        st.cat = generate_random_cat(0xCAFE_BABE, st.cat);

        let mut buf = [0u8; 512];
        let n = serialize_state(&st, &mut buf);
        let parsed = parse_state(&buf[..n]);
        assert_eq!(parsed.window_x, -320);
        assert_eq!(parsed.window_y, 440);
        assert_eq!(parsed.input_count, 5429);
        assert_eq!(parsed.cat, st.cat);
        assert_eq!(parsed.mp_port, 43210);
        assert_eq!(parsed.mp_layout, 1);
        assert_eq!(parsed.name_slice(), b"DONE");
        assert_eq!(parsed.host_ip, [84, 152, 91, 14]);
    }

    #[test]
    fn key_hold_does_not_double_count() {
        let mut st = State::default();
        let mut anim = InputAnim::new();
        assert!(anim.on_key_down(b'A' as u32, &mut st, 100));
        assert!(!anim.on_key_down(b'A' as u32, &mut st, 120));
        assert_eq!(st.key_count, 1);
        assert_eq!(st.input_count, 1);
        assert!(anim.left_paw_down());
        assert!(anim.on_key_up(b'A' as u32, st.cat.prop));
        assert!(anim.on_key_down(b'A' as u32, &mut st, 300));
        assert_eq!(st.key_count, 2);
    }

    #[test]
    fn random_generator_produces_valid_diverse_cats() {
        let base = CatConfig::default();
        let mut unique_hashes = std::collections::HashSet::new();
        let mut breeds_seen = std::collections::HashSet::new();
        for seed in 1u32..=200 {
            let c = generate_random_cat(seed * 7919, base);
            assert!(c.breed() < BREED_COUNT);
            assert!(c.pattern < PATTERN_COUNT);
            assert!(c.fur_color < FUR_COUNT);
            assert!(c.accent_color < FUR_COUNT);
            assert!(c.eye_style < EYE_STYLE_COUNT);
            assert!(c.eye_color < EYE_COLOR_COUNT);
            assert!(c.mouth_style < MOUTH_COUNT);
            assert!(c.hat < HAT_COUNT);
            assert!(c.glasses < GLASSES_COUNT);
            assert!(c.collar < COLLAR_COUNT);
            assert!(c.prop < PROP_COUNT);
            breeds_seen.insert(c.breed());
            unique_hashes.insert((c.breed(), c.pattern, c.fur_color, c.hat, c.prop, c.seed));
        }
        assert!(unique_hashes.len() > 180);
        assert_eq!(breeds_seen.len(), BREED_COUNT as usize, "generator should cover all dog breeds + cat");
    }

    #[test]
    fn lobby_code_roundtrip_and_checksum_validation() {
        let orig = LobbyCode {
            ext_ip: [84, 152, 91, 14],
            port: 42771,
            local_ip: [192, 168, 178, 42],
            key: [
                0xDE, 0xAD, 0xBE, 0xEF, 0x42, 0x99, 0x10, 0x20,
                0x30, 0x40, 0x50, 0x60, 0x70, 0x80, 0x90, 0xA0,
            ],
        };
        let mut buf = [0u8; 64];
        let n = encode_lobby_code(orig, &mut buf);
        assert!(buf.starts_with(b"MDOG-"));
        assert_eq!(decode_lobby_code(&buf[..n]), Some(orig));

        // Lowercase + surrounding whitespace should still decode cleanly
        let messy = format!("  {}  \r\n", core::str::from_utf8(&buf[..n]).unwrap().to_lowercase());
        assert_eq!(decode_lobby_code(messy.as_bytes()), Some(orig));

        // Corrupted character (even in the very last char!) must fail validation
        let mut bad = buf;
        bad[n - 1] = if bad[n - 1] == b'A' { b'B' } else { b'A' };
        assert_eq!(decode_lobby_code(&bad[..n]), None);
        let mut bad_mid = buf;
        bad_mid[10] = if bad_mid[10] == b'A' { b'B' } else { b'A' };
        assert_eq!(decode_lobby_code(&bad_mid[..n]), None);
    }

    #[test]
    fn cng_aes256_gcm_and_hmac_sha256_nist_rfc_vectors() {
        use crate::crypto::CngCrypto;
        unsafe {
            let mut c = CngCrypto::empty();
            assert!(c.init());

            // RFC 4231 Test Case 2 HMAC-SHA256
            assert_eq!(
                c.hmac_sha256(b"Jefe", &[b"what do ya want ", b"for nothing?"]),
                Some([
                    0x5b, 0xdc, 0xc1, 0x46, 0xbf, 0x60, 0x75, 0x4e,
                    0x6a, 0x04, 0x24, 0x26, 0x08, 0x95, 0x75, 0xc7,
                    0x5a, 0x00, 0x3f, 0x08, 0x9d, 0x27, 0x39, 0x83,
                    0x9d, 0xec, 0x58, 0xb9, 0x64, 0xec, 0x38, 0x43,
                ])
            );

            // NIST SP 800-38D AES-256-GCM Test Case 16
            let key: [u8; 32] = [
                0xfe, 0xff, 0xe9, 0x92, 0x86, 0x65, 0x73, 0x1c,
                0x6d, 0x6a, 0x8f, 0x94, 0x67, 0x30, 0x83, 0x08,
                0xfe, 0xff, 0xe9, 0x92, 0x86, 0x65, 0x73, 0x1c,
                0x6d, 0x6a, 0x8f, 0x94, 0x67, 0x30, 0x83, 0x08,
            ];
            let nonce: [u8; 12] = [
                0xca, 0xfe, 0xba, 0xbe, 0xfa, 0xce, 0xdb, 0xad, 0xde, 0xca, 0xf8, 0x88,
            ];
            let aad: [u8; 20] = [
                0xfe, 0xed, 0xfa, 0xce, 0xde, 0xad, 0xbe, 0xef, 0xfe, 0xed,
                0xfa, 0xce, 0xde, 0xad, 0xbe, 0xef, 0xab, 0xad, 0xda, 0xd2,
            ];
            let pt: [u8; 60] = [
                0xd9, 0x31, 0x32, 0x25, 0xf8, 0x84, 0x06, 0xe5, 0xa5, 0x59, 0x09, 0xc5, 0xaf, 0xf5, 0x26, 0x9a,
                0x86, 0xa7, 0xa9, 0x53, 0x15, 0x34, 0xf7, 0xda, 0x2e, 0x4c, 0x30, 0x3d, 0x8a, 0x31, 0x8a, 0x72,
                0x1c, 0x3c, 0x0c, 0x95, 0x95, 0x68, 0x09, 0x53, 0x2f, 0xcf, 0x0e, 0x24, 0x49, 0xa6, 0xb5, 0x25,
                0xb1, 0x6a, 0xed, 0xf5, 0xaa, 0x0d, 0xe6, 0x57, 0xba, 0x63, 0x7b, 0x39,
            ];
            let expected_ct: [u8; 60] = [
                0x52, 0x2d, 0xc1, 0xf0, 0x99, 0x56, 0x7d, 0x07, 0xf4, 0x7f, 0x37, 0xa3, 0x2a, 0x84, 0x42, 0x7d,
                0x64, 0x3a, 0x8c, 0xdc, 0xbf, 0xe5, 0xc0, 0xc9, 0x75, 0x98, 0xa2, 0xbd, 0x25, 0x55, 0xd1, 0xaa,
                0x8c, 0xb0, 0x8e, 0x48, 0x59, 0x0d, 0xbb, 0x3d, 0xa7, 0xb0, 0x8b, 0x10, 0x56, 0x82, 0x88, 0x38,
                0xc5, 0xf6, 0x1e, 0x63, 0x93, 0xba, 0x7a, 0x0a, 0xbc, 0xc9, 0xf6, 0x62,
            ];
            let expected_tag: [u8; 16] = [
                0x76, 0xfc, 0x6e, 0xce, 0x0f, 0x4e, 0x17, 0x68, 0xcd, 0xdf, 0x88, 0x53, 0xbb, 0x2d, 0x55, 0x1b,
            ];

            let mut ct = [0u8; 60];
            let mut tag = [0u8; 16];
            assert!(c.aead_seal(&key, &nonce, &aad, &pt, &mut ct, &mut tag));
            assert_eq!(ct, expected_ct);
            assert_eq!(tag, expected_tag);

            let mut dec = [0u8; 60];
            assert!(c.aead_open(&key, &nonce, &aad, &ct, &tag, &mut dec));
            assert_eq!(dec, pt);

            let mut bad_aad = aad;
            bad_aad[0] ^= 1;
            assert!(!c.aead_open(&key, &nonce, &bad_aad, &ct, &tag, &mut dec));
            c.shutdown();
        }
    }

    #[test]
    fn live_loopback_udp_lobby_syncs_slaps_and_blocks_replay_and_spoofing() {
        use crate::win32::{AF_INET, FIONBIO, IPPROTO_UDP, SOCK_DGRAM, SOCKADDR_IN, WSADATA, WSAStartup, bind, closesocket, getsockname, ioctlsocket, sendto, socket};
        unsafe {
            let mut wsa = WSADATA { raw: [0; 408] };
            assert_eq!(WSAStartup(0x0202, &mut wsa), 0);

            let hs = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
            let gs = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
            let rogue = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
            let mut haddr = SOCKADDR_IN { sin_family: AF_INET as u16, sin_port: 0, sin_addr: [127, 0, 0, 1], sin_zero: [0; 8] };
            let mut gaddr = SOCKADDR_IN { sin_family: AF_INET as u16, sin_port: 0, sin_addr: [127, 0, 0, 1], sin_zero: [0; 8] };
            let raddr = SOCKADDR_IN { sin_family: AF_INET as u16, sin_port: 0, sin_addr: [127, 0, 0, 1], sin_zero: [0; 8] };
            assert_eq!(bind(hs, &haddr, core::mem::size_of::<SOCKADDR_IN>() as i32), 0);
            assert_eq!(bind(gs, &gaddr, core::mem::size_of::<SOCKADDR_IN>() as i32), 0);
            assert_eq!(bind(rogue, &raddr, core::mem::size_of::<SOCKADDR_IN>() as i32), 0);
            let mut len = core::mem::size_of::<SOCKADDR_IN>() as i32;
            getsockname(hs, &mut haddr, &mut len);
            getsockname(gs, &mut gaddr, &mut len);
            let mut nb = 1u32;
            ioctlsocket(hs, FIONBIO, &mut nb);
            ioctlsocket(gs, FIONBIO, &mut nb);

            let key = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];

            let mut host = NetSession::new();
            assert!(host.crypto.init());
            let hs_key = derive_handshake_key(&host.crypto, &key).unwrap();
            host.wsa_ready = true;
            host.sock = hs;
            host.mode = NetMode::Hosting;
            host.key = key;
            host.handshake_key = hs_key;

            let mut guest = NetSession::new();
            assert!(guest.crypto.init());
            guest.wsa_ready = true;
            guest.sock = gs;
            guest.mode = NetMode::Joining;
            guest.key = key;
            guest.handshake_key = hs_key;
            guest.join_nonce = [0xAA, 0xBB, 0xCC, 0xDD, 0x11, 0x22, 0x33, 0x44];
            guest.tx_salt = [0x55; 8];
            guest.host_local_addr = haddr;

            let mut host_st = State::default();
            host_st.player_name = *b"HOST\0\0\0\0";
            host_st.cat.apply_preset(0);
            let host_anim = InputAnim::new();

            let mut guest_st = State::default();
            guest_st.player_name = *b"GUEST\0\0\0";
            guest_st.cat.apply_preset(1);
            let mut guest_anim = InputAnim::new();

            // 0. Capture-replay defense (CWE-294): rogue sending PKT_JOIN/PKT_STATE never allocates a peer slot!
            let mut fake_join = [0u8; PKT_LEN];
            assert!(build_wire_packet(&host.crypto, &mut fake_join, PKT_JOIN, 0, 1, &[1; 8], &hs_key, &[0x99; 44]));
            sendto(rogue, fake_join.as_ptr(), PKT_LEN as i32, 0, &haddr, core::mem::size_of::<SOCKADDR_IN>() as i32);
            let mut fake_state = [0u8; PKT_LEN];
            assert!(build_wire_packet(&host.crypto, &mut fake_state, PKT_STATE, 1, 1, &[2; 8], &hs_key, &[0x77; 44]));
            sendto(rogue, fake_state.as_ptr(), PKT_LEN as i32, 0, &haddr, core::mem::size_of::<SOCKADDR_IN>() as i32);
            std::thread::sleep(std::time::Duration::from_millis(15));
            assert!(!host.poll_incoming(host_st.cat, &host_st.player_name, 99, &host_anim, 990));
            assert_eq!(host.total_cats(), 1, "unverified JOIN/STATE must never allocate peer slots");

            // 1. Challenge-Response Handshake
            guest.send_local_state(guest_st.cat, &guest_st.player_name, 50, &guest_anim, 1000, true);
            std::thread::sleep(std::time::Duration::from_millis(15));
            assert!(!host.poll_incoming(host_st.cat, &host_st.player_name, 99, &host_anim, 1015));
            assert_eq!(host.total_cats(), 1);

            std::thread::sleep(std::time::Duration::from_millis(15));
            assert!(!guest.poll_incoming(guest_st.cat, &guest_st.player_name, 50, &guest_anim, 1030));
            assert_eq!(guest.join_stage, 1);

            std::thread::sleep(std::time::Duration::from_millis(15));
            assert!(host.poll_incoming(host_st.cat, &host_st.player_name, 99, &host_anim, 1045));
            assert_eq!(host.total_cats(), 2);

            std::thread::sleep(std::time::Duration::from_millis(15));
            assert!(guest.poll_incoming(guest_st.cat, &guest_st.player_name, 50, &guest_anim, 1060));
            assert_eq!(guest.mode, NetMode::Joined);
            assert_eq!(guest.total_cats(), 2);
            assert_eq!(guest.peers[0].name_slice(), b"HOST");

            std::thread::sleep(std::time::Duration::from_millis(15));
            assert!(host.poll_incoming(host_st.cat, &host_st.player_name, 99, &host_anim, 1075));
            assert_eq!(host.peers[0].name_slice(), b"GUEST");
            assert_eq!(host.peers[0].cat.breed(), BREED_SHIBA);
            assert_eq!(host.peers[0].cat.hat, 4);

            // 2. Origin validation defense (CWE-346): rogue peer cannot hijack or kick joined guest!
            let mut fake_leave = [0u8; PKT_LEN];
            assert!(build_wire_packet(&host.crypto, &mut fake_leave, PKT_LEAVE, 0, 999, &[3; 8], &guest.host_rx_key, &[0; 44]));
            sendto(rogue, fake_leave.as_ptr(), PKT_LEN as i32, 0, &gaddr, core::mem::size_of::<SOCKADDR_IN>() as i32);
            let mut fake_welcome = [0u8; PKT_LEN];
            assert!(build_wire_packet(&host.crypto, &mut fake_welcome, PKT_WELCOME, 2, 1000, &[4; 8], &guest.host_rx_key, &[0; 44]));
            sendto(rogue, fake_welcome.as_ptr(), PKT_LEN as i32, 0, &gaddr, core::mem::size_of::<SOCKADDR_IN>() as i32);
            std::thread::sleep(std::time::Duration::from_millis(15));
            assert!(!guest.poll_incoming(guest_st.cat, &guest_st.player_name, 50, &guest_anim, 1090));
            assert_eq!(guest.mode, NetMode::Joined);
            assert_eq!(guest.host_locked_addr.sin_port, haddr.sin_port);

            // 3. Guest changes breed to Pug, hat to Crown (2), and slaps a key!
            guest_st.cat.set_breed(BREED_PUG);
            guest_st.cat.hat = 2;
            guest_anim.on_key_down(b'A' as u32, &mut guest_st, 1100);
            guest.send_local_state(guest_st.cat, &guest_st.player_name, guest_st.input_count, &guest_anim, 1100, true);
            std::thread::sleep(std::time::Duration::from_millis(15));
            assert!(host.poll_incoming(host_st.cat, &host_st.player_name, 99, &host_anim, 1115));
            assert_eq!(host.peers[0].cat.breed(), BREED_PUG);
            assert_eq!(host.peers[0].cat.hat, 2);
            assert!(host.peers[0].anim.left_paw_down());
            assert_eq!(host.peers[0].input_count, 1);

            host.crypto.shutdown();
            guest.crypto.shutdown();
            closesocket(hs);
            closesocket(gs);
            closesocket(rogue);
        }
    }

    #[test]
    fn wire_packet_encrypts_and_rejects_tampering() {
        use crate::crypto::CngCrypto;
        unsafe {
            let mut c = CngCrypto::empty();
            assert!(c.init());
            let key = [0x11u8; 32];
            let wrong_key = [0x12u8; 32];
            let nonce_hi = [0xA1, 0xB2, 0xC3, 0xD4, 0xE5, 0xF6, 0x07, 0x18];
            let mut payload = [0u8; 44];
            for (i, b) in payload.iter_mut().enumerate() {
                *b = (i as u8).wrapping_mul(7).wrapping_add(3);
            }
            let mut pkt = [0u8; PKT_LEN];
            assert!(build_wire_packet(&c, &mut pkt, PKT_STATE, 2, 12345, &nonce_hi, &key, &payload));

            assert_ne!(&pkt[16..60], &payload[..]);
            assert_eq!(parse_wire_packet(&c, &pkt, &key), Some((PKT_STATE, 2, 12345, payload)));
            assert_eq!(parse_wire_packet(&c, &pkt, &wrong_key), None);
            let mut bad_ct = pkt;
            bad_ct[20] ^= 0x01;
            assert_eq!(parse_wire_packet(&c, &bad_ct, &key), None);
            let mut bad_hdr = pkt;
            bad_hdr[3] ^= 0x01;
            assert_eq!(parse_wire_packet(&c, &bad_hdr, &key), None);

            assert!(seq_is_newer(2, 1));
            assert!(!seq_is_newer(1, 1));
            assert!(!seq_is_newer(1, 2));
            assert!(!seq_is_newer(0, u32::MAX));
            c.shutdown();
        }
    }

    #[test]
    fn csprng_fills_random_bytes() {
        use crate::crypto::CngCrypto;
        let mut a = [0u8; 16];
        let mut b = [0u8; 16];
        unsafe {
            let mut c = CngCrypto::empty();
            assert!(c.init());
            assert!(c.fill_random(&mut a));
            assert!(c.fill_random(&mut b));
            c.shutdown();
        }
        assert_ne!(a, b);
    }

    #[test]
    fn four_player_squad_renders_row_and_grid_without_panic() {
        let mut st = State::default();
        st.input_count = 12345;
        st.player_name = *b"DONE\0\0\0\0";
        let mut net = NetSession::new();
        net.mode = NetMode::Hosting;
        net.has_ext_ip = true;
        for i in 0..3 {
            net.peers[i].active = true;
            net.peers[i].slot = (i + 1) as u8;
            net.peers[i].cat.apply_preset(i + 1);
            net.peers[i].input_count = 5000 + (i as u64) * 1111;
            net.peers[i].name = *b"FRIEND\0\0";
        }
        let anim = InputAnim::new();
        for layout in [0u8, 1u8] {
            st.mp_layout = layout;
            let (w, h) = window_pixel_size(1, 96, net.total_cats(), layout, true, false);
            let mut pixels = vec![0u32; (w * h) as usize];
            let mut canvas = Canvas { pixels: &mut pixels, width: w, height: h };
            render_frame(&mut canvas, &st, &anim, &net, 96, 500, false, DrawerHit::None);
            let non_zero = pixels.iter().filter(|&&p| (p >> 24) > 0).count();
            assert!(non_zero > 20_000);
        }
    }

    #[test]
    fn anim_settles_to_zero_cpu_idle() {
        let mut st = State::default();
        let mut anim = InputAnim::new();
        let _ = anim.on_key_down(b'A' as u32, &mut st, 100);
        let _ = anim.on_key_up(b'A' as u32, st.cat.prop);
        let mut active = true;
        for _ in 0..120 {
            let (_, still) = anim.tick(16);
            active = still;
            if !active {
                break;
            }
        }
        assert!(!active, "animation should settle cleanly to idle");
    }

    #[test]
    fn drawer_hit_test_covers_all_rows_and_buttons_across_dpi() {
        for dpi in [96u32, 144u32, 192u32] {
            let ui_s = crate::render::ui_pixel_scale(dpi);
            for scale in 0..SCALE_COUNT {
                let (w, _) = window_pixel_size(scale, dpi, 1, 0, false, true);
                let (_, squad_h) = squad_area_size(scale, dpi, 1, 0, false);
                let dw = (w / ui_s).max(216).min(256);
                let dx = (w - dw * ui_s) / 2;
                let dy = squad_h + 2 * ui_s;
                for row in 0..DRAWER_ROW_COUNT {
                    let ry = dy + (23 + (row as i32) * 14 + 6) * ui_s;
                    assert_eq!(
                        hit_test_ui(dx + 80 * ui_s, ry, w, scale, dpi, 1, 0, false, true),
                        DrawerHit::RowPrev(row)
                    );
                    assert_eq!(
                        hit_test_ui(dx + (dw - 16) * ui_s, ry, w, scale, dpi, 1, 0, false, true),
                        DrawerHit::RowNext(row)
                    );
                }
                let fy = dy + (23 + (DRAWER_ROW_COUNT as i32) * 14 + 12) * ui_s;
                assert_eq!(
                    hit_test_ui(dx + 25 * ui_s, fy, w, scale, dpi, 1, 0, false, true),
                    DrawerHit::Random
                );
                assert_eq!(
                    hit_test_ui(dx + (dw - 25) * ui_s, fy, w, scale, dpi, 1, 0, false, true),
                    DrawerHit::Done
                );
            }
        }
    }

    #[test]
    fn tray_icon_struct_layout_and_procedural_hicon_work() {
        use crate::render::render_tray_icon;
        use crate::win32::{DestroyIcon, NOTIFYICONDATAW, create_rgba_icon};
        // Must match Windows NOTIFYICONDATAW_V1_SIZE on x64
        #[cfg(target_pointer_width = "64")]
        assert_eq!(core::mem::size_of::<NOTIFYICONDATAW>(), 168);

        for preset_idx in [0usize, 1, 2, 3, 4, 8, 9] {
            let mut opaque = 0usize;
            unsafe {
                let hicon = create_rgba_icon(32, 32, &mut |pixels| {
                    let mut canvas = Canvas {
                        pixels,
                        width: 32,
                        height: 32,
                    };
                    render_tray_icon(&mut canvas, PRESETS[preset_idx].config);
                    opaque = pixels.iter().filter(|&&p| (p >> 24) > 128).count();
                });
                assert!(opaque > 250, "tray icon should draw a visible cat silhouette");
                assert!(!hicon.is_null());
                assert_ne!(DestroyIcon(hicon), 0);
            }
        }
    }

    #[test]
    fn single_instance_named_mutex_detects_duplicate() {
        use crate::win32::{CloseHandle, CreateMutexW, ERROR_ALREADY_EXISTS, GetLastError};
        let name: Vec<u16> = "Local\\MongoDogUnitTestMutex_01\0".encode_utf16().collect();
        unsafe {
            let m1 = CreateMutexW(core::ptr::null_mut(), 0, name.as_ptr());
            assert!(!m1.is_null());
            assert_ne!(GetLastError(), ERROR_ALREADY_EXISTS);
            let m2 = CreateMutexW(core::ptr::null_mut(), 0, name.as_ptr());
            assert!(!m2.is_null());
            assert_eq!(GetLastError(), ERROR_ALREADY_EXISTS);
            CloseHandle(m2);
            CloseHandle(m1);
        }
    }

    #[test]
    fn udp_connreset_disable_and_stray_packet_resilience() {
        use crate::win32::{AF_INET, FIONBIO, IPPROTO_UDP, SOCK_DGRAM, SOCKADDR_IN, WSADATA, WSAStartup, bind, closesocket, getsockname, ioctlsocket, sendto, socket};
        unsafe {
            let mut wsa = WSADATA { raw: [0; 408] };
            assert_eq!(WSAStartup(0x0202, &mut wsa), 0);

            let hs = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
            let gs = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
            assert!(disable_udp_connreset(hs));
            assert!(disable_udp_connreset(gs));

            let mut haddr = SOCKADDR_IN { sin_family: AF_INET as u16, sin_port: 0, sin_addr: [127, 0, 0, 1], sin_zero: [0; 8] };
            let mut gaddr = SOCKADDR_IN { sin_family: AF_INET as u16, sin_port: 0, sin_addr: [127, 0, 0, 1], sin_zero: [0; 8] };
            assert_eq!(bind(hs, &haddr, core::mem::size_of::<SOCKADDR_IN>() as i32), 0);
            assert_eq!(bind(gs, &gaddr, core::mem::size_of::<SOCKADDR_IN>() as i32), 0);
            let mut len = core::mem::size_of::<SOCKADDR_IN>() as i32;
            getsockname(hs, &mut haddr, &mut len);
            getsockname(gs, &mut gaddr, &mut len);
            let mut nb = 1u32;
            ioctlsocket(hs, FIONBIO, &mut nb);
            ioctlsocket(gs, FIONBIO, &mut nb);

            let key = [9u8; 16];
            let client_nonce = [1u8; 8];
            let server_chal = [2u8; 8];

            let mut guest = NetSession::new();
            assert!(guest.crypto.init());
            let s2c = derive_session_key(&guest.crypto, &key, b"S2C", &client_nonce, &server_chal, 1).unwrap();
            guest.wsa_ready = true;
            guest.sock = gs;
            guest.mode = NetMode::Joining;
            guest.key = key;
            guest.join_stage = 1;
            guest.join_nonce = client_nonce;
            guest.server_challenge = server_chal;
            guest.host_local_addr = haddr;
            guest.host_locked_addr = haddr;
            guest.host_locked = true;
            guest.tx_salt = [3u8; 8];

            // Send a stray 10-byte garbage UDP datagram BEFORE a real 76-byte PKT_WELCOME
            let junk = b"STRAY12345";
            sendto(hs, junk.as_ptr(), junk.len() as i32, 0, &gaddr, core::mem::size_of::<SOCKADDR_IN>() as i32);

            let mut welcome = [0u8; PKT_LEN];
            let mut payload = [0u8; 44];
            payload[16..20].copy_from_slice(b"HOST");
            assert!(build_wire_packet(&guest.crypto, &mut welcome, PKT_WELCOME, 1, 1, &[4u8; 8], &s2c, &payload));
            sendto(hs, welcome.as_ptr(), PKT_LEN as i32, 0, &gaddr, core::mem::size_of::<SOCKADDR_IN>() as i32);

            std::thread::sleep(std::time::Duration::from_millis(15));
            let st = State::default();
            let anim = InputAnim::new();
            assert!(guest.poll_incoming(st.cat, &st.player_name, 0, &anim, 1000));
            assert_eq!(guest.mode, NetMode::Joined);
            assert_eq!(guest.peers[0].name_slice(), b"HOST");

            guest.crypto.shutdown();
            closesocket(hs);
            closesocket(gs);
        }
    }

    #[test]
    fn global_size_bounds_allocation_check() {
        use crate::win32::{GMEM_MOVEABLE, GlobalAlloc, GlobalFree, GlobalSize};
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, 12);
            assert!(!h.is_null());
            assert!(GlobalSize(h) >= 12);
            GlobalFree(h);
        }
    }
}
