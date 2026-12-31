//! メモリの上の流れ (SHCreateMemStream) の、位置と長さの計算。

pub mod calls;
mod face;
pub mod held;
pub mod life;
pub mod resize;
pub mod streams;
pub mod want;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// STG_E_INVALIDFUNCTION。
pub const STG_E_INVALIDFUNCTION: u32 = 0x8003_0001;
/// STG_E_INVALIDPARAMETER。
pub const STG_E_INVALIDPARAMETER: u32 = 0x8003_0057;
/// STREAM_SEEK_SET・STREAM_SEEK_CUR・STREAM_SEEK_END。
const SEEK_SET: u32 = 0;
const SEEK_CUR: u32 = 1;
const SEEK_END: u32 = 2;
/// 初めに取る容量。
pub const FIRST_CAPACITY: u32 = 64;

/// 流れの位置と長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    /// 位置。
    pub position: u32,
    /// 中身の長さ。
    pub length: u32,
}

/// Seek の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seek {
    /// 符号付きの移動の下の 32 ビット。
    pub by: u32,
    /// 起点。
    pub origin: u32,
}

/// CopyTo の 64 ビットの数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 下の 32 ビット。
    pub count: u32,
    /// 上の 32 ビット。
    pub above: u32,
}

/// 伸ばす前の容量と、要る長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grown {
    /// 今の容量。
    pub capacity: u32,
    /// 要る長さ。
    pub length: u32,
}

/// 長さを入れるために取るブロックの大きさ。
///
/// # 契約
/// - 拒む: 今の容量に入れば `None` (取り替えない)
/// - 後: 今の容量の 2 倍と要る長さの大きい方 @test(a_block_doubles_until_it_fits)
#[must_use]
pub fn grown(Grown { capacity, length }: Grown) -> Option<u32> {
    (length > capacity).then(|| capacity.saturating_mul(2).max(length))
}

impl Cursor {
    /// 起点から動いた先。
    ///
    /// # 契約
    /// - 拒む: 知らない起点は STG_E_INVALIDPARAMETER、0 から 0x7FFFFFFF の外は STG_E_INVALIDFUNCTION
    /// - 後: 起点に符号付きの移動を足した位置 @kani(mem_stream_seek)
    pub const fn sought(self, Seek { by, origin }: Seek) -> Result<u32, u32> {
        let start = match origin {
            SEEK_SET => 0,
            SEEK_CUR => self.position,
            SEEK_END => self.length,
            _ => return Err(STG_E_INVALIDPARAMETER),
        };
        match start.checked_add_signed(by.cast_signed()) {
            Some(to) if to <= i32::MAX.cast_unsigned() => Ok(to),
            Some(_) | None => Err(STG_E_INVALIDFUNCTION),
        }
    }

    /// `count` バイトを頼んで読める数。
    ///
    /// # 契約
    /// - 後: 頼んだ数と残りの小さい方 (位置が長さを越えていれば 0) @kani(mem_stream_spans)
    #[must_use]
    pub const fn readable(self, count: u32) -> u32 {
        let left = self.length.saturating_sub(self.position);
        if count < left { count } else { left }
    }

    /// `count` バイトを頼んで読んだ後。
    ///
    /// # 契約
    /// - 後: 位置が [`Cursor::readable`] だけ進み、長さは変わらない @kani(mem_stream_spans)
    #[must_use]
    pub const fn read(self, count: u32) -> Cursor {
        Cursor { position: self.position.saturating_add(self.readable(count)), length: self.length }
    }

    /// 64 ビットの数を頼んで写せる数。
    ///
    /// # 契約
    /// - 拒む: 位置が長さを越えていて頼んだ数が 0 でなければ `None` (実機は中身の後ろの、別のデータを写す)
    /// - 後: 頼んだ数と残りの小さい方 @kani(mem_stream_copies)
    #[must_use]
    pub const fn copyable(self, Asked { count, above }: Asked) -> Option<u32> {
        let asked = if above == 0 { count } else { u32::MAX };
        if asked != 0 && self.position > self.length { None } else { Some(self.readable(asked)) }
    }

    /// `count` バイトを書いた後。
    ///
    /// # 契約
    /// - 拒む: 書いた終わりが 0x7FFFFFFF を越えれば `None`
    /// - 後: 位置は書いた終わり。長さは、数が 0 ならそのまま、他は元の長さと終わりの大きい方 @kani(mem_stream_spans)
    #[must_use]
    pub const fn written(self, count: u32) -> Option<Cursor> {
        match self.position.checked_add(count) {
            Some(end) if end <= i32::MAX.cast_unsigned() => Some(Cursor { position: end, length: if count == 0 || end < self.length { self.length } else { end } }),
            Some(_) | None => None,
        }
    }

    /// 中身のブロック `block` の、今の位置の番地。
    ///
    /// # 契約
    /// - 後: `block` から位置だけ先 (2^32 で回る) @test(a_stream_is_a_growing_file)
    #[must_use]
    pub const fn place(self, block: u32) -> u32 {
        block.wrapping_add(self.position)
    }
}
