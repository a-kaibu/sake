//! 大きさの決まった要素の動く配列 FDSA の、構造体と番号の計算。測った決まりは sake-shlwapi の fdsa.rs。

use sake_save::Save;

pub mod calls;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 配列がヒープにある印。
pub const ON_HEAP: u8 = 1;

/// 構造体 FDSA。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Array {
    /// 要素の数。
    pub count: i32,
    /// 配列の番地。
    pub items: u32,
    /// 持てる要素の数。
    pub capacity: i32,
    /// 一杯のときに伸ばす数。
    pub grow: u8,
    /// 要素の大きさ。
    pub size: u8,
    /// 印 ([`ON_HEAP`])。
    pub flags: u8,
    /// 使わない一バイト。
    pub rest: u8,
}

/// 64 ビットの構造体の欄。詰め物 (4 バイト目から) は書き換えないので、欄ごとに分ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WideFields {
    /// 0 バイト目の数。
    pub count: [u8; 4],
    /// 8 バイト目の配列の番地と、16 バイト目の持てる数と四つのバイト。
    pub rest: [u8; 16],
}

/// 64 ビットの 24 バイトの構造体を 32 ビットの 16 バイトの形にする。
///
/// # 契約
/// - 拒む: 上の 32 ビットに値のある配列の番地 (全てのビットが立つ番地を除く) は `None`
/// - 後: [`Array::wide_fields`] の逆。詰め物は読まない @test(the_wide_layout_keeps_every_field)
#[must_use]
pub const fn narrowed(wide: [u8; 24]) -> Option<[u8; 16]> {
    let [c0, c1, c2, c3, _, _, _, _, i0, i1, i2, i3, h0, h1, h2, h3, a0, a1, a2, a3, grow, size, flags, rest] = wide;
    let low = u32::from_le_bytes([i0, i1, i2, i3]);
    let high = u32::from_le_bytes([h0, h1, h2, h3]);
    if high != 0 && (high != u32::MAX || low != u32::MAX) {
        return None;
    }
    Some([c0, c1, c2, c3, i0, i1, i2, i3, a0, a1, a2, a3, grow, size, flags, rest])
}

/// 配列の中の写し (重なってもよい)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shift {
    /// 写す前の番地。
    pub from: u32,
    /// 写した後の番地。
    pub to: u32,
    /// バイトの数。
    pub len: u32,
}

/// InsertItem の働き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Insert {
    /// 入れない (-1)。
    Refused,
    /// 番号 `index` に入れる。`capacity` が今と違えば、先にその数のヒープの配列へ移す。
    At {
        /// 入れる番号。
        index: i32,
        /// 入れた後の持てる数。
        capacity: i32,
    },
}

impl Array {
    /// ゲストの 16 バイトから読む。
    ///
    /// # 契約
    /// - 後: [`Array::bytes`] の逆 @kani(fdsa_round_trip)
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        let [c0, c1, c2, c3, i0, i1, i2, i3, a0, a1, a2, a3, grow, size, flags, rest] = bytes;
        Array {
            count: i32::from_le_bytes([c0, c1, c2, c3]),
            items: u32::from_le_bytes([i0, i1, i2, i3]),
            capacity: i32::from_le_bytes([a0, a1, a2, a3]),
            grow,
            size,
            flags,
            rest,
        }
    }

    /// ゲストの 16 バイト。
    ///
    /// # 契約
    /// - 後: 数・番地・持てる数の小さい端の順の語と、四つのバイト @kani(fdsa_round_trip)
    #[must_use]
    pub const fn bytes(self) -> [u8; 16] {
        let [c0, c1, c2, c3] = self.count.to_le_bytes();
        let [i0, i1, i2, i3] = self.items.to_le_bytes();
        let [a0, a1, a2, a3] = self.capacity.to_le_bytes();
        [c0, c1, c2, c3, i0, i1, i2, i3, a0, a1, a2, a3, self.grow, self.size, self.flags, self.rest]
    }

    /// 64 ビットの構造体に書く欄。
    ///
    /// # 契約
    /// - 後: 配列の番地は 8 バイトで、上の 32 ビットは 0 @test(the_wide_layout_keeps_every_field)
    #[must_use]
    pub const fn wide_fields(self) -> WideFields {
        let [c0, c1, c2, c3, i0, i1, i2, i3, a0, a1, a2, a3, grow, size, flags, rest] = self.bytes();
        WideFields { count: [c0, c1, c2, c3], rest: [i0, i1, i2, i3, 0, 0, 0, 0, a0, a1, a2, a3, grow, size, flags, rest] }
    }

    /// `index` 番目の要素の、配列の初めからの位置 (バイトの数)。
    ///
    /// # 契約
    /// - 拒む: 負の番号と、32 ビットに収まらない位置は `None`
    /// - 後: 番号と大きさの積 @kani(fdsa_inserts)
    #[must_use]
    pub fn offset(self, index: i32) -> Option<u32> {
        u32::try_from(index).ok()?.checked_mul(u32::from(self.size))
    }

    /// 番号 `index` への InsertItem の働き。
    ///
    /// # 契約
    /// - 拒む: 数が負でなくて、持てる数より多いか持てる数があふれる構造体は `None` (測っていない)
    /// - 後: 負の番号と、伸ばす数が 0 の一杯の配列は `Refused`。他は数を越えない番号で、持てる数は一杯なら伸ばす数だけ多い @kani(fdsa_inserts) @test(sake::guests shlmisc::the_default_host_matches_windows)
    #[must_use]
    pub fn insert(self, index: i32) -> Option<Insert> {
        let index = index.min(self.count);
        if index < 0 {
            return Some(Insert::Refused);
        }
        if self.count > self.capacity {
            return None;
        }
        if self.count < self.capacity {
            return Some(Insert::At { index, capacity: self.capacity });
        }
        if self.grow == 0 {
            return Some(Insert::Refused);
        }
        let capacity = self.capacity.checked_add(i32::from(self.grow))?;
        Some(Insert::At { index, capacity })
    }

    /// 番号 `index` に要素を入れる前に、後ろを一つずらす写し。
    ///
    /// # 契約
    /// - 拒む: 数より大きいか負の番号と、32 ビットに収まらない位置は `None`
    /// - 後: `index` の要素から終わりの要素までを、一つ後ろへ写す @test(shifts_move_one_item)
    #[must_use]
    pub fn opening(self, index: i32) -> Option<Shift> {
        let place = self.offset(index)?;
        let from = self.items.wrapping_add(place);
        Some(Shift { from, to: from.wrapping_add(u32::from(self.size)), len: self.offset(self.count)?.checked_sub(place)? })
    }

    /// 番号 `index` の要素を消すときに、後ろを一つ詰める写し。
    ///
    /// # 契約
    /// - 拒む: 数の内でない番号と、32 ビットに収まらない位置は `None`
    /// - 後: `index` の次の要素から終わりの要素までを、一つ前へ写す @test(shifts_move_one_item)
    #[must_use]
    pub fn closing(self, index: i32) -> Option<Shift> {
        let place = self.offset(index)?;
        let to = self.items.wrapping_add(place);
        Some(Shift { from: to.wrapping_add(u32::from(self.size)), to, len: self.offset(self.count.checked_sub(1)?)?.checked_sub(place)? })
    }

    /// 番号 `index` の要素を消せるか。
    ///
    /// # 契約
    /// - 後: 0 以上で数より小さい番号なら真 @kani(fdsa_deletes)
    #[must_use]
    pub const fn holds(self, index: i32) -> bool {
        index >= 0 && index < self.count
    }
}

/// Initialize の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    /// 要素の大きさ。
    pub size: i32,
    /// 伸ばす数。
    pub grow: i32,
    /// 初めの配列の番地。
    pub items: u32,
    /// 初めの配列の数。
    pub count: i32,
}

/// Initialize の書く構造体と、初めの配列の 0 で埋めるバイトの数。
///
/// # 契約
/// - 拒む: 伸ばす数で割り切れない `count` は `None` (FALSE)
/// - 後: 数 0 で `items` の構造体と、大きさと数の積 (負と、32 ビットに収まらない積は `Err`) @kani(fdsa_starts) @test(sake::guests shlmisc::the_default_host_matches_windows)
#[must_use]
pub fn started(Start { size, grow, items, count }: Start) -> Option<(Array, Option<u32>)> {
    let grow = grow.max(1);
    if count.checked_rem(grow) != Some(0) {
        return None;
    }
    let [grow, ..] = grow.to_le_bytes();
    let [low, ..] = size.to_le_bytes();
    let array = Array { count: 0, items, capacity: count, grow, size: low, flags: 0, rest: 0 };
    let zeroed = if items == 0 { Some(0) } else { size.checked_mul(count).and_then(|bytes| u32::try_from(bytes).ok()) };
    Some((array, zeroed))
}
