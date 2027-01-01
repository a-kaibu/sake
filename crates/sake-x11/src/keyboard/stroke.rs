//! 打鍵: 一つのキーを、修飾のキーを押しながら打つ。

use flux_rs::attrs::spec;
use sake_scene::keys::{Chord, Held, Named, Tapped};

use super::{ALT, CONTROL, PRINTABLE, SHIFT};

/// 一つの打鍵。打てるキーの打鍵しか作れない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    code: u8,
    held: Held,
}

/// キーの上げ下げ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// 押す。
    Down,
    /// 離す。
    Up,
}

/// 打鍵の中の、一つのキーの上げ下げ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    /// 押すか離すか。
    pub motion: Motion,
    /// キーの番号。
    pub code: u8,
    /// その出来事の前に押している修飾の旗。
    pub state: u16,
}

impl Stroke {
    /// ASCII の印字できる文字 (空白を含む) を打つ打鍵。他の文字は `None`。
    #[must_use]
    #[spec(fn(u8) -> Option<Stroke>)]
    pub fn typing(letter: u8) -> Option<Stroke> {
        let at = usize::from(letter.checked_sub(b' ')?);
        PRINTABLE.get(at).map(|&(code, shift)| Stroke { code, held: Held { shift, ..Held::default() } })
    }

    /// キーの組 `chord` を打つ打鍵。
    #[must_use]
    pub fn pressing(chord: Chord) -> Option<Stroke> {
        let code = match chord.key {
            Tapped::Plain(plain) => Stroke::typing(plain.letter())?.code,
            Tapped::Named(Named::Escape) => 9,
            Tapped::Named(Named::Backspace) => 22,
            Tapped::Named(Named::Tab) => 23,
            Tapped::Named(Named::Enter) => 36,
            Tapped::Named(Named::Home) => 110,
            Tapped::Named(Named::Up) => 111,
            Tapped::Named(Named::PageUp) => 112,
            Tapped::Named(Named::Left) => 113,
            Tapped::Named(Named::Right) => 114,
            Tapped::Named(Named::End) => 115,
            Tapped::Named(Named::Down) => 116,
            Tapped::Named(Named::PageDown) => 117,
            Tapped::Named(Named::Delete) => 119,
        };
        Some(Stroke { code, held: chord.held })
    }

    /// 打鍵の上げ下げの列。修飾を順に押し、キーを押して離し、修飾を逆の順に離す。
    #[must_use]
    pub fn presses(self) -> Vec<Press> {
        // 状態の旗は Shift が 1、Control が 4、Mod1 (Alt) が 8。
        let modifiers = [(self.held.shift, SHIFT, 1), (self.held.control, CONTROL, 4), (self.held.alt, ALT, 8)];
        let mut state = 0;
        let mut presses = Vec::new();
        for (held, code, flag) in modifiers {
            if held {
                presses.push(Press { motion: Motion::Down, code, state });
                state |= flag;
            }
        }
        presses.push(Press { motion: Motion::Down, code: self.code, state });
        presses.push(Press { motion: Motion::Up, code: self.code, state });
        for (held, code, flag) in modifiers.into_iter().rev() {
            if held {
                presses.push(Press { motion: Motion::Up, code, state });
                state &= !flag;
            }
        }
        presses
    }
}

#[cfg(test)]
mod tests;
