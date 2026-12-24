# MongoDog

An ultra-lightweight, zero-dependency Windows **desktop dog & cat** pet that reacts live to every keyboard press, mouse click, scroll wheel, and cursor movement — with a built-in procedural **MongoDog & Cat generator** (5 dog breeds + cat), live customizer, system tray icon, single-instance protection, and **zero-third-party 4-player P2P multiplayer lobbies**.

<p align="center">
  <img src="assets/multiplayer_squad.png" alt="MongoDog 4-Player Multiplayer Squad" />
</p>

## Why MongoDog?

Most desktop pets ship a full game engine or web browser (50–250 MB binary, 100–300 MB RAM). MongoDog is written in pure `#![no_std]` `#![no_main]` Rust directly against Win32 with **zero external crates** and **zero embedded images**:

| Metric | MongoDog |
|---|---|
| **Binary size** | **~100 KB** standalone `.exe` (no DLLs, no assets, no CRT) |
| **Idle RAM** | **~250 KB** trimmed working set (`~1.6 MB` private commit) |
| **Idle CPU** | **0.0%** (animation timer stops completely when paws settle) |
| **External dependencies** | **0** crates (only system `kernel32`, `user32`, `gdi32`, `imm32`, `shell32`, `ws2_32`) |
| **Third-party servers** | **0** (no Google, no Cloudflare, no STUN/relays, no telemetry) |

---

## Procedural MongoDog & Cat Generator

Every pet is generated mathematically at runtime with an anti-aliased 2D Signed Distance Field (SDF) renderer, per-pixel transparency (`UpdateLayeredWindow`), and seeded coat patterns — including **5 distinct MongoDog breeds** plus classic cats:

<p align="center">
  <img src="assets/presets.png" alt="MongoDog 12 Built-in Dog & Cat Presets" />
</p>

### Live Studio Customizer

Double-click your pet (or press `C` while focused, or right-click → **Customize Pet...**) to mix and match breeds and traits live — including in multiplayer, where your friends see your pet update in real time:

<p align="center">
  <img src="assets/customizer.png" alt="MongoDog Studio Live Customizer" />
</p>

- **6 Procedural Breeds:** Puppy (Golden/Lab/Dalmatian floppy ears), Shiba (fluffy cheeks + eyebrow dots), Corgi (tall oversized ears), Hound (long droopy Beagle/Spaniel ears), Pug (folded ears + squishy dark snout mask), and Cat
- **8 Coat Patterns:** Solid, Tuxedo, Tabby, Calico, Siamese, Bicolor, Spotted, Ombre (with unique procedural seed variation)
- **16 Fur & Accent Colors** + **6 Eye Styles** × **10 Eye Colors** + **5 Mouths**
- **9 Hats:** Beanie, Crown, Headset, Sprout, Top Hat, Witch Hat, Halo, Bow, None
- **5 Glasses:** Round, Shades, Heart, Monocle, None
- **5 Collars:** Bell, Bowtie, Scarf, Bandana, None
- **5 Interactive Desks:** Drums, Keyboard & Mouse, Piano, DJ Decks, Clean Desk
- **12 Curated Presets** (8 MongoDogs + 4 Cats) + 1-click **Random** aesthetic generator

---

## Controls

| Action | Behavior |
|---|---|
| **Left-drag** | Move cat anywhere on screen (position is auto-saved) |
| **Double-click** / `C` | Toggle the **Live Cat Customizer** drawer |
| **Right-click** *(cat or tray)* | Open context menu (Customize, Random, Multiplayer, Presets, Desk, Size, Counter, Center on This Monitor, Hide/Show, Always on Top, Lock Position, Stats, Quit) |
| **Tray left-click** | Show, bring cat to front, and wave paws |
| **Tray double-click** | Teleport & center cat onto the current monitor |
| `R` *(focused)* | Generate a fresh random cat |
| `Esc` *(focused)* | Close the Customizer drawer |
| `Alt+F4` *(focused)* | Save state and quit |

---

## 4-Player P2P Multiplayer Lobbies (Zero Third-Party Servers)

Hang out on screen with up to **3 friends** (4 cats total) in a **Horizontal Row** or **2×2 Grid**. You see every friend's live paw slaps, mouse clicks, cursor eye tracking, counters, sleepy AFK eyes, and real-time cat customizations.

### Privacy & Architecture
- **No external servers ever contacted** — zero Google, zero Cloudflare, zero STUN, zero relays.
- **OS CSPRNG + RFC 8439 ChaCha20-Poly1305 AEAD UDP** — each lobby generates a fresh 128-bit key using Windows CNG CSPRNG (`BCryptGenRandom`), completes a single-use challenge-response join handshake to derive per-peer directional 256-bit session keys (`HMAC-SHA256`), and authenticates every 76-byte UDP packet with a 128-bit Poly1305 tag, source-origin validation, and strict monotonic replay protection.
- **Zero key-identity leakage** — never transmits typed characters or virtual keycodes; only paw slaps, click/scroll state, quantized eye direction, counter, name tag, and the 16-byte `CatConfig`.
- **Event-driven (`WSAAsyncSelect`)** — zero background threads, zero polling loops.
- **Multi-monitor & Per-Monitor DPI v2** — crisp native vector rendering on mixed 1080p/1440p/4K monitors (`WM_DPICHANGED`) and automatic work-area clamping on monitor unplug or resolution changes (`WM_DISPLAYCHANGE`, `MonitorFromRect`).

### Hosting a Lobby
1. **Router with UPnP (e.g. FRITZ!Box)** or **LAN / WireGuard / Tailscale / Radmin VPN:**
   - Right-click → **Multiplayer (4P P2P)** → **Create Lobby (Auto UPnP / LAN)**.
   - MongoDog talks strictly to your own local router over LAN for UPnP (`AddPortMapping` + `GetExternalIPAddress`), copies a `MDOG-...` code to your clipboard, and automatically removes the UPnP mapping when you leave or quit.
2. **Router without UPnP (e.g. Telekom Speedport):**
   - Forward UDP port `42771` (configurable in `state.txt`) to your PC once in your router settings.
   - Copy your public IP from your router's status page → Right-click → **Multiplayer (4P P2P)** → **Create Lobby (Use Clipboard IP)**.
   - MongoDog saves the IP for convenience and copies your `MDOG-...` lobby code to your clipboard.
3. Paste the `MDOG-...` code to your friends (e.g. in Discord).

### Joining a Lobby
1. Copy the host's `MDOG-...` code.
2. Right-click your cat → **Multiplayer (4P P2P)** → **Join Lobby (From Clipboard)**.
3. Your client decodes the host's address & key locally and connects directly via UDP.

---

## Persistence (`state.txt`)

Counters, window position, cat DNA, and multiplayer preferences are saved automatically to `%APPDATA%\MongoDog\state.txt`:

```text
window_x,window_y,image_x,image_y,frame,key_count,left_click_count,right_click_count,wheel_count,input_count
cat,pattern,fur,accent,eye_style,eye_color,mouth,blush,hat,glasses,collar,prop,counter_mode,scale,flags,seed
mp,port,layout,name,host_ip
```

- `name` defaults to your Windows username (up to 8 characters) and can be customized by editing line 3.
- `port` defaults to `42771`.
- `host_ip` is optional (leave empty for automatic local UPnP / LAN / VPN detection).

---

## Building from Source

Requires Rust (edition 2024) on Windows (`x86_64-pc-windows-msvc`) or Linux cross-compiling with MinGW-w64 (`x86_64-pc-windows-gnu`):

```sh
# Windows (MSVC)
cargo build --release --bin mongodog

# Linux cross-compile for Windows
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu --bin mongodog

# Run tests (Windows)
cargo test
```

## License

Licensed under the [MIT License](LICENSE).
