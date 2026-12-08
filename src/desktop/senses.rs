//! What the desktop slime "senses", with no special permissions and on every desktop:
//! - new screenshots (image files appearing in picture folders)
//! - low battery / charger plugged in (/sys/class/power_supply)
//! - heavy system load (/proc/loadavg)
//! - the terminal slime (local socket): commands run and faces shown
//!
//! (Global keystrokes are not readable under Wayland, by design, for security.)

use std::os::unix::net::UnixDatagram;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};
use std::{env, fs};

pub enum Event {
    Screenshot,
    BatteryLow,
    Charging,
    Hot,
    Command { ok: bool },
    Face(String),
}

/// Desktop slime socket; the terminal sends it short text messages.
pub fn socket_path() -> PathBuf {
    match env::var_os("XDG_RUNTIME_DIR") {
        Some(d) => PathBuf::from(d).join("slime-sama.sock"),
        None => env::temp_dir().join(format!("slime-sama-{}.sock", unsafe { libc::getuid() })),
    }
}

/// Sends from the terminal. Silent if the desktop slime is not running.
pub fn notify(msg: &str) {
    if let Ok(s) = UnixDatagram::unbound() {
        let _ = s.send_to(msg.as_bytes(), socket_path());
    }
}

pub struct Senses {
    sock: Option<UnixDatagram>,
    shot_dirs: Vec<PathBuf>,
    last_shot: SystemTime,
    next_shot_check: Instant,
    next_slow_check: Instant,
    battery_low_warned: bool,
    was_discharging: Option<bool>,
    hot_checks: u32,
    next_hot: Instant,
}

impl Senses {
    pub fn new() -> Senses {
        let path = socket_path();
        let _ = fs::remove_file(&path); // stale socket from a previous instance
        let sock = UnixDatagram::bind(&path).ok();
        if let Some(s) = &sock {
            let _ = s.set_nonblocking(true);
        }
        Senses {
            sock,
            shot_dirs: screenshot_dirs(),
            last_shot: SystemTime::now(),
            next_shot_check: Instant::now(),
            next_slow_check: Instant::now() + Duration::from_secs(5),
            battery_low_warned: false,
            was_discharging: None,
            hot_checks: 0,
            next_hot: Instant::now(),
        }
    }

    pub fn poll(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        if let Some(s) = &self.sock {
            let mut buf = [0u8; 256];
            while let Ok(n) = s.recv(&mut buf) {
                let msg = String::from_utf8_lossy(&buf[..n]);
                match msg.split_once(' ') {
                    Some(("cmd", st)) => events.push(Event::Command { ok: st.trim() == "0" }),
                    Some(("face", f)) => events.push(Event::Face(f.trim().to_string())),
                    _ => {}
                }
            }
        }
        let now = Instant::now();
        if now >= self.next_shot_check {
            self.next_shot_check = now + Duration::from_millis(1500);
            if self.new_screenshot() {
                events.push(Event::Screenshot);
            }
        }
        if now >= self.next_slow_check {
            self.next_slow_check = now + Duration::from_secs(20);
            events.extend(self.battery());
            if self.hot() {
                events.push(Event::Hot);
            }
        }
        events
    }

    fn new_screenshot(&mut self) -> bool {
        let newest = self
            .shot_dirs
            .iter()
            .filter_map(|d| fs::read_dir(d).ok())
            .flatten()
            .flatten()
            .filter(|e| {
                let name = e.file_name().to_string_lossy().to_lowercase();
                [".png", ".jpg", ".jpeg", ".webp"].iter().any(|ext| name.ends_with(ext))
            })
            .filter_map(|e| e.metadata().ok()?.modified().ok())
            .max();
        match newest {
            Some(t) if t > self.last_shot => {
                self.last_shot = t;
                true
            }
            _ => false,
        }
    }

    fn battery(&mut self) -> Vec<Event> {
        let Some(bat) = fs::read_dir("/sys/class/power_supply").ok().and_then(|d| {
            d.flatten()
                .map(|e| e.path())
                .find(|p| fs::read_to_string(p.join("type")).is_ok_and(|t| t.trim() == "Battery"))
        }) else {
            return vec![];
        };
        let capacity: u32 = fs::read_to_string(bat.join("capacity"))
            .ok()
            .and_then(|c| c.trim().parse().ok())
            .unwrap_or(100);
        let discharging = fs::read_to_string(bat.join("status")).is_ok_and(|s| s.trim() == "Discharging");
        let mut ev = vec![];
        if self.was_discharging == Some(true) && !discharging {
            ev.push(Event::Charging);
        }
        self.was_discharging = Some(discharging);
        if discharging && capacity <= 15 && !self.battery_low_warned {
            ev.push(Event::BatteryLow);
            self.battery_low_warned = true;
        }
        if !discharging || capacity > 20 {
            self.battery_low_warned = false;
        }
        ev
    }

    /// Load average above the core count two checks in a row; fires at most once every 15 minutes.
    fn hot(&mut self) -> bool {
        let load: f32 = fs::read_to_string("/proc/loadavg")
            .ok()
            .and_then(|l| l.split_whitespace().next()?.parse().ok())
            .unwrap_or(0.0);
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get()) as f32;
        self.hot_checks = if load > cores * 1.2 { self.hot_checks + 1 } else { 0 };
        if self.hot_checks >= 2 && Instant::now() >= self.next_hot {
            self.next_hot = Instant::now() + Duration::from_secs(900);
            return true;
        }
        false
    }
}

impl Drop for Senses {
    fn drop(&mut self) {
        if self.sock.is_some() {
            let _ = fs::remove_file(socket_path());
        }
    }
}

/// Folders where screenshot tools save (GNOME, KDE Spectacle, grim/hyprshot, Flameshot...).
fn screenshot_dirs() -> Vec<PathBuf> {
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else {
        return vec![];
    };
    let mut bases = vec![home.join("Pictures"), home.join("Images")];
    if let Ok(out) = std::process::Command::new("xdg-user-dir").arg("PICTURES").output() {
        let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        if p.is_absolute() {
            bases.push(p);
        }
    }
    let mut dirs: Vec<PathBuf> = env::var_os("XDG_SCREENSHOTS_DIR").map(PathBuf::from).into_iter().collect();
    for b in bases {
        for sub in [
            "",
            "Screenshots",
            "Captures d’écran",
            "Captures d'écran",
            "Capturas de pantalla",
            "Bildschirmfotos",
        ] {
            dirs.push(if sub.is_empty() { b.clone() } else { b.join(sub) });
        }
    }
    dirs.retain(|d| d.is_dir());
    dirs.sort();
    dirs.dedup();
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_messages_reach_the_desktop_slime() {
        let dir = env::temp_dir().join(format!("slime-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // SAFETY: isolated test; the variable is only read by this test process
        unsafe { env::set_var("XDG_RUNTIME_DIR", &dir) };
        let mut s = Senses::new();
        notify("cmd 1");
        notify("face roi");
        let ev = s.poll();
        assert!(matches!(ev.first(), Some(Event::Command { ok: false })));
        assert!(matches!(ev.get(1), Some(Event::Face(f)) if f == "roi"));
        drop(s);
        assert!(!socket_path().exists(), "socket removed on shutdown");
        fs::remove_dir_all(dir).ok();
    }
}
