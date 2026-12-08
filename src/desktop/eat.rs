//! "Predator" mode: the slime swallows the window under it and spits it out later.
//! - Hyprland: the window shrinks and slides into the slime's mouth, waits in a hidden special
//!   workspace (`special:slime`), then comes back out, growing back to its original place.
//! - KDE Plasma 6: a small KWin script minimizes and later restores it.
//!
//! Elsewhere (GNOME...) there is no clean way to touch other apps' windows, so no meals.

use std::process::Command;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

/// Point in slime-surface coordinates.
pub type Pt = (f32, f32);
/// x, y, width, height (Hyprland global coordinates)
type Geo = (i64, i64, i64, i64);

/// One window animation at a time; shutdown also waits for the running one to finish.
static ANIM: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, PartialEq, Debug)]
enum Wm {
    Hyprland,
    Kde,
}

/// A window in the stomach, plus what is needed to give it back.
#[derive(Clone, PartialEq, Debug)]
pub enum Meal {
    Hypr {
        addr: String,
        ws: i64,
        floating: bool,
        geo: Geo,
        off: (i64, i64),
    },
    Kde {
        mark: u32,
    },
}

/// Eat / spit hooks, wired to the real desktop (or to fakes in tests).
#[derive(Clone, Copy)]
pub struct Stomach {
    /// (meal number, pointer, slime mouth)
    pub eat: fn(u32, Pt, Pt) -> Option<Meal>,
    /// (meal, slime mouth, animate?)
    pub spit: fn(&Meal, Pt, bool),
}

pub fn detect() -> Option<Stomach> {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        Some(Stomach {
            eat: |n, p, m| eat(Wm::Hyprland, n, p, m),
            spit,
        })
    } else if std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE")) {
        Some(Stomach {
            eat: |n, p, m| eat(Wm::Kde, n, p, m),
            spit,
        })
    } else {
        None
    }
}

/// Swallows the window under the cursor. `n` is the meal number (used as a marker on KDE).
fn eat(wm: Wm, n: u32, pointer: Pt, mouth: Pt) -> Option<Meal> {
    match wm {
        Wm::Hyprland => {
            let (cx, cy) = parse_point(&hyprctl(&["cursorpos"])?)?;
            let (addr, ws, floating, geo) = window_at(&hyprctl(&["clients"])?, cx, cy)?;
            // slime surface → global screen offset, measured via the pointer
            let off = (cx - pointer.0 as i64, cy - pointer.1 as i64);
            let meal = Meal::Hypr {
                addr: addr.clone(),
                ws,
                floating,
                geo,
                off,
            };
            let mouth = morsel(mouth, off);
            thread::spawn(move || {
                let _anim = ANIM.lock();
                if !floating {
                    dispatch(&format!("togglefloating address:{addr}"));
                }
                place(&addr, geo);
                slide(&addr, geo, mouth, |p| p * p); // accelerating: sucked in
                dispatch(&format!("movetoworkspacesilent special:slime,address:{addr}"));
            });
            Some(meal)
        }
        Wm::Kde => {
            // A unique 0.99... opacity marks the window so it can be found again when spitting it out.
            // shortcut: KWin returns nothing to the caller, so we assume a window was there; upgrade to kdotool or a custom D-Bus call to know for sure.
            let mark = 0.99 - n as f64 * 0.0001;
            kwin(&format!(
                "const p = workspace.cursorPos; const o = workspace.stackingOrder;
                 for (let i = o.length - 1; i >= 0; i--) {{
                   const w = o[i], g = w.frameGeometry;
                   if (!w.normalWindow || w.minimized || !(w.onAllDesktops || w.desktops.includes(workspace.currentDesktop))) continue;
                   if (p.x < g.x || p.y < g.y || p.x >= g.x + g.width || p.y >= g.y + g.height) continue;
                   w.opacity = {mark}; w.minimized = true; break;
                 }}"
            ))?;
            Some(Meal::Kde { mark: n })
        }
    }
}

/// Spits a window back out where it was.
fn spit(meal: &Meal, mouth: Pt, animate: bool) {
    match meal.clone() {
        Meal::Hypr {
            addr,
            ws,
            floating,
            geo,
            off,
        } => {
            let out = move || {
                let _anim = ANIM.lock();
                let mouth = morsel(mouth, off);
                if animate {
                    place(&addr, mouth);
                }
                dispatch(&format!("movetoworkspacesilent {ws},address:{addr}"));
                if animate {
                    slide(&addr, mouth, geo, |p| 1.0 - (1.0 - p) * (1.0 - p)); // bursts out, then slows down
                }
                place(&addr, geo);
                if !floating {
                    dispatch(&format!("togglefloating address:{addr}"));
                }
            };
            if animate {
                thread::spawn(out);
            } else {
                out(); // on shutdown: right now, before the process exits
            }
        }
        Meal::Kde { mark } => {
            let mark = 0.99 - mark as f64 * 0.0001;
            kwin(&format!(
                "for (const w of workspace.stackingOrder) {{
                   if (Math.abs(w.opacity - {mark}) < 0.00001) {{ w.opacity = 1; w.minimized = false; workspace.activeWindow = w; }}
                 }}"
            ));
        }
    }
}

/// Small window-sized bite at the mouth (global coordinates).
fn morsel(mouth: Pt, off: (i64, i64)) -> Geo {
    (mouth.0 as i64 + off.0 - 20, mouth.1 as i64 + off.1 - 15, 40, 30)
}

fn dispatch(cmd: &str) {
    hyprctl(&["dispatch", cmd]);
}

fn place(addr: &str, (x, y, w, h): Geo) {
    hyprctl(&[
        "--batch",
        &format!("dispatch resizewindowpixel exact {w} {h},address:{addr} ; dispatch movewindowpixel exact {x} {y},address:{addr}"),
    ]);
}

/// Animates the window from `a` to `b` (~0.4 s). `ease` maps progress 0..1 → 0..1.
fn slide(addr: &str, a: Geo, b: Geo, ease: fn(f32) -> f32) {
    const STEPS: u32 = 12;
    for i in 1..=STEPS {
        let p = ease(i as f32 / STEPS as f32);
        let mix = |u: i64, v: i64| u + ((v - u) as f32 * p) as i64;
        place(addr, (mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2), mix(a.3, b.3)));
        thread::sleep(Duration::from_millis(28));
    }
}

fn hyprctl(args: &[&str]) -> Option<String> {
    let out = Command::new("hyprctl").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Runs a one-shot KWin script (D-Bus org.kde.KWin /Scripting).
fn kwin(js: &str) -> Option<()> {
    let path = std::env::temp_dir().join(format!("slime-sama-kwin-{}.js", std::process::id()));
    std::fs::write(&path, js).ok()?;
    let send = |obj: &str, method: &str, args: &[&str]| {
        Command::new("dbus-send")
            .args(["--session", "--print-reply", "--dest=org.kde.KWin", obj, method])
            .args(args)
            .output()
            .ok()
    };
    let name = "string:slime-sama";
    send("/Scripting", "org.kde.kwin.Scripting.unloadScript", &[name]);
    let out = send(
        "/Scripting",
        "org.kde.kwin.Scripting.loadScript",
        &[&format!("string:{}", path.display()), name],
    )?;
    let id: i64 = String::from_utf8_lossy(&out.stdout).split_whitespace().last()?.parse().ok()?;
    let ran = id >= 0 && send(&format!("/Scripting/Script{id}"), "org.kde.kwin.Script.run", &[]).is_some_and(|o| o.status.success());
    send("/Scripting", "org.kde.kwin.Scripting.unloadScript", &[name]);
    let _ = std::fs::remove_file(path);
    ran.then_some(())
}

/// "2339, 683" → (2339, 683)
fn parse_point(s: &str) -> Option<(i64, i64)> {
    let (a, b) = s.trim().split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// A Hyprland window: (address, workspace, floating?, geometry).
type Client = (String, i64, bool, Geo);

/// Visible window under (x, y) in the text output of `hyprctl clients`.
/// Floating windows win; otherwise the most recently focused one.
fn window_at(clients: &str, x: i64, y: i64) -> Option<Client> {
    let mut best: Option<((bool, i64), Client)> = None;
    for block in clients.split("\nWindow ").map(|b| b.trim_start_matches("Window ")) {
        let Some(id) = block.split_whitespace().next() else { continue };
        let addr = format!("0x{id}");
        let field = |k: &str| {
            block
                .lines()
                .find_map(|l| l.trim().strip_prefix(k)?.strip_prefix(": ").map(str::trim))
        };
        let num = |k: &str| field(k).and_then(|v| v.parse::<i64>().ok());
        let ws = field("workspace").and_then(|v| v.split_whitespace().next()?.parse::<i64>().ok());
        let (Some((wx, wy)), Some((w, h)), Some(ws)) = (field("at").and_then(parse_point), field("size").and_then(parse_point), ws) else {
            continue;
        };
        // shortcut: without the `visible` field (Hyprland < 0.5x) the window is assumed visible, upgrade if older Hyprland must be supported
        let shown = num("mapped") == Some(1) && num("hidden") != Some(1) && num("visible") != Some(0) && ws > 0;
        if !shown || x < wx || y < wy || x >= wx + w || y >= wy + h {
            continue;
        }
        let floating = num("floating") == Some(1);
        let rank = (floating, -num("focusHistoryID").unwrap_or(99));
        if best.as_ref().is_none_or(|b| rank > b.0) {
            best = Some((rank, (addr, ws, floating, (wx, wy, w, h))));
        }
    }
    best.map(|b| b.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIENTS: &str = "Window 56239bfc7af0 -> zed:\n\tmapped: 1\n\thidden: 0\n\tvisible: 1\n\tat: 0,0\n\tsize: 1000,800\n\tworkspace: 2 (2)\n\tfloating: 0\n\tfocusHistoryID: 1\n\n\
Window 5623aaaa0001 -> kitty:\n\tmapped: 1\n\thidden: 0\n\tvisible: 1\n\tat: 100,100\n\tsize: 300,300\n\tworkspace: 2 (2)\n\tfloating: 1\n\tfocusHistoryID: 2\n\n\
Window 5623bbbb0002 -> hidden:\n\tmapped: 1\n\thidden: 0\n\tvisible: 0\n\tat: 0,0\n\tsize: 1000,800\n\tworkspace: 3 (3)\n\tfloating: 0\n\tfocusHistoryID: 0\n";

    #[test]
    fn finds_the_window_under_the_cursor() {
        assert_eq!(parse_point("2339, 683\n"), Some((2339, 683)));
        assert_eq!(
            window_at(CLIENTS, 150, 150),
            Some(("0x5623aaaa0001".into(), 2, true, (100, 100, 300, 300))),
            "the floating window wins"
        );
        assert_eq!(
            window_at(CLIENTS, 900, 700),
            Some(("0x56239bfc7af0".into(), 2, false, (0, 0, 1000, 800))),
            "not the window from a hidden workspace"
        );
        assert_eq!(window_at(CLIENTS, 1500, 900), None);
    }
}
