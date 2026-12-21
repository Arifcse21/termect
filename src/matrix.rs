use std::time::{Duration, Instant};

/// How long the app must be idle before the local matrix rain screensaver
/// appears.
pub const MATRIX_RAIN_IDLE_AFTER: Duration = Duration::from_secs(5 * 60);

/// Time between rain steps. The event loop ticks faster than this, so the
/// animation stays smooth without advancing too quickly.
const STEP_INTERVAL: Duration = Duration::from_millis(55);

const GLYPHS: &[u8] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz#$%&*+-=<>?@^~";

pub fn matrix_rain_due(idle_for: Duration) -> bool {
    idle_for >= MATRIX_RAIN_IDLE_AFTER
}

#[derive(Clone, Debug)]
pub struct MatrixColumn {
    /// Row of the leading (brightest) glyph. May be negative while entering
    /// from above the screen.
    pub head: i32,
    /// Glyphs from the head backwards along the trail.
    pub glyphs: Vec<u8>,
    speed: i32,
}

#[derive(Debug)]
pub struct MatrixRain {
    width: u16,
    height: u16,
    columns: Vec<MatrixColumn>,
    rng: u64,
    last_step: Instant,
}

impl Default for MatrixRain {
    fn default() -> Self {
        Self::new()
    }
}

impl MatrixRain {
    pub fn new() -> Self {
        Self {
            width: 0,
            height: 0,
            columns: Vec::new(),
            rng: rand::random::<u64>(),
            last_step: Instant::now(),
        }
    }

    #[cfg(test)]
    pub fn with_seed(width: u16, height: u16, seed: u64) -> Self {
        let mut rain = Self {
            width: 0,
            height: 0,
            columns: Vec::new(),
            rng: seed,
            last_step: Instant::now(),
        };
        rain.resize(width, height);
        rain
    }

    pub fn columns(&self) -> &[MatrixColumn] {
        &self.columns
    }

    pub fn resize(&mut self, width: u16, height: u16) {
        if width == self.width && height == self.height {
            return;
        }
        self.width = width;
        self.height = height;
        self.columns.clear();
        if width == 0 || height == 0 {
            return;
        }
        let mut rng = self.rng;
        self.columns = (0..width)
            .map(|_| {
                let mut col = MatrixColumn {
                    head: 0,
                    glyphs: Vec::new(),
                    speed: 1,
                };
                reset_column(&mut col, height, &mut rng, true);
                col
            })
            .collect();
        self.rng = rng;
    }

    pub fn advance(&mut self, now: Instant) {
        if self.width == 0 || self.height == 0 {
            self.last_step = now;
            return;
        }
        if now.saturating_duration_since(self.last_step) < STEP_INTERVAL {
            return;
        }
        self.last_step = now;
        self.step();
    }

    pub fn step(&mut self) {
        if self.columns.is_empty() || self.height == 0 {
            return;
        }
        let mut rng = self.rng;
        for col in &mut self.columns {
            col.head += col.speed;
            if col.head - col.glyphs.len() as i32 > self.height as i32 {
                reset_column(col, self.height, &mut rng, false);
            } else if next_rand(&mut rng) % 6 == 0 && !col.glyphs.is_empty() {
                let idx = (next_rand(&mut rng) as usize) % col.glyphs.len();
                col.glyphs[idx] = random_glyph(&mut rng);
            }
        }
        self.rng = rng;
    }
}

fn next_rand(rng: &mut u64) -> u64 {
    // SplitMix64: tiny deterministic generator so the animation needs no
    // shared state and tests can seed it.
    *rng = rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *rng;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn rand_range(rng: &mut u64, lo: i32, hi_exclusive: i32) -> i32 {
    if hi_exclusive <= lo {
        return lo;
    }
    let span = (hi_exclusive - lo) as u64;
    lo + (next_rand(rng) % span) as i32
}

fn random_glyph(rng: &mut u64) -> u8 {
    GLYPHS[(next_rand(rng) as usize) % GLYPHS.len()]
}

fn reset_column(col: &mut MatrixColumn, height: u16, rng: &mut u64, initial: bool) {
    let h = height as i32;
    let max_trail = h.clamp(4, 28);
    let trail = rand_range(rng, 4, max_trail + 1).max(1);
    col.head = if initial {
        rand_range(rng, -trail, h.max(1))
    } else {
        -rand_range(rng, 1, trail + 1)
    };
    col.speed = if next_rand(rng) % 4 == 0 { 2 } else { 1 };
    col.glyphs = (0..trail).map(|_| random_glyph(rng)).collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_rain_starts_after_5_minutes_idle() {
        assert_eq!(MATRIX_RAIN_IDLE_AFTER, Duration::from_secs(5 * 60));
        assert!(!matrix_rain_due(Duration::from_secs(5 * 60 - 1)));
        assert!(matrix_rain_due(Duration::from_secs(5 * 60)));
        assert!(matrix_rain_due(Duration::from_secs(10 * 60)));
    }

    #[test]
    fn matrix_rain_resizes_and_advances_columns() {
        let mut rain = MatrixRain::with_seed(12, 10, 42);
        assert_eq!(rain.columns().len(), 12);
        assert!(rain.columns().iter().all(|c| !c.glyphs.is_empty()));
        assert!(rain
            .columns()
            .iter()
            .flat_map(|c| c.glyphs.iter())
            .all(|g| GLYPHS.contains(g)));

        let before: Vec<i32> = rain.columns().iter().map(|c| c.head).collect();
        rain.step();
        let after: Vec<i32> = rain.columns().iter().map(|c| c.head).collect();
        assert_ne!(before, after);
        assert_eq!(rain.columns().len(), 12);

        rain.resize(8, 6);
        assert_eq!(rain.columns().len(), 8);
        rain.resize(0, 0);
        assert!(rain.columns().is_empty());
    }
}
