//! slime-sama: a slime that lives in your terminal. It fixes your typos, judges you in Japanese
//! and reacts to what you do (opening a terminal, commit, push, rm -rf, vim, all-nighters…).

mod anim;
mod desktop;

use anim::Anim;
use std::io::{self, BufRead, IsTerminal, Write};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, exit};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

/// (Japanese, romaji, French, English)
type Line = (&'static str, &'static str, &'static str, &'static str);
/// A slime face (image file name) and what it says.
type Moment = (&'static str, Line);

// ---------- command not found (depends on today's error count)
const LOST: &[Moment] = &[
    (
        "perplexe",
        (
            "えーー？……なにそれぇ？",
            "ēē? …nani soree?",
            "Heeein ? …C'est quoi ça ?",
            "Huuuh? …What's that?",
        ),
    ),
    (
        "confus",
        (
            "んー……？そんなコマンド、ないよぉ？",
            "nn…? sonna komando, nai yoo?",
            "Mmh… ? Cette commande existe pas, tu sais ?",
            "Hmm…? That command doesn't exist, y'know?",
        ),
    ),
];
const ANNOYED: &[Moment] = &[
    (
        "agace",
        (
            "えーーーー……。また間違えたのぉ？……ボケーー。",
            "ēēē… mata machigaeta noo? …bokēē.",
            "Eeeeh… t'as encore raté ? …Boulet.",
            "Eeeeh… you messed up again? …Dummy.",
        ),
    ),
    (
        "boude",
        (
            "はぁーー……。ちゃんと打ってよぉ……",
            "hāā… chanto utte yoo…",
            "Pfff… tape correctement…",
            "Sigh… type properly…",
        ),
    ),
];
const ANGRY: &[Moment] = &[
    (
        "colere",
        (
            "もぉーー！いい加減にしろぉっ！",
            "mōō! ii kagen ni shiroo!",
            "Raaah ! Ça suffit maintenant !",
            "Ugh! That's enough!",
        ),
    ),
    (
        "colere",
        (
            "ねぇ……何回目だと思ってるのぉ？……ボケェ。",
            "nee… nankaime da to omotteru noo? …bokee.",
            "Dis… tu crois que c'est la combientième fois ? …Boulet.",
            "Hey… how many times is this now? …Dummy.",
        ),
    ),
];
const DESPAIR: &[Moment] = &[
    (
        "crie",
        (
            "あーーもう……知らない。知らないからねっ！",
            "āā mō… shiranai. shiranai kara ne!",
            "Aaah… j'abandonne. Débrouille-toi !",
            "Aaah… I give up. You're on your own!",
        ),
    ),
    (
        "crie",
        (
            "ねぇ……キーボード、逆さまじゃなーい？",
            "nee… kībōdo, sakasama janāi?",
            "Dis… ton clavier serait pas à l'envers ?",
            "Hey… is your keyboard upside down?",
        ),
    ),
];
const GUESS: Moment = (
    "fier",
    (
        "ふふーん……もしかしてぇ、これかなぁ？",
        "fufūn… moshikashitee, kore kanaa?",
        "Hmhm… tu voulais pas plutôt dire ça ?",
        "Hehe… did you mean this?",
    ),
);
const ACCEPTED: Moment = (
    "ok",
    (
        "よし、いってらっしゃい！",
        "yoshi, itterasshai!",
        "Allez, c'est parti !",
        "Alright, off you go!",
    ),
);
const REFUSED: Moment = (
    "boude",
    (
        "ふーん……いいけどぉ。",
        "fūn… ii kedoo.",
        "Hmpf… comme tu veux.",
        "Hmph… fine, whatever.",
    ),
);
/// Typing a kind word as a command: not an error, the slime blushes.
const SWEET: Moment = (
    "amoureux",
    (
        "えへへ……照れるなぁ。",
        "ehehe… tereru naa.",
        "Héhé… tu me fais rougir.",
        "Hehe… you're making me blush.",
    ),
);
const SWEET_WORDS: &[&str] = &[
    "merci",
    "thanks",
    "thx",
    "arigato",
    "arigatou",
    "ありがとう",
    "love",
    "iloveyou",
    "slime",
    "rimuru",
    "リムル",
];

// ---------- terminal opened (once per time of day)
const MORNING: Moment = (
    "coucou",
    (
        "おはよう！今日もがんばろ！",
        "ohayō! kyō mo ganbaro!",
        "Bonjour ! On s'y met ?",
        "Morning! Let's do this!",
    ),
);
const AFTERNOON: Moment = (
    "content",
    (
        "やっほー！調子どう？",
        "yahhō! chōshi dō?",
        "Coucou ! Ça va ?",
        "Hey! How's it going?",
    ),
);
const EVENING: Moment = (
    "calme",
    (
        "こんばんは〜。ゆっくりいこう。",
        "konbanwa~. yukkuri ikō.",
        "Bonsoir~ On y va tranquille.",
        "Evening~ Let's take it easy.",
    ),
);
const NIGHT: Moment = (
    "fatigue",
    (
        "こんな時間に……？早く寝なさい……",
        "konna jikan ni…? hayaku nenasai…",
        "À cette heure-ci… ? Va dormir…",
        "At this hour…? Go to sleep…",
    ),
);
const FRIDAY: Moment = (
    "vibe",
    (
        "金曜日だ〜！あと少し！",
        "kin'yōbi da~! ato sukoshi!",
        "C'est vendredi~ ! Plus qu'un effort !",
        "It's Friday~! Almost there!",
    ),
);
const WEEKEND: Moment = (
    "chapeau",
    (
        "週末なのに仕事？のんびりしよ〜",
        "shūmatsu na noni shigoto? nonbiri shiyo~",
        "Le week-end et tu bosses ? Détends-toi~",
        "Working on the weekend? Chill~",
    ),
);
const VALENTINE: Moment = (
    "amoureux",
    (
        "ハッピーバレンタイン！大好きだよ！",
        "happī barentain! daisuki da yo!",
        "Joyeuse Saint-Valentin ! Je t'adore !",
        "Happy Valentine's! Love you!",
    ),
);
const SURPRISE: Line = (
    "ばぁっ！びっくりした？",
    "bā! bikkuri shita?",
    "Bouh ! Je t'ai surpris ?",
    "Boo! Did I surprise you?",
);

// ---------- reactions after a command
const BREAK: Moment = (
    "fatigue",
    (
        "ずっと作業してるね……ちょっと休憩しよ？",
        "zutto sagyō shiteru ne… chotto kyūkei shiyo?",
        "Ça fait deux heures que tu bosses… une pause ?",
        "Two hours straight… take a break?",
    ),
);
const FROZEN: Moment = (
    "gele",
    ("固まってた……？", "katamatteta…?", "T'étais bloqué… ?", "Were you frozen…?"),
);
const THREE_FAILS: Moment = (
    "boo nul",
    (
        "ダサっ……三連敗じゃん。",
        "dasa'… sanrenpai jan.",
        "La loose… trois échecs d'affilée.",
        "Lame… three fails in a row.",
    ),
);
const COMMIT: Moment = (
    "heureux",
    ("コミットおめでとう！", "komitto omedetō!", "Bravo pour le commit !", "Nice commit!"),
);
const AMEND: Moment = (
    "gene",
    (
        "見なかったことにするね……",
        "minakatta koto ni suru ne…",
        "Je vais faire comme si j'avais rien vu…",
        "I'll pretend I didn't see that…",
    ),
);
const FORCE_PUSH: Moment = (
    "electrise",
    (
        "ちょっ……フォースプッシュ！？",
        "cho'… fōsu pusshu!?",
        "Attends… un force push !?",
        "Wait… a force push!?",
    ),
);
const PUSH: Moment = ("ok", ("プッシュ完了！", "pusshu kanryō!", "Push envoyé !", "Pushed!"));
const RM_RF: Moment = (
    "bouche-bee",
    (
        "え、全部消しちゃったの！？",
        "e, zenbu keshichatta no!?",
        "Hein, t'as tout effacé !?",
        "Wait, you deleted everything!?",
    ),
);
const KILL: Moment = ("ecrase", ("容赦ないね……", "yōsha nai ne…", "Sans pitié…", "Merciless…"));
const VIM: Moment = (
    "brillant",
    (
        "Vimから生還！すごい！",
        "Vim kara seikan! sugoi!",
        "Sorti de Vim vivant ! Bravo !",
        "Escaped Vim alive! Amazing!",
    ),
);
const MAN: Moment = (
    "moustache",
    (
        "ふむ……マニュアルを読むとは感心じゃ。",
        "fumu… manyuaru o yomu to wa kanshin ja.",
        "Hmm… lire le manuel, voilà qui est sage.",
        "Hmm… reading the manual, how wise.",
    ),
);
const SSH: Moment = (
    "vole",
    (
        "おかえり〜！旅はどうだった？",
        "okaeri~! tabi wa dō datta?",
        "Bon retour~ ! C'était bien le voyage ?",
        "Welcome back~! How was the trip?",
    ),
);
const CAT: Moment = (
    "chat",
    ("にゃー？呼んだ？", "nyā? yonda?", "Miaou ? Tu m'as appelé ?", "Meow? You called?"),
);
const UPGRADE: Moment = (
    "serein",
    (
        "システム最新！安心〜",
        "shisutemu saishin! anshin~",
        "Système à jour ! Tranquille~",
        "System up to date! Peace~",
    ),
);
const SUDO: Moment = ("roi", ("よかろう。", "yokarō.", "Soit.", "So be it."));
const LONG_OK: Moment = (
    "nice",
    (
        "おつかれ！終わったよ〜！",
        "otsukare! owatta yo~!",
        "Bien joué ! C'est fini~ !",
        "Good job! All done~!",
    ),
);
const LONG_FAIL: Moment = (
    "colere",
    (
        "えぇ……あんなに待ったのに……",
        "ee… anna ni matta noni…",
        "Quoi… tout ce temps pour rien…",
        "What… all that waiting for nothing…",
    ),
);

/// All faces and their animation. A test checks this matches the list in assets/slime/README.md exactly
/// and that each face has at least one moment above.
const FACES: &[(&str, Anim)] = &[
    ("agace", Anim::Shake),
    ("amoureux", Anim::Bounce),
    ("boo nul", Anim::Shake),
    ("bouche-bee", Anim::Shake),
    ("boude", Anim::Jelly),
    ("brillant", Anim::Bounce),
    ("calme", Anim::Jelly),
    ("chapeau", Anim::Bounce),
    ("chat", Anim::Bounce),
    ("colere", Anim::Shake),
    ("confus", Anim::Jelly),
    ("content", Anim::Bounce),
    ("coucou", Anim::Bounce),
    ("crie", Anim::Shake),
    ("ecrase", Anim::Jelly),
    ("electrise", Anim::Shake),
    ("fatigue", Anim::Jelly),
    ("fier", Anim::Bounce),
    ("gele", Anim::Shake),
    ("gene", Anim::Jelly),
    ("heureux", Anim::Bounce),
    ("moustache", Anim::Jelly),
    ("nice", Anim::Bounce),
    ("ok", Anim::Bounce),
    ("perplexe", Anim::Jelly),
    ("roi", Anim::Bounce),
    ("serein", Anim::Jelly),
    ("vibe", Anim::Bounce),
    ("vole", Anim::Bounce),
];

/// Interactive programs: staying in them for a long time is not a "long command".
const INTERACTIVE: &[&str] = &[
    "",
    "vim",
    "nvim",
    "vi",
    "nano",
    "emacs",
    "micro",
    "less",
    "more",
    "man",
    "ssh",
    "top",
    "htop",
    "btop",
    "tmux",
    "screen",
    "watch",
    "tail",
    "python",
    "python3",
    "ipython",
    "node",
    "irb",
    "psql",
    "mysql",
    "sqlite3",
    "claude",
    "zsh",
    "bash",
    "fish",
    "sh",
    "su",
    "yazi",
    "ranger",
    "lazygit",
    "journalctl",
];

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["init"] => init("zsh"),
        ["init", shell] => init(shell),
        ["not-found", cmd, rest @ ..] => not_found(cmd, rest),
        ["after", status, secs, fails, brk, cmdline] => {
            let m = reaction(
                status.parse().unwrap_or(0),
                secs.parse().unwrap_or(0),
                fails.parse().unwrap_or(0),
                *brk == "1",
                cmdline,
                chance,
            );
            match m {
                Some(m) => show(m),
                None => desktop::notify(&format!("cmd {status}")), // the desktop slime hops as you type commands
            }
        }
        ["hello"] => hello(),
        ["desktop"] => desktop::run(),
        ["show"] => display(FACES[random(FACES.len())].0, None, None),
        ["show", name] if FACES.iter().any(|f| f.0 == *name) => display(name, None, None),
        ["show", _] => {
            eprintln!(
                "{} {}",
                tr("Visages :", "Faces:"),
                FACES.iter().map(|f| f.0).collect::<Vec<_>>().join(", ")
            );
            exit(1);
        }
        _ => {
            eprintln!(
                "{}",
                tr(
                    "usage : slime-sama init [zsh|bash]   (à mettre dans ton .zshrc / .bashrc)\n        slime-sama show [visage]\n        slime-sama desktop   (le slime sur le bureau)",
                    "usage: slime-sama init [zsh|bash]   (put it in your .zshrc / .bashrc)\n       slime-sama show [face]\n       slime-sama desktop   (the slime on your desktop)"
                )
            );
            exit(2);
        }
    }
}

/// Shell hooks, loaded with `eval "$(slime-sama init zsh)"`.
/// zsh: command not found + reactions after each command + greeting. bash has no native preexec,
/// so only command not found + greeting.
fn init(shell: &str) {
    // absolute path: if the binary disappears, the hook cannot loop on itself
    let exe = env::current_exe().expect("cannot find the path of the current executable");
    let exe = format!("'{}'", exe.display());
    if shell == "bash" {
        println!("command_not_found_handle() {{ {exe} not-found \"$@\"; }}");
        println!("[[ $- == *i* ]] && {exe} hello");
        return;
    }
    print!(
        r#"command_not_found_handler() {{ {exe} not-found "$@"; }}
zmodload zsh/datetime
typeset -g _slime_cmd= _slime_t=0 _slime_fails=0 _slime_t0=$EPOCHSECONDS _slime_break=0
_slime_preexec() {{ _slime_cmd=$1; _slime_t=$EPOCHSECONDS; }}
_slime_precmd() {{
  local st=$?
  [[ -z $_slime_cmd ]] && return
  if (( st != 0 && st != 127 && st != 130 )); then (( _slime_fails++ )); else _slime_fails=0; fi
  local brk=0
  if (( ! _slime_break && EPOCHSECONDS - _slime_t0 > 7200 )); then _slime_break=1; brk=1; fi
  {exe} after $st $(( EPOCHSECONDS - _slime_t )) $_slime_fails $brk "$_slime_cmd"
  _slime_cmd=
}}
autoload -Uz add-zsh-hook
add-zsh-hook preexec _slime_preexec
precmd_functions=(_slime_precmd $precmd_functions)  # first, so it sees the real $?
[[ -o interactive ]] && {exe} hello
"#
    );
}

fn not_found(cmd: &str, rest: &[&str]) -> ! {
    if SWEET_WORDS.contains(&cmd.to_lowercase().as_str()) {
        show(SWEET);
        exit(127);
    }
    let errors = bump_daily_counter();
    let guess = suggest(cmd, &path_commands());

    match &guess {
        Some(g) => show_with(GUESS, Some(&format!("{g} {}", rest.join(" ")))),
        None => {
            let pool = match errors {
                0..=2 => LOST,
                3..=5 => ANNOYED,
                6..=9 => ANGRY,
                _ => DESPAIR,
            };
            show(pool[random(pool.len())]);
        }
    }

    if let Some(g) = guess
        && io::stdin().is_terminal()
    {
        print!(
            "  \x1b[2m↵ {}\x1b[0m ",
            tr("Entrée = lancer · n = annuler", "Enter = run · n = cancel")
        );
        io::stdout().flush().ok();
        let mut answer = String::new();
        io::stdin().lock().read_line(&mut answer).ok();
        if matches!(answer.trim().to_lowercase().as_str(), "" | "o" | "y") {
            say_inline(ACCEPTED);
            let err = Command::new(&g).args(rest).exec(); // only returns on failure
            eprintln!("slime-sama: {} {g}: {err}", tr("impossible de lancer", "cannot run"));
            exit(126);
        }
        say_inline(REFUSED);
    }
    exit(127) // standard "command not found" exit code
}

/// The slime's reaction to a finished command, if any. `roll(n)` is true one time in n
/// (used for frequent commands, otherwise it would get annoying).
fn reaction(status: i32, secs: u64, fails: u32, brk: bool, cmdline: &str, roll: impl Fn(u32) -> bool) -> Option<Moment> {
    if status == 127 {
        return None; // already handled by not-found
    }
    if brk {
        return Some(BREAK);
    }
    if status == 130 {
        return (secs >= 10).then_some(FROZEN); // Ctrl-C after a long wait
    }

    let words: Vec<&str> = cmdline.split_whitespace().collect();
    let mut i = 0;
    let mut sudo = false;
    while let Some(w) = words.get(i) {
        match *w {
            "sudo" | "doas" => sudo = true,
            "command" | "time" | "nohup" | "exec" | "noglob" => {}
            w if sudo && w.starts_with('-') => {}
            w if w.contains('=') && !w.starts_with('-') => {} // VAR=value cmd
            _ => break,
        }
        i += 1;
    }
    let prog = words.get(i).map(|p| p.rsplit('/').next().unwrap_or(p)).unwrap_or("");
    let args = &words[(i + 1).min(words.len())..];
    let has = |f: &str| args.contains(&f);

    if prog == "ssh" {
        return Some(SSH);
    }
    if fails == 3 {
        return Some(THREE_FAILS);
    }
    if status == 0 {
        let m = match prog {
            "git" if args.first() == Some(&"commit") => Some(if has("--amend") { AMEND } else { COMMIT }),
            "git" if args.first() == Some(&"push") => Some(if args.iter().any(|a| *a == "-f" || a.starts_with("--force")) {
                FORCE_PUSH
            } else {
                PUSH
            }),
            "rm" if recursive_force(args) => Some(RM_RF),
            "kill" if args.iter().any(|a| matches!(*a, "-9" | "-KILL" | "-SIGKILL")) => Some(KILL),
            "killall" | "pkill" => Some(KILL),
            "apt" | "apt-get" | "dnf" | "pacman" | "yay" | "paru" | "zypper" | "flatpak" | "brew"
                if args
                    .iter()
                    .any(|a| a.contains("upgrade") || a.starts_with("-Syu") || (*a == "update" && !prog.starts_with("apt"))) =>
            {
                Some(UPGRADE)
            }
            "vim" | "nvim" | "vi" if roll(3) => Some(VIM),
            "man" if roll(2) => Some(MAN),
            "cat" if roll(4) => Some(CAT),
            _ => None,
        };
        if m.is_some() {
            return m;
        }
        if sudo && roll(4) {
            return Some(SUDO);
        }
    }
    if secs >= 30 && !INTERACTIVE.contains(&prog) {
        return Some(if status == 0 { LONG_OK } else { LONG_FAIL });
    }
    None
}

/// `rm` with both recursive and force (-rf, -fr, -Rf, -r -f, --recursive --force…).
fn recursive_force(args: &[&str]) -> bool {
    let short = |c: &[char]| args.iter().any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains(c));
    (short(&['r', 'R']) || args.contains(&"--recursive")) && (short(&['f']) || args.contains(&"--force"))
}

/// Greeting when a terminal opens: one per time of day (morning, afternoon, evening, night).
/// The first one of the day may be special (Friday, weekend, Valentine's Day). Otherwise, rarely, a surprise.
fn hello() {
    let now = now_local();
    let slot = match now.hour {
        0..=4 => "night",
        5..=10 => "morning",
        11..=17 => "afternoon",
        _ => "evening",
    };
    let file = cache_dir().map(|d| d.join("hello"));
    let last = file.as_ref().and_then(|f| fs::read_to_string(f).ok()).unwrap_or_default();
    let (last_day, last_slot) = last.trim().split_once(' ').unwrap_or(("", ""));
    let today = now.day.to_string();

    if last_day == today && last_slot == slot {
        if chance(30) {
            display(FACES[random(FACES.len())].0, Some(SURPRISE), None);
        }
        return;
    }
    let first_today = last_day != today;
    let m = match slot {
        "night" => NIGHT,
        _ if first_today && now.month == 2 && now.mday == 14 => VALENTINE,
        _ if first_today && (now.wday == 0 || now.wday == 6) => WEEKEND,
        _ if first_today && now.wday == 5 => FRIDAY,
        "morning" => MORNING,
        "afternoon" => AFTERNOON,
        _ => EVENING,
    };
    if let Some(f) = &file {
        fs::create_dir_all(f.parent().unwrap()).ok();
        fs::write(f, format!("{today} {slot}")).ok();
    }
    show(m);
}

/// Closest command in PATH, if it is close enough to be a typo.
fn suggest(cmd: &str, candidates: &[String]) -> Option<String> {
    let max = if cmd.chars().count() <= 4 { 1 } else { 2 };
    candidates
        .iter()
        .filter(|c| c.as_str() != cmd)
        .map(|c| (strsim::damerau_levenshtein(cmd, c), c))
        .filter(|(d, _)| *d <= max)
        .min_by_key(|(d, c)| (*d, c.len()))
        .map(|(_, c)| c.clone())
}

fn path_commands() -> Vec<String> {
    let mut out: Vec<String> = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Number of errors today (including this one), stored in ~/.cache/slime-sama/count.
fn bump_daily_counter() -> u32 {
    let Some(dir) = cache_dir() else { return 1 };
    let file = dir.join("count");
    let today = now_local().day;
    let n = fs::read_to_string(&file)
        .ok()
        .and_then(|s| {
            let (day, n) = s.trim().split_once(' ')?;
            (day.parse::<i64>().ok()? == today).then(|| n.parse::<u32>().ok())?
        })
        .unwrap_or(0)
        + 1;
    fs::create_dir_all(&dir).ok();
    fs::write(&file, format!("{today} {n}")).ok();
    n
}

fn show(m: Moment) {
    show_with(m, None);
}

fn show_with((face, line): Moment, command: Option<&str>) {
    desktop::notify(&format!("face {face}")); // the desktop slime makes the same face
    display(face, Some(line), command);
}

/// The slime on the left, its text on the right (vertically centered). The text is printed first,
/// then the slime animates beside it, so you read while it moves.
fn display(face: &str, line: Option<Line>, command: Option<&str>) {
    let mut text = Vec::new();
    if let Some((jp, romaji, fr, en)) = line {
        text.push(format!("\x1b[1;36m{jp}\x1b[0m"));
        text.push(format!("\x1b[2m{romaji}\x1b[0m"));
        text.push(format!("« {} »", tr(fr, en)));
    }
    if let Some(c) = command {
        text.push(format!("\x1b[1;32m→ {}\x1b[0m", c.trim_end()));
    }

    let path = data_dir()
        .map(|d| d.join("slime").join(format!("{face}.png")))
        .filter(|p| p.exists());
    let Some(path) = path.filter(|_| io::stdout().is_terminal()) else {
        text.iter().for_each(|t| println!("  {t}")); // no image (or not a terminal): text only
        return;
    };
    let anim = FACES.iter().find(|f| f.0 == face).map_or(Anim::Jelly, |f| f.1);
    if anim::supported()
        && let Ok(a) = anim::prepare(&path, anim)
    {
        beside(a.rows, &text, || anim::play(&a));
    } else {
        let rows = anim::block_rows(&path).unwrap_or(1);
        let conf = viuer::Config {
            width: Some(anim::COLS),
            absolute_offset: false,
            restore_cursor: true,
            transparent: true,
            ..Default::default()
        };
        beside(rows, &text, || {
            viuer::print_from_file(&path, &conf).map(|_| ()).map_err(io::Error::other)
        });
    }
}

/// Reserves the space, writes the text to the right of the image area, draws the image at the top left
/// (drawing must not move the cursor), then puts the cursor below everything.
fn beside(image_rows: u32, text: &[String], draw: impl FnOnce() -> io::Result<()>) {
    let n = text.len() as u32;
    let height = image_rows.max(n);
    let top = (height - n).div_ceil(2); // round toward the bottom: the slime's body is at the bottom
    let up = |k: u32| if k > 0 { format!("\x1b[{k}A") } else { String::new() };
    let down = |k: u32| if k > 0 { format!("\x1b[{k}B") } else { String::new() };

    let mut s = format!("{}{}{}", "\n".repeat(height as usize), up(height), down(top));
    for t in text {
        s += &format!("\r\x1b[{}C{t}\n", anim::COLS + 2);
    }
    s += &up(top + n);
    print!("{s}");
    io::stdout().flush().ok();
    draw().ok(); // image failed: the text is already there
    print!("{}\r", down(height));
    io::stdout().flush().ok();
}

/// Short one-line reply without an image (after answering the "Enter to run" prompt).
fn say_inline((_, (jp, romaji, fr, en)): Moment) {
    println!("  \x1b[1;36m{jp}\x1b[0m \x1b[2m{romaji} · {}\x1b[0m", tr(fr, en));
}

/// Picks the string for the system language: French if the locale is fr, English otherwise.
fn tr<'a>(fr: &'a str, en: &'a str) -> &'a str {
    if is_french(&locale()) { fr } else { en }
}

/// Same precedence as libc: LC_ALL > LC_MESSAGES > LANG.
fn locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|k| env::var(k).ok())
        .find(|v| !v.is_empty())
        .unwrap_or_default()
}

fn is_french(locale: &str) -> bool {
    locale.starts_with("fr")
}

/// Images are not bundled in the binary: $SLIME_SAMA_DIR/slime or ~/.local/share/slime-sama/slime.
fn data_dir() -> Option<PathBuf> {
    env::var_os("SLIME_SAMA_DIR")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/slime-sama")))
}

fn cache_dir() -> Option<PathBuf> {
    env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .map(|d| d.join("slime-sama"))
}

struct LocalTime {
    /// unique day id (year * 1000 + day of year)
    day: i64,
    hour: i32,
    /// 0 = Sunday
    wday: i32,
    month: i32,
    mday: i32,
}

/// Local time (system time zone) via libc.
fn now_local() -> LocalTime {
    // SAFETY: localtime_r writes into our own zero-initialized `tm`; time(NULL) writes nothing.
    let tm = unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    };
    LocalTime {
        day: tm.tm_year as i64 * 1000 + tm.tm_yday as i64,
        hour: tm.tm_hour,
        wday: tm.tm_wday,
        month: tm.tm_mon + 1,
        mday: tm.tm_mday,
    }
}

fn random(n: usize) -> usize {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    nanos as usize / 1000 % n // /1000: the last digits of the nanoseconds are sometimes constant
}

fn chance(n: u32) -> bool {
    random(n as usize) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cands() -> Vec<String> {
        ["git", "ls", "python3", "cat", "grep", "sudo"].map(String::from).to_vec()
    }

    #[test]
    fn fixes_common_typos() {
        assert_eq!(suggest("gti", &cands()).as_deref(), Some("git"));
        assert_eq!(suggest("sl", &cands()).as_deref(), Some("ls"));
        assert_eq!(suggest("pyhton3", &cands()).as_deref(), Some("python3"));
        assert_eq!(suggest("grpe", &cands()).as_deref(), Some("grep"));
    }

    #[test]
    fn no_wild_guesses() {
        assert_eq!(suggest("blablabla", &cands()), None);
        assert_eq!(suggest("xyz", &cands()), None);
    }

    #[test]
    fn picks_language_from_locale() {
        assert!(is_french("fr_FR.UTF-8"));
        assert!(!is_french("en_US.UTF-8"));
        assert!(!is_french(""));
    }

    fn all_moments() -> Vec<Moment> {
        let mut v = [LOST, ANNOYED, ANGRY, DESPAIR].concat();
        v.extend([
            GUESS,
            ACCEPTED,
            REFUSED,
            SWEET,
            MORNING,
            AFTERNOON,
            EVENING,
            NIGHT,
            FRIDAY,
            WEEKEND,
            VALENTINE,
            BREAK,
            FROZEN,
            THREE_FAILS,
            COMMIT,
            AMEND,
            FORCE_PUSH,
            PUSH,
            RM_RF,
            KILL,
            VIM,
            MAN,
            SSH,
            CAT,
            UPGRADE,
            SUDO,
            LONG_OK,
            LONG_FAIL,
        ]);
        v
    }

    /// No forgotten face: FACES matches the documented file list (the artwork itself is not in the
    /// repository), and every face has at least one moment.
    #[test]
    fn every_face_is_used() {
        let doc = include_str!("../assets/slime/README.md");
        let mut files: Vec<&str> = doc.split('`').filter_map(|w| w.strip_suffix(".png")).collect();
        files.sort();
        let faces: Vec<&str> = FACES.iter().map(|f| f.0).collect();
        assert_eq!(files, faces, "FACES does not match assets/slime/README.md");
        let used: Vec<&str> = all_moments().iter().map(|m| m.0).collect();
        for f in &faces {
            assert!(used.contains(f), "face never used: {f}");
        }
        for u in &used {
            assert!(faces.contains(u), "moment with an unknown face: {u}");
        }
    }

    #[test]
    fn reacts_to_what_you_do() {
        let r = |st, secs, fails, cmd| reaction(st, secs, fails, false, cmd, |_| true).map(|m| m.0);
        assert_eq!(r(0, 1, 0, "git commit -m wip"), Some("heureux"));
        assert_eq!(r(0, 1, 0, "git commit --amend"), Some("gene"));
        assert_eq!(r(0, 1, 0, "git push --force-with-lease"), Some("electrise"));
        assert_eq!(r(0, 1, 0, "git push"), Some("ok"));
        assert_eq!(r(0, 1, 0, "rm -rf build"), Some("bouche-bee"));
        assert_eq!(r(0, 1, 0, "rm -r -f build"), Some("bouche-bee"));
        assert_eq!(r(0, 1, 0, "rm build"), None);
        assert_eq!(r(0, 1, 0, "kill -9 1234"), Some("ecrase"));
        assert_eq!(r(0, 1, 0, "sudo apt upgrade"), Some("serein"));
        assert_eq!(r(0, 1, 0, "sudo apt update"), Some("roi")); // apt update upgrades nothing
        assert_eq!(r(0, 1, 0, "/usr/bin/vim notes"), Some("brillant"));
        assert_eq!(r(0, 900, 0, "ssh server"), Some("vole"));
        assert_eq!(r(0, 45, 0, "cargo build"), Some("nice"));
        assert_eq!(r(1, 45, 1, "cargo build"), Some("colere"));
        assert_eq!(r(0, 600, 0, "nvim x"), Some("brillant"));
        assert_eq!(r(0, 600, 0, "htop"), None); // interactive: not a "long command"
        assert_eq!(r(130, 20, 0, "make"), Some("gele"));
        assert_eq!(r(130, 2, 0, "make"), None);
        assert_eq!(r(1, 1, 3, "make"), Some("boo nul"));
        assert_eq!(r(127, 1, 0, "gti"), None);
        assert_eq!(r(0, 1, 0, "ls"), None);
        assert_eq!(reaction(0, 1, 0, true, "ls", |_| true).map(|m| m.0), Some("fatigue"));
    }
}
