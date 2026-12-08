//! `slime-sama desktop`: the slime lives on the desktop, above the windows.
//!
//! It mostly stays put and keeps itself busy (dancing, hat, philosopher moustache, flying, shivering…),
//! moves around now and then, and reacts to hovering, clicks, screenshots, the battery
//! and commands typed in the terminal. Drag it with the mouse; right click = goodbye.
//! Held still over a window, it asks to eat it (Hyprland, KDE: see eat.rs).
//!
//! Behavior lives here, independent of rendering. Two backends show a fullscreen transparent
//! surface where only the slime's area takes mouse input:
//! - wayland.rs: layer-shell protocol (Hyprland, KDE Plasma, Sway…)
//! - x11.rs: X11 window (GNOME via XWayland, X11 sessions)

mod draw;
mod eat;
mod senses;
mod wayland;
mod x11;

use crate::Line;
use ab_glyph::FontVec;
use draw::{Rect, Region};
use eat::Pt;
use image::{RgbaImage, imageops};
use std::collections::HashMap;
use std::f32::consts::PI;

pub use senses::notify;

/// On-screen slime width, in pixels.
const SPRITE_W: u32 = 120;
const GRAVITY: f32 = 2600.0;
const HOP_TIME: f32 = 0.55;
const HOP_SPEED: f32 = 170.0;

/// Lines for each face. A test checks that all 29 faces in assets/slime are listed.
const FACE_LINES: &[(&str, &[Line])] = &[
    (
        "agace",
        &[
            ("つつかないで！", "tsutsukanaide!", "Arrête de me pousser !", "Stop poking me!"),
            ("もう、なに？", "mō, nani?", "Quoi encore ?", "What now?"),
            (
                "くすぐったいってば！",
                "kusuguttai tteba!",
                "Ça chatouille, j'ai dit !",
                "I said it tickles!",
            ),
        ],
    ),
    (
        "amoureux",
        &[
            ("好きなの？", "suki na no?", "Tu m'aimes bien, hein ?", "You like me, huh?"),
            (
                "えへへ…照れるなぁ",
                "ehehe… tereru naa",
                "Héhé… tu me fais rougir",
                "Hehe… you're making me blush",
            ),
            (
                "ずっと一緒にいようね",
                "zutto issho ni iyō ne",
                "On reste ensemble, hein ?",
                "Let's stay together, okay?",
            ),
        ],
    ),
    (
        "boo nul",
        &[
            ("ダサっ…", "dasa'…", "La loose…", "Lame…"),
            ("ぷくー！", "pukū!", "Hmpf !", "Hmph!"),
            ("つまんないの", "tsumannai no", "Je m'ennuie", "Boring"),
        ],
    ),
    (
        "bouche-bee",
        &[
            ("わっ！", "wa'!", "Ah !", "Whoa!"),
            ("えっ、なに！？", "e', nani!?", "Hein, quoi !?", "Huh, what!?"),
            ("びっくりした…", "bikkuri shita…", "Tu m'as fait peur…", "You scared me…"),
        ],
    ),
    (
        "boude",
        &[
            ("ふん！", "fun!", "Hmpf !", "Hmph!"),
            ("かまってよ…", "kamatte yo…", "Occupe-toi de moi…", "Pay attention to me…"),
            ("もう知らない", "mō shiranai", "Je boude.", "I'm sulking."),
        ],
    ),
    (
        "brillant",
        &[
            ("キラーン☆", "kirān", "Bling ☆", "Sparkle ☆"),
            (
                "今日もかわいいでしょ？",
                "kyō mo kawaii desho?",
                "Toujours aussi mignon, non ?",
                "Cute as ever, right?",
            ),
            ("ピカピカだよ☆", "pikapika da yo", "Tout brillant ☆", "All shiny ☆"),
        ],
    ),
    (
        "calme",
        &[
            ("ふぅ…", "fū…", "Ahh…", "Phew…"),
            ("のんびりしよう", "nonbiri shiyō", "On se détend", "Let's relax"),
            ("いい天気だね", "ii tenki da ne", "Il fait beau, hein", "Nice weather, huh"),
        ],
    ),
    (
        "chapeau",
        &[
            ("日向ぼっこ〜", "hinatabokko~", "Bain de soleil~", "Sunbathing~"),
            (
                "旅に出ようかな",
                "tabi ni deyō ka na",
                "Et si je partais en voyage ?",
                "Maybe I'll go on a trip",
            ),
            ("似合う？", "niau?", "Ça me va bien ?", "Does it suit me?"),
        ],
    ),
    (
        "chat",
        &[
            ("にゃーん", "nyān", "Miaou~", "Meow~"),
            (
                "猫じゃないよ…にゃ",
                "neko janai yo… nya",
                "Je suis pas un chat… miaou",
                "I'm not a cat… meow",
            ),
            ("ごろごろ", "gorogoro", "Ronron", "Purr purr"),
        ],
    ),
    (
        "colere",
        &[
            ("しつこい！", "shitsukoi!", "Lâche-moi !", "Knock it off!"),
            ("怒ったぞ！", "okotta zo!", "Là je suis fâché !", "Now I'm mad!"),
            ("もぉーー！", "mōō!", "Raaah !", "Ugh!"),
        ],
    ),
    (
        "confus",
        &[
            ("目が回る〜", "me ga mawaru~", "La tête me tourne~", "I'm dizzy~"),
            ("あれ？ここどこ？", "are? koko doko?", "Hein ? Je suis où ?", "Huh? Where am I?"),
            ("ぐるぐる…", "guruguru…", "Ça tourne…", "Spinning…"),
        ],
    ),
    (
        "content",
        &[
            ("るんるん♪", "runrun", "Tralala ♪", "La la ♪"),
            ("楽しいね！", "tanoshii ne!", "C'est chouette !", "This is fun!"),
            ("やったー！", "yattā!", "Youpi !", "Yay!"),
        ],
    ),
    (
        "coucou",
        &[
            ("やっほー！", "yahhō!", "Coucou !", "Hi!"),
            ("ん〜〜っ、伸び〜", "n~~, nobi~", "Mmmh, je m'étire~", "Mmm, big stretch~"),
            ("おーい！", "ōi!", "Ohé !", "Hey there!"),
        ],
    ),
    (
        "crie",
        &[
            ("きゃーーっ！", "kyāā!", "Aaaaah !", "Aaaaah!"),
            ("助けてーー！", "tasukete~!", "Au secours !", "Help!"),
            ("飛んでるーー！", "tonderu~!", "Je vole !", "I'm flying!"),
        ],
    ),
    (
        "ecrase",
        &[
            ("いたた…", "itata…", "Aïe aïe…", "Ouch…"),
            ("ぺしゃんこ…", "peshanko…", "Tout aplati…", "Squashed…"),
            ("優しくしてよ…", "yasashiku shite yo…", "Doucement…", "Be gentle…"),
        ],
    ),
    (
        "electrise",
        &[
            ("ビリビリ！", "biribiri!", "Bzzzt !", "Bzzzt!"),
            ("元気100倍！", "genki hyakubai!", "Plein d'énergie !", "Full of energy!"),
            ("しびれる〜！", "shibireru~!", "Ça picote~ !", "Tingly~!"),
        ],
    ),
    (
        "fatigue",
        &[
            ("むにゃ…", "munya…", "Mmh…", "Mmh…"),
            ("眠い…", "nemui…", "J'ai sommeil…", "Sleepy…"),
            ("あと五分…", "ato gofun…", "Encore cinq minutes…", "Five more minutes…"),
        ],
    ),
    (
        "fier",
        &[
            (
                "ふふん、スライム様だぞ！",
                "fufun, suraimu-sama da zo!",
                "Héhé, c'est Slime-sama !",
                "Heh, it's Slime-sama!",
            ),
            ("すごいでしょ？", "sugoi desho?", "Impressionnant, non ?", "Impressive, right?"),
            ("当然！", "tōzen!", "Évidemment !", "Of course!"),
        ],
    ),
    (
        "gele",
        &[
            ("さ、寒い…", "sa, samui…", "F-froid…", "S-so cold…"),
            ("カチコチ…", "kachikochi…", "Tout gelé…", "Frozen solid…"),
            ("ブルブル", "buruburu", "Brrr", "Brrr"),
        ],
    ),
    (
        "gene",
        &[
            ("見ないでよ…", "minaide yo…", "Me regarde pas comme ça…", "Don't stare…"),
            ("くすぐったい！", "kusuguttai!", "Ça chatouille !", "That tickles!"),
            ("恥ずかしい…", "hazukashii…", "C'est gênant…", "Embarrassing…"),
        ],
    ),
    (
        "heureux",
        &[
            ("えへへ〜", "ehehe~", "Héhé~", "Hehe~"),
            ("うれしい！", "ureshii!", "Trop content !", "So happy!"),
            ("もっとなでて！", "motto nadete!", "Encore des caresses !", "More pats!"),
        ],
    ),
    (
        "moustache",
        &[
            ("ふむ…", "fumu…", "Hmm…", "Hmm…"),
            (
                "わしは賢いのじゃ",
                "washi wa kashikoi no ja",
                "Je suis très sage, vois-tu",
                "I am very wise, you see",
            ),
            (
                "人生とは…ぷるぷるじゃ",
                "jinsei to wa… purupuru ja",
                "La vie, c'est… gélatineux",
                "Life is… jiggly",
            ),
        ],
    ),
    (
        "nice",
        &[
            ("ぷくー", "pukū", "Pfouuu", "Pfff"),
            ("いい感じ！", "ii kanji!", "Ça roule !", "Feeling good!"),
            ("おつかれ！", "otsukare!", "Bon boulot !", "Good job!"),
        ],
    ),
    (
        "ok",
        &[
            ("よいしょ", "yoisho", "Hop là", "Upsy-daisy"),
            ("オッケー！", "okkē!", "OK !", "Okay!"),
            ("任せて！", "makasete!", "Compte sur moi !", "Leave it to me!"),
        ],
    ),
    (
        "perplexe",
        &[
            ("ん？", "n?", "Hein ?", "Hm?"),
            ("なになに？", "nani nani?", "Quoi, quoi ?", "What is it?"),
            ("どうしたの？", "dō shita no?", "Qu'est-ce qu'il y a ?", "What's up?"),
        ],
    ),
    (
        "roi",
        &[
            (
                "余はスライム王である！",
                "yo wa suraimu-ō de aru!",
                "Je suis le Roi Slime !",
                "I am the Slime King!",
            ),
            ("ひれ伏せ〜", "hirefuse~", "Prosterne-toi~", "Bow before me~"),
            ("苦しゅうない", "kurushū nai", "Tu peux approcher", "You may approach"),
        ],
    ),
    (
        "serein",
        &[
            ("ぷるぷる", "purupuru", "Gloup gloup", "Jiggle jiggle"),
            ("今日も平和だね", "kyō mo heiwa da ne", "Tout est calme", "All is peaceful"),
            ("ぼーっ…", "bō…", "…", "…zoning out"),
        ],
    ),
    (
        "vibe",
        &[
            ("ふんふ〜ん♪", "funfu~n", "Lalala~", "La la la~"),
            ("ノリノリ！", "norinori!", "Ça groove !", "Grooving!"),
            ("踊ろう！", "odorō!", "On danse !", "Let's dance!"),
        ],
    ),
    (
        "vole",
        &[
            ("飛べるよ！", "toberu yo!", "Je sais voler !", "I can fly!"),
            ("ぱたぱた〜", "patapata~", "Flap flap~", "Flap flap~"),
            ("空の散歩〜", "sora no sanpo~", "Balade dans le ciel~", "Sky stroll~"),
        ],
    ),
];

// ---------- lines tied to a specific event
const HELLO: Line = ("やっほー！", "yahhō!", "Coucou !", "Hi!");
const BYE: Line = ("またね〜！", "mata ne~!", "À plus~ !", "See ya~!");
const NIGHT_HELLO: Line = (
    "こんな時間まで…？",
    "konna jikan made…?",
    "Encore debout à cette heure… ?",
    "Still up at this hour…?",
);
const GRABBED: Line = (
    "わぁぁ！下ろしてー！",
    "wāā! oroshite~!",
    "Waaah ! Pose-moi !",
    "Waaah! Put me down!",
);
const NICE_LANDING: Line = ("着地成功！", "chakuchi seikō!", "Atterrissage réussi !", "Nailed the landing!");
const SCREENSHOTS: &[(&str, Line)] = &[
    (
        "roi",
        (
            "撮った？ちゃんと撮ってね！",
            "totta? chanto totte ne!",
            "Une photo ? Prends mon bon profil !",
            "Took a pic? Get my good side!",
        ),
    ),
    (
        "chapeau",
        (
            "撮影タイム？ポーズ！",
            "satsuei taimu? pōzu!",
            "Séance photo ? Je prends la pose !",
            "Photo time? Striking a pose!",
        ),
    ),
    (
        "brillant",
        (
            "写真映えするでしょ☆",
            "shashin-bae suru desho",
            "Je suis photogénique, hein ☆",
            "I'm photogenic, right ☆",
        ),
    ),
];
const BATTERY_LOW: (&str, Line) = (
    "boo nul",
    (
        "電池やばいよ…",
        "denchi yabai yo…",
        "La batterie est presque vide…",
        "Battery's almost dead…",
    ),
);
const CHARGING: (&str, Line) = (
    "electrise",
    ("充電キターー！", "jūden kitā!", "Recharge ! Ça fait du bien !", "Charging! Yesss!"),
);
const HOT: (&str, Line) = (
    "electrise",
    ("パソコン熱いよ！", "pasokon atsui yo!", "Le PC chauffe !", "The PC's burning up!"),
);
const CHEER: (&str, Line) = ("content", ("がんばれ〜！", "ganbare~!", "Courage~ !", "You got this~!"));
const CMD_FAIL: (&str, Line) = ("perplexe", ("あれ、失敗？", "are, shippai?", "Oups, raté ?", "Oops, failed?"));
const CRAVE: (&str, Line) = (
    "brillant",
    (
        "これ、食べていい？",
        "kore, tabete ii?",
        "Je peux la manger ? (lâche-moi)",
        "Can I eat it? (drop me)",
    ),
);
const SLURP: Line = ("ずずずっ…！", "zuzuzu'…!", "Slurrrp… !", "Slurrrp…!");
const ATE: (&str, Line) = (
    "heureux",
    (
        "捕食者！…ごちそうさま！",
        "hoshokusha! … gochisōsama!",
        "Prédateur ! … Merci pour le repas !",
        "Predator! … Thanks for the meal!",
    ),
);
const NOTHING: (&str, Line) = (
    "perplexe",
    (
        "食べるものがない…",
        "taberu mono ga nai…",
        "Rien à manger ici…",
        "Nothing to eat here…",
    ),
);
const SPIT: (&str, Line) = (
    "boo nul",
    ("ぺっ！返すよ", "pe'! kaesu yo", "Ptoui ! Je te la rends", "Ptooey! Have it back"),
);
const BURP: (&str, Line) = (
    "gene",
    (
        "げぷっ…胃袋いっぱい",
        "gepu'… ibukuro ippai",
        "Burp… estomac plein, je la rends",
        "Burp… stomach full, giving it back",
    ),
);
/// Max swallowed windows (it grows with each meal).
const BELLY_MAX: usize = 3;

/// How the slime moves during an in-place activity.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Style {
    Breathe,
    Dance,
    Bounce,
    Shiver,
    Puff,
}

/// In-place activities when bored: (face, style). "vole" is separate (it takes off).
const ACTIVITIES: &[(&str, Style)] = &[
    ("calme", Style::Breathe),
    ("vibe", Style::Dance),
    ("content", Style::Bounce),
    ("chapeau", Style::Breathe),
    ("moustache", Style::Breathe),
    ("brillant", Style::Bounce),
    ("nice", Style::Puff),
    ("chat", Style::Breathe),
    ("gele", Style::Shiver),
    ("roi", Style::Breathe),
    ("coucou", Style::Bounce),
    ("perplexe", Style::Breathe),
    ("electrise", Style::Shiver),
    ("boo nul", Style::Puff),
    ("serein", Style::Breathe),
];
const POKES: &[&str] = &["heureux", "gene", "chat", "fier", "perplexe", "amoureux"];
const HOVERS: &[&str] = &["gene", "amoureux", "heureux"];

fn style_of(face: &str) -> Style {
    match face {
        "colere" | "gele" | "electrise" | "agace" => Style::Shiver,
        "vibe" => Style::Dance,
        "nice" | "boo nul" | "boude" => Style::Puff,
        "content" | "heureux" | "brillant" | "coucou" | "fier" | "ok" => Style::Bounce,
        _ => Style::Breathe,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    /// airborne (falling, thrown, small hop)
    Air,
    /// grounded, breathing, neutral face; `until` = when it decides what to do next
    Idle {
        until: f32,
    },
    /// busy in place (face + way of moving)
    Busy {
        face: &'static str,
        style: Style,
        until: f32,
    },
    /// hopping along (neutral face)
    Hop {
        dir: f32,
        hops: u32,
    },
    /// flies a bit (bat wings) then comes down
    Fly {
        until: f32,
    },
    Sleep,
    /// held by the mouse; offset from the pointer to its feet
    Dragged {
        gx: f32,
        gy: f32,
    },
    /// says goodbye, then quits
    Leaving {
        at: f32,
    },
    /// sucks in a window while hanging in the air, then falls
    Gulping {
        until: f32,
    },
}

pub enum Button {
    Left,
    Right,
}

/// Cursor the backend should show over the slime.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cursor {
    Grab,
    Grabbing,
}

pub struct Pet {
    sw: f32,
    sh: f32,
    /// feet: x center, y bottom (screen coordinates)
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    mode: Mode,
    mode_since: f32,
    t: f32,
    facing_left: bool,
    landed_at: f32,
    reaction: Option<(&'static str, f32)>,
    bubble: Option<(Line, f32)>,
    last_interaction: f32,
    last_hover_reaction: f32,
    pokes: Vec<f32>,
    angry_until: f32,
    press: Option<(f32, f32, f32)>,
    pointer_hist: Vec<(f32, f32, f32)>,
    shake: f32,
    /// dropped/thrown by the mouse (react to that landing, not to the arrival fall)
    thrown: bool,
    sprites: HashMap<&'static str, RgbaImage>,
    font: Option<FontVec>,
    senses: Option<senses::Senses>,
    stomach: Option<eat::Stomach>,
    /// swallowed windows, with the time it spits each back on its own
    belly: Vec<(eat::Meal, f32)>,
    meals: u32,
    still_since: f32,
    /// held still over a window: it asks to eat it (pointer position)
    craving: Option<(f32, f32)>,
    pub quit: bool,
    seed: u64,
}

impl Pet {
    pub fn new() -> Pet {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64)
            | 1;
        let mut pet = Pet {
            sw: 1920.0,
            sh: 1080.0,
            x: 300.0,
            y: -50.0,
            vx: 0.0,
            vy: 0.0,
            mode: Mode::Air,
            mode_since: 0.0,
            t: 0.0,
            facing_left: false,
            landed_at: -10.0,
            reaction: None,
            bubble: None,
            last_interaction: 0.0,
            last_hover_reaction: -100.0,
            pokes: Vec::new(),
            angry_until: 0.0,
            press: None,
            pointer_hist: Vec::new(),
            shake: 0.0,
            thrown: false,
            sprites: HashMap::new(),
            font: draw::japanese_font(),
            senses: None,
            stomach: None,
            belly: Vec::new(),
            meals: 0,
            still_since: 0.0,
            craving: None,
            quit: false,
            seed,
        };
        if crate::now_local().hour < 5 {
            pet.say_line("fatigue", NIGHT_HELLO, 3.5);
        } else {
            pet.say_line("coucou", HELLO, 3.0);
        }
        pet
    }

    /// Hooks up the "senses" (screenshots, battery, terminal). Separate so tests stay isolated.
    pub fn with_senses(mut self) -> Pet {
        self.senses = Some(senses::Senses::new());
        self.stomach = eat::detect();
        self
    }

    /// Screen size (known after the first configure). The slime drops from the top, somewhere on the left.
    pub fn resize(&mut self, w: u32, h: u32) {
        let first = self.sw == 1920.0 && self.sh == 1080.0 && self.t == 0.0;
        (self.sw, self.sh) = (w as f32, h as f32);
        if first {
            self.x = w as f32 * (0.15 + 0.2 * self.rand());
        }
        self.x = self.x.clamp(SPRITE_W as f32 / 2.0, self.sw - SPRITE_W as f32 / 2.0);
    }

    fn rand(&mut self) -> f32 {
        // xorshift: a slime doesn't need a real RNG crate
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed % 10_000) as f32 / 10_000.0
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[(self.rand() * items.len() as f32) as usize % items.len()]
    }

    fn set_mode(&mut self, m: Mode) {
        self.mode = m;
        self.mode_since = self.t;
    }

    fn lines_of(face: &str) -> &'static [Line] {
        FACE_LINES.iter().find(|f| f.0 == face).map_or(&[], |f| f.1)
    }

    /// Shows a face with one of its lines at random.
    fn say(&mut self, face: &'static str, secs: f32) {
        let lines = Self::lines_of(face);
        if lines.is_empty() {
            return;
        }
        let line = self.pick(lines);
        self.say_line(face, line, secs);
    }

    fn say_line(&mut self, face: &'static str, line: Line, secs: f32) {
        self.reaction = Some((face, self.t + secs));
        self.bubble = Some((line, self.t + secs));
    }

    fn floor(&self) -> f32 {
        self.sh - 2.0
    }

    fn on_ground(&self) -> bool {
        matches!(self.mode, Mode::Idle { .. } | Mode::Busy { .. } | Mode::Hop { .. })
    }

    fn rest(&mut self, min: f32, max: f32) {
        let until = self.t + min + (max - min) * self.rand();
        self.set_mode(Mode::Idle { until });
    }

    fn hop_in_place(&mut self, height: f32) {
        self.vy = -height;
        self.vx = 0.0;
        self.set_mode(Mode::Air);
    }

    // ---------- mouse (screen coordinates)

    pub fn cursor(&self) -> Cursor {
        if self.is_dragged() || self.press.is_some() {
            Cursor::Grabbing
        } else {
            Cursor::Grab
        }
    }

    pub fn pointer_enter(&mut self) {
        let calm = matches!(self.mode, Mode::Idle { .. } | Mode::Busy { .. });
        if calm && self.t - self.last_hover_reaction > 12.0 && self.rand() < 0.4 {
            let face = self.pick(HOVERS);
            self.say(face, 2.5);
            self.last_hover_reaction = self.t;
        }
    }

    pub fn pointer_move(&mut self, x: f32, y: f32) {
        if let Some(&(t0, x0, y0)) = self.pointer_hist.last() {
            // shaking the slime while holding it makes it dizzy
            if self.is_dragged() && self.t > t0 {
                self.shake += ((x - x0).abs() + (y - y0).abs()) / 1000.0;
            }
            if (x - x0).abs() + (y - y0).abs() > 3.0 {
                self.still_since = self.t;
            }
        }
        if let Some((cx, cy)) = self.craving
            && (x - cx).abs() + (y - cy).abs() > 40.0
        {
            self.craving = None; // carried away: no longer hungry
            self.say_line("bouche-bee", GRABBED, 60.0);
        }
        self.pointer_hist.push((self.t, x, y));
        self.pointer_hist.retain(|p| self.t - p.0 < 0.1);
        if let Some((px, py, _)) = self.press
            && !matches!(self.mode, Mode::Dragged { .. } | Mode::Leaving { .. })
            && ((x - px).powi(2) + (y - py).powi(2)).sqrt() > 6.0
        {
            self.set_mode(Mode::Dragged {
                gx: self.x - px,
                gy: self.y - py,
            });
            self.say_line("bouche-bee", GRABBED, 60.0);
            self.shake = 0.0;
        }
        if let Mode::Dragged { gx, gy } = self.mode {
            (self.x, self.y) = (x + gx, y + gy);
            if self.shake > 6.0 && self.reaction.is_some_and(|r| r.0 != "confus") {
                self.say("confus", 60.0);
            }
        }
    }

    pub fn pointer_down(&mut self, b: Button, x: f32, y: f32) {
        self.last_interaction = self.t;
        match b {
            Button::Right => {
                self.spit_all();
                self.say_line("coucou", BYE, 10.0);
                self.set_mode(Mode::Leaving { at: self.t + 1.6 });
            }
            Button::Left => {
                self.press = Some((x, y, self.t));
                self.pointer_hist.clear();
                self.pointer_hist.push((self.t, x, y));
            }
        }
    }

    pub fn pointer_up(&mut self) {
        let Some((_, _, pressed_at)) = self.press.take() else { return };
        if let Mode::Dragged { .. } = self.mode
            && self.craving.take().is_some()
        {
            self.gulp();
        } else if let Mode::Dragged { .. } = self.mode {
            // throw velocity = pointer movement over the last 100 ms
            let (vx, vy) = match (self.pointer_hist.first(), self.pointer_hist.last()) {
                (Some(a), Some(b)) if b.0 - a.0 > 0.01 => ((b.1 - a.1) / (b.0 - a.0), (b.2 - a.2) / (b.0 - a.0)),
                _ => (0.0, 0.0),
            };
            (self.vx, self.vy) = (vx.clamp(-2500.0, 2500.0), vy.clamp(-2500.0, 2500.0));
            let dizzy = self.shake > 6.0;
            self.bubble = None;
            self.reaction = None;
            if dizzy {
                self.say("confus", 2.5);
            } else if vx.abs() + vy.abs() > 900.0 {
                self.say("crie", 1.5);
            }
            self.thrown = true;
            self.set_mode(Mode::Air);
        } else if self.t - pressed_at < 0.4 {
            self.poke();
        }
    }

    pub fn is_dragged(&self) -> bool {
        matches!(self.mode, Mode::Dragged { .. })
    }

    fn poke(&mut self) {
        if !self.belly.is_empty() {
            self.spit(SPIT);
            return;
        }
        if self.mode == Mode::Sleep {
            self.say("bouche-bee", 2.5);
            self.rest(2.0, 4.0);
            return;
        }
        if self.t < self.angry_until {
            // still angry: it sulks and turns its back
            self.say("boude", 3.0);
            self.facing_left = !self.facing_left;
            self.angry_until = self.t + 4.0;
            return;
        }
        self.pokes.push(self.t);
        self.pokes.retain(|p| self.t - p < 3.0);
        let face = match self.pokes.len() {
            0..=2 => self.pick(POKES),
            3..=4 => "agace",
            _ => {
                self.angry_until = self.t + 5.0;
                self.pokes.clear();
                "colere"
            }
        };
        self.say(face, 2.5);
        if self.on_ground() && face != "colere" {
            self.hop_in_place(450.0);
        }
    }

    // ---------- Predator (eat.rs)

    fn gulp(&mut self) {
        self.bubble = None;
        self.reaction = None;
        (self.vx, self.vy) = (0.0, 0.0);
        self.set_mode(Mode::Air);
        let Some(stomach) = self.stomach else { return };
        let pointer = self.pointer_hist.last().map_or((self.x, self.y), |p| (p.1, p.2));
        match (stomach.eat)(self.meals + 1, pointer, self.mouth()) {
            Some(meal) => {
                self.meals += 1;
                let digest_at = self.t + 45.0 + 45.0 * self.rand();
                self.belly.push((meal, digest_at));
                self.say_line("bouche-bee", SLURP, 0.7);
                self.set_mode(Mode::Gulping { until: self.t + 0.7 });
            }
            None => self.say_line(NOTHING.0, NOTHING.1, 2.5),
        }
    }

    /// Body center, where windows go in and come out.
    fn mouth(&mut self) -> Pt {
        let hb = self.hitbox();
        ((hb.x + hb.w / 2) as f32, (hb.y + hb.h / 2) as f32)
    }

    /// Spits out the last swallowed window.
    fn spit(&mut self, (face, line): (&'static str, Line)) {
        if let (Some((meal, _)), Some(stomach)) = (self.belly.pop(), self.stomach) {
            (stomach.spit)(&meal, self.mouth(), true);
            self.say_line(face, line, 2.5);
            if self.on_ground() {
                self.hop_in_place(350.0);
            }
        }
    }

    fn spit_all(&mut self) {
        if let Some(stomach) = self.stomach {
            let mouth = self.mouth();
            for (meal, _) in std::mem::take(&mut self.belly).into_iter().rev() {
                (stomach.spit)(&meal, mouth, false);
            }
        }
    }

    /// Grows with what's in its belly.
    fn fat(&self) -> f32 {
        1.0 + 0.15 * self.belly.len() as f32
    }

    // ---------- what the slime "senses" (senses.rs)

    fn on_event(&mut self, e: senses::Event) {
        use senses::Event::*;
        let asleep = self.mode == Mode::Sleep;
        match e {
            Screenshot => {
                let (face, line) = self.pick(SCREENSHOTS);
                if asleep || self.on_ground() {
                    self.say_line(face, line, 5.0);
                    self.set_mode(Mode::Busy {
                        face,
                        style: Style::Bounce,
                        until: self.t + 5.0,
                    });
                }
            }
            BatteryLow => self.say_line(BATTERY_LOW.0, BATTERY_LOW.1, 4.0),
            Charging => {
                self.say_line(CHARGING.0, CHARGING.1, 3.0);
                if self.on_ground() {
                    self.hop_in_place(500.0);
                }
            }
            Hot => self.say_line(HOT.0, HOT.1, 3.5),
            // a command ran in the terminal: it hops, or mumbles if asleep
            Command { ok } => {
                if asleep {
                    if self.rand() < 0.15 {
                        self.say("fatigue", 2.0);
                    }
                } else if self.on_ground() && self.reaction.is_none() {
                    let r = self.rand();
                    if !ok && r < 0.3 {
                        self.say_line(CMD_FAIL.0, CMD_FAIL.1, 2.5);
                    } else if r < 0.12 {
                        self.say_line(CHEER.0, CHEER.1, 2.0);
                    }
                    if r < 0.6 {
                        let h = 260.0 + 200.0 * self.rand();
                        self.hop_in_place(h);
                    }
                }
            }
            // the terminal slime just reacted: the desktop one makes the same face
            Face(face) if !asleep => {
                if let Some(&(f, _)) = FACE_LINES.iter().find(|(f, _)| *f == face) {
                    self.say(f, 3.0);
                    if self.on_ground() {
                        let style = style_of(f);
                        self.set_mode(Mode::Busy {
                            face: f,
                            style,
                            until: self.t + 3.0,
                        });
                    }
                }
            }
            Face(_) => {}
        }
    }

    // ---------- simulation

    pub fn tick(&mut self, dt: f32) {
        let dt = dt.min(0.05);
        self.t += dt;
        if self.reaction.is_some_and(|r| self.t > r.1) {
            self.reaction = None;
        }
        if self.bubble.is_some_and(|b| self.t > b.1) {
            self.bubble = None;
        }
        if let Some(events) = self.senses.as_mut().map(|s| s.poll()) {
            for e in events {
                self.on_event(e);
            }
        }
        if STOP.load(std::sync::atomic::Ordering::Relaxed) {
            self.quit = true;
        }
        if self.is_dragged()
            && self.craving.is_none()
            && self.stomach.is_some()
            && self.belly.len() < BELLY_MAX
            && self.t - self.still_since > 1.0
            && let Some(&(_, x, y)) = self.pointer_hist.last()
        {
            self.craving = Some((x, y));
            self.say_line(CRAVE.0, CRAVE.1, 60.0);
        }
        if self.belly.last().is_some_and(|b| self.t > b.1) && self.on_ground() && self.reaction.is_none() {
            self.spit(BURP);
        }
        let half = SPRITE_W as f32 / 2.0;

        match self.mode {
            Mode::Air => {
                self.vy += GRAVITY * dt;
                self.x += self.vx * dt;
                self.y += self.vy * dt;
                if self.x < half || self.x > self.sw - half {
                    self.vx = -self.vx * 0.6; // bounce off screen edges
                    self.x = self.x.clamp(half, self.sw - half);
                }
                if self.y < 60.0 && self.vy < 0.0 {
                    self.vy = 0.0; // don't leave through the top
                }
                if self.y >= self.floor() {
                    self.land();
                }
            }
            Mode::Idle { until } | Mode::Busy { until, .. } if self.t > until => self.decide(),
            Mode::Hop { dir, hops } => {
                let p = (self.t - self.mode_since) / HOP_TIME;
                if p < 0.6 {
                    self.x = (self.x + dir * HOP_SPEED * dt).clamp(half, self.sw - half);
                }
                if p >= 1.0 {
                    if hops <= 1 || self.x <= half || self.x >= self.sw - half {
                        self.rest(3.0, 7.0);
                    } else {
                        self.set_mode(Mode::Hop { dir, hops: hops - 1 });
                    }
                }
            }
            Mode::Fly { until } => {
                // rise to ~170 px, sway while floating, then drop
                let target = self.floor() - 170.0 + (self.t * 3.0).sin() * 12.0;
                self.y += (target - self.y) * (3.0 * dt).min(1.0);
                self.x = (self.x + (self.t * 0.8).sin() * 60.0 * dt).clamp(half, self.sw - half);
                if self.t > until {
                    self.vy = 0.0;
                    self.set_mode(Mode::Air);
                }
            }
            Mode::Leaving { at } if self.t > at => self.quit = true,
            Mode::Gulping { until } if self.t > until => {
                self.say_line(ATE.0, ATE.1, 3.0);
                self.set_mode(Mode::Air);
            }
            _ => {}
        }
    }

    fn land(&mut self) {
        let impact = self.vy;
        self.y = self.floor();
        self.vy = 0.0;
        self.vx = 0.0;
        self.landed_at = self.t;
        let thrown = std::mem::take(&mut self.thrown);
        let dizzy = std::mem::take(&mut self.shake) > 6.0;
        if thrown && !dizzy {
            if impact > 1500.0 {
                self.say("ecrase", 2.5);
            } else if impact > 700.0 && self.rand() < 0.5 {
                self.say_line("fier", NICE_LANDING, 2.0);
            } else if self.rand() < 0.4 {
                self.say("ok", 1.8);
            }
        }
        self.rest(2.0, 5.0);
    }

    /// End of a pause: mostly in-place activities, sometimes a short walk,
    /// a nap if it has been bored for a long time.
    fn decide(&mut self) {
        let bored = self.t - self.last_interaction;
        let night = self.senses.is_some() && crate::now_local().hour < 6;
        let r = self.rand();
        if (bored > 150.0 || night) && r < 0.25 {
            if bored < 400.0 && self.rand() < 0.5 {
                self.say("boude", 3.0); // "pay attention to me…" before dozing off
                self.set_mode(Mode::Busy {
                    face: "boude",
                    style: Style::Puff,
                    until: self.t + 3.0,
                });
            } else {
                self.say("fatigue", 2.0);
                self.set_mode(Mode::Sleep);
            }
            return;
        }
        if r < 0.40 {
            self.rest(4.0, 10.0); // doing nothing is fine too
        } else if r < 0.78 {
            let (face, style) = self.pick(ACTIVITIES);
            if self.rand() < 0.55 {
                self.say(face, 3.0);
            }
            let until = self.t + 4.0 + 5.0 * self.rand();
            self.set_mode(Mode::Busy { face, style, until });
        } else if r < 0.84 {
            self.say("vole", 3.0);
            let until = self.t + 4.0 + 3.0 * self.rand();
            self.set_mode(Mode::Fly { until });
        } else {
            let dir = if self.x < self.sw * 0.2 {
                1.0
            } else if self.x > self.sw * 0.8 || self.rand() < 0.5 {
                -1.0
            } else {
                1.0
            };
            self.facing_left = dir < 0.0;
            let hops = 2 + (self.rand() * 4.0) as u32;
            self.set_mode(Mode::Hop { dir, hops });
        }
    }

    // ---------- rendering

    fn face(&self) -> &'static str {
        if let Some((f, _)) = self.reaction {
            return f;
        }
        match self.mode {
            Mode::Sleep => "fatigue",
            Mode::Busy { face, .. } => face,
            Mode::Fly { .. } => "vole",
            Mode::Dragged { .. } => "bouche-bee",
            _ => "serein", // neutral face, including while moving
        }
    }

    /// (x scale, y scale, vertical offset as a fraction of height, horizontal offset in px).
    fn pose(&self) -> (f32, f32, f32, f32) {
        let since = self.t - self.mode_since;
        let landing = self.t - self.landed_at;
        let t = self.t;
        let breathe = |period: f32, amp: f32| {
            let s = (t * 2.0 * PI / period).sin() * amp;
            (1.0 - s * 0.6, 1.0 + s, 0.0, 0.0)
        };
        match self.mode {
            Mode::Hop { .. } => {
                let (sx, sy, _, dy) = crate::anim::pose(crate::anim::Anim::Bounce, (since / HOP_TIME).min(1.0));
                (sx, sy, dy * 0.6, 0.0)
            }
            Mode::Air => {
                let s = (self.vy.abs() / 2500.0).min(0.18);
                (1.0 - s * 0.6, 1.0 + s, 0.0, 0.0)
            }
            Mode::Gulping { .. } => {
                // swells while sucking in, trembling more and more
                let p = (since / 0.7).min(1.0);
                let s = (t * 40.0).sin() * 0.05 * p;
                (1.0 + 0.25 * p + s, 1.0 - 0.1 * p - s, 0.0, (t * 53.0).sin() * 3.0 * p)
            }
            Mode::Dragged { .. } => {
                let w = (t * 9.0).sin() * 0.04;
                (0.9 + w, 1.14 - w, 0.0, 0.0)
            }
            _ if landing < 0.35 => {
                let (sx, sy, _, _) = crate::anim::pose(crate::anim::Anim::Bounce, 0.6 + 0.4 * landing / 0.35);
                (sx, sy, 0.0, 0.0)
            }
            Mode::Sleep => breathe(3.2, 0.04),
            Mode::Fly { .. } => {
                let s = (t * 9.0).sin() * 0.05; // wing flaps
                (1.0 + s, 1.0 - s, 0.0, 0.0)
            }
            Mode::Busy { style, .. } => match style {
                Style::Breathe => breathe(2.6, 0.03),
                Style::Dance => {
                    let s = (t * 2.0 * PI * 2.2).sin();
                    (1.0 - 0.06 * s, 1.0 + 0.08 * s, 0.0, (t * 2.0 * PI * 1.1).sin() * 10.0)
                }
                Style::Bounce => {
                    let p = (since / 0.7).fract();
                    let (sx, sy, _, dy) = crate::anim::pose(crate::anim::Anim::Bounce, p);
                    (sx, sy, dy * 0.3, 0.0)
                }
                Style::Shiver => {
                    let (sx, sy, _, _) = breathe(0.5, 0.02);
                    (sx, sy, 0.0, (t * 47.0).sin() * 2.5)
                }
                Style::Puff => {
                    let s = ((t * 2.0 * PI / 1.8).sin() * 0.5 + 0.5) * 0.08;
                    (1.0 + s, 1.0 + s * 0.4, 0.0, 0.0)
                }
            },
            _ => breathe(2.2, 0.025),
        }
    }

    fn sprite(&mut self, face: &'static str) -> Option<&RgbaImage> {
        if !self.sprites.contains_key(face) {
            let path = crate::data_dir()?.join("slime").join(format!("{face}.png"));
            let img = image::open(path).ok()?.into_rgba8();
            let h = img.height() * SPRITE_W / img.width();
            self.sprites
                .insert(face, imageops::resize(&img, SPRITE_W, h.max(1), imageops::FilterType::Lanczos3));
        }
        self.sprites.get(face)
    }

    /// Clickable area: the slime's body.
    pub fn hitbox(&mut self) -> Rect {
        let face = self.face();
        let fat = self.fat();
        let h = (self.sprite(face).map_or(80, |s| s.height()) as f32 * fat) as i32;
        let w = (SPRITE_W as f32 * fat) as i32;
        Rect::new(self.x as i32 - w / 2, self.y as i32 - h, w, h).clip(self.sw as i32, self.sh as i32)
    }

    /// Draws the scene. `extra` = area last drawn in this buffer (to clear).
    /// Returns the redrawn region and the area covered by the current scene.
    pub fn render(&mut self, extra: Rect) -> (Region, Rect) {
        let face = self.face();
        let (sx, sy, dy, dx) = self.pose();
        let (sx, sy) = (sx * self.fat(), sy * self.fat());
        let flip = self.facing_left;
        let Some(base) = self.sprite(face).cloned() else {
            return (Region::new(extra.clip(self.sw as i32, self.sh as i32)), Rect::default());
        };
        let (w, h) = (
            (base.width() as f32 * sx).round().max(1.0) as u32,
            (base.height() as f32 * sy).round().max(1.0) as u32,
        );
        let mut img = imageops::resize(&base, w, h, imageops::FilterType::Triangle);
        if flip {
            imageops::flip_horizontal_in_place(&mut img);
        }
        let ox = (self.x + dx) as i32 - w as i32 / 2;
        let oy = (self.y + dy * base.height() as f32) as i32 - h as i32;
        let mut scene = Rect::new(ox, oy, w as i32, h as i32);

        // speech bubble above the head
        let mut bubble = None;
        if let (Some(((jp, _romaji, fr, en), _)), Some(font)) = (self.bubble, &self.font) {
            let tr = crate::tr(fr, en);
            let bw = draw::text_width(font, 17.0, jp).max(draw::text_width(font, 13.0, tr)) as i32 + 26;
            let bh = 52;
            let bx = (self.x as i32 - bw / 2).clamp(4, (self.sw as i32 - bw - 4).max(4));
            let by = (oy - bh - 14).max(2);
            let r = Rect::new(bx, by, bw, bh);
            scene = scene.union(Rect::new(bx, by, bw, bh + 14));
            bubble = Some((r, jp, tr));
        }
        let zzz = self.mode == Mode::Sleep && self.bubble.is_none();
        if zzz {
            scene = scene.union(Rect::new(ox + w as i32 - 10, oy - 40, 60, 44));
        }

        let dirty = scene.union(extra).clip(self.sw as i32, self.sh as i32);
        let mut region = Region::new(dirty);
        region.image(&img, ox, oy);
        if let (Some((r, jp, tr)), Some(font)) = (bubble, &self.font) {
            let (fill, border) = ([255, 255, 255, 240], [70, 110, 160, 255]);
            region.bubble(r, 12.0, fill, border, 2.0);
            let tip = (self.x as i32).clamp(r.x + 14, r.x + r.w - 14);
            region.tail(tip, r.y + r.h - 2, 12, fill, border);
            region.text(font, 17.0, (r.x + 13) as f32, (r.y + 23) as f32, jp, [30, 60, 110, 255]);
            region.text(font, 13.0, (r.x + 13) as f32, (r.y + 42) as f32, tr, [90, 100, 120, 255]);
        }
        if zzz && let Some(font) = &self.font {
            let bob = (self.t * 2.0).sin() * 4.0;
            region.text(
                font,
                16.0,
                (ox + w as i32) as f32,
                oy as f32 - 18.0 + bob,
                "z",
                [120, 150, 220, 230],
            );
            region.text(
                font,
                22.0,
                (ox + w as i32 + 14) as f32,
                oy as f32 - 4.0 - bob,
                "Z",
                [120, 150, 220, 230],
            );
        }
        (region, scene.clip(self.sw as i32, self.sh as i32))
    }
}

impl Drop for Pet {
    /// Whatever happens (right click, Ctrl+C, logout), swallowed windows come back.
    fn drop(&mut self) {
        self.spit_all();
    }
}

/// Set by SIGINT/SIGTERM/SIGHUP: the slime stops cleanly (and spits its windows back).
static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

extern "C" fn on_stop(_: libc::c_int) {
    STOP.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Runs the slime on the desktop: Wayland layer-shell when possible, otherwise X11 (GNOME goes through XWayland).
pub fn run() {
    if crate::data_dir().map(|d| d.join("slime/serein.png")).is_none_or(|p| !p.exists()) {
        eprintln!(
            "{}",
            crate::tr(
                "slime-sama : images introuvables (~/.local/share/slime-sama/slime)",
                "slime-sama: images not found (~/.local/share/slime-sama/slime)"
            )
        );
        std::process::exit(1);
    }
    unsafe {
        libc::signal(libc::SIGINT, on_stop as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, on_stop as *const () as libc::sighandler_t);
        libc::signal(libc::SIGHUP, on_stop as *const () as libc::sighandler_t);
    }
    // SLIME_SAMA_BACKEND=x11 forces X11 (in case auto-detection gets it wrong)
    let wayland_err = if std::env::var("SLIME_SAMA_BACKEND").is_ok_and(|b| b == "x11") {
        "disabled".to_string()
    } else {
        match wayland::run() {
            Ok(()) => return,
            Err(e) => e,
        }
    };
    if let Err(e) = x11::run() {
        eprintln!("slime-sama: Wayland ({wayland_err}) / X11 ({e})");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pet() -> Pet {
        let mut p = Pet::new();
        p.font = None;
        p.resize(1000, 600);
        p
    }

    fn run(p: &mut Pet, secs: f32) {
        for _ in 0..(secs * 60.0) as u32 {
            p.tick(1.0 / 60.0);
        }
    }

    /// No face forgotten: every face in assets/slime has desktop lines and
    /// every referenced face exists.
    #[test]
    fn every_face_has_lines() {
        let desk: Vec<&str> = FACE_LINES.iter().map(|f| f.0).collect();
        for (face, _) in crate::FACES {
            assert!(desk.contains(face), "face without desktop lines: {face}");
        }
        let cited = ACTIVITIES
            .iter()
            .map(|a| a.0)
            .chain(POKES.iter().copied())
            .chain(HOVERS.iter().copied());
        let events = SCREENSHOTS
            .iter()
            .map(|s| s.0)
            .chain([BATTERY_LOW.0, CHARGING.0, HOT.0, CHEER.0, CMD_FAIL.0]);
        for f in cited.chain(events) {
            assert!(desk.contains(&f), "unknown face: {f}");
        }
        assert!(FACE_LINES.iter().all(|(_, l)| l.len() >= 2), "at least 2 lines per face");
    }

    #[test]
    fn mostly_stays_put_and_never_leaves_screen() {
        let mut p = pet();
        let mut moving = 0;
        let total = 60 * 600;
        for _ in 0..total {
            p.tick(1.0 / 60.0);
            assert!(p.x >= 59.0 && p.x <= 941.0, "left the screen: {}", p.x);
            assert!(p.y <= p.floor() + 0.01);
            if matches!(p.mode, Mode::Hop { .. }) {
                moving += 1;
                if p.reaction.is_none() {
                    assert_eq!(p.face(), "serein", "neutral face while moving");
                }
            }
        }
        assert!(moving * 4 < total, "moves too often: {moving}/{total}");
    }

    #[test]
    fn arrival_says_hello_not_ouch() {
        let mut p = pet();
        run(&mut p, 1.0);
        assert!(p.on_ground(), "should have landed");
        assert!(matches!(p.reaction.map(|r| r.0), Some("coucou" | "fatigue")));
    }

    #[test]
    fn click_pokes_drag_throws_right_click_leaves() {
        let mut p = pet();
        run(&mut p, 2.0);
        let (x, y) = (p.x, p.y - 20.0);
        p.pointer_down(Button::Left, x, y);
        assert_eq!(p.cursor(), Cursor::Grabbing);
        p.tick(0.05);
        p.pointer_up();
        assert!(p.bubble.is_some(), "a click should make it talk");
        assert_eq!(p.cursor(), Cursor::Grab);
        run(&mut p, 2.0);

        let (x, y) = (p.x, p.y - 20.0);
        p.pointer_down(Button::Left, x, y);
        for i in 1..=10 {
            p.tick(0.01);
            p.pointer_move(x + i as f32 * 30.0, y - i as f32 * 30.0);
        }
        assert!(p.is_dragged());
        assert_eq!(p.face(), "bouche-bee");
        p.pointer_up();
        assert_eq!(p.mode, Mode::Air);
        assert!(p.vx > 0.0 && p.vy < 0.0, "thrown up and to the right");

        p.pointer_down(Button::Right, p.x, p.y);
        run(&mut p, 3.0);
        assert!(p.quit);
    }

    #[test]
    fn poking_too_much_makes_it_angry_then_sulk() {
        let mut p = pet();
        run(&mut p, 2.0);
        for _ in 0..5 {
            p.pointer_down(Button::Left, p.x, p.y - 10.0);
            p.tick(0.05);
            p.pointer_up();
            p.tick(0.1);
        }
        assert_eq!(p.face(), "colere");
        p.pointer_down(Button::Left, p.x, p.y - 10.0);
        p.tick(0.05);
        p.pointer_up();
        assert_eq!(p.face(), "boude");
    }

    #[test]
    fn shaking_makes_it_dizzy() {
        let mut p = pet();
        run(&mut p, 2.0);
        let (x, y) = (p.x, p.y - 20.0);
        p.pointer_down(Button::Left, x, y);
        for i in 0..80 {
            p.tick(0.01);
            p.pointer_move(x + if i % 2 == 0 { 120.0 } else { -120.0 }, y - 100.0);
        }
        assert_eq!(p.face(), "confus");
    }

    #[test]
    fn reacts_to_screenshot_and_terminal() {
        let mut p = pet();
        run(&mut p, 2.0);
        p.reaction = None;
        p.on_event(senses::Event::Screenshot);
        assert!(matches!(p.face(), "roi" | "chapeau" | "brillant"));
        run(&mut p, 6.0);
        p.on_event(senses::Event::Face("heureux".into()));
        assert_eq!(p.face(), "heureux");
    }

    static SPAT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    fn grab_and_hold(p: &mut Pet, secs: f32) {
        let (x, y) = (p.x, p.y - 20.0);
        p.pointer_down(Button::Left, x, y);
        for i in 1..=10 {
            p.tick(0.01);
            p.pointer_move(x + i as f32 * 10.0, y - i as f32 * 10.0);
        }
        run(p, secs);
    }

    #[test]
    fn held_still_over_a_window_it_eats_it_and_gives_it_back() {
        let mut p = pet();
        p.stomach = Some(eat::Stomach {
            eat: |n, _, _| Some(eat::Meal::Kde { mark: n }),
            spit: |_, _, _| {
                SPAT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            },
        });
        run(&mut p, 2.0);

        // just moving it: no meal
        grab_and_hold(&mut p, 0.3);
        assert_ne!(p.face(), "brillant");
        p.pointer_up();
        run(&mut p, 2.0);

        // held still: it asks; moved a lot: it gives up
        grab_and_hold(&mut p, 1.2);
        assert_eq!(p.face(), "brillant");
        let (x, y) = (p.pointer_hist.last().unwrap().1, p.pointer_hist.last().unwrap().2);
        p.pointer_move(x + 100.0, y);
        assert_eq!(p.face(), "bouche-bee");
        run(&mut p, 0.3);
        p.pointer_up();
        assert!(p.belly.is_empty());
        run(&mut p, 2.0);
        grab_and_hold(&mut p, 1.2);
        p.pointer_up();
        assert_eq!(p.face(), "bouche-bee", "dropped after asking: it gulps");
        assert!(matches!(p.mode, Mode::Gulping { .. }));
        run(&mut p, 0.8);
        assert_eq!(p.face(), "heureux", "…then it has eaten");
        assert_eq!(p.belly.len(), 1);
        assert!(p.fat() > 1.0);

        run(&mut p, 2.0);
        p.reaction = None;
        p.pointer_down(Button::Left, p.x, p.y - 10.0);
        p.tick(0.05);
        p.pointer_up();
        assert!(p.belly.is_empty(), "a click: it spits it out");
        assert_eq!(SPAT.load(std::sync::atomic::Ordering::SeqCst), 1);

        run(&mut p, 2.0);
        grab_and_hold(&mut p, 1.2);
        p.pointer_up();
        assert_eq!(p.belly.len(), 1);
        drop(p);
        assert_eq!(
            SPAT.load(std::sync::atomic::Ordering::SeqCst),
            2,
            "on shutdown it gives everything back"
        );
    }
}
