//! 行の置き場の大きさの受け方と、作り方の option。

use sake_image::Size;

use super::refusal::Refusal;

#[cfg(test)]
mod tests;

/// 4 の倍数へ切り上げた行の幅。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `ValueOverflow` @kani(wic_buffers_hold_the_rows)
/// - 後: `row` 以上の最小の 4 の倍数 @kani(wic_buffers_hold_the_rows)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
pub fn aligned(row: u64) -> Result<u32, Refusal> {
    row.checked_next_multiple_of(4).and_then(|stride| u32::try_from(stride).ok()).ok_or(Refusal::ValueOverflow)
}

/// 行の幅が一行のバイト数に足りるか。
///
/// # 契約
/// - 拒む: 足りなければ `InvalidArgument`
/// - 後: 隣の行と重ならない @kani(wic_buffers_hold_the_rows)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
pub const fn wide_enough(row: u64, stride: u32) -> Result<(), Refusal> {
    let [a, b, c, d] = stride.to_le_bytes();
    if u64::from_le_bytes([a, b, c, d, 0, 0, 0, 0]) < row { Err(Refusal::InvalidArgument) } else { Ok(()) }
}

/// 置き場に一定の幅で並べる行。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lines {
    /// 一行のバイト数。
    pub row: u64,
    /// 行の間隔 (バイト)。
    pub stride: u32,
    /// 行の数。
    pub height: u32,
}

impl Lines {
    /// 占めるバイト数 (最後の行は一行のバイト数だけ)。
    ///
    /// # 契約
    /// - 後: 行が無ければ 0 @kani(wic_buffers_hold_the_rows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[must_use]
    pub fn span(self) -> u64 {
        match self.height.checked_sub(1) {
            None => 0,
            Some(before) => u64::from(self.stride).wrapping_mul(u64::from(before)).saturating_add(self.row),
        }
    }

    /// `size` バイトの置き場に全ての行が入るか。
    ///
    /// # 契約
    /// - 拒む: 入らなければ `InsufficientBuffer`
    /// - 後: 全ての行の終わりが `size` までにある @kani(wic_buffers_hold_the_rows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (拒む)
    pub fn long_enough(self, size: u32) -> Result<(), Refusal> {
        if u64::from(size) < self.span() { Err(Refusal::InsufficientBuffer) } else { Ok(()) }
    }
}

/// 大きさの変換の、源の形式 (1 画素 `bits` ビット) で数えた絵の大きさが 32 ビットの計算に収まるか。
///
/// # 契約
/// - 拒む: 一行のビット数に 7 を足して 0x7fffffff を超えるか、4 の倍数の行の幅と高さの積が 0xffffffff を超えれば `ValueOverflow` @kani(wic_scaled_sizes)
/// - 後: 積は 32 ビットに収まる @kani(wic_scaled_sizes) @test(sake::guests wicscaler::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (拒む)
pub fn scaled(bits: u8, size: Size) -> Result<(), Refusal> {
    let row = u64::from(size.width).wrapping_mul(u64::from(bits)).wrapping_add(7);
    if row > 0x7FFF_FFFF {
        return Err(Refusal::ValueOverflow);
    }
    let stride = aligned(row.wrapping_shr(3))?;
    if u64::from(stride).wrapping_mul(u64::from(size.height)) > 0xFFFF_FFFF { Err(Refusal::ValueOverflow) } else { Ok(()) }
}

/// CreateBitmap の option (WICBitmapCreateCacheOption)。上の 4 ビットは見ない。
///
/// # 契約
/// - 拒む: 0 (WICBitmapNoCache) は `InvalidArgument`、3 以上は `OutOfMemory` @kani(wic_cache_options)
/// - 後: 1 (使うときに置く) は偽、2 (今置く) は真 @kani(wic_cache_options)
///
/// 篩型で絞らない: 語はどの値でも (拒む)
pub const fn cached(option: u32) -> Result<bool, Refusal> {
    match option & 0x0FFF_FFFF {
        0 => Err(Refusal::InvalidArgument),
        1 => Ok(false),
        2 => Ok(true),
        _ => Err(Refusal::OutOfMemory),
    }
}
