#![allow(dead_code)]

use crate::math::Rgb;

pub const PATTERN_COUNT: u8 = 8;
pub const FUR_COUNT: u8 = 16;
pub const EYE_STYLE_COUNT: u8 = 6;
pub const EYE_COLOR_COUNT: u8 = 10;
pub const MOUTH_COUNT: u8 = 5;
pub const BLUSH_COUNT: u8 = 4;
pub const HAT_COUNT: u8 = 9;
pub const GLASSES_COUNT: u8 = 5;
pub const COLLAR_COUNT: u8 = 5;
pub const PROP_COUNT: u8 = 5;
pub const COUNTER_MODE_COUNT: u8 = 3;
pub const SCALE_COUNT: u8 = 3;
pub const PRESET_COUNT: usize = 12;

pub const BREED_CAT: u8 = 0;
pub const BREED_PUPPY: u8 = 1;
pub const BREED_SHIBA: u8 = 2;
pub const BREED_CORGI: u8 = 3;
pub const BREED_HOUND: u8 = 4;
pub const BREED_PUG: u8 = 5;
pub const BREED_COUNT: u8 = 6;
pub const BREED_SHIFT: u8 = 4;
pub const BREED_MASK: u8 = 0xF0;

pub const FLAG_FLIPPED: u8 = 1 << 0;
pub const FLAG_TOPMOST: u8 = 1 << 1;
pub const FLAG_LOCKED: u8 = 1 << 2;
pub const FLAG_WHISKERS: u8 = 1 << 3;

#[inline]
pub const fn breed_flag(breed: u8) -> u8 {
    (breed & 0x0F) << BREED_SHIFT
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct CatConfig {
    pub pattern: u8,
    pub fur_color: u8,
    pub accent_color: u8,
    pub eye_style: u8,
    pub eye_color: u8,
    pub mouth_style: u8,
    pub blush: u8,
    pub hat: u8,
    pub glasses: u8,
    pub collar: u8,
    pub prop: u8,
    pub counter_mode: u8,
    pub scale: u8,
    pub flags: u8,
    pub seed: u16,
}

impl Default for CatConfig {
    fn default() -> Self {
        PRESETS[0].config
    }
}

impl CatConfig {
    pub fn sanitize(&mut self) {
        self.pattern %= PATTERN_COUNT;
        self.fur_color %= FUR_COUNT;
        self.accent_color %= FUR_COUNT;
        self.eye_style %= EYE_STYLE_COUNT;
        self.eye_color %= EYE_COLOR_COUNT;
        self.mouth_style %= MOUTH_COUNT;
        self.blush %= BLUSH_COUNT;
        self.hat %= HAT_COUNT;
        self.glasses %= GLASSES_COUNT;
        self.collar %= COLLAR_COUNT;
        self.prop %= PROP_COUNT;
        self.counter_mode %= COUNTER_MODE_COUNT;
        self.scale %= SCALE_COUNT;
        let b = ((self.flags >> BREED_SHIFT) & 0x0F) % BREED_COUNT;
        self.flags = (self.flags & 0x0F) | (b << BREED_SHIFT);
    }

    #[inline]
    pub fn breed(self) -> u8 {
        ((self.flags >> BREED_SHIFT) & 0x0F) % BREED_COUNT
    }

    #[inline]
    pub fn set_breed(&mut self, breed: u8) {
        self.flags = (self.flags & !BREED_MASK) | (((breed % BREED_COUNT) & 0x0F) << BREED_SHIFT);
    }

    #[inline]
    pub fn is_dog(self) -> bool {
        self.breed() != BREED_CAT
    }

    #[inline]
    pub fn flipped(self) -> bool {
        (self.flags & FLAG_FLIPPED) != 0
    }

    #[inline]
    pub fn always_on_top(self) -> bool {
        (self.flags & FLAG_TOPMOST) != 0
    }

    #[inline]
    pub fn locked(self) -> bool {
        (self.flags & FLAG_LOCKED) != 0
    }

    #[inline]
    pub fn whiskers(self) -> bool {
        (self.flags & FLAG_WHISKERS) != 0
    }

    pub fn scale_factor(self) -> f32 {
        match self.scale {
            0 => 0.78,
            2 => 1.32,
            _ => 1.0,
        }
    }

    pub fn fur_rgb(self) -> Rgb {
        FUR_PALETTE[(self.fur_color % FUR_COUNT) as usize].1
    }

    pub fn accent_rgb(self) -> Rgb {
        FUR_PALETTE[(self.accent_color % FUR_COUNT) as usize].1
    }

    pub fn eye_rgb(self) -> Rgb {
        EYE_PALETTE[(self.eye_color % EYE_COLOR_COUNT) as usize].1
    }

    /// Outline color adapts gracefully for very dark cats so they stay crisp on dark wallpapers.
    pub fn outline_rgb(self) -> Rgb {
        let fur = self.fur_rgb();
        if fur.luma() < 48 {
            Rgb::new(15, 16, 24)
        } else {
            Rgb::new(42, 32, 30)
        }
    }

    /// Inner ear tint harmonized with fur.
    pub fn inner_ear_rgb(self) -> Rgb {
        let fur = self.fur_rgb();
        if fur.luma() < 55 {
            Rgb::new(112, 76, 94)
        } else {
            Rgb::new(247, 174, 188)
        }
    }

    pub fn blush_rgb(self) -> Option<Rgb> {
        match self.blush {
            0 => Some(Rgb::new(255, 140, 162)), // Rosy
            1 => Some(Rgb::new(255, 166, 128)), // Peach
            2 => Some(Rgb::new(210, 152, 255)), // Lavender
            _ => None,
        }
    }

    pub fn apply_preset(&mut self, idx: usize) {
        let p = PRESETS[idx % PRESET_COUNT].config;
        let keep_counter = self.counter_mode;
        let keep_scale = self.scale;
        let keep_flags = self.flags & (FLAG_TOPMOST | FLAG_LOCKED | FLAG_FLIPPED);
        *self = p;
        self.counter_mode = keep_counter;
        self.scale = keep_scale;
        self.flags = (p.flags & (FLAG_WHISKERS | BREED_MASK)) | keep_flags;
    }

    pub fn matching_preset(&self) -> Option<usize> {
        let mut i = 0;
        while i < PRESET_COUNT {
            let p = PRESETS[i].config;
            if p.breed() == self.breed()
                && p.pattern == self.pattern
                && p.fur_color == self.fur_color
                && p.accent_color == self.accent_color
                && p.eye_style == self.eye_style
                && p.eye_color == self.eye_color
                && p.mouth_style == self.mouth_style
                && p.hat == self.hat
                && p.glasses == self.glasses
                && p.collar == self.collar
                && p.prop == self.prop
            {
                return Some(i);
            }
            i += 1;
        }
        None
    }
}

pub struct Preset {
    pub name: &'static [u8],
    pub config: CatConfig,
}

pub const FUR_PALETTE: [(&[u8], Rgb); 16] = [
    (b"SNOW WHITE", Rgb::new(253, 251, 246)),
    (b"WARM CREAM", Rgb::new(247, 232, 202)),
    (b"GINGER", Rgb::new(242, 154, 75)),
    (b"HONEY GOLD", Rgb::new(245, 202, 108)),
    (b"CHOCOLATE", Rgb::new(128, 84, 58)),
    (b"WARM GRAY", Rgb::new(162, 170, 180)),
    (b"RUSSIAN BLUE", Rgb::new(112, 128, 154)),
    (b"CHARCOAL", Rgb::new(66, 70, 82)),
    (b"VOID BLACK", Rgb::new(36, 37, 46)),
    (b"SAKURA PINK", Rgb::new(252, 198, 214)),
    (b"MINT CREAM", Rgb::new(182, 240, 216)),
    (b"LAVENDER", Rgb::new(206, 194, 248)),
    (b"SKY BLUE", Rgb::new(182, 224, 254)),
    (b"PEACH", Rgb::new(254, 196, 162)),
    (b"ESPRESSO", Rgb::new(82, 56, 44)),
    (b"CYBER NAVY", Rgb::new(34, 42, 68)),
];

pub const EYE_PALETTE: [(&[u8], Rgb); 10] = [
    (b"ONYX", Rgb::new(30, 26, 30)),
    (b"EMERALD", Rgb::new(46, 188, 120)),
    (b"SKY", Rgb::new(66, 168, 246)),
    (b"AMBER", Rgb::new(236, 158, 38)),
    (b"RUBY", Rgb::new(228, 68, 92)),
    (b"VIOLET", Rgb::new(152, 104, 244)),
    (b"MINT", Rgb::new(64, 234, 186)),
    (b"GOLD", Rgb::new(246, 206, 62)),
    (b"PINK", Rgb::new(244, 114, 178)),
    (b"CYAN", Rgb::new(56, 222, 248)),
];

pub const PATTERN_NAMES: [&[u8]; 8] = [
    b"SOLID",
    b"TUXEDO",
    b"TABBY",
    b"CALICO",
    b"SIAMESE",
    b"BICOLOR",
    b"SPOTTED",
    b"OMBRE",
];

pub const EYE_STYLE_NAMES: [&[u8]; 6] = [
    b"CLASSIC",
    b"SPARKLE",
    b"HAPPY",
    b"SLEEPY",
    b"STARRY",
    b"WIDE",
];

pub const MOUTH_NAMES: [&[u8]; 5] = [
    b"CLASSIC :3",
    b"SMUG",
    b"BLEP",
    b"SURPRISED",
    b"MINIMAL",
];

pub const BLUSH_NAMES: [&[u8]; 4] = [b"ROSY", b"PEACH", b"LAVENDER", b"NONE"];

pub const HAT_NAMES: [&[u8]; 9] = [
    b"NONE",
    b"BEANIE",
    b"CROWN",
    b"HEADSET",
    b"SPROUT",
    b"TOP HAT",
    b"WITCH HAT",
    b"HALO",
    b"BOW",
];

pub const GLASSES_NAMES: [&[u8]; 5] = [b"NONE", b"ROUND", b"SHADES", b"HEART", b"MONOCLE"];

pub const COLLAR_NAMES: [&[u8]; 5] = [b"NONE", b"BELL", b"BOWTIE", b"SCARF", b"BANDANA"];

pub const PROP_NAMES: [&[u8]; 5] = [
    b"DRUMS",
    b"KEYB & MOUSE",
    b"PIANO",
    b"DJ DECKS",
    b"CLEAN DESK",
];

pub const COUNTER_NAMES: [&[u8]; 3] = [b"TOTAL", b"SPLIT K/M", b"HIDDEN"];
pub const SCALE_NAMES: [&[u8]; 3] = [b"SMALL", b"NORMAL", b"BIG"];
pub const BREED_NAMES: [&[u8]; 6] = [b"CAT", b"PUPPY", b"SHIBA", b"CORGI", b"HOUND", b"PUG"];

pub const PRESETS: [Preset; PRESET_COUNT] = [
    // 8 MongoDog presets first!
    Preset {
        name: b"MONGO GOLDEN",
        config: CatConfig {
            pattern: 0,
            fur_color: 3, // Honey Gold
            accent_color: 1,
            eye_style: 1,
            eye_color: 0,
            mouth_style: 0,
            blush: 0,
            hat: 0,
            glasses: 0,
            collar: 1,
            prop: 0,
            counter_mode: 0,
            scale: 1,
            flags: FLAG_TOPMOST | FLAG_WHISKERS | breed_flag(BREED_PUPPY),
            seed: 42,
        },
    },
    Preset {
        name: b"DOGE SHIBA",
        config: CatConfig {
            pattern: 1,
            fur_color: 2, // Ginger
            accent_color: 1, // Warm Cream
            eye_style: 0,
            eye_color: 0,
            mouth_style: 1,
            blush: 1,
            hat: 4, // Sprout
            glasses: 0,
            collar: 4, // Bandana
            prop: 1,
            counter_mode: 0,
            scale: 1,
            flags: FLAG_TOPMOST | FLAG_WHISKERS | breed_flag(BREED_SHIBA),
            seed: 108,
        },
    },
    Preset {
        name: b"DERPY PUG",
        config: CatConfig {
            pattern: 0,
            fur_color: 1, // Warm Cream
            accent_color: 14, // Espresso
            eye_style: 5, // Wide derpy eyes
            eye_color: 0,
            mouth_style: 2, // Blep tongue
            blush: 0,
            hat: 0,
            glasses: 0,
            collar: 2, // Bowtie
            prop: 0,
            counter_mode: 0,
            scale: 1,
            flags: FLAG_TOPMOST | FLAG_WHISKERS | breed_flag(BREED_PUG),
            seed: 212,
        },
    },
    Preset {
        name: b"ROYAL CORGI",
        config: CatConfig {
            pattern: 5, // Bicolor
            fur_color: 2, // Ginger
            accent_color: 0, // Snow White
            eye_style: 1,
            eye_color: 3, // Amber
            mouth_style: 0,
            blush: 0,
            hat: 2, // Crown
            glasses: 0,
            collar: 1, // Bell
            prop: 2, // Piano
            counter_mode: 0,
            scale: 1,
            flags: FLAG_TOPMOST | FLAG_WHISKERS | breed_flag(BREED_CORGI),
            seed: 315,
        },
    },
    Preset {
        name: b"CHILL BEAGLE",
        config: CatConfig {
            pattern: 3, // Tricolor Calico
            fur_color: 0,
            accent_color: 2,
            eye_style: 3, // Sleepy chill
            eye_color: 0,
            mouth_style: 1,
            blush: 3,
            hat: 1, // Beanie
            glasses: 2, // Shades
            collar: 4, // Bandana
            prop: 3, // DJ Decks
            counter_mode: 0,
            scale: 1,
            flags: FLAG_TOPMOST | FLAG_WHISKERS | breed_flag(BREED_HOUND),
            seed: 419,
        },
    },
    Preset {
        name: b"DALMATIAN DJ",
        config: CatConfig {
            pattern: 6, // Spotted
            fur_color: 0, // Snow White
            accent_color: 8, // Void Black
            eye_style: 1,
            eye_color: 2, // Sky
            mouth_style: 2,
            blush: 0,
            hat: 3, // Headset
            glasses: 0,
            collar: 4,
            prop: 3, // DJ Decks
            counter_mode: 0,
            scale: 1,
            flags: FLAG_TOPMOST | FLAG_WHISKERS | breed_flag(BREED_PUPPY),
            seed: 525,
        },
    },
    Preset {
        name: b"CYBER HUSKY",
        config: CatConfig {
            pattern: 1, // Tuxedo mask
            fur_color: 7, // Charcoal
            accent_color: 0, // Snow White
            eye_style: 4, // Starry
            eye_color: 9, // Cyan
            mouth_style: 1,
            blush: 2,
            hat: 3, // Headset
            glasses: 0,
            collar: 0,
            prop: 1, // Keyb & Mouse
            counter_mode: 0,
            scale: 1,
            flags: FLAG_TOPMOST | FLAG_WHISKERS | breed_flag(BREED_SHIBA),
            seed: 630,
        },
    },
    Preset {
        name: b"CHOCO PUP",
        config: CatConfig {
            pattern: 1,
            fur_color: 4, // Chocolate
            accent_color: 1, // Warm Cream
            eye_style: 1,
            eye_color: 3, // Amber
            mouth_style: 0,
            blush: 1,
            hat: 5, // Top Hat
            glasses: 1, // Round
            collar: 3, // Scarf
            prop: 2, // Piano
            counter_mode: 0,
            scale: 1,
            flags: FLAG_TOPMOST | FLAG_WHISKERS | breed_flag(BREED_HOUND),
            seed: 735,
        },
    },
    // 4 Classic Cat presets
    Preset {
        name: b"SNOW KITTY",
        config: CatConfig {
            pattern: 0,
            fur_color: 0,
            accent_color: 1,
            eye_style: 0,
            eye_color: 0,
            mouth_style: 0,
            blush: 0,
            hat: 0,
            glasses: 0,
            collar: 0,
            prop: 0,
            counter_mode: 0,
            scale: 1,
            flags: FLAG_TOPMOST | FLAG_WHISKERS | breed_flag(BREED_CAT),
            seed: 42,
        },
    },
    Preset {
        name: b"GAMER VOID",
        config: CatConfig {
            pattern: 0,
            fur_color: 8,
            accent_color: 10,
            eye_style: 1,
            eye_color: 6,
            mouth_style: 1,
            blush: 2,
            hat: 3,
            glasses: 0,
            collar: 0,
            prop: 1,
            counter_mode: 0,
            scale: 1,
            flags: FLAG_TOPMOST | FLAG_WHISKERS | breed_flag(BREED_CAT),
            seed: 101,
        },
    },
    Preset {
        name: b"ORANGE CHAOS",
        config: CatConfig {
            pattern: 2,
            fur_color: 2,
            accent_color: 4,
            eye_style: 5,
            eye_color: 3,
            mouth_style: 2,
            blush: 1,
            hat: 4,
            glasses: 0,
            collar: 1,
            prop: 0,
            counter_mode: 0,
            scale: 1,
            flags: FLAG_TOPMOST | FLAG_WHISKERS | breed_flag(BREED_CAT),
            seed: 303,
        },
    },
    Preset {
        name: b"SAKURA MOCHI",
        config: CatConfig {
            pattern: 7,
            fur_color: 9,
            accent_color: 0,
            eye_style: 4,
            eye_color: 8,
            mouth_style: 0,
            blush: 0,
            hat: 8,
            glasses: 3,
            collar: 2,
            prop: 0,
            counter_mode: 0,
            scale: 1,
            flags: FLAG_TOPMOST | FLAG_WHISKERS | breed_flag(BREED_CAT),
            seed: 606,
        },
    },
];

/// Fast xorshift32 PRNG (zero dependencies).
#[inline]
pub fn next_rng(state: &mut u32) -> u32 {
    let mut x = *state;
    if x == 0 {
        x = 0x6D2B_79F5;
    }
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    x
}

/// Deterministic hash to float in [0.0, 1.0) for organic per-cat procedural pattern details.
#[inline]
pub fn seed_hash_f32(seed: u16, salt: u32) -> f32 {
    let mut x = (seed as u32).wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    ((x & 0xFFFF) as f32) * (1.0 / 65536.0)
}

/// Procedural aesthetic Cat Generator: creates unique, charming, readable cats while
/// preserving the user's preferred window scale, counter mode, and window flags!
pub fn generate_random_cat(seed_in: u32, current: CatConfig) -> CatConfig {
    let mut rng = seed_in ^ 0xA5A5_1337;
    let _ = next_rng(&mut rng);

    let archetype = next_rng(&mut rng) % 10;
    let (pattern, fur_color, accent_color) = match archetype {
        // 0..3: Classic realistic domestic cats
        0 => {
            let furs = [0u8, 1, 2, 3, 5, 6, 7, 8];
            let fur = furs[(next_rng(&mut rng) as usize) % furs.len()];
            let acc = if fur == 0 || fur == 1 { 2 } else { 0 };
            (0u8, fur, acc)
        }
        1 => {
            // Tuxedo
            let darks = [7u8, 8, 6, 4, 14, 15];
            let fur = darks[(next_rng(&mut rng) as usize) % darks.len()];
            let acc = if (next_rng(&mut rng) & 1) == 0 { 0 } else { 1 };
            (1u8, fur, acc)
        }
        2 => {
            // Tabby
            let pairs: [(u8, u8); 5] = [(2, 4), (3, 4), (5, 7), (1, 2), (13, 4)];
            let (fur, acc) = pairs[(next_rng(&mut rng) as usize) % pairs.len()];
            (2u8, fur, acc)
        }
        3 => {
            // Calico
            let bases = [0u8, 1];
            let patches = [2u8, 3, 13, 9];
            let fur = bases[(next_rng(&mut rng) as usize) % bases.len()];
            let acc = patches[(next_rng(&mut rng) as usize) % patches.len()];
            (3u8, fur, acc)
        }
        4 => {
            // Siamese
            let pairs: [(u8, u8); 4] = [(1, 14), (0, 6), (1, 4), (0, 7)];
            let (fur, acc) = pairs[(next_rng(&mut rng) as usize) % pairs.len()];
            (4u8, fur, acc)
        }
        5 => {
            // Bicolor / Cow cat
            let pairs: [(u8, u8); 6] = [(0, 8), (0, 2), (0, 6), (1, 4), (6, 0), (2, 0)];
            let (fur, acc) = pairs[(next_rng(&mut rng) as usize) % pairs.len()];
            (5u8, fur, acc)
        }
        6 => {
            // Spotted
            let pairs: [(u8, u8); 5] = [(0, 8), (1, 4), (3, 14), (0, 2), (10, 6)];
            let (fur, acc) = pairs[(next_rng(&mut rng) as usize) % pairs.len()];
            (6u8, fur, acc)
        }
        // 7..9: Stylized pastel / cyber / fantasy cats
        7 => {
            // Pastel ombre
            let pastels = [9u8, 10, 11, 12, 13];
            let fur = pastels[(next_rng(&mut rng) as usize) % pastels.len()];
            let acc = if (next_rng(&mut rng) & 1) == 0 {
                0
            } else {
                pastels[((next_rng(&mut rng) as usize) + 1) % pastels.len()]
            };
            (7u8, fur, acc)
        }
        8 => {
            // Cyber / Midnight
            let darks = [8u8, 15, 7];
            let neons = [9u8, 10, 11, 12];
            let fur = darks[(next_rng(&mut rng) as usize) % darks.len()];
            let acc = neons[(next_rng(&mut rng) as usize) % neons.len()];
            let pat = if (next_rng(&mut rng) & 1) == 0 { 7 } else { 6 };
            (pat, fur, acc)
        }
        _ => {
            // Wild pastel solid
            let pastels = [9u8, 10, 11, 12, 13];
            let fur = pastels[(next_rng(&mut rng) as usize) % pastels.len()];
            let acc = (fur + 3) % FUR_COUNT;
            (0u8, fur, acc)
        }
    };

    let fur_luma = FUR_PALETTE[fur_color as usize].1.luma();
    let eye_style = (next_rng(&mut rng) % EYE_STYLE_COUNT as u32) as u8;
    let eye_color = if fur_luma < 65 {
        // Bright glowing eyes on dark cats
        let bright = [1u8, 2, 3, 5, 6, 7, 8, 9];
        bright[(next_rng(&mut rng) as usize) % bright.len()]
    } else if eye_style == 0 && (next_rng(&mut rng) % 3) != 0 {
        0 // Classic onyx dots look iconic on light cats!
    } else {
        (next_rng(&mut rng) % EYE_COLOR_COUNT as u32) as u8
    };

    let mouth_style = (next_rng(&mut rng) % MOUTH_COUNT as u32) as u8;
    let blush = (next_rng(&mut rng) % BLUSH_COUNT as u32) as u8;

    // Tasteful accessory rolling: avoid cluttering every single slot at once
    let hat = if (next_rng(&mut rng) % 10) < 7 {
        1 + (next_rng(&mut rng) % (HAT_COUNT as u32 - 1)) as u8
    } else {
        0
    };
    let glasses = if (next_rng(&mut rng) % 10) < 4 {
        1 + (next_rng(&mut rng) % (GLASSES_COUNT as u32 - 1)) as u8
    } else {
        0
    };
    let collar = if (next_rng(&mut rng) % 10) < 6 {
        1 + (next_rng(&mut rng) % (COLLAR_COUNT as u32 - 1)) as u8
    } else {
        0
    };
    let prop = (next_rng(&mut rng) % PROP_COUNT as u32) as u8;
    let seed = (next_rng(&mut rng) & 0xFFFF) as u16;
    // 75% MongoDogs across all 5 dog breeds, 25% Cats!
    let breed_roll = next_rng(&mut rng) % 20;
    let breed = if breed_roll < 15 {
        1 + (breed_roll % (BREED_COUNT as u32 - 1)) as u8
    } else {
        BREED_CAT
    };

    let mut cfg = CatConfig {
        pattern,
        fur_color,
        accent_color,
        eye_style,
        eye_color,
        mouth_style,
        blush,
        hat,
        glasses,
        collar,
        prop,
        counter_mode: current.counter_mode,
        scale: current.scale,
        flags: ((current.flags & !BREED_MASK) | FLAG_WHISKERS) | breed_flag(breed),
        seed,
    };
    cfg.sanitize();
    cfg
}
