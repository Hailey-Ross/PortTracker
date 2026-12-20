use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

pub struct Scheme {
    pub name: &'static str,
    pub jp: &'static str,
    pub tag: &'static str,
    pub a: Color32,
    pub a2: Color32,
    pub a3: Color32,
    pub b: Color32,
    pub c: Color32,
    pub c2: Color32,
    pub bg: Color32,
    pub panel: Color32,
    pub fg: Color32,
    pub fg2: Color32,
    pub fg3: Color32,
}

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

macro_rules! scheme {
    ($name:expr, $jp:expr, $tag:expr, $a:expr, $a2:expr, $a3:expr, $b:expr, $c:expr, $c2:expr, $bg:expr, $panel:expr, $fg:expr, $fg2:expr, $fg3:expr) => {
        Scheme { name: $name, jp: $jp, tag: $tag, a: hex($a), a2: hex($a2), a3: hex($a3), b: hex($b), c: hex($c), c2: hex($c2), bg: hex($bg), panel: hex($panel), fg: hex($fg), fg2: hex($fg2), fg3: hex($fg3) }
    };
}

pub const MAIN_SCREENS: [(&str, &str); 2] = [("radar", "Radar"), ("feed", "Live feed")];

pub fn main_screen_index(name: &str) -> usize {
    MAIN_SCREENS.iter().position(|m| m.0.eq_ignore_ascii_case(name.trim())).unwrap_or(0)
}

pub const SCHEMES: [Scheme; 5] = [
    scheme!("NERV", "第3新東京", "Tactical orange", 0xFF8A1F, 0xFFB366, 0x7A4514, 0x3EF0D0, 0xFF3B5C, 0xFF8095, 0x05070A, 0x0B0F14, 0xF2F2EE, 0xC9C9C2, 0x8C8C86),
    scheme!("SIBYL", "シビュラ", "Clear signal blue", 0x3DB8FF, 0x8FD6FF, 0x1B4E6E, 0x8CFFB4, 0xFF4F7B, 0xFF92AE, 0x04070D, 0x0A1220, 0xEAF4FF, 0xB9C8DA, 0x8A9AB0),
    scheme!("GHOST", "攻殻", "Terminal green", 0x7CFF6B, 0xB8FFAE, 0x2F6B28, 0xF5E663, 0xFF5A4E, 0xFF9A92, 0x030805, 0x08120B, 0xE8F5E9, 0xB4C9B6, 0x859B88),
    scheme!("AKIRA", "ネオ東京", "Neo-Tokyo red", 0xFF2E4C, 0xFF7A8E, 0x6E1422, 0xFFD23F, 0x3EC8FF, 0x9BE3FF, 0x080405, 0x140A0C, 0xF7EDEE, 0xD3BFC2, 0xA08D90),
    scheme!("NEON", "夜の街", "Night city", 0xFF3EC8, 0xFF8FE0, 0x6B1A55, 0x39E6FF, 0xFFE14D, 0xFFF0A0, 0x07040D, 0x110A1C, 0xF4EEFF, 0xCBC1DE, 0x9A90AE),
];

#[cfg(test)]
pub const JP_LABELS: &[&str] = &[
    "追跡", "色調", "状態", "追加", "記録", "待機中", "設定", "保存", "巡回", "接続", "新着", "動作", "更新", "一覧", "起動", "警告", "終了", "走査中", "停止", "表示",
];

#[cfg(test)]
pub const JP_GLYPHS: &str = "追跡色調状態加記録待機中設定保存巡回接続新着動作更一覧起警告終了第東京シビュラ攻殻ネオ夜の街走査停止表示";

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pal {
    pub a: Color32,
    pub a2: Color32,
    pub a3: Color32,
    pub b: Color32,
    pub c: Color32,
    pub c2: Color32,
    pub bg: Color32,
    pub panel: Color32,
    pub fg: Color32,
    pub fg2: Color32,
    pub fg3: Color32,
    pub line: Color32,
    pub line2: Color32,
}

pub fn mix(x: Color32, y: Color32, t: f32) -> Color32 {
    let l = |p: u8, q: u8| (p as f32 + (q as f32 - p as f32) * t + 0.5) as u8;
    Color32::from_rgb(l(x.r(), y.r()), l(x.g(), y.g()), l(x.b(), y.b()))
}

const fn ch(p: u8, q: u8, pct: u32) -> u8 {
    ((p as u32 * (100 - pct) + q as u32 * pct + 50) / 100) as u8
}

const fn mix_pct(x: Color32, y: Color32, pct: u32) -> Color32 {
    Color32::from_rgb(ch(x.r(), y.r(), pct), ch(x.g(), y.g(), pct), ch(x.b(), y.b(), pct))
}

impl Pal {
    pub const fn of(s: &Scheme) -> Pal {
        Pal {
            a: s.a,
            a2: s.a2,
            a3: s.a3,
            b: s.b,
            c: s.c,
            c2: s.c2,
            bg: s.bg,
            panel: s.panel,
            fg: s.fg,
            fg2: s.fg2,
            fg3: s.fg3,
            line: mix_pct(s.bg, s.fg3, 30),
            line2: mix_pct(s.bg, s.fg3, 70),
        }
    }

    pub fn lerp(&self, o: &Pal, t: f32) -> Pal {
        let m = |x: Color32, y: Color32| mix(x, y, t.clamp(0.0, 1.0));
        Pal {
            a: m(self.a, o.a),
            a2: m(self.a2, o.a2),
            a3: m(self.a3, o.a3),
            b: m(self.b, o.b),
            c: m(self.c, o.c),
            c2: m(self.c2, o.c2),
            bg: m(self.bg, o.bg),
            panel: m(self.panel, o.panel),
            fg: m(self.fg, o.fg),
            fg2: m(self.fg2, o.fg2),
            fg3: m(self.fg3, o.fg3),
            line: m(self.line, o.line),
            line2: m(self.line2, o.line2),
        }
    }
}

static PAL: RwLock<Pal> = RwLock::new(Pal::of(&SCHEMES[0]));
static MOTION: AtomicBool = AtomicBool::new(true);

pub fn p() -> Pal {
    *PAL.read().unwrap_or_else(|e| e.into_inner())
}

pub fn set_pal(pal: Pal) -> bool {
    let mut cur = PAL.write().unwrap_or_else(|e| e.into_inner());
    let changed = *cur != pal;
    *cur = pal;
    changed
}

pub fn motion() -> bool {
    MOTION.load(Ordering::Relaxed)
}

pub fn set_motion(on: bool) {
    MOTION.store(on, Ordering::Relaxed);
}

pub fn scheme_index(name: &str) -> usize {
    SCHEMES.iter().position(|s| s.name.eq_ignore_ascii_case(name.trim())).unwrap_or(0)
}

pub struct Fade {
    from: Pal,
    to: Pal,
    since: f64,
}

impl Fade {
    pub fn new(name: &str) -> Fade {
        let p = Pal::of(&SCHEMES[scheme_index(name)]);
        Fade { from: p, to: p, since: f64::NEG_INFINITY }
    }

    pub fn go(&mut self, name: &str, now: f64) {
        let target = Pal::of(&SCHEMES[scheme_index(name)]);
        if target != self.to {
            self.from = self.at(now);
            self.to = target;
            self.since = now;
        }
    }

    pub fn at(&self, now: f64) -> Pal {
        if !motion() {
            return self.to;
        }
        let t = ((now - self.since) / 0.4).clamp(0.0, 1.0) as f32;
        let e = 1.0 - (1.0 - t).powi(3);
        self.from.lerp(&self.to, e)
    }

    pub fn running(&self, now: f64) -> bool {
        motion() && now - self.since < 0.4
    }
}

pub const TITLE: &str = "title";
pub const JP: &str = "jp";

pub fn title(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(TITLE.into()))
}

pub fn jp(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(JP.into()))
}

pub fn body(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

pub fn fonts() -> FontDefinitions {
    let mut f = FontDefinitions::default();
    let add = |f: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        f.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(&mut f, "oswald", include_bytes!("../assets/fonts/Oswald-SemiBold.ttf"));
    add(&mut f, "barlow", include_bytes!("../assets/fonts/BarlowCondensed-Medium.ttf"));
    add(&mut f, "share-mono", include_bytes!("../assets/fonts/ShareTechMono-Regular.ttf"));
    add(&mut f, "noto-jp", include_bytes!("../assets/fonts/NotoSansJP-Black-Subset.ttf"));
    let prop = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let monos = f.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    let chain = |first: &[&str], rest: &[String]| first.iter().map(|s| s.to_string()).chain(rest.iter().cloned()).collect::<Vec<_>>();
    f.families.insert(FontFamily::Name(TITLE.into()), chain(&["oswald", "noto-jp"], &prop));
    f.families.insert(FontFamily::Name(JP.into()), chain(&["noto-jp", "oswald"], &prop));
    f.families.insert(FontFamily::Proportional, chain(&["barlow", "noto-jp"], &prop));
    f.families.insert(FontFamily::Monospace, chain(&["share-mono", "noto-jp"], &monos));
    f
}

pub fn os_animations_on() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION};
    let mut on: i32 = 1;
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on as *mut i32 as *mut _, 0) };
    ok == 0 || on != 0
}

pub fn window_shown(hwnd: isize) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
    if hwnd == 0 {
        return true;
    }
    unsafe { IsWindowVisible(hwnd as _) != 0 && IsIconic(hwnd as _) == 0 }
}

pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_japanese_label_and_scheme_name_is_in_the_font_subset() {
        for s in JP_LABELS.iter().copied().chain(SCHEMES.iter().map(|s| s.jp)) {
            for ch in s.chars().filter(|c| !c.is_ascii()) {
                assert!(JP_GLYPHS.contains(ch), "{ch} from {s} is not in the bundled Japanese subset");
            }
        }
    }

    #[test]
    fn the_japanese_subset_font_holds_every_glyph() {
        let fonts = egui::epaint::text::Fonts::new(1.0, 1024, fonts());
        for ch in JP_GLYPHS.chars() {
            assert!(fonts.has_glyph(&jp(14.0), ch), "{ch} has no glyph in the bundled fonts");
        }
    }

    #[test]
    fn scheme_names_pick_a_scheme_and_unknown_names_fall_back_to_nerv() {
        assert_eq!(scheme_index("SIBYL"), 1);
        assert_eq!(scheme_index("neon"), 4);
        assert_eq!(scheme_index(""), 0);
        assert_eq!(scheme_index("plaid"), 0);
        assert_eq!(Pal::of(&SCHEMES[0]).a, Color32::from_rgb(0xFF, 0x8A, 0x1F));
        assert_eq!(main_screen_index("feed"), 1);
        assert_eq!(main_screen_index("radar"), 0);
        assert_eq!(main_screen_index("something else"), 0);
    }
}
