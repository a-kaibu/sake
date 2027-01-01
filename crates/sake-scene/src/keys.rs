//! 打つキー。文字を持たないキーか英小文字・数字を、Ctrl・Shift・Alt を押しながら打つ組 (`Enter`・`ctrl+s`・`shift+Tab`)。

use core::str::FromStr;

use crate::Unreadable;

/// 文字を持たないキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    /// 改行。
    Enter,
    /// タブ。
    Tab,
    /// 取り消し。
    Escape,
    /// 前の一文字を消す。
    Backspace,
    /// 後ろの一文字を消す。
    Delete,
    /// 上の矢印。
    Up,
    /// 下の矢印。
    Down,
    /// 左の矢印。
    Left,
    /// 右の矢印。
    Right,
    /// 行の頭。
    Home,
    /// 行の終わり。
    End,
    /// 前のページ。
    PageUp,
    /// 次のページ。
    PageDown,
}

impl Named {
    /// 全ての文字を持たないキー。
    pub const ALL: [Named; 13] = [
        Named::Enter,
        Named::Tab,
        Named::Escape,
        Named::Backspace,
        Named::Delete,
        Named::Up,
        Named::Down,
        Named::Left,
        Named::Right,
        Named::Home,
        Named::End,
        Named::PageUp,
        Named::PageDown,
    ];

    /// 命令に書く名前。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Named::Enter => "Enter",
            Named::Tab => "Tab",
            Named::Escape => "Escape",
            Named::Backspace => "Backspace",
            Named::Delete => "Delete",
            Named::Up => "Up",
            Named::Down => "Down",
            Named::Left => "Left",
            Named::Right => "Right",
            Named::Home => "Home",
            Named::End => "End",
            Named::PageUp => "PageUp",
            Named::PageDown => "PageDown",
        }
    }
}

/// 英小文字か数字のキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plain(u8);

impl Plain {
    /// キーの文字 (英小文字か数字の ASCII)。他の文字のキーは `None`。
    #[must_use]
    pub const fn new(letter: u8) -> Option<Plain> {
        if letter.is_ascii_lowercase() || letter.is_ascii_digit() { Some(Plain(letter)) } else { None }
    }

    /// キーの文字。
    #[must_use]
    pub const fn letter(self) -> u8 {
        self.0
    }
}

/// 打つキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tapped {
    /// 文字を持たないキー。
    Named(Named),
    /// 英小文字か数字のキー。
    Plain(Plain),
}

/// 打つ間押しておくキー。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    /// Ctrl。
    pub control: bool,
    /// Shift。
    pub shift: bool,
    /// Alt。
    pub alt: bool,
}

/// キーの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    /// 打つ間押しておくキー。
    pub held: Held,
    /// 打つキー。
    pub key: Tapped,
}

impl FromStr for Chord {
    type Err = Unreadable;

    /// `ctrl+`・`shift+`・`alt+` を一度ずつ好きな順で前に付けた、[`Named::name`] の名前か英小文字・数字一つ。
    fn from_str(text: &str) -> Result<Chord, Unreadable> {
        let mut parts = text.split('+').rev();
        let last = parts.next().ok_or(Unreadable)?;
        let named = Named::ALL.into_iter().find(|named| named.name() == last).map(Tapped::Named);
        let key = match (named, last.as_bytes()) {
            (Some(key), _) => key,
            (None, &[letter]) => Tapped::Plain(Plain::new(letter).ok_or(Unreadable)?),
            (None, _) => return Err(Unreadable),
        };
        let mut held = Held::default();
        for part in parts {
            let flag = match part {
                "ctrl" => &mut held.control,
                "shift" => &mut held.shift,
                "alt" => &mut held.alt,
                _ => return Err(Unreadable),
            };
            if core::mem::replace(flag, true) {
                return Err(Unreadable);
            }
        }
        Ok(Chord { held, key })
    }
}

#[cfg(test)]
mod tests;
