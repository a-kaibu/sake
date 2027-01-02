//! 呼び出しの渡す地域が、どの重みで並べるか (guest/lcorder.golden と、全ての地域のキーを不変の地域・日本語の地域と
//! 比べた記録 docs/measured/kernel32.md)。

use crate::codepage::{CodePage, ansi, wide};

/// BMP の全ての一文字のキーと英字の組のキーが不変の地域と同じと測った地域。
const INVARIANT: [u32; 131] = [
    0x0007, 0x0009, 0x007f, 0x0401, 0x0403, 0x0407, 0x0408, 0x0409, 0x040d, 0x0410, 0x0413, 0x0416,
    0x041e, 0x0421, 0x0423, 0x042b, 0x042d, 0x0430, 0x0431, 0x0432, 0x0433, 0x0434, 0x0435, 0x0436,
    0x0437, 0x0438, 0x0439, 0x043d, 0x043e, 0x0441, 0x0443, 0x0445, 0x0446, 0x0447, 0x0448, 0x0449,
    0x044a, 0x044b, 0x044c, 0x044d, 0x044e, 0x044f, 0x0451, 0x0453, 0x0454, 0x0455, 0x0456, 0x0457,
    0x0458, 0x045b, 0x045c, 0x045d, 0x045e, 0x0461, 0x0464, 0x0466, 0x0467, 0x0468, 0x0469, 0x046a,
    0x046b, 0x046c, 0x046e, 0x0470, 0x0471, 0x0472, 0x0474, 0x0476, 0x0477, 0x0478, 0x0479, 0x0483,
    0x0484, 0x0487, 0x0491, 0x0492, 0x0801, 0x0803, 0x0807, 0x0809, 0x0810, 0x0813, 0x0816, 0x082e,
    0x0832, 0x083c, 0x083e, 0x0845, 0x0849, 0x085d, 0x0860, 0x0861, 0x0867, 0x086b, 0x0c01, 0x0c07,
    0x0c09, 0x0c51, 0x0c6b, 0x1001, 0x1007, 0x1009, 0x1401, 0x1407, 0x1409, 0x1801, 0x1809, 0x1c01,
    0x1c09, 0x2001, 0x2009, 0x2401, 0x2409, 0x2801, 0x2809, 0x2c01, 0x2c09, 0x3001, 0x3009, 0x3401,
    0x3409, 0x3801, 0x3809, 0x3c01, 0x3c09, 0x4001, 0x4009, 0x4409, 0x4809, 0x4c09, 0x1007f,
];

/// ASCII の字と英字の組のキーは不変の地域と同じで、他の字に違いのある地域。
const ASCII_INVARIANT: [u32; 106] = [
    0x0004, 0x000a, 0x000c, 0x0019, 0x0402, 0x0404, 0x040b, 0x040c, 0x040f, 0x0415, 0x0417, 0x0418,
    0x0419, 0x041d, 0x041f, 0x0420, 0x0422, 0x0424, 0x0428, 0x0429, 0x042f, 0x043b, 0x043f, 0x0440,
    0x0444, 0x0450, 0x0459, 0x045a, 0x0463, 0x0465, 0x046d, 0x0473, 0x0482, 0x0485, 0x0486, 0x0488,
    0x048c, 0x0804, 0x080a, 0x080c, 0x0818, 0x0819, 0x081d, 0x0820, 0x083b, 0x0843, 0x0846, 0x0850,
    0x0859, 0x0873, 0x0c04, 0x0c0a, 0x0c0c, 0x0c3b, 0x0c50, 0x1004, 0x100a, 0x100c, 0x103b, 0x1404,
    0x140a, 0x140c, 0x143b, 0x180a, 0x180c, 0x183b, 0x1c0a, 0x1c0c, 0x1c3b, 0x200a, 0x200c, 0x203b,
    0x240a, 0x240c, 0x243b, 0x280a, 0x280c, 0x2c0a, 0x2c0c, 0x300a, 0x300c, 0x340a, 0x340c, 0x380a,
    0x380c, 0x3c0a, 0x3c0c, 0x400a, 0x440a, 0x480a, 0x4c0a, 0x500a, 0x540a, 0x580a, 0x5c0a,
    0x10407, 0x10437, 0x20804, 0x21004, 0x21404, 0x30404, 0x40404, 0x40c04, 0x41404, 0x50804,
    0x51004,
];

/// 利用者とシステムの既定の地域を指す番号 (0・利用者・システム・利用者の既定の独自の地域・指定の無い独自の地域)。
const DEFAULTS: [u32; 5] = [0, 0x400, 0x800, 0xC00, 0x1000];
/// 日本語の並び (中立の日本語と日本語 (日本))。
const JAPANESE: [u32; 2] = [0x0011, 0x0411];
/// `ERROR_INVALID_PARAMETER` と測った番号。
const INVALID: [u32; 3] = [0x7777, 0xFFFF, 0x0001_0411];

/// 地域の並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Collator {
    /// 既定の地域 (機械のコードページの重み)。
    Default,
    /// 日本語の重み。
    Japanese,
    /// 不変の地域と同じ並び。
    Invariant,
    /// ASCII の字だけが不変の地域と同じ並び。
    AsciiInvariant,
    /// 無い地域。
    Invalid,
}

impl Collator {
    /// 地域の番号の並べ方。並べ方を測っていない地域は `None`。
    ///
    /// # 契約
    /// - 後: 測った表の地域だけが並べ方を持つ @test(every_listed_locale_has_one_collator)
    pub(super) fn of(lcid: u32) -> Option<Self> {
        let listed = |table: &[u32]| table.contains(&lcid);
        if listed(&DEFAULTS) {
            Some(Self::Default)
        } else if listed(&JAPANESE) {
            Some(Self::Japanese)
        } else if listed(&INVARIANT) {
            Some(Self::Invariant)
        } else if listed(&ASCII_INVARIANT) {
            Some(Self::AsciiInvariant)
        } else if listed(&INVALID) {
            Some(Self::Invalid)
        } else {
            None
        }
    }

    /// UTF-16 の二つの列を並べるコードページ。この地域での順を測っていない字があれば `None`。
    ///
    /// # 契約
    /// - 後: 同じ列と ASCII の列はいつも決まる @test(ascii_is_ordered_in_every_collator)
    pub(super) fn wide(self, first: &[u16], second: &[u16], system: CodePage) -> Option<CodePage> {
        let every = |test: fn(u16) -> bool| first.iter().chain(second).all(|unit| test(*unit));
        let western = |units: &[u16]| ansi(units, CodePage::Western).is_some_and(|bytes| wide(&bytes, CodePage::Western).as_deref() == Some(units));
        match self {
            // 既定の地域は、コードページが 1252 の機械 (英語 (米国)) では不変の地域と同じ並び。
            Self::Default if system == CodePage::Japanese => Some(system),
            Self::Japanese => Some(CodePage::Japanese),
            Self::Default | Self::Invariant if western(first) && western(second) => Some(CodePage::Western),
            // 仮名と記号は、不変の地域でも日本語の地域と同じキーになる (漢字と U+2015 と円記号は違う)。
            Self::Default | Self::Invariant if every(|unit| unit < 0x3190 && unit != 0x2015 && unit != 0x5C) => Some(CodePage::Japanese),
            Self::AsciiInvariant if first == second || every(|unit| unit < 0x80) => Some(CodePage::Western),
            Self::Default | Self::Invariant | Self::AsciiInvariant | Self::Invalid => None,
        }
    }

    /// ANSI の二つの列を並べるコードページ。既定と日本語の他の地域は、その地域のコードページによらない ASCII の列だけ。
    ///
    /// # 契約
    /// - 後: ASCII の列はいつも決まる @test(ascii_is_ordered_in_every_collator)
    pub(super) fn narrow(self, first: &[u8], second: &[u8], system: CodePage) -> Option<CodePage> {
        match self {
            Self::Default => Some(system),
            Self::Japanese => Some(CodePage::Japanese),
            Self::Invariant | Self::AsciiInvariant
                if first.iter().chain(second).all(u8::is_ascii) =>
            {
                Some(CodePage::Western)
            }
            Self::Invariant | Self::AsciiInvariant | Self::Invalid => None,
        }
    }
}
