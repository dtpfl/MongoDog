use crate::cat::*;
use crate::font::{draw_text, format_u64_commas, push_bytes, push_u64, text_width};
use crate::input::InputAnim;
use crate::math::*;
use crate::net::{MAX_REMOTE_PEERS, NetMode, NetSession};
use crate::state::State;

pub const BASE_W: i32 = 220;
pub const BASE_H: i32 = 160;
pub const MULTI_STEP_W: i32 = 198;
pub const TOP_BAR_H: i32 = 18;
pub const DRAWER_H: i32 = 254;

const DESK_COS: f32 = 0.9955;
const DESK_SIN: f32 = 0.0948;

#[inline]
fn desk_top_y(x: f32) -> f32 {
    112.0 + (x - 110.0) * 0.095
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum DrawerHit {
    None,
    RowPrev(u8),
    RowNext(u8),
    Random,
    Flip,
    Done,
    PanelBg,
    LobbyBadge,
}

pub const DRAWER_ROW_COUNT: u8 = 14;

pub fn scale_factor_of(scale: u8) -> f32 {
    match scale {
        0 => 0.78f32,
        2 => 1.32f32,
        _ => 1.0f32,
    }
}

#[inline]
pub fn effective_scale(scale: u8, dpi: u32) -> f32 {
    scale_factor_of(scale) * (dpi.clamp(72, 384) as f32 / 96.0)
}

#[inline]
pub fn ui_pixel_scale(dpi: u32) -> i32 {
    if dpi >= 168 { 2 } else { 1 }
}

pub fn squad_grid_dims(total_cats: usize, mp_layout: u8) -> (i32, i32) {
    let n = total_cats.clamp(1, 4) as i32;
    if n == 1 {
        (1, 1)
    } else if mp_layout == 1 {
        (2, if n > 2 { 2 } else { 1 })
    } else {
        (n, 1)
    }
}

pub fn squad_area_size(
    scale: u8,
    dpi: u32,
    total_cats: usize,
    mp_layout: u8,
    show_top_bar: bool,
) -> (i32, i32) {
    let s = effective_scale(scale, dpi);
    let ui_s = ui_pixel_scale(dpi);
    let (cols, rows) = squad_grid_dims(total_cats, mp_layout);
    let cat_h = (BASE_H as f32 * s + 0.5) as i32;
    let w = if cols == 1 {
        (BASE_W as f32 * s + 0.5) as i32
    } else {
        (((cols - 1) * MULTI_STEP_W + BASE_W) as f32 * s + 0.5) as i32
    };
    let top_h = if show_top_bar { TOP_BAR_H * ui_s } else { 0 };
    (w, top_h + rows * cat_h)
}

pub fn window_pixel_size(
    scale: u8,
    dpi: u32,
    total_cats: usize,
    mp_layout: u8,
    show_top_bar: bool,
    drawer_open: bool,
) -> (i32, i32) {
    let ui_s = ui_pixel_scale(dpi);
    let (sw, sh) = squad_area_size(scale, dpi, total_cats, mp_layout, show_top_bar);
    if drawer_open {
        (sw.max(220 * ui_s), sh + DRAWER_H * ui_s)
    } else {
        (sw, sh)
    }
}

/// Returns `(dx_px, dy_px, dw_logical)` for the customizer drawer.
fn drawer_origin(win_w: i32, squad_h: i32, ui_s: i32) -> (i32, i32, i32) {
    let avail_logical = (win_w / ui_s).max(216);
    let dw = avail_logical.min(256).max(216);
    let dx = (win_w - dw * ui_s) / 2;
    let dy = squad_h + 2 * ui_s;
    (dx, dy, dw)
}

#[allow(clippy::too_many_arguments)]
pub fn hit_test_ui(
    px: i32,
    py: i32,
    win_w: i32,
    scale: u8,
    dpi: u32,
    total_cats: usize,
    mp_layout: u8,
    show_top_bar: bool,
    drawer_open: bool,
) -> DrawerHit {
    let ui_s = ui_pixel_scale(dpi);
    if show_top_bar
        && py >= ui_s
        && py <= TOP_BAR_H * ui_s
        && px >= win_w / 2 - 80 * ui_s
        && px <= win_w / 2 + 80 * ui_s
    {
        return DrawerHit::LobbyBadge;
    }
    if !drawer_open {
        return DrawerHit::None;
    }
    let (_, squad_h) = squad_area_size(scale, dpi, total_cats, mp_layout, show_top_bar);
    let (dx, dy, dw) = drawer_origin(win_w, squad_h, ui_s);
    if px < dx || py < dy {
        return DrawerHit::None;
    }
    let x = (px - dx) / ui_s;
    let y = (py - dy) / ui_s;
    if x < 4 || x >= dw - 4 || y < 0 || y >= DRAWER_H - 4 {
        return DrawerHit::None;
    }
    if y >= 5 && y <= 20 && x >= dw - 24 && x <= dw - 8 {
        return DrawerHit::Done;
    }

    let row_y0 = 23;
    let row_h = 14;
    if y >= row_y0 && y < row_y0 + (DRAWER_ROW_COUNT as i32) * row_h {
        let row = ((y - row_y0) / row_h) as u8;
        let prev_x0 = 74;
        let prev_x1 = 92;
        let next_x0 = dw - 26;
        let next_x1 = dw - 8;
        if x >= prev_x0 && x <= prev_x1 {
            return DrawerHit::RowPrev(row);
        }
        if x >= next_x0 && x <= next_x1 {
            return DrawerHit::RowNext(row);
        }
        if x > prev_x1 && x < next_x0 {
            return DrawerHit::RowNext(row);
        }
        return DrawerHit::PanelBg;
    }

    let fy = row_y0 + (DRAWER_ROW_COUNT as i32) * row_h + 4;
    if y >= fy && y <= fy + 22 {
        let inner_w = dw - 20;
        let b1_w = (inner_w * 44) / 100;
        let b2_w = (inner_w * 26) / 100;
        let x1 = 10;
        let x2 = x1 + b1_w + 4;
        let x3 = x2 + b2_w + 4;
        if x >= x1 && x < x1 + b1_w {
            return DrawerHit::Random;
        }
        if x >= x2 && x < x2 + b2_w {
            return DrawerHit::Flip;
        }
        if x >= x3 && x <= dw - 10 {
            return DrawerHit::Done;
        }
    }

    DrawerHit::PanelBg
}

#[derive(Clone, Copy)]
struct DrawCtx {
    scale: f32,
    x_off_px: f32,
    y_off_px: f32,
    flip_w: f32,
}

impl DrawCtx {
    #[inline]
    fn fill(
        self,
        canvas: &mut Canvas,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        color: Rgb,
        opacity: f32,
        mut f: impl FnMut(f32, f32) -> f32,
    ) {
        canvas.raster_sdf(
            self.scale, self.x_off_px, self.y_off_px, self.flip_w,
            x0, y0, x1, y1, color, color, 0.0, opacity, &mut f,
        );
    }

    #[inline]
    fn stroke(
        self,
        canvas: &mut Canvas,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        fill: Rgb,
        stroke: Rgb,
        stroke_w: f32,
        mut f: impl FnMut(f32, f32) -> f32,
    ) {
        canvas.raster_sdf(
            self.scale, self.x_off_px, self.y_off_px, self.flip_w,
            x0, y0, x1, y1, fill, stroke, stroke_w, 1.0, &mut f,
        );
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn circle(
        self,
        canvas: &mut Canvas,
        cx: f32,
        cy: f32,
        r: f32,
        fill: Rgb,
        stroke: Rgb,
        stroke_w: f32,
        alpha: f32,
    ) {
        let p = r + 2.0;
        canvas.raster_sdf(
            self.scale, self.x_off_px, self.y_off_px, self.flip_w,
            cx - p, cy - p, cx + p, cy + p,
            fill, stroke, stroke_w, alpha,
            &mut |lx, ly| sd_circle(lx, ly, cx, cy, r),
        );
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn ellipse(
        self,
        canvas: &mut Canvas,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        cos_a: f32,
        sin_a: f32,
        fill: Rgb,
        stroke: Rgb,
        stroke_w: f32,
        alpha: f32,
    ) {
        let m = maxf(rx, ry) + 3.0;
        canvas.raster_sdf(
            self.scale, self.x_off_px, self.y_off_px, self.flip_w,
            cx - m, cy - m, cx + m, cy + m,
            fill, stroke, stroke_w, alpha,
            &mut |lx, ly| sd_rot_ellipse(lx, ly, cx, cy, rx, ry, cos_a, sin_a),
        );
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn rbox(
        self,
        canvas: &mut Canvas,
        cx: f32,
        cy: f32,
        hx: f32,
        hy: f32,
        r: f32,
        cos_a: f32,
        sin_a: f32,
        fill: Rgb,
        stroke: Rgb,
        stroke_w: f32,
        alpha: f32,
    ) {
        let pad_x = hx * absf(cos_a) + hy * absf(sin_a) + 3.0;
        let pad_y = hx * absf(sin_a) + hy * absf(cos_a) + 3.0;
        canvas.raster_sdf(
            self.scale, self.x_off_px, self.y_off_px, self.flip_w,
            cx - pad_x, cy - pad_y, cx + pad_x, cy + pad_y,
            fill, stroke, stroke_w, alpha,
            &mut |lx, ly| sd_rot_round_box(lx, ly, cx, cy, hx, hy, r, cos_a, sin_a),
        );
    }

    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn seg(
        self,
        canvas: &mut Canvas,
        ax: f32,
        ay: f32,
        bx: f32,
        by: f32,
        r: f32,
        col: Rgb,
        alpha: f32,
    ) {
        let p = r + 2.0;
        canvas.raster_sdf(
            self.scale, self.x_off_px, self.y_off_px, self.flip_w,
            minf(ax, bx) - p, minf(ay, by) - p, maxf(ax, bx) + p, maxf(ay, by) + p,
            col, col, 0.0, alpha,
            &mut |lx, ly| sd_segment(lx, ly, ax, ay, bx, by) - r,
        );
    }
}

fn pet_body_sdf(lx: f32, ly: f32, breed: u8, bounce: f32, ear_wiggle: f32) -> f32 {
    let (head_rx, head_ry) = match breed {
        BREED_PUG => (48.0, 35.5),
        BREED_HOUND => (44.5, 35.0),
        BREED_SHIBA | BREED_CORGI => (47.5, 34.5),
        _ => (46.5, 34.5),
    };
    let head = sd_rot_ellipse(
        lx, ly, 111.0, 75.0 + bounce * 0.85, head_rx + bounce * 0.65, head_ry - bounce * 0.4, DESK_COS, DESK_SIN,
    );
    let torso = sd_rot_ellipse(
        lx, ly, 110.0, 106.0 + bounce * 0.55, 54.0 + bounce * 0.5, 30.0, DESK_COS, DESK_SIN,
    );
    let mut body = smin(head, torso, 12.0);

    match breed {
        BREED_CAT => {
            let ear_l = sd_triangle(
                lx, ly,
                72.0, 57.0 + bounce * 0.7,
                77.5 - ear_wiggle * 0.6, 29.0 + bounce * 0.9 + ear_wiggle,
                98.5, 46.0 + bounce * 0.8,
            ) - 5.2;
            let ear_r = sd_triangle(
                lx, ly,
                125.0, 48.5 + bounce * 0.8,
                145.5 + ear_wiggle * 0.6, 32.5 + bounce * 0.9 - ear_wiggle,
                149.5, 60.5 + bounce * 0.7,
            ) - 5.2;
            body = smin(body, minf(ear_l, ear_r), 5.5);
        }
        BREED_SHIBA => {
            // Plumper rounded upright dog ears + fluffy Shiba cheeks
            let ear_l = sd_triangle(
                lx, ly,
                70.0, 57.0 + bounce * 0.7,
                74.0 - ear_wiggle * 0.6, 28.0 + bounce * 0.9 + ear_wiggle,
                98.0, 45.0 + bounce * 0.8,
            ) - 6.8;
            let ear_r = sd_triangle(
                lx, ly,
                124.0, 48.0 + bounce * 0.8,
                149.0 + ear_wiggle * 0.6, 31.5 + bounce * 0.9 - ear_wiggle,
                152.0, 60.5 + bounce * 0.7,
            ) - 6.8;
            let cheek_l = sd_ellipse(lx, ly, 69.0, 82.5 + bounce * 0.8, 13.0, 10.0);
            let cheek_r = sd_ellipse(lx, ly, 153.5, 86.0 + bounce * 0.8, 13.0, 10.0);
            body = smin(body, minf(ear_l, ear_r), 6.5);
            body = smin(body, minf(cheek_l, cheek_r), 6.0);
        }
        BREED_CORGI => {
            // Iconic huge tall rounded Corgi ears + plump cheeks!
            let ear_l = sd_rot_ellipse(
                lx, ly,
                75.5 - ear_wiggle * 0.7, 36.5 + bounce * 0.9 + ear_wiggle,
                13.5, 22.5, 0.92, -0.39,
            );
            let ear_r = sd_rot_ellipse(
                lx, ly,
                147.0 + ear_wiggle * 0.7, 40.0 + bounce * 0.9 - ear_wiggle,
                13.5, 22.5, 0.92, 0.39,
            );
            let cheek_l = sd_ellipse(lx, ly, 71.0, 83.0 + bounce * 0.8, 11.5, 9.5);
            let cheek_r = sd_ellipse(lx, ly, 151.5, 86.5 + bounce * 0.8, 11.5, 9.5);
            body = smin(body, minf(ear_l, ear_r), 6.0);
            body = smin(body, minf(cheek_l, cheek_r), 5.5);
        }
        _ => {
            // PUPPY / HOUND / PUG: floppy & folded ears are layered cleanly on top with crisp outlines!
        }
    }

    let clip = ly - (desk_top_y(lx) + 9.0);
    smax(body, clip, 2.5)
}

fn shade_coat(lx: f32, ly: f32, d_body: f32, cfg: CatConfig, bounce: f32) -> Rgb {
    let base = cfg.fur_rgb();
    let acc = cfg.accent_rgb();
    let s0 = seed_hash_f32(cfg.seed, 1);
    let s1 = seed_hash_f32(cfg.seed, 2);
    let s2 = seed_hash_f32(cfg.seed, 3);
    let s3 = seed_hash_f32(cfg.seed, 4);

    let mut col = match cfg.pattern {
        0 => base,
        1 => {
            let muzzle = sd_ellipse(lx, ly, 111.0, 82.0 + bounce * 0.8, 17.5, 11.5);
            let bib = sd_ellipse(lx, ly, 111.0, 102.0 + bounce * 0.6, 26.0, 21.0);
            base.mix(acc, clampf(0.5 - smin(muzzle, bib, 6.0) * 0.65, 0.0, 1.0))
        }
        2 => {
            let m1 = sd_segment(lx, ly, 103.5, 43.0 + bounce, 101.5, 55.0 + bounce) - 2.1;
            let m2 = sd_segment(lx, ly, 111.5, 42.0 + bounce, 111.0, 56.5 + bounce) - 2.3;
            let m3 = sd_segment(lx, ly, 119.5, 44.0 + bounce, 120.5, 56.0 + bounce) - 2.1;
            let cl1 = sd_segment(lx, ly, 66.0, 67.0 + bounce, 78.0, 69.5 + bounce) - 1.9;
            let cl2 = sd_segment(lx, ly, 65.0, 75.5 + bounce, 77.5, 76.5 + bounce) - 1.8;
            let cr1 = sd_segment(lx, ly, 145.0, 72.5 + bounce, 157.0, 71.0 + bounce) - 1.9;
            let cr2 = sd_segment(lx, ly, 145.0, 79.5 + bounce, 157.0, 80.5 + bounce) - 1.8;
            let d = minf(minf(minf(m1, m2), m3), minf(minf(cl1, cl2), minf(cr1, cr2)));
            base.mix(acc, clampf(0.5 - d * 0.7, 0.0, 1.0) * 0.78)
        }
        3 => {
            let ox1 = (s0 - 0.5) * 14.0;
            let oy1 = (s1 - 0.5) * 10.0;
            let ox2 = (s2 - 0.5) * 14.0;
            let oy2 = (s3 - 0.5) * 10.0;
            let p1 = sd_rot_ellipse(lx, ly, 84.0 + ox1, 50.0 + oy1 + bounce * 0.8, 25.0, 20.0, 0.92, 0.38);
            let p2 = sd_rot_ellipse(lx, ly, 142.0 + ox2, 56.0 + oy2 + bounce * 0.8, 23.0, 19.0, 0.9, -0.42);
            let p3 = sd_circle(lx, ly, 72.0 - ox2 * 0.5, 95.0 + bounce * 0.6, 17.0);
            base.mix(acc, clampf(0.5 - p1 * 0.55, 0.0, 1.0))
                .mix(Rgb::new(56, 48, 52), clampf(0.5 - minf(p2, p3) * 0.55, 0.0, 1.0))
        }
        4 => {
            let face_t = smoothstep(10.0, -10.0, sd_ellipse(lx, ly, 111.5, 76.0 + bounce * 0.85, 22.0, 15.0)) * 0.76;
            let ear_t = smoothstep(55.0, 34.0, ly - bounce) * 0.82;
            base.mix(acc, maxf(face_t, ear_t))
        }
        5 => {
            let side = if (cfg.seed & 1) == 0 { 1.0 } else { -1.0 };
            let cap_l = sd_ellipse(lx, ly, 84.0 + (s0 - 0.5) * 8.0, 48.0 + bounce * 0.8, 28.0, 22.0);
            let cap_r = sd_ellipse(lx, ly, 138.0 + (s1 - 0.5) * 8.0, 50.0 + bounce * 0.8, 28.0, 22.0);
            let flank = sd_circle(lx, ly, 110.0 + side * 42.0, 96.0 + bounce * 0.6, 22.0);
            base.mix(acc, clampf(0.5 - minf(minf(cap_l, cap_r), flank) * 0.6, 0.0, 1.0))
        }
        6 => {
            let mut d = sd_circle(lx, ly, 82.0 + s0 * 10.0, 52.0 + s1 * 8.0 + bounce * 0.7, 8.5);
            d = minf(d, sd_circle(lx, ly, 136.0 - s1 * 10.0, 54.0 + s2 * 8.0 + bounce * 0.7, 9.0));
            d = minf(d, sd_circle(lx, ly, 108.0 + (s2 - 0.5) * 14.0, 46.0 + s3 * 6.0 + bounce * 0.7, 6.5));
            d = minf(d, sd_circle(lx, ly, 70.0 + s3 * 8.0, 86.0 + s0 * 8.0 + bounce * 0.7, 9.5));
            d = minf(d, sd_circle(lx, ly, 148.0 - s0 * 8.0, 89.0 + s1 * 8.0 + bounce * 0.7, 8.5));
            d = minf(d, sd_circle(lx, ly, 118.0 + (s1 - 0.5) * 16.0, 97.0 + bounce * 0.7, 7.0));
            base.mix(acc, clampf(0.5 - d * 0.65, 0.0, 1.0) * 0.88)
        }
        _ => {
            let grad = clampf((ly - 35.0) / 80.0 + (lx - 110.0) * 0.0025, 0.0, 1.0);
            let mut c = base.mix(acc, grad * 0.85);
            let st1 = sd_sparkle(lx, ly, 88.0 + s0 * 10.0, 49.0 + bounce * 0.8, 3.8);
            let st2 = sd_sparkle(lx, ly, 128.0 - s1 * 8.0, 52.0 + bounce * 0.8, 3.2);
            let st3 = sd_sparkle(lx, ly, 110.0 + (s2 - 0.5) * 12.0, 44.0 + bounce * 0.8, 2.6);
            let sd = minf(minf(st1, st2), st3);
            if sd < 1.0 {
                c = c.mix(Rgb::new(255, 252, 232), clampf(0.5 - sd, 0.0, 1.0) * 0.75);
            }
            c
        }
    };

    let shade_t = clampf((ly - 52.0) / 72.0, 0.0, 1.0);
    if col.luma() > 50 {
        col = col.darken(shade_t * 0.065);
        let hl = sd_ellipse(lx, ly, 102.0, 50.0 + bounce * 0.8, 22.0, 8.0);
        if hl < 4.0 {
            col = col.lighten(smoothstep(4.0, -4.0, hl) * 0.14);
        }
    } else if d_body > -3.0 && ly < 92.0 {
        let rim = smoothstep(-3.0, -0.8, d_body) * smoothstep(92.0, 52.0, ly);
        col = col.lighten(rim * 0.24);
    }
    col
}

fn paw_color(cfg: CatConfig) -> Rgb {
    match cfg.pattern {
        1 | 4 => cfg.accent_rgb(),
        _ => cfg.fur_rgb(),
    }
}

/// Render 1 to 4 cats (local player + up to 3 connected multiplayer friends) + optional lobby bar & customizer!
#[allow(clippy::too_many_arguments)]
pub fn render_frame(
    canvas: &mut Canvas,
    state: &State,
    anim: &InputAnim,
    net: &NetSession,
    dpi: u32,
    now: u64,
    drawer_open: bool,
    hover_hit: DrawerHit,
) {
    canvas.clear();

    let s = effective_scale(state.cat.scale, dpi);
    let ui_s = ui_pixel_scale(dpi);
    let total_cats = net.total_cats();
    let show_top_bar = net.is_active() || net.active_toast(now).is_some();
    let (squad_w, squad_h) = squad_area_size(state.cat.scale, dpi, total_cats, state.mp_layout, show_top_bar);
    let base_x_off = ((canvas.width - squad_w) as f32 * 0.5).max(0.0);
    let top_h = if show_top_bar { TOP_BAR_H * ui_s } else { 0 };
    let (cols, _) = squad_grid_dims(total_cats, state.mp_layout);
    let step_x = if cols > 1 { MULTI_STEP_W as f32 * s } else { 0.0 };
    let step_y = BASE_H as f32 * s;
    let show_names = net.is_active();

    if show_top_bar {
        draw_lobby_bar(canvas, net, ui_s, now, hover_hit == DrawerHit::LobbyBadge);
    }

    // Slot 0: Local player
    render_single_cat(
        canvas,
        state.cat,
        anim,
        now,
        s,
        ui_s,
        base_x_off,
        top_h as f32,
        state.input_count,
        state.key_count,
        state.left_click_count,
        state.right_click_count,
        state.wheel_count,
        if show_names { Some(state.name_slice()) } else { None },
        state.cat.counter_mode,
    );

    // Slots 1..=3: Remote connected friends!
    let mut cell_idx = 1i32;
    let mut i = 0usize;
    while i < MAX_REMOTE_PEERS {
        if net.peers[i].active {
            let p = &net.peers[i];
            let col = cell_idx % cols;
            let row = cell_idx / cols;
            let ox = base_x_off + (col as f32) * step_x;
            let oy = top_h as f32 + (row as f32) * step_y;
            let mut pcat = p.cat;
            pcat.scale = state.cat.scale;
            render_single_cat(
                canvas,
                pcat,
                &p.anim,
                now,
                s,
                ui_s,
                ox,
                oy,
                p.input_count,
                0,
                0,
                0,
                0,
                Some(p.name_slice()),
                0,
            );
            cell_idx += 1;
        }
        i += 1;
    }

    if drawer_open {
        draw_customizer_drawer(canvas, state, squad_h, ui_s, hover_hit);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_single_cat(
    canvas: &mut Canvas,
    cfg: CatConfig,
    anim: &InputAnim,
    now: u64,
    s: f32,
    ui_s: i32,
    x_off_px: f32,
    y_off_px: f32,
    input_count: u64,
    key_count: u32,
    left_clicks: u32,
    right_clicks: u32,
    wheel_clicks: u32,
    name_tag: Option<&[u8]>,
    counter_mode: u8,
) {
    let ctx = DrawCtx {
        scale: s,
        x_off_px,
        y_off_px,
        flip_w: if cfg.flipped() { BASE_W as f32 } else { 0.0 },
    };

    let bounce = anim.bounce_offset();
    let ear_wiggle = if anim.left_impact_ms > 0 && anim.right_impact_ms == 0 {
        -1.8 * (anim.left_impact_ms as f32 / 150.0)
    } else if anim.right_impact_ms > 0 && anim.left_impact_ms == 0 {
        1.8 * (anim.right_impact_ms as f32 / 150.0)
    } else {
        0.0
    };
    let outline = cfg.outline_rgb();
    let dark_fur = cfg.fur_rgb().luma() < 55;

    // 1. Desk drop shadow
    ctx.rbox(canvas, 110.0, 129.0, 92.0, 9.0, 7.0, DESK_COS, DESK_SIN, Rgb::new(12, 14, 22), Rgb::new(12, 14, 22), 0.0, 0.22);

    // 2. Pet Head + Ears + Torso with procedural coat pattern
    let breed = cfg.breed();
    {
        let px0 = maxf(floorf(36.0 * s + x_off_px), 0.0) as i32;
        let py0 = maxf(floorf(8.0 * s + y_off_px), 0.0) as i32;
        let px1 = minf(floorf(186.0 * s + x_off_px) + 1.0, canvas.width as f32) as i32;
        let py1 = minf(floorf(130.0 * s + y_off_px) + 1.0, canvas.height as f32) as i32;
        let inv_s = 1.0 / s;
        let aa = inv_s * 1.1;
        let stroke_w = 2.7;

        let mut py = py0;
        while py < py1 {
            let ly = (py as f32 + 0.5 - y_off_px) * inv_s;
            let mut px = px0;
            while px < px1 {
                let mut lx = (px as f32 + 0.5 - x_off_px) * inv_s;
                if ctx.flip_w > 0.0 {
                    lx = ctx.flip_w - lx;
                }
                let d = pet_body_sdf(lx, ly, breed, bounce, ear_wiggle);
                let outer = d - stroke_w;
                if outer < aa + if dark_fur { 1.4 } else { 0.0 } {
                    if dark_fur && outer > -aa {
                        let halo = clampf(1.0 - (outer + aa) / (1.8 + aa), 0.0, 1.0) * 0.22;
                        if halo > 0.005 {
                            canvas.blend_px(px, py, Rgb::new(200, 215, 245), halo);
                        }
                    }
                    if outer < aa {
                        let outer_cov = clampf(0.5 - outer / aa, 0.0, 1.0);
                        let inner_cov = clampf(0.5 - d / aa, 0.0, 1.0);
                        let col = if inner_cov > 0.002 {
                            outline.mix(shade_coat(lx, ly, d, cfg, bounce), inner_cov)
                        } else {
                            outline
                        };
                        canvas.blend_px(px, py, col, outer_cov);
                    }
                }
                px += 1;
            }
            py += 1;
        }
    }

    // 3. Breed-specific Ears (upright inner ears OR crisp outlined floppy/folded dog ears!)
    let inner_ear = cfg.inner_ear_rgb();
    let floppy_ear_col = match cfg.pattern {
        3 | 4 | 5 | 6 => cfg.accent_rgb(),
        _ => {
            if dark_fur {
                cfg.fur_rgb().lighten(0.08)
            } else {
                cfg.fur_rgb().darken(0.18)
            }
        }
    };
    match breed {
        BREED_CAT | BREED_SHIBA => {
            ctx.fill(canvas, 68.0, 26.0, 154.0, 65.0, inner_ear, 0.92, |lx, ly| {
                let il = sd_triangle(
                    lx, ly, 77.5, 51.5 + bounce * 0.75, 80.5 - ear_wiggle * 0.4, 35.5 + bounce * 0.9 + ear_wiggle, 92.0, 45.5 + bounce * 0.8,
                ) - 2.2;
                let ir = sd_triangle(
                    lx, ly, 129.5, 48.0 + bounce * 0.8, 141.5 + ear_wiggle * 0.4, 38.5 + bounce * 0.9 - ear_wiggle, 144.0, 54.5 + bounce * 0.75,
                ) - 2.2;
                minf(il, ir)
            });
        }
        BREED_CORGI => {
            ctx.ellipse(canvas, 76.5 - ear_wiggle * 0.6, 39.0 + bounce * 0.9 + ear_wiggle, 7.2, 14.5, 0.92, -0.39, inner_ear, inner_ear, 0.0, 0.90);
            ctx.ellipse(canvas, 146.0 + ear_wiggle * 0.6, 42.5 + bounce * 0.9 - ear_wiggle, 7.2, 14.5, 0.92, 0.39, inner_ear, inner_ear, 0.0, 0.90);
        }
        BREED_PUPPY => {
            // Soft floppy Golden / Labrador / Dalmatian ears that bounce when slapping!
            ctx.ellipse(canvas, 62.5 - ear_wiggle * 0.9, 68.5 + bounce * 0.8 + ear_wiggle * 1.3, 13.5, 22.0, 0.94, 0.34, floppy_ear_col, outline, 2.6, 1.0);
            ctx.ellipse(canvas, 159.5 + ear_wiggle * 0.9, 72.0 + bounce * 0.8 - ear_wiggle * 1.3, 13.5, 22.0, 0.94, -0.34, floppy_ear_col, outline, 2.6, 1.0);
        }
        BREED_HOUND => {
            // Extra-long velvety droopy Beagle / Spaniel hound ears!
            ctx.ellipse(canvas, 59.5 - ear_wiggle * 1.0, 79.0 + bounce * 0.8 + ear_wiggle * 1.6, 14.2, 28.0, 0.97, 0.24, floppy_ear_col, outline, 2.6, 1.0);
            ctx.ellipse(canvas, 162.5 + ear_wiggle * 1.0, 82.0 + bounce * 0.8 - ear_wiggle * 1.6, 14.2, 28.0, 0.97, -0.24, floppy_ear_col, outline, 2.6, 1.0);
        }
        BREED_PUG => {
            // Classic folded-down triangular dark pug ears + cute forehead wrinkle!
            let pug_ear = if dark_fur { cfg.fur_rgb().lighten(0.1) } else { Rgb::new(50, 42, 44) };
            ctx.stroke(canvas, 50.0, 36.0, 172.0, 74.0, pug_ear, outline, 2.5, |lx, ly| {
                let l = sd_triangle(
                    lx, ly,
                    70.0 - ear_wiggle * 0.4, 44.0 + bounce * 0.8 + ear_wiggle * 0.6,
                    88.0, 44.5 + bounce * 0.85,
                    59.0 - ear_wiggle * 0.7, 65.5 + bounce * 0.8 + ear_wiggle,
                ) - 3.6;
                let r = sd_triangle(
                    lx, ly,
                    152.0 + ear_wiggle * 0.4, 47.0 + bounce * 0.8 - ear_wiggle * 0.6,
                    134.0, 47.0 + bounce * 0.85,
                    163.0 + ear_wiggle * 0.7, 68.5 + bounce * 0.8 - ear_wiggle,
                ) - 3.6;
                minf(l, r)
            });
            // Cute pug forehead wrinkle
            let wr_col = if dark_fur { Rgb::new(90, 96, 116) } else { outline };
            ctx.fill(canvas, 98.0, 50.0, 125.0, 62.0, wr_col, 0.55, |lx, ly| {
                sd_quad_curve(lx, ly, 102.0, 57.0 + bounce * 0.9, 111.0, 53.5 + bounce * 0.9, 120.5, 58.0 + bounce * 0.9) - 1.1
            });
        }
        _ => {}
    }

    // 3b. Dog Snout / Muzzle cushion (before eyes & mouth!)
    if cfg.is_dog() {
        if breed == BREED_PUG {
            let mask_col = if dark_fur { cfg.fur_rgb().darken(0.25) } else { Rgb::new(56, 48, 50) };
            ctx.ellipse(canvas, 111.0, 81.5 + bounce * 0.88, 22.0, 14.0, DESK_COS, DESK_SIN, mask_col, mask_col, 0.0, 0.82);
        } else {
            let snout_col = if dark_fur {
                cfg.accent_rgb().mix(cfg.fur_rgb(), 0.35)
            } else {
                cfg.fur_rgb().mix(Rgb::new(255, 250, 240), 0.62)
            };
            let srx = if breed == BREED_SHIBA || breed == BREED_CORGI { 23.0 } else { 19.5 };
            ctx.ellipse(canvas, 111.0, 82.0 + bounce * 0.88, srx, 12.5, DESK_COS, DESK_SIN, snout_col, snout_col, 0.0, 0.86);
        }
    }

    // 4. Cheek Blush
    if let Some(blush_col) = cfg.blush_rgb() {
        let ba = if anim.is_excited() { 0.65 } else { 0.42 };
        ctx.ellipse(canvas, 75.5, 77.5 + bounce * 0.85, 8.0, 4.4, 1.0, 0.0, blush_col, blush_col, 0.0, ba);
        ctx.ellipse(canvas, 146.5, 81.0 + bounce * 0.85, 8.0, 4.4, 1.0, 0.0, blush_col, blush_col, 0.0, ba);
    }

    // 5. Eyes
    let eye_look_x = if cfg.flipped() { -anim.eye_x } else { anim.eye_x };
    let eye_look_y = anim.eye_y;
    let ex_l = 90.0 + eye_look_x * 2.0;
    let ey_l = 69.0 + bounce * 0.9 + eye_look_y * 1.4;
    let ex_r = 132.0 + eye_look_x * 2.0;
    let ey_r = 72.5 + bounce * 0.9 + eye_look_y * 1.4;
    draw_eyes(canvas, ctx, cfg, anim, now, ex_l, ey_l, ex_r, ey_r, eye_look_x, eye_look_y);

    // 6. Nose & Mouth
    draw_mouth(canvas, ctx, cfg, anim, bounce, outline);

    // 7. Cat Whiskers OR Cute Dog Eyebrow Dots!
    if cfg.whiskers() {
        let b = bounce * 0.8;
        if cfg.is_dog() {
            // Expressive Shiba / Puppy eyebrow dots above the eyes!
            let brow_col = if cfg.fur_rgb().luma() < 140 {
                Rgb::new(248, 232, 204)
            } else {
                cfg.fur_rgb().darken(0.32)
            };
            ctx.ellipse(canvas, 89.5, 56.5 + b, 4.4, 2.4, 0.98, -0.18, brow_col, brow_col, 0.0, 0.92);
            ctx.ellipse(canvas, 132.5, 59.5 + b, 4.4, 2.4, 0.98, 0.18, brow_col, brow_col, 0.0, 0.92);
        } else {
            let wcol = if dark_fur { Rgb::new(175, 184, 210) } else { outline };
            ctx.seg(canvas, 54.0, 72.5 + b, 68.0, 74.5 + b, 1.1, wcol, 0.88);
            ctx.seg(canvas, 52.0, 81.5 + b, 67.5, 80.5 + b, 1.1, wcol, 0.88);
            ctx.seg(canvas, 154.0, 78.5 + b, 169.0, 77.5 + b, 1.1, wcol, 0.88);
            ctx.seg(canvas, 154.0, 84.5 + b, 168.5, 87.5 + b, 1.1, wcol, 0.88);
        }
    }

    // 8. Collar / Glasses / Hat / Desk / Paws
    draw_collar(canvas, ctx, cfg, bounce, outline);
    draw_glasses(canvas, ctx, cfg, ex_l, ey_l, ex_r, ey_r, outline);
    draw_hat(canvas, ctx, cfg, bounce, ear_wiggle, outline);
    draw_desk_and_prop(canvas, ctx, cfg, anim, outline);
    draw_paws(canvas, ctx, cfg, anim, bounce, outline);

    // 9. Excited Combo Sparkles
    if anim.is_excited() {
        let pulse = 0.65 + 0.35 * sinf((anim.combo_energy as f32) * 0.08);
        ctx.fill(canvas, 36.0, 20.0, 188.0, 64.0, Rgb::new(255, 218, 76), pulse, |lx, ly| {
            minf(sd_sparkle(lx, ly, 52.0, 42.0 - bounce, 5.5), sd_sparkle(lx, ly, 170.0, 46.0 - bounce, 4.8))
        });
    }

    // 10. Counter (+ optional Name Tag in multiplayer!)
    if counter_mode != 2 || name_tag.is_some() {
        draw_counter_pill(
            canvas,
            s,
            ui_s,
            x_off_px,
            y_off_px,
            input_count,
            key_count,
            left_clicks,
            right_clicks,
            wheel_clicks,
            anim,
            counter_mode,
            name_tag,
        );
    }
}

fn draw_lobby_bar(canvas: &mut Canvas, net: &NetSession, ui_s: i32, now: u64, hovered: bool) {
    let mut buf = [0u8; 40];
    let text: &[u8] = if let Some(toast) = net.active_toast(now) {
        toast
    } else {
        let mut p = 0usize;
        match net.mode {
            NetMode::Hosting => {
                push_bytes(b"HOST ", &mut buf, &mut p);
                push_u64(net.total_cats() as u64, &mut buf, &mut p);
                push_bytes(b"/4 ", &mut buf, &mut p);
                if net.upnp_ok {
                    push_bytes(b"UPNP", &mut buf, &mut p);
                } else if net.has_ext_ip {
                    push_bytes(b"EXT", &mut buf, &mut p);
                } else {
                    push_bytes(b"LAN/VPN", &mut buf, &mut p);
                }
            }
            NetMode::Joining => push_bytes(b"JOINING LOBBY...", &mut buf, &mut p),
            NetMode::Joined => {
                push_bytes(b"LOBBY ", &mut buf, &mut p);
                push_u64(net.total_cats() as u64, &mut buf, &mut p);
                push_bytes(b"/4", &mut buf, &mut p);
            }
            NetMode::Solo => {}
        }
        &buf[..p]
    };

    if text.is_empty() {
        return;
    }

    let ui = DrawCtx { scale: 1.0, x_off_px: 0.0, y_off_px: 0.0, flip_w: 0.0 };
    let tw = text_width(text, ui_s);
    let pill_w = (tw + 26 * ui_s).max(86 * ui_s);
    let cx = canvas.width / 2;
    let cy = 9 * ui_s;
    let bg = if hovered { Rgb::new(36, 42, 62) } else { Rgb::new(22, 24, 34) };
    let border = if net.mode == NetMode::Joining {
        Rgb::new(236, 178, 72)
    } else {
        Rgb::new(82, 162, 146)
    };
    let hy = 7.5 * ui_s as f32;
    ui.rbox(canvas, cx as f32, cy as f32, pill_w as f32 * 0.5, hy, hy, 1.0, 0.0, bg, border, 1.1 * ui_s as f32, 0.96);

    let dot_col = match net.mode {
        NetMode::Hosting | NetMode::Joined => Rgb::new(86, 244, 166),
        NetMode::Joining => Rgb::new(250, 198, 72),
        NetMode::Solo => Rgb::new(140, 192, 255),
    };
    let dot_x = cx - pill_w / 2 + 9 * ui_s;
    ui.circle(canvas, dot_x as f32, cy as f32, 2.3 * ui_s as f32, dot_col, dot_col, 0.0, 1.0);
    draw_text(canvas, dot_x + 7 * ui_s, cy - (7 * ui_s) / 2, text, ui_s, Rgb::new(236, 244, 255), 1.0);
}

#[allow(clippy::too_many_arguments)]
fn draw_eyes(
    canvas: &mut Canvas,
    ctx: DrawCtx,
    cfg: CatConfig,
    anim: &InputAnim,
    now: u64,
    ex_l: f32,
    ey_l: f32,
    ex_r: f32,
    ey_r: f32,
    look_x: f32,
    look_y: f32,
) {
    let dark_fur = cfg.fur_rgb().luma() < 55;
    let eye_col = cfg.eye_rgb();
    let rim = cfg.outline_rgb();
    let lid_col = if dark_fur { Rgb::new(210, 220, 240) } else { rim };
    let white = Rgb::new(255, 255, 255);

    if anim.is_blinking() || anim.is_sleepy(now) {
        ctx.fill(canvas, 78.0, 60.0, 146.0, 84.0, lid_col, 1.0, |lx, ly| {
            let dl = sd_quad_curve(lx, ly, ex_l - 5.8, ey_l + 0.5, ex_l, ey_l + 3.2, ex_l + 5.8, ey_l + 0.8) - 1.5;
            let dr = sd_quad_curve(lx, ly, ex_r - 5.8, ey_r + 0.5, ex_r, ey_r + 3.2, ex_r + 5.8, ey_r + 0.8) - 1.5;
            minf(dl, dr)
        });
        return;
    }

    let pair = [(ex_l, ey_l), (ex_r, ey_r)];
    match cfg.eye_style {
        0 => {
            let col = if dark_fur && cfg.eye_color == 0 { Rgb::new(240, 246, 255) } else { eye_col };
            for (ex, ey) in pair {
                ctx.circle(canvas, ex, ey, 5.2, col, col, 0.0, 1.0);
                ctx.circle(canvas, ex - 1.8, ey - 1.8, 1.7, white, white, 0.0, 0.96);
            }
        }
        1 => {
            let px_off = look_x * 1.1;
            let py_off = look_y * 0.9;
            let pup = Rgb::new(22, 18, 28);
            for (ex, ey) in pair {
                ctx.ellipse(canvas, ex, ey, 5.8, 6.4, 1.0, 0.0, eye_col, rim, 1.4, 1.0);
                ctx.ellipse(canvas, ex + px_off, ey + py_off, 2.9, 3.5, 1.0, 0.0, pup, pup, 0.0, 0.95);
                ctx.circle(canvas, ex - 2.0, ey - 2.2, 1.9, white, white, 0.0, 0.98);
                ctx.circle(canvas, ex + 1.8, ey + 2.2, 1.0, white, white, 0.0, 0.98);
            }
        }
        2 => {
            ctx.fill(canvas, 78.0, 58.0, 146.0, 84.0, lid_col, 1.0, |lx, ly| {
                let dl = sd_quad_curve(lx, ly, ex_l - 6.0, ey_l + 2.0, ex_l, ey_l - 4.8, ex_l + 6.0, ey_l + 2.2) - 1.7;
                let dr = sd_quad_curve(lx, ly, ex_r - 6.0, ey_r + 2.0, ex_r, ey_r - 4.8, ex_r + 6.0, ey_r + 2.2) - 1.7;
                minf(dl, dr)
            });
        }
        3 => {
            ctx.fill(canvas, 78.0, 58.0, 146.0, 86.0, eye_col, 1.0, |lx, ly| {
                let l = smax(sd_circle(lx, ly, ex_l, ey_l, 5.4), (ey_l - 0.8) - ly, 0.4);
                let r = smax(sd_circle(lx, ly, ex_r, ey_r, 5.4), (ey_r - 0.8) - ly, 0.4);
                minf(l, r)
            });
            for (ex, ey) in pair {
                ctx.seg(canvas, ex - 6.2, ey - 1.0, ex + 6.2, ey - 0.4, 1.4, lid_col, 1.0);
            }
        }
        4 => {
            for (ex, ey) in pair {
                ctx.circle(canvas, ex, ey, 6.2, eye_col, rim, 1.3, 1.0);
            }
            ctx.fill(canvas, 78.0, 58.0, 146.0, 86.0, Rgb::new(255, 255, 240), 0.98, |lx, ly| {
                minf(sd_sparkle(lx, ly, ex_l, ey_l, 4.4), sd_sparkle(lx, ly, ex_r, ey_r, 4.4))
            });
        }
        _ => {
            let px_off = look_x * 1.8;
            let py_off = look_y * 1.4;
            for (ex, ey) in pair {
                ctx.circle(canvas, ex, ey, 7.0, white, rim, 1.5, 1.0);
                ctx.circle(canvas, ex + px_off, ey + py_off, 4.2, eye_col, eye_col, 0.0, 1.0);
                ctx.circle(canvas, ex + px_off - 1.5, ey + py_off - 1.6, 1.5, white, white, 0.0, 0.98);
            }
        }
    }
}

fn draw_mouth(
    canvas: &mut Canvas,
    ctx: DrawCtx,
    cfg: CatConfig,
    anim: &InputAnim,
    bounce: f32,
    outline: Rgb,
) {
    let dark_fur = cfg.fur_rgb().luma() < 55;
    let is_pug = cfg.breed() == BREED_PUG;
    let line_col = if dark_fur || is_pug {
        Rgb::new(236, 240, 248)
    } else {
        outline
    };
    let nx = 111.0;
    let ny = 75.5 + bounce * 0.9;

    if cfg.is_dog() {
        // Big glossy button dog nose + wet shine!
        let nose_col = if dark_fur {
            Rgb::new(66, 60, 70)
        } else {
            Rgb::new(34, 28, 30)
        };
        let nrx = if is_pug { 7.2 } else { 6.2 };
        let nry = if is_pug { 4.4 } else { 4.1 };
        ctx.ellipse(canvas, nx, ny + 0.5, nrx, nry, DESK_COS, DESK_SIN, nose_col, outline, 0.9, 1.0);
        ctx.ellipse(canvas, nx - 2.1, ny - 0.8, 2.0, 1.1, 0.96, -0.25, Rgb::new(255, 255, 255), Rgb::new(255, 255, 255), 0.0, 0.65);

        // Short vertical philtrum line under nose
        ctx.seg(canvas, nx, ny + 4.3, nx, ny + 7.2, 1.05, line_col, 0.95);

        let excited = anim.is_excited() || (anim.left_paw_down() && anim.right_paw_down());
        if excited || cfg.mouth_style == 2 {
            // Happy dog tongue sticking out!
            let tw = if excited { 5.4 } else { 4.4 };
            let th = if excited { 6.8 } else { 5.8 };
            ctx.ellipse(canvas, nx + 0.4, ny + 10.6, tw, th, 1.0, 0.0, Rgb::new(255, 126, 152), outline, 1.25, 1.0);
            ctx.seg(canvas, nx + 0.4, ny + 7.6, nx + 0.4, ny + 13.0, 0.85, Rgb::new(212, 86, 114), 0.75);
        }

        match cfg.mouth_style {
            1 => {
                ctx.fill(canvas, 96.0, 76.0, 127.0, 95.0, line_col, 1.0, |lx, ly| {
                    sd_quad_curve(lx, ly, nx - 8.5, ny + 7.4, nx + 1.0, ny + 10.6, nx + 10.5, ny + 4.8) - 1.35
                });
            }
            3 if !excited => {
                ctx.ellipse(canvas, nx, ny + 9.2, 4.0, 4.4, 1.0, 0.0, Rgb::new(240, 118, 142), line_col, 1.25, 1.0);
            }
            _ => {
                // Classic joyful dog jowl smile
                ctx.fill(canvas, 94.0, 76.0, 128.0, 96.0, line_col, 1.0, |lx, ly| {
                    let l = sd_quad_curve(lx, ly, nx - 9.8, ny + 6.4, nx - 4.8, ny + 11.0, nx, ny + 6.8) - 1.3;
                    let r = sd_quad_curve(lx, ly, nx, ny + 6.8, nx + 5.0, ny + 11.4, nx + 9.8, ny + 7.0) - 1.3;
                    minf(l, r)
                });
            }
        }
        return;
    }

    if cfg.mouth_style != 4 {
        ctx.fill(canvas, 104.0, 70.0, 118.0, 83.0, Rgb::new(246, 142, 162), 1.0, |lx, ly| {
            sd_triangle(lx, ly, nx - 3.2, ny - 1.3, nx + 3.2, ny - 1.0, nx, ny + 2.2) - 0.8
        });
    }

    if anim.is_excited() || (anim.left_paw_down() && anim.right_paw_down()) {
        ctx.stroke(canvas, 100.0, 75.0, 122.0, 92.0, Rgb::new(242, 114, 138), line_col, 1.4, |lx, ly| {
            smax(sd_ellipse(lx, ly, nx, ny + 5.2, 6.2, 5.2), (ny + 3.0) - ly, 0.5)
        });
        return;
    }

    match cfg.mouth_style {
        0 | 4 => {
            ctx.fill(canvas, 98.0, 74.0, 124.0, 90.0, line_col, 1.0, |lx, ly| {
                let l = sd_quad_curve(lx, ly, nx - 7.5, ny + 3.2, nx - 3.5, ny + 7.2, nx, ny + 3.2) - 1.25;
                let r = sd_quad_curve(lx, ly, nx, ny + 3.2, nx + 3.8, ny + 7.5, nx + 7.5, ny + 3.8) - 1.25;
                minf(l, r)
            });
        }
        1 => {
            ctx.fill(canvas, 98.0, 74.0, 125.0, 90.0, line_col, 1.0, |lx, ly| {
                sd_quad_curve(lx, ly, nx - 6.5, ny + 4.8, nx + 1.0, ny + 6.8, nx + 8.5, ny + 1.8) - 1.35
            });
        }
        2 => {
            ctx.ellipse(canvas, nx + 0.5, ny + 7.2, 3.6, 4.4, 1.0, 0.0, Rgb::new(255, 136, 160), line_col, 1.2, 1.0);
            ctx.fill(canvas, 98.0, 74.0, 124.0, 90.0, line_col, 1.0, |lx, ly| {
                let l = sd_quad_curve(lx, ly, nx - 7.2, ny + 3.2, nx - 3.5, ny + 6.8, nx, ny + 3.2) - 1.25;
                let r = sd_quad_curve(lx, ly, nx, ny + 3.2, nx + 3.8, ny + 7.0, nx + 7.2, ny + 3.6) - 1.25;
                minf(l, r)
            });
        }
        _ => {
            ctx.ellipse(canvas, nx, ny + 5.8, 3.6, 4.2, 1.0, 0.0, Rgb::new(240, 118, 142), line_col, 1.3, 1.0);
        }
    }
}

fn draw_collar(canvas: &mut Canvas, ctx: DrawCtx, cfg: CatConfig, bounce: f32, outline: Rgb) {
    if cfg.collar == 0 {
        return;
    }
    let y0 = 96.5 + bounce * 0.7;
    let col_main = match cfg.collar {
        1 => Rgb::new(224, 64, 78),
        2 => if cfg.fur_rgb().luma() < 80 { Rgb::new(224, 68, 92) } else { Rgb::new(56, 72, 118) },
        3 => Rgb::new(218, 84, 96),
        _ => Rgb::new(72, 152, 226),
    };

    match cfg.collar {
        1 => {
            ctx.stroke(canvas, 72.0, 88.0, 150.0, 112.0, col_main, outline, 1.5, |lx, ly| {
                sd_quad_curve(lx, ly, 78.0, y0 - 2.0, 111.0, y0 + 5.5, 144.0, y0 + 1.0) - 3.0
            });
            ctx.circle(canvas, 111.0, y0 + 5.5, 4.6, Rgb::new(250, 206, 64), outline, 1.4, 1.0);
            ctx.circle(canvas, 111.0, y0 + 7.2, 1.2, outline, outline, 0.0, 0.9);
        }
        2 => {
            ctx.stroke(canvas, 92.0, 86.0, 130.0, 112.0, col_main, outline, 1.5, |lx, ly| {
                let wl = sd_triangle(lx, ly, 111.0, y0 + 1.5, 97.0, y0 - 4.5, 97.0, y0 + 6.5) - 1.5;
                let wr = sd_triangle(lx, ly, 111.0, y0 + 1.5, 125.0, y0 - 3.5, 125.0, y0 + 7.5) - 1.5;
                minf(wl, wr)
            });
            ctx.circle(canvas, 111.0, y0 + 1.5, 3.0, col_main.lighten(0.16), outline, 1.3, 1.0);
        }
        3 => {
            ctx.stroke(canvas, 68.0, 86.0, 154.0, 118.0, col_main, outline, 1.6, |lx, ly| {
                let wrap = sd_quad_curve(lx, ly, 75.0, y0 - 1.5, 111.0, y0 + 6.0, 147.0, y0 + 1.5) - 5.2;
                let tail = sd_rot_round_box(lx, ly, 127.0, y0 + 9.0, 6.2, 8.5, 2.5, 0.96, -0.25);
                smin(wrap, tail, 2.0)
            });
            let stripe = Rgb::new(252, 240, 214);
            ctx.seg(canvas, 92.0, y0 - 2.0, 90.0, y0 + 7.0, 1.5, stripe, 0.85);
            ctx.seg(canvas, 114.0, y0 + 1.0, 113.0, y0 + 9.5, 1.5, stripe, 0.85);
        }
        _ => {
            ctx.stroke(canvas, 76.0, 88.0, 146.0, 118.0, col_main, outline, 1.5, |lx, ly| {
                sd_triangle(lx, ly, 83.0, y0 - 1.5, 139.0, y0 + 2.0, 111.0, y0 + 14.5) - 2.2
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_glasses(
    canvas: &mut Canvas,
    ctx: DrawCtx,
    cfg: CatConfig,
    ex_l: f32,
    ey_l: f32,
    ex_r: f32,
    ey_r: f32,
    outline: Rgb,
) {
    if cfg.glasses == 0 {
        return;
    }
    match cfg.glasses {
        1 => {
            let tint = Rgb::new(210, 242, 255);
            ctx.circle(canvas, ex_l, ey_l, 10.5, tint, tint, 0.0, 0.25);
            ctx.circle(canvas, ex_r, ey_r, 10.5, tint, tint, 0.0, 0.25);
            ctx.fill(canvas, 70.0, 52.0, 152.0, 92.0, Rgb::new(52, 46, 56), 1.0, |lx, ly| {
                let rl = absf(sd_circle(lx, ly, ex_l, ey_l, 10.6)) - 1.3;
                let rr = absf(sd_circle(lx, ly, ex_r, ey_r, 10.6)) - 1.3;
                let br = sd_segment(lx, ly, ex_l + 10.2, ey_l, ex_r - 10.2, ey_r) - 1.25;
                minf(minf(rl, rr), br)
            });
        }
        2 => {
            let lens = Rgb::new(24, 26, 36);
            let frame = Rgb::new(14, 15, 22);
            ctx.seg(canvas, ex_l + 10.0, ey_l - 2.0, ex_r - 10.0, ey_r - 2.0, 2.2, frame, 1.0);
            ctx.rbox(canvas, ex_l, ey_l + 0.5, 11.8, 7.2, 2.6, DESK_COS, DESK_SIN, lens, frame, 1.5, 1.0);
            ctx.rbox(canvas, ex_r, ey_r + 0.5, 11.8, 7.2, 2.6, DESK_COS, DESK_SIN, lens, frame, 1.5, 1.0);
            let white = Rgb::new(255, 255, 255);
            ctx.seg(canvas, ex_l - 6.0, ey_l + 3.5, ex_l - 1.0, ey_l - 3.5, 1.2, white, 0.78);
            ctx.seg(canvas, ex_r - 6.0, ey_r + 3.5, ex_r - 1.0, ey_r - 3.5, 1.2, white, 0.78);
        }
        3 => {
            ctx.stroke(canvas, 70.0, 54.0, 152.0, 94.0, Rgb::new(242, 88, 148), Rgb::new(255, 228, 240), 1.5, |lx, ly| {
                let hl = sd_heart(lx, ly, ex_l, ey_l + 2.2, 12.0);
                let hr = sd_heart(lx, ly, ex_r, ey_r + 2.2, 12.0);
                let br = sd_segment(lx, ly, ex_l + 8.5, ey_l + 0.4, ex_r - 8.5, ey_r + 0.4) - 1.1;
                minf(minf(hl, hr), br)
            });
        }
        _ => {
            let tint = Rgb::new(220, 246, 255);
            ctx.circle(canvas, ex_r, ey_r, 10.6, tint, tint, 0.0, 0.25);
            ctx.stroke(canvas, 116.0, 56.0, 156.0, 104.0, Rgb::new(242, 198, 66), outline, 0.7, |lx, ly| {
                let ring = absf(sd_circle(lx, ly, ex_r, ey_r, 10.8)) - 1.3;
                let chain = sd_quad_curve(lx, ly, ex_r + 10.5, ey_r + 2.0, ex_r + 14.0, ey_r + 16.0, ex_r + 8.0, ey_r + 25.0) - 0.85;
                minf(ring, chain)
            });
        }
    }
}

fn draw_hat(
    canvas: &mut Canvas,
    ctx: DrawCtx,
    cfg: CatConfig,
    bounce: f32,
    ear_wiggle: f32,
    outline: Rgb,
) {
    if cfg.hat == 0 {
        return;
    }
    let hy = bounce * 0.9;
    let hat_col = {
        let a = cfg.accent_rgb();
        if a.luma() > 235 { Rgb::new(224, 88, 102) } else { a }
    };

    match cfg.hat {
        1 => {
            ctx.stroke(canvas, 80.0, 12.0, 144.0, 54.0, hat_col, outline, 2.0, |lx, ly| {
                let dome = smax(
                    sd_rot_ellipse(lx, ly, 111.5, 41.0 + hy, 22.0, 17.0, DESK_COS, DESK_SIN),
                    ly - (44.0 + hy + (lx - 111.0) * 0.09),
                    1.2,
                );
                minf(dome, sd_circle(lx, ly, 112.5, 21.5 + hy, 5.5))
            });
            ctx.rbox(canvas, 111.5, 42.5 + hy, 23.5, 4.6, 3.2, DESK_COS, DESK_SIN, hat_col.darken(0.16), outline, 1.8, 1.0);
        }
        2 => {
            ctx.stroke(canvas, 84.0, 14.0, 140.0, 50.0, Rgb::new(252, 206, 62), outline, 2.0, |lx, ly| {
                let base = sd_rot_round_box(lx, ly, 111.5, 38.0 + hy, 15.0, 5.0, 2.0, DESK_COS, DESK_SIN);
                let p1 = sd_triangle(lx, ly, 97.0, 38.0 + hy, 95.0, 22.0 + hy, 106.0, 35.0 + hy) - 1.2;
                let p2 = sd_triangle(lx, ly, 104.5, 36.0 + hy, 112.0, 19.5 + hy, 119.0, 37.0 + hy) - 1.2;
                let p3 = sd_triangle(lx, ly, 117.5, 37.0 + hy, 128.5, 24.0 + hy, 125.5, 40.0 + hy) - 1.2;
                minf(minf(base, p1), minf(p2, p3))
            });
            let ruby = Rgb::new(232, 54, 86);
            ctx.circle(canvas, 111.5, 37.5 + hy, 2.7, ruby, ruby, 0.0, 1.0);
        }
        3 => {
            let band = Rgb::new(48, 52, 66);
            ctx.stroke(canvas, 50.0, 16.0, 172.0, 86.0, band, outline, 1.8, |lx, ly| {
                sd_quad_curve(lx, ly, 62.0, 68.0 + hy, 111.0, 12.0 + hy, 160.0, 74.0 + hy) - 3.0
            });
            ctx.rbox(canvas, 60.0, 71.0 + hy, 6.8, 12.5, 5.0, 0.99, -0.1, band, outline, 2.0, 1.0);
            ctx.rbox(canvas, 162.5, 76.5 + hy, 6.8, 12.5, 5.0, 0.99, 0.1, band, outline, 2.0, 1.0);
            let glow = cfg.eye_rgb();
            ctx.ellipse(canvas, 58.2, 71.0 + hy, 2.6, 6.8, 1.0, 0.0, glow, glow, 0.0, 0.95);
            ctx.ellipse(canvas, 164.2, 76.5 + hy, 2.6, 6.8, 1.0, 0.0, glow, glow, 0.0, 0.95);
        }
        4 => {
            let sway = ear_wiggle * 0.9;
            ctx.stroke(canvas, 92.0, 12.0, 134.0, 48.0, Rgb::new(62, 152, 66), outline, 1.3, |lx, ly| {
                sd_quad_curve(lx, ly, 111.5, 42.5 + hy, 111.0 + sway * 0.4, 32.0 + hy, 112.0 + sway, 24.0 + hy) - 1.5
            });
            let leaf = Rgb::new(98, 206, 92);
            ctx.ellipse(canvas, 103.5 + sway, 22.0 + hy, 8.2, 4.2, 0.86, 0.5, leaf, outline, 1.6, 1.0);
            ctx.ellipse(canvas, 120.0 + sway, 23.0 + hy, 8.2, 4.2, 0.86, -0.5, leaf, outline, 1.6, 1.0);
        }
        5 => {
            let dark = Rgb::new(40, 42, 52);
            ctx.rbox(canvas, 112.0, 26.0 + hy, 13.5, 13.0, 2.5, DESK_COS, DESK_SIN, dark, outline, 2.0, 1.0);
            ctx.rbox(canvas, 111.5, 39.5 + hy, 22.0, 3.2, 2.8, DESK_COS, DESK_SIN, dark, outline, 2.0, 1.0);
            let rib = Rgb::new(212, 64, 82);
            ctx.rbox(canvas, 111.6, 35.0 + hy, 13.4, 2.6, 0.8, DESK_COS, DESK_SIN, rib, rib, 0.0, 1.0);
        }
        6 => {
            ctx.stroke(canvas, 74.0, 6.0, 150.0, 52.0, Rgb::new(72, 50, 118), outline, 2.0, |lx, ly| {
                let cone = sd_triangle(lx, ly, 92.0, 39.0 + hy, 115.0 + ear_wiggle, 10.0 + hy, 131.0, 42.5 + hy) - 2.0;
                let brim = sd_rot_ellipse(lx, ly, 111.5, 41.0 + hy, 28.0, 5.2, DESK_COS, DESK_SIN);
                minf(cone, brim)
            });
            let band = Rgb::new(244, 192, 64);
            ctx.rbox(canvas, 111.5, 36.5 + hy, 16.5, 2.4, 1.0, DESK_COS, DESK_SIN, band, band, 0.0, 1.0);
        }
        7 => {
            let halo_y = 20.0 + hy * 0.5;
            ctx.fill(canvas, 84.0, 8.0, 140.0, 34.0, Rgb::new(255, 236, 138), 0.35, |lx, ly| {
                absf(sd_rot_ellipse(lx, ly, 111.5, halo_y, 18.0, 4.6, DESK_COS, DESK_SIN)) - 4.0
            });
            ctx.stroke(canvas, 86.0, 10.0, 138.0, 32.0, Rgb::new(255, 224, 84), Rgb::new(196, 142, 24), 1.0, |lx, ly| {
                absf(sd_rot_ellipse(lx, ly, 111.5, halo_y, 18.0, 4.6, DESK_COS, DESK_SIN)) - 1.9
            });
        }
        _ => {
            let bow_col = Rgb::new(244, 102, 148);
            let bx = 132.0;
            let by = 43.0 + hy;
            ctx.ellipse(canvas, bx - 7.5, by - 2.0, 7.5, 5.2, 0.9, 0.42, bow_col, outline, 1.7, 1.0);
            ctx.ellipse(canvas, bx + 7.5, by + 2.5, 7.5, 5.2, 0.9, 0.42, bow_col, outline, 1.7, 1.0);
            ctx.circle(canvas, bx, by + 0.3, 3.4, bow_col.lighten(0.18), outline, 1.4, 1.0);
        }
    }
}

fn draw_desk_and_prop(
    canvas: &mut Canvas,
    ctx: DrawCtx,
    cfg: CatConfig,
    anim: &InputAnim,
    outline: Rgb,
) {
    let dark_desk = cfg.prop == 1 || cfg.prop == 3;
    let desk_fill = if dark_desk { Rgb::new(42, 46, 58) } else { Rgb::new(250, 248, 244) };
    let desk_edge = if dark_desk { Rgb::new(24, 26, 36) } else { outline };

    ctx.rbox(canvas, 110.0, 122.0, 93.0, 10.5, 5.0, DESK_COS, DESK_SIN, desk_fill, desk_edge, 2.5, 1.0);

    match cfg.prop {
        0 => {
            let l_press = if anim.left_paw_down() { 2.0 } else { 0.0 };
            let r_press = if anim.right_paw_down() { 2.0 } else { 0.0 };
            let wood = Rgb::new(196, 124, 68);
            let wood_dark = Rgb::new(152, 88, 44);
            let skin = Rgb::new(252, 238, 210);
            let brass = Rgb::new(236, 186, 78);

            ctx.rbox(canvas, 108.0, 121.0, 18.0, 4.0, 1.5, DESK_COS, DESK_SIN, wood_dark, outline, 1.8, 1.0);

            let drums = [
                (66.0f32, 113.0 + l_press, 19.0f32, 21.5f32, 9.2f32, anim.left_impact_ms),
                (150.0f32, 120.5 + r_press, 22.0f32, 24.5f32, 10.2f32, anim.right_impact_ms),
            ];
            for (cx, cy, bw, rw, rh, imp) in drums {
                ctx.rbox(canvas, cx, cy + 8.5, bw, 9.5, 5.5, DESK_COS, DESK_SIN, wood, outline, 2.0, 1.0);
                ctx.rbox(canvas, cx, cy + 12.0, bw - 0.8, 1.8, 1.0, DESK_COS, DESK_SIN, wood_dark, wood_dark, 0.0, 0.75);
                ctx.ellipse(canvas, cx, cy, rw, rh, DESK_COS, DESK_SIN, wood, outline, 2.0, 1.0);
                ctx.ellipse(canvas, cx, cy - 0.5, rw - 3.2, rh - 2.0, DESK_COS, DESK_SIN, skin, brass, 1.8, 1.0);
                if imp > 0 {
                    let t = 1.0 - (imp as f32 / 150.0);
                    ctx.fill(canvas, cx - rw, cy - rh, cx + rw, cy + rh, brass, (1.0 - t) * 0.8, |lx, ly| {
                        absf(sd_rot_ellipse(lx, ly, cx, cy - 0.5, 5.0 + t * 13.5, 2.0 + t * 5.2, DESK_COS, DESK_SIN)) - 1.2
                    });
                }
            }
        }
        1 => {
            let led = cfg.eye_rgb();
            ctx.rbox(canvas, 84.0, 114.0, 44.0, 11.5, 3.0, DESK_COS, DESK_SIN, Rgb::new(28, 30, 40), Rgb::new(82, 92, 118), 1.6, 1.0);
            let mut slot = 0u8;
            while slot < 14 {
                let row = (slot / 7) as f32;
                let col = (slot % 7) as f32;
                let local_x = -34.0 + col * 11.3;
                let local_y = -4.2 + row * 8.0;
                let kx = 84.0 + local_x * DESK_COS - local_y * DESK_SIN;
                let ky = 114.0 + local_x * DESK_SIN + local_y * DESK_COS;
                let kcol = if anim.key_flash_ms > 0 && anim.key_flash_slot == slot { led } else { Rgb::new(66, 72, 90) };
                ctx.rbox(canvas, kx, ky, 4.4, 2.9, 1.0, DESK_COS, DESK_SIN, kcol, kcol, 0.0, 1.0);
                slot += 1;
            }

            let mx = 164.0 + (if cfg.flipped() { -anim.eye_x } else { anim.eye_x }) * 6.0;
            let my = 122.0 + anim.eye_y * 2.5;
            ctx.ellipse(canvas, mx, my, 13.0, 9.0, DESK_COS, DESK_SIN, Rgb::new(56, 62, 78), Rgb::new(18, 20, 28), 1.8, 1.0);
            let wheel_col = if anim.mouse_flash_ms > 0 && anim.mouse_btn_flash == 3 { led } else { Rgb::new(130, 142, 168) };
            ctx.rbox(canvas, mx, my - 3.5, 1.8, 3.5, 1.0, DESK_COS, DESK_SIN, wheel_col, wheel_col, 0.0, 1.0);
            if anim.mouse_flash_ms > 0 && (anim.mouse_btn_flash == 1 || anim.mouse_btn_flash == 2) {
                let bx = if anim.mouse_btn_flash == 1 { mx - 5.2 } else { mx + 5.2 };
                ctx.circle(canvas, bx, my - 3.0, 3.6, led, led, 0.0, 0.9);
            }
        }
        2 => {
            let accent = cfg.eye_rgb();
            ctx.rbox(canvas, 110.0, 117.0, 68.0, 11.5, 2.8, DESK_COS, DESK_SIN, Rgb::new(252, 250, 246), outline, 2.0, 1.0);
            let active_key = (anim.key_flash_slot % 10) as i32;
            if anim.key_flash_ms > 0 || anim.left_paw_down() || anim.right_paw_down() {
                let local_x = -61.0 + (active_key as f32) * 13.5;
                let kx = 110.0 + local_x * DESK_COS;
                let ky = 117.0 + local_x * DESK_SIN;
                ctx.rbox(canvas, kx, ky, 5.5, 10.0, 1.0, DESK_COS, DESK_SIN, accent, accent, 0.0, 0.72);
            }
            let black_key = Rgb::new(34, 34, 42);
            let mut k = 0;
            while k < 9 {
                let local_x = -54.0 + (k as f32) * 13.5;
                let lx_top = 110.0 + local_x * DESK_COS + 10.0 * DESK_SIN;
                let ly_top = 117.0 + local_x * DESK_SIN - 10.0 * DESK_COS;
                let lx_bot = 110.0 + local_x * DESK_COS - 10.0 * DESK_SIN;
                let ly_bot = 117.0 + local_x * DESK_SIN + 10.0 * DESK_COS;
                ctx.seg(canvas, lx_top, ly_top, lx_bot, ly_bot, 0.65, outline, 0.55);
                if k % 7 != 2 && k % 7 != 6 {
                    let bx = 110.0 + local_x * DESK_COS + 4.0 * DESK_SIN;
                    let by = 117.0 + local_x * DESK_SIN - 4.0 * DESK_COS;
                    ctx.rbox(canvas, bx, by, 3.3, 6.2, 1.0, DESK_COS, DESK_SIN, black_key, black_key, 0.0, 1.0);
                }
                k += 1;
            }
        }
        3 => {
            let label = cfg.eye_rgb();
            let spin = (anim.turntable_step as f32) * 0.55;
            let cs = cosf(spin);
            let sn = sinf(spin);
            ctx.rbox(canvas, 110.0, 118.0, 12.0, 9.0, 2.0, DESK_COS, DESK_SIN, Rgb::new(62, 68, 84), Rgb::new(22, 24, 32), 1.4, 1.0);
            for (cx, cy) in [(68.0f32, 114.0f32), (152.0f32, 122.0f32)] {
                ctx.ellipse(canvas, cx, cy, 21.0, 9.8, DESK_COS, DESK_SIN, Rgb::new(24, 26, 34), Rgb::new(92, 102, 124), 1.6, 1.0);
                ctx.seg(canvas, cx, cy, cx + cs * 15.0, cy + sn * 6.5, 1.1, Rgb::new(140, 152, 180), 0.75);
                ctx.ellipse(canvas, cx, cy, 6.8, 3.2, DESK_COS, DESK_SIN, label, label, 0.0, 1.0);
            }
        }
        _ => {
            let rip = Rgb::new(180, 188, 206);
            for (cx, cy, imp) in [(66.0f32, 111.0f32, anim.left_impact_ms), (152.0f32, 119.0f32, anim.right_impact_ms)] {
                if imp > 0 {
                    let t = 1.0 - (imp as f32 / 150.0);
                    ctx.fill(canvas, cx - 24.0, cy - 12.0, cx + 24.0, cy + 12.0, rip, (1.0 - t) * 0.85, |lx, ly| {
                        absf(sd_rot_ellipse(lx, ly, cx, cy, 4.0 + t * 16.0, 1.8 + t * 6.5, DESK_COS, DESK_SIN)) - 1.2
                    });
                }
            }
        }
    }
}

fn draw_paws(
    canvas: &mut Canvas,
    ctx: DrawCtx,
    cfg: CatConfig,
    anim: &InputAnim,
    bounce: f32,
    outline: Rgb,
) {
    let pcol = paw_color(cfg);
    let pad = cfg.inner_ear_rgb();
    let l_down = anim.left_paw_down();
    let r_down = anim.right_paw_down();
    let kb_mouse = cfg.prop == 1;
    let burst_col = Rgb::new(255, 206, 82);

    if l_down {
        let px = if kb_mouse { 82.0 } else { 66.0 };
        let py = if kb_mouse { 110.0 } else { 109.5 };
        ctx.ellipse(canvas, px, py, 14.5, 10.5, 0.96, 0.28, pcol, outline, 2.5, 1.0);
        ctx.seg(canvas, px - 4.5, py + 4.5, px - 5.5, py + 9.2, 0.85, outline, 0.65);
        ctx.seg(canvas, px + 2.5, py + 5.0, px + 2.2, py + 9.5, 0.85, outline, 0.65);
        if anim.left_impact_ms > 0 {
            let t = 1.0 - (anim.left_impact_ms as f32 / 150.0);
            let sp = 14.0 + t * 10.0;
            let a = (1.0 - t) * 0.95;
            ctx.seg(canvas, px - 14.0, py - 10.0, px - sp - 6.0, py - sp, 1.3, burst_col, a);
            ctx.seg(canvas, px - 2.0, py - 13.0, px - 3.0, py - sp - 8.0, 1.3, burst_col, a);
            ctx.seg(canvas, px + 11.0, py - 11.0, px + sp + 3.0, py - sp - 2.0, 1.3, burst_col, a);
        }
    } else {
        let px = 46.0;
        let py = 82.0 + bounce * 0.65;
        ctx.ellipse(canvas, px, py, 11.5, 14.0, 0.90, -0.44, pcol, outline, 2.5, 1.0);
        ctx.ellipse(canvas, px + 0.5, py + 2.8, 4.2, 3.2, 1.0, 0.0, pad, pad, 0.0, 0.92);
        ctx.circle(canvas, px - 4.2, py - 2.8, 1.9, pad, pad, 0.0, 0.92);
        ctx.circle(canvas, px - 0.3, py - 4.8, 1.9, pad, pad, 0.0, 0.92);
        ctx.circle(canvas, px + 3.8, py - 3.2, 1.9, pad, pad, 0.0, 0.92);
    }

    if r_down || (kb_mouse && (absf(anim.eye_x) > 0.05 || absf(anim.eye_y) > 0.05)) {
        let px = if kb_mouse {
            162.0 + (if cfg.flipped() { -anim.eye_x } else { anim.eye_x }) * 5.0
        } else {
            152.0
        };
        let py = if kb_mouse {
            117.5 + anim.eye_y * 2.2 + if r_down { 1.8 } else { 0.0 }
        } else {
            117.5
        };
        ctx.ellipse(canvas, px, py, 14.5, 10.5, 0.96, -0.22, pcol, outline, 2.5, 1.0);
        ctx.seg(canvas, px - 3.0, py + 5.0, px - 2.8, py + 9.5, 0.85, outline, 0.65);
        ctx.seg(canvas, px + 4.0, py + 4.5, px + 4.8, py + 9.0, 0.85, outline, 0.65);
        if anim.right_impact_ms > 0 {
            let t = 1.0 - (anim.right_impact_ms as f32 / 150.0);
            let sp = 14.0 + t * 10.0;
            let a = (1.0 - t) * 0.95;
            ctx.seg(canvas, px - 12.0, py - 11.0, px - sp - 4.0, py - sp - 1.0, 1.3, burst_col, a);
            ctx.seg(canvas, px + 1.0, py - 13.0, px + 2.0, py - sp - 8.0, 1.3, burst_col, a);
            ctx.seg(canvas, px + 14.0, py - 10.0, px + sp + 6.0, py - sp, 1.3, burst_col, a);
        }
    } else {
        let px = 175.0;
        let py = 90.0 + bounce * 0.65;
        ctx.ellipse(canvas, px, py, 11.5, 14.0, 0.90, 0.44, pcol, outline, 2.5, 1.0);
        ctx.ellipse(canvas, px - 0.5, py + 2.8, 4.2, 3.2, 1.0, 0.0, pad, pad, 0.0, 0.92);
        ctx.circle(canvas, px - 3.8, py - 3.2, 1.9, pad, pad, 0.0, 0.92);
        ctx.circle(canvas, px + 0.3, py - 4.8, 1.9, pad, pad, 0.0, 0.92);
        ctx.circle(canvas, px + 4.2, py - 2.8, 1.9, pad, pad, 0.0, 0.92);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_counter_pill(
    canvas: &mut Canvas,
    s: f32,
    ui_s: i32,
    x_off_px: f32,
    y_off_px: f32,
    input_count: u64,
    key_count: u32,
    left_clicks: u32,
    right_clicks: u32,
    wheel_clicks: u32,
    anim: &InputAnim,
    counter_mode: u8,
    name_tag: Option<&[u8]>,
) {
    let mut num_buf = [0u8; 40];
    let num_text: &[u8] = if counter_mode == 2 {
        b""
    } else if counter_mode == 1 && name_tag.is_none() {
        let mut pos = 0usize;
        let mice = (left_clicks as u64)
            .saturating_add(right_clicks as u64)
            .saturating_add(wheel_clicks as u64);
        push_bytes(b"K:", &mut num_buf, &mut pos);
        push_u64(key_count as u64, &mut num_buf, &mut pos);
        push_bytes(b" M:", &mut num_buf, &mut pos);
        push_u64(mice, &mut num_buf, &mut pos);
        &num_buf[..pos]
    } else {
        let mut tmp = [0u8; 32];
        let num = format_u64_commas(input_count, &mut tmp);
        let len = num.len().min(num_buf.len());
        let mut i = 0;
        while i < len {
            num_buf[i] = num[i];
            i += 1;
        }
        &num_buf[..len]
    };

    let name = name_tag.unwrap_or(b"");
    if name.is_empty() && num_text.is_empty() {
        return;
    }

    let ui = DrawCtx { scale: 1.0, x_off_px: 0.0, y_off_px: 0.0, flip_w: 0.0 };
    let font_px = if (s >= 1.25 && name.is_empty()) || ui_s >= 2 { 2 } else { 1 };
    let name_w = text_width(name, font_px);
    let num_w = text_width(num_text, font_px);
    let gap = if !name.is_empty() && !num_text.is_empty() { 7 * font_px } else { 0 };
    let tw = name_w + gap + num_w;
    let pad_x = if font_px == 2 { 16 } else { 11 };
    let dot_space = if font_px == 2 { 14 } else { 9 };
    let pill_w_px = (tw + pad_x * 2 + dot_space).max(54 * font_px);
    let pill_h_px = if font_px == 2 { 22 } else { 16 };
    let cx_px = (x_off_px + BASE_W as f32 * s * 0.5) as i32;
    let cy_px = (y_off_px + BASE_H as f32 * s - (pill_h_px as f32 * 0.5) - 2.0) as i32;
    let hx = pill_w_px as f32 * 0.5;
    let hy = pill_h_px as f32 * 0.5;

    ui.rbox(canvas, cx_px as f32, cy_px as f32, hx, hy, hy, 1.0, 0.0, Rgb::new(22, 24, 34), Rgb::new(86, 94, 118), 1.2, 1.0);

    let active = anim.left_paw_down() || anim.right_paw_down() || anim.bounce_ms > 0;
    let dot_col = if active { Rgb::new(86, 244, 166) } else { Rgb::new(112, 126, 152) };
    let dot_x = cx_px as f32 - hx + (pad_x as f32 * 0.65) + 2.0;
    let dot_r = if font_px == 2 { 3.2 } else { 2.4 };
    ui.circle(canvas, dot_x, cy_px as f32, dot_r, dot_col, dot_col, 0.0, 1.0);

    let mut tx = (dot_x as i32) + if font_px == 2 { 10 } else { 7 };
    let ty = cy_px - (7 * font_px) / 2;
    if !name.is_empty() {
        draw_text(canvas, tx, ty, name, font_px, Rgb::new(146, 208, 255), 1.0);
        tx += name_w + gap;
    }
    if !num_text.is_empty() {
        draw_text(canvas, tx, ty, num_text, font_px, Rgb::new(244, 248, 255), 1.0);
    }
}

fn draw_customizer_drawer(canvas: &mut Canvas, state: &State, squad_h: i32, ui_s: i32, hover: DrawerHit) {
    let cfg = state.cat;
    let (dx, dy, dw) = drawer_origin(canvas.width, squad_h, ui_s);
    let dh = DRAWER_H - 4;
    let ui = DrawCtx { scale: ui_s as f32, x_off_px: dx as f32, y_off_px: dy as f32, flip_w: 0.0 };

    ui.rbox(
        canvas,
        (dw / 2) as f32,
        (dh / 2) as f32,
        (dw - 10) as f32 * 0.5,
        (dh - 2) as f32 * 0.5,
        9.0,
        1.0,
        0.0,
        Rgb::new(22, 24, 34),
        Rgb::new(94, 106, 138),
        1.3,
        1.0,
    );

    draw_text(canvas, dx + 12 * ui_s, dy + 8 * ui_s, b"MONGODOG STUDIO", ui_s, Rgb::new(150, 212, 255), 1.0);
    let x_col = if hover == DrawerHit::Done { Rgb::new(255, 118, 134) } else { Rgb::new(160, 170, 194) };
    draw_text(canvas, dx + (dw - 20) * ui_s, dy + 8 * ui_s, b"X", ui_s, x_col, 1.0);

    let div_col = Rgb::new(66, 74, 98);
    ui.rbox(canvas, (dw / 2) as f32, 20.0, (dw - 22) as f32 * 0.5, 0.5, 0.0, 1.0, 0.0, div_col, div_col, 0.0, 0.85);

    let preset_name: &[u8] = match cfg.matching_preset() {
        Some(i) => PRESETS[i].name,
        None => b"CUSTOM",
    };

    let rows: [(&[u8], &[u8], Option<Rgb>); 14] = [
        (b"PRESET", preset_name, None),
        (b"BREED", BREED_NAMES[cfg.breed() as usize], None),
        (b"PATTERN", PATTERN_NAMES[(cfg.pattern % PATTERN_COUNT) as usize], None),
        (b"FUR", FUR_PALETTE[(cfg.fur_color % FUR_COUNT) as usize].0, Some(cfg.fur_rgb())),
        (b"ACCENT", FUR_PALETTE[(cfg.accent_color % FUR_COUNT) as usize].0, Some(cfg.accent_rgb())),
        (b"EYES", EYE_STYLE_NAMES[(cfg.eye_style % EYE_STYLE_COUNT) as usize], None),
        (b"EYE COL", EYE_PALETTE[(cfg.eye_color % EYE_COLOR_COUNT) as usize].0, Some(cfg.eye_rgb())),
        (b"MOUTH", MOUTH_NAMES[(cfg.mouth_style % MOUTH_COUNT) as usize], None),
        (b"HAT", HAT_NAMES[(cfg.hat % HAT_COUNT) as usize], None),
        (b"GLASSES", GLASSES_NAMES[(cfg.glasses % GLASSES_COUNT) as usize], None),
        (b"COLLAR", COLLAR_NAMES[(cfg.collar % COLLAR_COUNT) as usize], None),
        (b"DESK", PROP_NAMES[(cfg.prop % PROP_COUNT) as usize], None),
        (b"COUNTER", COUNTER_NAMES[(cfg.counter_mode % COUNTER_MODE_COUNT) as usize], None),
        (b"SIZE", SCALE_NAMES[(cfg.scale % SCALE_COUNT) as usize], None),
    ];

    let row_y0 = 23;
    let row_h = 14;
    let prev_x = 78;
    let next_x = dw - 18;
    let hi_col = Rgb::new(46, 54, 78);

    let mut i = 0u8;
    while i < DRAWER_ROW_COUNT {
        let ry = row_y0 + (i as i32) * row_h;
        let (label, val, swatch) = rows[i as usize];

        if hover == DrawerHit::RowPrev(i) || hover == DrawerHit::RowNext(i) {
            ui.rbox(
                canvas,
                (dw / 2) as f32,
                (ry + row_h / 2) as f32,
                (dw - 20) as f32 * 0.5,
                (row_h as f32) * 0.45,
                3.0,
                1.0,
                0.0,
                hi_col,
                hi_col,
                0.0,
                0.75,
            );
        }

        draw_text(canvas, dx + 12 * ui_s, dy + (ry + 3) * ui_s, label, ui_s, Rgb::new(152, 162, 188), 1.0);
        let prev_col = if hover == DrawerHit::RowPrev(i) { Rgb::new(112, 244, 186) } else { Rgb::new(190, 200, 224) };
        let next_col = if hover == DrawerHit::RowNext(i) { Rgb::new(112, 244, 186) } else { Rgb::new(190, 200, 224) };
        draw_text(canvas, dx + prev_x * ui_s, dy + (ry + 3) * ui_s, b"<", ui_s, prev_col, 1.0);
        draw_text(canvas, dx + next_x * ui_s, dy + (ry + 3) * ui_s, b">", ui_s, next_col, 1.0);

        let mut val_x = 92;
        if let Some(sw) = swatch {
            ui.circle(canvas, (val_x + 4) as f32, (ry + 6) as f32, 3.6, sw, Rgb::new(210, 218, 238), 0.8, 1.0);
            val_x += 12;
        }
        draw_text(canvas, dx + val_x * ui_s, dy + (ry + 3) * ui_s, val, ui_s, Rgb::new(242, 246, 255), 1.0);
        i += 1;
    }

    let fy = row_y0 + (DRAWER_ROW_COUNT as i32) * row_h + 5;
    let fh = 19;
    let inner_w = dw - 20;
    let b1_w = (inner_w * 44) / 100;
    let b2_w = (inner_w * 26) / 100;
    let b3_w = inner_w - b1_w - b2_w - 8;
    let x1 = 10;
    let x2 = x1 + b1_w + 4;
    let x3 = x2 + b2_w + 4;

    let btns: [(i32, i32, &[u8], Rgb, DrawerHit); 3] = [
        (x1, b1_w, b"RANDOM", Rgb::new(98, 76, 198), DrawerHit::Random),
        (x2, b2_w, b"FLIP", Rgb::new(56, 68, 96), DrawerHit::Flip),
        (x3, b3_w, b"DONE", Rgb::new(44, 146, 108), DrawerHit::Done),
    ];
    for (bx, bw, label, bg, target) in btns {
        let fill = if hover == target { bg.lighten(0.16) } else { bg };
        ui.rbox(canvas, (bx + bw / 2) as f32, (fy + fh / 2) as f32, bw as f32 * 0.5, fh as f32 * 0.5, 5.0, 1.0, 0.0, fill, fill, 0.0, 1.0);
        let tw = text_width(label, ui_s);
        draw_text(canvas, dx + bx * ui_s + (bw * ui_s - tw) / 2, dy + fy * ui_s + (fh * ui_s - 7 * ui_s) / 2, label, ui_s, Rgb::new(250, 252, 255), 1.0);
    }
}

/// Render a high-contrast, zoomed-in 32x32 procedural pet-head icon for the Windows system tray.
/// Matches both the user's chosen fur/pattern colors and their exact MongoDog breed or Cat!
pub fn render_tray_icon(canvas: &mut Canvas, cat: CatConfig) {
    canvas.clear();
    let ctx = DrawCtx {
        scale: (canvas.width.min(canvas.height) as f32) / 32.0,
        x_off_px: 0.0,
        y_off_px: 0.0,
        flip_w: 0.0,
    };
    let breed = cat.breed();
    let fur = cat.fur_rgb();
    let accent = cat.accent_rgb();
    let dark_fur = fur.luma() < 58;
    let outline = if dark_fur {
        Rgb::new(226, 232, 246)
    } else {
        Rgb::new(34, 26, 28)
    };
    let ear_inner = cat.inner_ear_rgb();

    // Head + upright ears (for Cat / Shiba / Corgi) or clean round dog head (for Puppy / Hound / Pug)
    ctx.stroke(canvas, 1.0, 1.0, 31.0, 31.0, fur, outline, 1.7, |x, y| {
        let head = sd_ellipse(x, y, 16.0, 18.8, 10.8, 9.2);
        match breed {
            BREED_CAT | BREED_SHIBA => {
                let ear_l = sd_triangle(x, y, 5.6, 15.0, 7.2, 4.0, 14.0, 11.2) - 1.1;
                let ear_r = sd_triangle(x, y, 26.4, 15.0, 24.8, 4.0, 18.0, 11.2) - 1.1;
                smin(head, minf(ear_l, ear_r), 2.2)
            }
            BREED_CORGI => {
                let ear_l = sd_rot_ellipse(x, y, 8.2, 9.2, 3.8, 6.4, 0.92, -0.39);
                let ear_r = sd_rot_ellipse(x, y, 23.8, 9.2, 3.8, 6.4, 0.92, 0.39);
                smin(head, minf(ear_l, ear_r), 2.0)
            }
            _ => head,
        }
    });

    // Floppy / folded dog ears layered cleanly on top
    let floppy_col = match cat.pattern {
        3 | 4 | 5 | 6 => accent,
        _ => if dark_fur { fur.lighten(0.1) } else { fur.darken(0.22) },
    };
    match breed {
        BREED_CAT | BREED_SHIBA => {
            ctx.fill(canvas, 6.0, 5.0, 26.0, 14.0, ear_inner, 0.92, |x, y| {
                let l = sd_triangle(x, y, 7.4, 12.6, 8.2, 6.8, 12.2, 10.8);
                let r = sd_triangle(x, y, 24.6, 12.6, 23.8, 6.8, 19.8, 10.8);
                minf(l, r)
            });
        }
        BREED_CORGI => {
            ctx.ellipse(canvas, 8.5, 9.6, 1.9, 4.1, 0.92, -0.39, ear_inner, ear_inner, 0.0, 0.9);
            ctx.ellipse(canvas, 23.5, 9.6, 1.9, 4.1, 0.92, 0.39, ear_inner, ear_inner, 0.0, 0.9);
        }
        BREED_PUPPY => {
            ctx.ellipse(canvas, 5.2, 17.5, 3.6, 6.2, 0.94, 0.34, floppy_col, outline, 1.5, 1.0);
            ctx.ellipse(canvas, 26.8, 17.5, 3.6, 6.2, 0.94, -0.34, floppy_col, outline, 1.5, 1.0);
        }
        BREED_HOUND => {
            ctx.ellipse(canvas, 4.8, 20.0, 3.8, 8.0, 0.97, 0.24, floppy_col, outline, 1.5, 1.0);
            ctx.ellipse(canvas, 27.2, 20.0, 3.8, 8.0, 0.97, -0.24, floppy_col, outline, 1.5, 1.0);
        }
        BREED_PUG => {
            let pug_ear = if dark_fur { fur.lighten(0.12) } else { Rgb::new(48, 40, 42) };
            ctx.stroke(canvas, 2.0, 7.0, 30.0, 20.0, pug_ear, outline, 1.4, |x, y| {
                let l = sd_triangle(x, y, 6.2, 10.2, 11.4, 10.6, 3.8, 16.8) - 1.0;
                let r = sd_triangle(x, y, 25.8, 10.2, 20.6, 10.6, 28.2, 16.8) - 1.0;
                minf(l, r)
            });
        }
        _ => {}
    }

    // Dog muzzle cushion / Pug dark mask
    if cat.is_dog() {
        let snout = if breed == BREED_PUG {
            Rgb::new(56, 48, 50)
        } else if dark_fur {
            accent.mix(fur, 0.35)
        } else {
            fur.mix(Rgb::new(255, 250, 240), 0.65)
        };
        ctx.ellipse(canvas, 16.0, 22.0, 6.2, 4.2, 1.0, 0.0, snout, snout, 0.0, 0.88);
    }

    // Eyes + white sparkles
    let eye_col = if dark_fur {
        cat.eye_rgb().lighten(0.25)
    } else {
        Rgb::new(28, 24, 30)
    };
    let white = Rgb::new(255, 255, 255);
    ctx.circle(canvas, 11.4, 18.2, 2.2, eye_col, eye_col, 0.0, 1.0);
    ctx.circle(canvas, 20.6, 18.2, 2.2, eye_col, eye_col, 0.0, 1.0);
    ctx.circle(canvas, 10.6, 17.3, 0.8, white, white, 0.0, 0.95);
    ctx.circle(canvas, 19.8, 17.3, 0.8, white, white, 0.0, 0.95);

    // Nose (big glossy dog nose vs cute pink cat nose!)
    if cat.is_dog() {
        let nose = if dark_fur { Rgb::new(82, 78, 92) } else { Rgb::new(32, 26, 28) };
        ctx.ellipse(canvas, 16.0, 21.4, 2.8, 1.9, 1.0, 0.0, nose, nose, 0.0, 1.0);
        if breed == BREED_PUG || cat.mouth_style == 2 {
            let pink = Rgb::new(250, 124, 152);
            ctx.ellipse(canvas, 16.0, 25.0, 1.8, 1.9, 1.0, 0.0, pink, pink, 0.0, 1.0);
        }
    } else {
        let nose = Rgb::new(242, 126, 154);
        ctx.ellipse(canvas, 16.0, 21.8, 1.9, 1.25, 1.0, 0.0, nose, nose, 0.0, 1.0);
    }
}
