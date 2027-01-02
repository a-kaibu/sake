//! X の誤りと、要求を実行できない理由。

use super::Unsupported;
use crate::wire::Short;

/// X の誤り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Code {
    Request,
    Value,
    Window,
    Pixmap,
    Atom,
    Cursor,
    Font,
    Match,
    Drawable,
    Access,
    Alloc,
    Colormap,
    GContext,
    IdChoice,
    Name,
    Length,
    Device,
    /// XKB の `BadKeyboard`。
    Keyboard,
}

impl Code {
    pub(super) const fn number(self) -> u8 {
        match self {
            Code::Request => 1,
            Code::Keyboard => 137,
            Code::Value => 2,
            Code::Window => 3,
            Code::Pixmap => 4,
            Code::Atom => 5,
            Code::Cursor => 6,
            Code::Font => 7,
            Code::Match => 8,
            Code::Drawable => 9,
            Code::Access => 10,
            Code::Alloc => 11,
            Code::Colormap => 12,
            Code::GContext => 13,
            Code::IdChoice => 14,
            Code::Name => 15,
            Code::Length => 16,
            // 拡張の誤りは、QueryExtension の答える始めの番号から。XInput の `BadDevice`。
            Code::Device => 129,
        }
    }
}

/// 要求を実行できない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fail {
    /// 誤りを返して次の要求へ進む。値は誤りの欄に書く数。
    Error(Code, u32),
    /// 扱わない。
    Unsupported(Unsupported),
}

impl From<Short> for Fail {
    fn from(Short: Short) -> Fail {
        Fail::Error(Code::Length, 0)
    }
}
