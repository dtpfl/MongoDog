#![allow(dead_code)]

pub const PI: f32 = 3.14159265;
pub const TAU: f32 = 6.28318530;

#[inline]
pub fn sqrtf(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    #[cfg(target_arch = "x86_64")]
    unsafe {
        use core::arch::x86_64::{_mm_cvtss_f32, _mm_set_ss, _mm_sqrt_ss};
        _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(x)))
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let mut g = x * 0.5 + 0.5;
        let mut i = 0;
        while i < 8 {
            g = 0.5 * (g + x / g);
            i += 1;
        }
        g
    }
}

#[inline]
pub fn absf(x: f32) -> f32 {
    if x < 0.0 { -x } else { x }
}

#[inline]
pub fn minf(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

#[inline]
pub fn maxf(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

#[inline]
pub fn clampf(x: f32, lo: f32, hi: f32) -> f32 {
    minf(maxf(x, lo), hi)
}

#[inline]
pub fn lerpf(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
pub fn floorf(x: f32) -> f32 {
    let i = x as i32 as f32;
    if x < i { i - 1.0 } else { i }
}

pub fn sinf(mut x: f32) -> f32 {
    x -= floorf((x + PI) / TAU) * TAU;
    let y = 1.2732395 * x - 0.40528473 * x * absf(x);
    0.225 * (y * absf(y) - y) + y
}

pub fn cosf(x: f32) -> f32 {
    sinf(x + PI * 0.5)
}

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = clampf((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = maxf(k - absf(a - b), 0.0) / k;
    minf(a, b) - h * h * k * 0.25
}

pub fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

pub fn sd_circle(px: f32, py: f32, cx: f32, cy: f32, r: f32) -> f32 {
    let dx = px - cx;
    let dy = py - cy;
    sqrtf(dx * dx + dy * dy) - r
}

pub fn sd_ellipse(px: f32, py: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    let x = px - cx;
    let y = py - cy;
    let nx = x / rx;
    let ny = y / ry;
    let k0 = sqrtf(nx * nx + ny * ny);
    if k0 < 1e-6 {
        return -minf(rx, ry);
    }
    let gx = nx / rx;
    let gy = ny / ry;
    let k1 = sqrtf(gx * gx + gy * gy);
    k0 * (k0 - 1.0) / k1
}

pub fn sd_rot_ellipse(
    px: f32,
    py: f32,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    cos_a: f32,
    sin_a: f32,
) -> f32 {
    let dx = px - cx;
    let dy = py - cy;
    let lx = dx * cos_a + dy * sin_a;
    let ly = -dx * sin_a + dy * cos_a;
    sd_ellipse(lx, ly, 0.0, 0.0, rx, ry)
}

pub fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = bax * bax + bay * bay;
    let h = if denom > 1e-6 {
        clampf((pax * bax + pay * bay) / denom, 0.0, 1.0)
    } else {
        0.0
    };
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    sqrtf(dx * dx + dy * dy)
}

pub fn sd_round_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = absf(px - cx) - (hx - r);
    let qy = absf(py - cy) - (hy - r);
    let ox = maxf(qx, 0.0);
    let oy = maxf(qy, 0.0);
    sqrtf(ox * ox + oy * oy) + minf(maxf(qx, qy), 0.0) - r
}

pub fn sd_rot_round_box(
    px: f32,
    py: f32,
    cx: f32,
    cy: f32,
    hx: f32,
    hy: f32,
    r: f32,
    cos_a: f32,
    sin_a: f32,
) -> f32 {
    let dx = px - cx;
    let dy = py - cy;
    let lx = dx * cos_a + dy * sin_a;
    let ly = -dx * sin_a + dy * cos_a;
    sd_round_box(lx, ly, 0.0, 0.0, hx, hy, r)
}

pub fn sd_triangle(
    px: f32,
    py: f32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    cx: f32,
    cy: f32,
) -> f32 {
    let e0x = bx - ax;
    let e0y = by - ay;
    let e1x = cx - bx;
    let e1y = cy - by;
    let e2x = ax - cx;
    let e2y = ay - cy;

    let v0x = px - ax;
    let v0y = py - ay;
    let v1x = px - bx;
    let v1y = py - by;
    let v2x = px - cx;
    let v2y = py - cy;

    let t0 = clampf((v0x * e0x + v0y * e0y) / (e0x * e0x + e0y * e0y + 1e-6), 0.0, 1.0);
    let t1 = clampf((v1x * e1x + v1y * e1y) / (e1x * e1x + e1y * e1y + 1e-6), 0.0, 1.0);
    let t2 = clampf((v2x * e2x + v2y * e2y) / (e2x * e2x + e2y * e2y + 1e-6), 0.0, 1.0);

    let pq0x = v0x - e0x * t0;
    let pq0y = v0y - e0y * t0;
    let pq1x = v1x - e1x * t1;
    let pq1y = v1y - e1y * t1;
    let pq2x = v2x - e2x * t2;
    let pq2y = v2y - e2y * t2;

    let s = if e0x * e2y - e0y * e2x < 0.0 { -1.0 } else { 1.0 };

    let d0 = pq0x * pq0x + pq0y * pq0y;
    let d1 = pq1x * pq1x + pq1y * pq1y;
    let d2 = pq2x * pq2x + pq2y * pq2y;
    let min_d = minf(d0, minf(d1, d2));

    let s0 = s * (v0x * e0y - v0y * e0x);
    let s1 = s * (v1x * e1y - v1y * e1x);
    let s2 = s * (v2x * e2y - v2y * e2x);
    let min_s = minf(s0, minf(s1, s2));

    let dist = sqrtf(min_d);
    if min_s > 0.0 { -dist } else { dist }
}

pub fn sd_quad_curve(
    px: f32,
    py: f32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    cx: f32,
    cy: f32,
) -> f32 {
    let mut prev_x = ax;
    let mut prev_y = ay;
    let mut best = 1e9f32;
    let mut i = 1;
    while i <= 5 {
        let t = (i as f32) * 0.2;
        let u = 1.0 - t;
        let nx = u * u * ax + 2.0 * u * t * bx + t * t * cx;
        let ny = u * u * ay + 2.0 * u * t * by + t * t * cy;
        let d = sd_segment(px, py, prev_x, prev_y, nx, ny);
        if d < best {
            best = d;
        }
        prev_x = nx;
        prev_y = ny;
        i += 1;
    }
    best
}

pub fn sd_heart(px: f32, py: f32, cx: f32, cy: f32, s: f32) -> f32 {
    let x = absf((px - cx) / s);
    let y = -(py - cy) / s + 0.45;
    if y + x > 1.0 {
        let dx = x - 0.25;
        let dy = y - 0.75;
        (sqrtf(dx * dx + dy * dy) - 0.35355339) * s
    } else {
        let d1x = x;
        let d1y = y - 1.0;
        let m = 0.5 * maxf(x + y, 0.0);
        let d2x = x - m;
        let d2y = y - m;
        let d = sqrtf(minf(d1x * d1x + d1y * d1y, d2x * d2x + d2y * d2y));
        let sign = if x - y < 0.0 { -1.0 } else { 1.0 };
        d * sign * s
    }
}

pub fn sd_sparkle(px: f32, py: f32, cx: f32, cy: f32, r: f32) -> f32 {
    let x = absf(px - cx);
    let y = absf(py - cy);
    let d1 = sd_ellipse(x, y, 0.0, 0.0, r, r * 0.28);
    let d2 = sd_ellipse(x, y, 0.0, 0.0, r * 0.28, r);
    minf(d1, d2)
}

#[derive(Clone, Copy)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn mix(self, other: Rgb, t: f32) -> Rgb {
        let t = clampf(t, 0.0, 1.0);
        Rgb {
            r: (self.r as f32 + (other.r as f32 - self.r as f32) * t) as u8,
            g: (self.g as f32 + (other.g as f32 - self.g as f32) * t) as u8,
            b: (self.b as f32 + (other.b as f32 - self.b as f32) * t) as u8,
        }
    }

    pub fn darken(self, amt: f32) -> Rgb {
        self.mix(Rgb::new(0, 0, 0), amt)
    }

    pub fn lighten(self, amt: f32) -> Rgb {
        self.mix(Rgb::new(255, 255, 255), amt)
    }

    pub fn luma(self) -> u32 {
        (self.r as u32 * 77 + self.g as u32 * 150 + self.b as u32 * 29) >> 8
    }
}

/// Premultiplied BGRA framebuffer view (zero heap allocation!).
pub struct Canvas<'a> {
    pub pixels: &'a mut [u32],
    pub width: i32,
    pub height: i32,
}

impl<'a> Canvas<'a> {
    pub fn clear(&mut self) {
        for p in self.pixels.iter_mut() {
            *p = 0;
        }
    }

    pub fn blend_px(&mut self, x: i32, y: i32, c: Rgb, alpha: f32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height || alpha <= 0.002 {
            return;
        }
        let idx = (y * self.width + x) as usize;
        let Some(slot) = self.pixels.get_mut(idx) else {
            return;
        };
        if alpha >= 0.998 {
            *slot = (255u32 << 24) | ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32);
            return;
        }
        let dst = *slot;
        let da = ((dst >> 24) & 0xFF) as f32;
        let dr = ((dst >> 16) & 0xFF) as f32;
        let dg = ((dst >> 8) & 0xFF) as f32;
        let db = (dst & 0xFF) as f32;

        let inv = 1.0 - alpha;
        let or = ((c.r as f32) * alpha + dr * inv + 0.5) as u32;
        let og = ((c.g as f32) * alpha + dg * inv + 0.5) as u32;
        let ob = ((c.b as f32) * alpha + db * inv + 0.5) as u32;
        let oa = (255.0 * alpha + da * inv + 0.5) as u32;

        *slot = (oa.min(255) << 24)
            | (or.min(255) << 16)
            | (og.min(255) << 8)
            | ob.min(255);
    }

    /// Single unified SDF rasterizer (both fill-only when `stroke_w <= 0.0` and fill+stroke!).
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    pub fn raster_sdf(
        &mut self,
        scale: f32,
        x_off_px: f32,
        y_off_px: f32,
        flip_w: f32,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        fill: Rgb,
        stroke: Rgb,
        stroke_w: f32,
        opacity: f32,
        f: &mut dyn FnMut(f32, f32) -> f32,
    ) {
        let pad = if stroke_w > 0.0 { stroke_w + 2.0 } else { 0.0 };
        let (rx0, rx1) = if flip_w > 0.0 {
            (flip_w - (x1 + pad), flip_w - (x0 - pad))
        } else {
            (x0 - pad, x1 + pad)
        };
        let px0 = maxf(floorf(rx0 * scale + x_off_px), 0.0) as i32;
        let py0 = maxf(floorf((y0 - pad) * scale + y_off_px), 0.0) as i32;
        let px1 = minf(floorf(rx1 * scale + x_off_px) + 1.0, self.width as f32) as i32;
        let py1 = minf(floorf((y1 + pad) * scale + y_off_px) + 1.0, self.height as f32) as i32;
        let inv_s = 1.0 / scale;
        let aa = inv_s * 1.1;

        let mut py = py0;
        while py < py1 {
            let ly = (py as f32 + 0.5 - y_off_px) * inv_s;
            let mut px = px0;
            while px < px1 {
                let mut lx = (px as f32 + 0.5 - x_off_px) * inv_s;
                if flip_w > 0.0 {
                    lx = flip_w - lx;
                }
                let d = f(lx, ly);
                if stroke_w > 0.0 {
                    let outer = d - stroke_w;
                    if outer < aa {
                        let outer_cov = clampf(0.5 - outer / aa, 0.0, 1.0) * opacity;
                        if outer_cov > 0.004 {
                            let inner_cov = clampf(0.5 - d / aa, 0.0, 1.0);
                            self.blend_px(px, py, stroke.mix(fill, inner_cov), outer_cov);
                        }
                    }
                } else if d < aa {
                    let cov = clampf(0.5 - d / aa, 0.0, 1.0) * opacity;
                    if cov > 0.004 {
                        self.blend_px(px, py, fill, cov);
                    }
                }
                px += 1;
            }
            py += 1;
        }
    }
}
