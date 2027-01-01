//! 共有の色のパネル (`NSColorPanel`)。
//!
//! 中身は RGB のつまみの形の読める欄で、色は 16 進の欄に入れて選ぶ。欄の並びと、入れた文字の扱いは macOS 26 の記録
//! (`guest/mac/golden/appkit-colorpanel.stdout`)。

use super::{Caret, Child, Kind, Opening, Screen, Style};
use crate::appkit::views::Ink;

/// パネルの欄の色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    /// 赤。
    pub red: u8,
    /// 緑。
    pub green: u8,
    /// 青。
    pub blue: u8,
}

impl Rgb {
    /// 白。
    pub const WHITE: Self = Self { red: 255, green: 255, blue: 255 };

    /// 16 進の欄に出る六桁。
    #[must_use]
    pub fn hex(self) -> Vec<u16> {
        format!("{:02X}{:02X}{:02X}", self.red, self.green, self.blue).encode_utf16().collect()
    }
}

/// 16 進の欄に入れた文字の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    /// 六桁の 16 進数: その色を選ぶ。
    Picked(Rgb),
    /// 16 進の字が一つも無い: 欄は今の色に戻る。
    Reverted,
    /// ほかの形は測っていない。
    Unmeasured,
}

impl Typed {
    /// 欄に `units` を入れたときの扱い。
    #[must_use]
    pub fn of(units: &[u16]) -> Self {
        // (16 進の字は ASCII だけ)
        let digits: Vec<u8> = units.iter().filter_map(|&unit| char::from_u32(u32::from(unit)).and_then(|character| character.to_digit(16)).and_then(|digit| u8::try_from(digit).ok())).collect();
        match (digits.as_slice(), units.len()) {
            ([], _) => Self::Reverted,
            (&[a, b, c, d, e, f], 6) => {
                let byte = |high: u8, low: u8| high.wrapping_shl(4) | low;
                Self::Picked(Rgb { red: byte(a, b), green: byte(c, d), blue: byte(e, f) })
            }
            _ => Self::Unmeasured,
        }
    }
}

/// パネルの窓と部品。番地はゲストのオブジェクトの番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelParts {
    /// 窓 (`NSColorPanel`)。
    pub window: u64,
    /// 中身の部品。
    pub content: u64,
    /// 「Red」「Green」「Blue」の見出しと値の組。
    pub channels: [[u64; 2]; 3],
    /// 「Hex Color #」の見出し。
    pub caption: u64,
    /// 16 進の欄。
    pub hex: u64,
}

/// 開いた色のパネル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorPanel {
    /// 部品。
    pub parts: PanelParts,
    /// `-color` が返すオブジェクト。
    pub color: u64,
    /// 欄に出している色。
    pub shown: Rgb,
}

/// `NSWindowStyleMaskTitled | NSWindowStyleMaskClosable`。
const STYLE: u64 = 3;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

impl Screen {
    /// 出ていない色のパネルを作る。色は白で、`color` はそれを指すオブジェクト。
    pub fn open_panel(&mut self, parts: PanelParts, color: u64) {
        let PanelParts { window, content, channels, caption, hex } = parts;
        self.open(Opening { window, content, style: STYLE });
        if let Some(found) = self.windows.get_mut(&window) {
            found.title = units("Colors");
        }
        let names = ["Red", "Green", "Blue"];
        for ([name, value], text) in channels.into_iter().zip(names) {
            for (at, kind) in [(name, Kind::label(units(text))), (value, Kind::label(Vec::new()))] {
                self.place(at, kind);
                self.add(Child { parent: content, child: at });
            }
        }
        self.place(caption, Kind::label(units("Hex Color #")));
        self.place(hex, Kind::Field { value: Vec::new(), caret: Caret::End, style: Style::FIELD, ink: Ink::default() });
        self.add(Child { parent: content, child: caption });
        self.add(Child { parent: content, child: hex });
        self.panel = Some(ColorPanel { parts, color, shown: Rgb::WHITE });
        self.paint(Rgb::WHITE);
    }

    /// パネルの `-color` が返すオブジェクトを `color` にする。パネルが無ければ何もしない。
    pub const fn take_color(&mut self, color: u64) {
        if let Some(panel) = self.panel {
            self.panel = Some(ColorPanel { color, ..panel });
        }
    }

    /// パネルの欄を `shown` の色にする。パネルが無ければ何もしない。
    pub fn paint(&mut self, shown: Rgb) {
        let Some(panel) = self.panel else { return };
        self.panel = Some(ColorPanel { shown, ..panel });
        let parts = panel.parts;
        for ([_, at], value) in parts.channels.into_iter().zip([shown.red, shown.green, shown.blue]) {
            self.write(at, units(&value.to_string()));
        }
        self.write(parts.hex, shown.hex());
    }

    fn write(&mut self, at: u64, text: Vec<u16>) {
        if let Some(Kind::Field { value, caret, .. }) = self.views.get_mut(&at).map(|view| &mut view.kind) {
            (*caret, *value) = (Caret::after_setting(&text), text);
        }
    }

    /// 窓 `at` が色、フォント、開く、保存のパネルか。
    #[must_use]
    pub fn is_panel(&self, at: u64) -> bool {
        self.panel.is_some_and(|panel| panel.parts.window == at) || self.chooser.is_some_and(|chooser| chooser.window == at) || self.browser.as_ref().is_some_and(|browser| browser.parts.window == at)
    }

    /// パネルを除いて、出ている一番前の窓の中身の部品。
    #[must_use]
    pub fn main_content(&self) -> Option<u64> {
        let mut front: Option<((i64, u32), u64)> = None;
        for (&at, window) in &self.windows {
            let above = match front {
                Some((depth, _)) => window.depth() > depth,
                None => true,
            };
            if window.visible && !self.is_panel(at) && above {
                front = Some((window.depth(), window.content));
            }
        }
        front.map(|(_, content)| content)
    }
}

#[cfg(test)]
mod tests;
