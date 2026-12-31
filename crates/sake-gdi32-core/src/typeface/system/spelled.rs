//! A の関数の文字の番号の読み方。

use super::*;

/// GetGlyphOutlineA の文字の引数を、文字集合のコードページのバイトの列として読んだもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spelled {
    /// 1 バイトの字。
    One(u8),
    /// 2 バイトの字 (後のバイトは 0 でない)。
    Pair([u8; 2]),
    /// 先のバイトだけで、後のバイトが 0。
    Cut,
}

impl Spelled {
    /// 文字の引数 `ch` を文字集合 `charset` (ANSI_CHARSET か SHIFTJIS_CHARSET、[`charset`]) で読む。
    ///
    /// Windows 実機 (808、guest/glyphchar.ja-golden): 上の 16 ビットは見ない。SHIFTJIS_CHARSET で、上のバイトが 932 の先のバイトなら
    /// 2 バイトの字で、他は上のバイトも見ない (char を符号付きのまま広げた 0xFFBA は 0xBA と同じ)。
    ///
    /// # 契約
    /// - 後: 上の読み方 @kani(gdi_system_spelled) @test(sake::guests japan::glyphchar::the_japanese_host_matches_windows)
    #[must_use]
    pub const fn of(ch: u32, charset: u8) -> Spelled {
        let [low, high, _, _] = ch.to_le_bytes();
        match (charset, high, low) {
            (SHIFTJIS_CHARSET, high, 0) if is_lead(high) => Spelled::Cut,
            (SHIFTJIS_CHARSET, high, low) if is_lead(high) => Spelled::Pair([high, low]),
            (_, _, low) => Spelled::One(low),
        }
    }

    /// 文字集合 `charset` での符号位置。
    ///
    /// # 契約
    /// - 拒む: 後のバイトの無い字は文字にならないので `None`
    /// - 後: SHIFTJIS_CHARSET は 932、他は 1252 で読んだ字 (932 に無い並びと先のバイトだけの字は U+30FB) @test(sake::guests japan::glyphchar::the_japanese_host_matches_windows)
    pub fn code(self, charset: u8) -> Option<u32> {
        let units = match (self, charset) {
            (Spelled::Cut, _) => return None,
            (Spelled::One(byte), SHIFTJIS_CHARSET) => drawn_japanese(&[byte]),
            (Spelled::Pair(pair), _) => drawn_japanese(&pair),
            (Spelled::One(byte), _) => return Some(u32::from(western_unit(byte))),
        };
        units?.first().copied().map(u32::from)
    }
}
