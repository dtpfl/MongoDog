#![cfg_attr(not(test), no_std)]

pub mod app;
pub mod cat;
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
            key: [0xDE, 0xAD, 0xBE, 0xEF, 0x42, 0x99],
        };
        let mut buf = [0u8; 44];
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
    fn live_loopback_udp_lobby_syncs_slaps_and_cat_changes() {
        use crate::win32::{AF_INET, FIONBIO, IPPROTO_UDP, SOCK_DGRAM, SOCKADDR_IN, WSADATA, WSAStartup, bind, closesocket, getsockname, ioctlsocket, socket};
        unsafe {
            let mut wsa = WSADATA { raw: [0; 408] };
            assert_eq!(WSAStartup(0x0202, &mut wsa), 0);

            let hs = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
            let gs = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
            let mut haddr = SOCKADDR_IN { sin_family: AF_INET as u16, sin_port: 0, sin_addr: [127, 0, 0, 1], sin_zero: [0; 8] };
            let gaddr = SOCKADDR_IN { sin_family: AF_INET as u16, sin_port: 0, sin_addr: [127, 0, 0, 1], sin_zero: [0; 8] };
            assert_eq!(bind(hs, &haddr, core::mem::size_of::<SOCKADDR_IN>() as i32), 0);
            assert_eq!(bind(gs, &gaddr, core::mem::size_of::<SOCKADDR_IN>() as i32), 0);
            let mut hlen = core::mem::size_of::<SOCKADDR_IN>() as i32;
            getsockname(hs, &mut haddr, &mut hlen);
            let mut nb = 1u32;
            ioctlsocket(hs, FIONBIO, &mut nb);
            ioctlsocket(gs, FIONBIO, &mut nb);

            let key = [1, 2, 3, 4, 5, 6];
            let mut host = NetSession::new();
            host.wsa_ready = true;
            host.sock = hs;
            host.mode = NetMode::Hosting;
            host.key = key;

            let mut guest = NetSession::new();
            guest.wsa_ready = true;
            guest.sock = gs;
            guest.mode = NetMode::Joining;
            guest.key = key;
            guest.host_local_addr = haddr;

            let mut host_st = State::default();
            host_st.player_name = *b"HOST\0\0\0\0";
            host_st.cat.apply_preset(0);
            let host_anim = InputAnim::new();

            let mut guest_st = State::default();
            guest_st.player_name = *b"GUEST\0\0\0";
            guest_st.cat.apply_preset(1); // Doge Shiba (Sprout hat, Shiba breed)
            let mut guest_anim = InputAnim::new();

            // 1. Guest sends JOIN -> Host receives & sends WELCOME -> Guest receives WELCOME
            guest.send_local_state(guest_st.cat, &guest_st.player_name, 50, &guest_anim, 1000, true);
            std::thread::sleep(std::time::Duration::from_millis(15));
            assert!(host.poll_incoming(host_st.cat, &host_st.player_name, 99, &host_anim, 1015));
            assert_eq!(host.total_cats(), 2);
            assert_eq!(host.peers[0].name_slice(), b"GUEST");
            assert_eq!(host.peers[0].cat.breed(), BREED_SHIBA);
            assert_eq!(host.peers[0].cat.hat, 4); // Sprout from Doge Shiba

            std::thread::sleep(std::time::Duration::from_millis(15));
            assert!(guest.poll_incoming(guest_st.cat, &guest_st.player_name, 50, &guest_anim, 1030));
            assert_eq!(guest.mode, NetMode::Joined);
            assert_eq!(guest.total_cats(), 2);
            assert_eq!(guest.peers[0].name_slice(), b"HOST");

            // 2. Guest changes breed to Pug, hat to Crown (2), and slaps a key!
            guest_st.cat.set_breed(BREED_PUG);
            guest_st.cat.hat = 2;
            guest_anim.on_key_down(b'A' as u32, &mut guest_st, 1100);
            guest.send_local_state(guest_st.cat, &guest_st.player_name, guest_st.input_count, &guest_anim, 1100, true);
            std::thread::sleep(std::time::Duration::from_millis(15));
            assert!(host.poll_incoming(host_st.cat, &host_st.player_name, 99, &host_anim, 1115));
            assert_eq!(host.peers[0].cat.breed(), BREED_PUG); // Breed synced live!
            assert_eq!(host.peers[0].cat.hat, 2); // Crown synced live!
            assert!(host.peers[0].anim.left_paw_down()); // Paw slap synced live!
            assert_eq!(host.peers[0].input_count, 1);

            closesocket(hs);
            closesocket(gs);
        }
    }

    #[test]
    fn wire_packet_encrypts_and_rejects_tampering() {
        let key = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66];
        let wrong_key = [0x11, 0x22, 0x33, 0x44, 0x55, 0x67];
        let mut payload = [0u8; 44];
        for (i, b) in payload.iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(7).wrapping_add(3);
        }
        let mut pkt = [0u8; PKT_LEN];
        build_wire_packet(&mut pkt, 3, 2, 12345, &key, &payload);

        // Ciphertext must differ from plaintext
        assert_ne!(&pkt[8..52], &payload[..]);
        // Valid key decrypts exact payload + seq
        assert_eq!(parse_wire_packet(&pkt, &key), Some((3, 2, 12345, payload)));
        // Wrong key is rejected
        assert_eq!(parse_wire_packet(&pkt, &wrong_key), None);
        // Single flipped bit is rejected by MAC
        pkt[20] ^= 0x01;
        assert_eq!(parse_wire_packet(&pkt, &key), None);

        // Replay sequence number validation (including u32 wrap-around)
        assert!(seq_is_newer(2, 1));
        assert!(!seq_is_newer(1, 1));
        assert!(!seq_is_newer(1, 2));
        assert!(seq_is_newer(0, u32::MAX));
        assert!(!seq_is_newer(u32::MAX, 0));
    }

    #[test]
    fn csprng_fills_random_bytes() {
        let mut a = [0u8; 6];
        let mut b = [0u8; 6];
        unsafe {
            assert!(crate::win32::fill_csprng(&mut a));
            assert!(crate::win32::fill_csprng(&mut b));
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
        net.upnp_ok = true;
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
    fn upnp_soap_add_body_is_complete_and_not_truncated() {
        let mut body = [0u8; 768];
        for svc in [
            b"urn:schemas-upnp-org:service:WANIPConnection:1".as_slice(),
            b"urn:schemas-upnp-org:service:WANPPPConnection:1".as_slice(),
            b"urn:schemas-upnp-org:service:WANIPConnection:2".as_slice(),
        ] {
            for lease in [3600u32, 0u32] {
                let len = build_upnp_add_body(svc, [255, 255, 255, 255], 65535, lease, &mut body);
                assert!(len < body.len(), "SOAP body must fit with headroom (len={len})");
                let xml = core::str::from_utf8(&body[..len]).unwrap();
                assert!(xml.starts_with("<?xml version=\"1.0\"?>"));
                assert!(xml.ends_with("</u:AddPortMapping></s:Body></s:Envelope>"), "truncated XML: {xml}");
                assert!(xml.contains("<NewInternalClient>255.255.255.255</NewInternalClient>"));
                assert!(xml.contains("<NewExternalPort>65535</NewExternalPort>"));
                assert!(xml.contains(&format!("<NewLeaseDuration>{lease}</NewLeaseDuration>")));
            }
        }
    }

    #[test]
    fn upnp_parsers_handle_large_fritzbox_xml_igd2_and_ssdp_location() {
        let ssdp = b"HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=1800\r\nLOCATION: http://192.168.178.1:49000/igddesc.xml\r\nST: urn:schemas-upnp-org:device:InternetGatewayDevice:1\r\n\r\n";
        let (ip, port, path, plen) = parse_ssdp_location(ssdp).expect("valid FRITZ!Box SSDP");
        assert_eq!(ip, [192, 168, 178, 1]);
        assert_eq!(port, 49000);
        assert_eq!(&path[..plen], b"/igddesc.xml");

        // Must reject non-LAN IPs in LOCATION (strict zero-external-server invariant)
        let ext_ssdp = b"HTTP/1.1 200 OK\r\nLOCATION: http://8.8.8.8:80/desc.xml\r\n\r\n";
        assert!(parse_ssdp_location(ext_ssdp).is_none());

        // Realistic > 4 KB FRITZ!Box igddesc.xml (previously truncated at 2048 bytes!)
        let mut big_xml = Vec::new();
        big_xml.extend_from_slice(b"HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\n\r\n<root><device>");
        for _ in 0..80 {
            big_xml.extend_from_slice(b"<icon><mimetype>image/png</mimetype><width>48</width><height>48</height></icon>");
        }
        big_xml.extend_from_slice(
            b"<service><serviceType>urn:schemas-upnp-org:service:WANCommonInterfaceConfig:1</serviceType><controlURL>/igdupnp/control/WANCommonIFC1</controlURL></service>"
        );
        big_xml.extend_from_slice(
            b"<service><serviceType>urn:schemas-upnp-org:service:WANIPConnection:1</serviceType><controlURL>/igdupnp/control/WANIPConn1</controlURL></service></device></root>"
        );
        assert!(big_xml.len() > 4096);
        let (ctrl, clen, is_ppp, ver) = parse_upnp_service(&big_xml).expect("parse >4KB XML");
        assert_eq!(&ctrl[..clen], b"/igdupnp/control/WANIPConn1");
        assert!(!is_ppp);
        assert_eq!(ver, 1);

        // IGDv2 + controlURL appearing before serviceType + absolute http:// controlURL
        let igd2 = b"<service><controlURL>http://192.168.178.1:49000/igd2upnp/control/WANIPConn1</controlURL><serviceType>urn:schemas-upnp-org:service:WANIPConnection:2</serviceType></service>";
        let (ctrl2, clen2, is_ppp2, ver2) = parse_upnp_service(igd2).expect("parse IGDv2");
        assert_eq!(&ctrl2[..clen2], b"/igd2upnp/control/WANIPConn1");
        assert!(!is_ppp2);
        assert_eq!(ver2, 2);

        // HTTP status & GetExternalIPAddress parsing
        assert!(http_status_is_200(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n"));
        assert!(http_status_is_200(b"HTTP/1.0 200\r\n\r\n"));
        assert!(!http_status_is_200(b"HTTP/1.1 500 Internal Server Error\r\n\r\n200 OK"));
        let ext_resp = b"HTTP/1.1 200 OK\r\n\r\n<s:Envelope><s:Body><u:GetExternalIPAddressResponse><NewExternalIPAddress>84.152.91.14</NewExternalIPAddress></u:GetExternalIPAddressResponse></s:Body></s:Envelope>";
        assert_eq!(parse_upnp_ext_ip_response(ext_resp), Some([84, 152, 91, 14]));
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

            let key = [9, 8, 7, 6, 5, 4];
            let mut guest = NetSession::new();
            guest.wsa_ready = true;
            guest.sock = gs;
            guest.mode = NetMode::Joining;
            guest.key = key;

            // Send a stray 10-byte garbage UDP datagram BEFORE a real 56-byte PKT_WELCOME
            let junk = b"STRAY12345";
            sendto(hs, junk.as_ptr(), junk.len() as i32, 0, &gaddr, core::mem::size_of::<SOCKADDR_IN>() as i32);

            let mut welcome = [0u8; PKT_LEN];
            let mut payload = [0u8; 44];
            payload[16..20].copy_from_slice(b"HOST");
            build_wire_packet(&mut welcome, 2, 1, 1, &key, &payload);
            sendto(hs, welcome.as_ptr(), PKT_LEN as i32, 0, &gaddr, core::mem::size_of::<SOCKADDR_IN>() as i32);

            std::thread::sleep(std::time::Duration::from_millis(15));
            let st = State::default();
            let anim = InputAnim::new();
            assert!(guest.poll_incoming(st.cat, &st.player_name, 0, &anim, 1000));
            assert_eq!(guest.mode, NetMode::Joined);
            assert_eq!(guest.peers[0].name_slice(), b"HOST");

            closesocket(hs);
            closesocket(gs);
        }
    }
}
