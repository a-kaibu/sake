//! 文字を一つ進む・戻る計算 (CharNext*・CharPrev*)。測った規則は `sake-user32` の `charstep` にある。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// `byte` が範囲 `leads` の先頭のバイトか。
///
/// # 契約
/// - 後: どれかの範囲に入れば真 @kani(user_char_prev_offset)
#[must_use]
pub fn is_lead(leads: &[(u8, u8)], byte: u8) -> bool {
    for &(start, end) in leads {
        if start <= byte && byte <= end {
            return true;
        }
    }
    false
}

/// 今の番地とその次の 1 バイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 今の番地のバイト。
    pub first: u8,
    /// 次の番地のバイト。
    pub second: u8,
}

/// CharNextA が進むバイト数。
///
/// # 契約
/// - 後: 終わりの 0 なら 0、先頭のバイト (`lead`) と 0 でない次のバイトなら 2、他は 1 @test(the_next_character_is_one_or_two_bytes)
#[must_use]
pub const fn next_width(Pair { first, second }: Pair, lead: bool) -> u32 {
    match (first, lead, second) {
        (0, _, _) => 0,
        (_, true, 1..) => 2,
        (_, true, 0) | (_, false, _) => 1,
    }
}

/// 今の 2 つ前から初めへ向かって先頭のバイトが `leads` 個続くときの、前の文字のバイトの数。
///
/// # 契約
/// - 後: 奇数なら 2、偶数なら 1 @kani(user_char_prev_offset)
#[must_use]
pub const fn prev_width(leads: u32) -> u32 {
    (leads & 1).wrapping_add(1)
}

/// 今の前の単位の数と、そのうち今の直前に続く印の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marked {
    /// 初めから今までの単位の数。
    pub len: u32,
    /// 直前に続く印の単位の数。
    pub marks: u32,
}

/// 初めから `len` 単位の今の前に印が `marks` 個続くときに、CharPrevW が戻る単位の数。
///
/// # 契約
/// - 後: 初めまで全て印なら 1、他は印と字の数 @kani(user_char_prev_units)
#[must_use]
pub const fn prev_units(Marked { len, marks }: Marked) -> u32 {
    if marks >= len { 1 } else { marks.wrapping_add(1) }
}

/// ゲストの文字の並びの中の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor(pub u32);

impl Cursor {
    /// `bytes` バイト先の番地 (32 ビットで回る)。
    #[must_use]
    pub const fn forward(self, bytes: u32) -> Cursor {
        Cursor(self.0.wrapping_add(bytes))
    }

    /// `bytes` バイト前の番地 (32 ビットで回る)。
    #[must_use]
    pub const fn back(self, bytes: u32) -> Cursor {
        Cursor(self.0.wrapping_sub(bytes))
    }

    /// `units` 単位 (2 バイトずつ) 前の番地 (32 ビットで回る)。
    ///
    /// # 契約
    /// - 後: 2 × `units` バイト前 @test(the_cursor_moves_by_bytes_and_units)
    #[must_use]
    pub const fn back_units(self, units: u32) -> Cursor {
        self.back(units.wrapping_mul(2))
    }

    /// `start` からここまでのバイトの数 (32 ビットで回る)。
    #[must_use]
    pub const fn since(self, start: Cursor) -> u32 {
        self.0.wrapping_sub(start.0)
    }
}
