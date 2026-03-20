use std::{env, fs, path::PathBuf};

pub struct State {
    pub window_x: i32,
    pub window_y: i32,
    pub image_x: i32,
    pub image_y: i32,
    pub frame: i32,
    pub key_count: u32,
    pub left_click_count: u32,
    pub right_click_count: u32,
    pub wheel_count: u32,
    pub input_count: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            window_x: 100,
            window_y: 100,
            image_x: 50,
            image_y: 50,
            frame: 0,
            key_count: 0,
            left_click_count: 0,
            right_click_count: 0,
            wheel_count: 0,
            input_count: 0,
        }
    }
}

impl State {
    pub fn load() -> Self {
        let content = fs::read_to_string(state_file().unwrap_or_default())
            .ok()
            .unwrap_or_default();
        let parts: Vec<&str> = content.trim().split(',').collect();
        Self {
            window_x: parts.first().and_then(|v| v.parse().ok()).unwrap_or(100),
            window_y: parts.get(1).and_then(|v| v.parse().ok()).unwrap_or(100),
            image_x: parts.get(2).and_then(|v| v.parse().ok()).unwrap_or(50),
            image_y: parts.get(3).and_then(|v| v.parse().ok()).unwrap_or(50),
            frame: parts.get(4).and_then(|v| v.parse().ok()).unwrap_or(0),
            key_count: parts.get(5).and_then(|v| v.parse().ok()).unwrap_or(0),
            left_click_count: parts.get(6).and_then(|v| v.parse().ok()).unwrap_or(0),
            right_click_count: parts.get(7).and_then(|v| v.parse().ok()).unwrap_or(0),
            wheel_count: parts.get(8).and_then(|v| v.parse().ok()).unwrap_or(0),
            input_count: parts.get(9).and_then(|v| v.parse().ok()).unwrap_or(0),
        }
    }

    pub fn save(&self) {
        let c = format!(
            "{},{},{},{},{},{},{},{},{},{}",
            self.window_x,
            self.window_y,
            self.image_x,
            self.image_y,
            self.frame,
            self.key_count,
            self.left_click_count,
            self.right_click_count,
            self.wheel_count,
            self.input_count
        );
        if let Some(p) = state_file() {
            let _ = fs::write(p, c);
        }
    }
}

fn state_file() -> Option<PathBuf> {
    let appdata = env::var("APPDATA").ok()?;
    let dir = PathBuf::from(appdata).join("MongoDog");
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join("state.txt"))
}
