//! 渡すポインタと印の番号、長さの数え方。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 最初に渡すポインタの番号 (GDI+ のポインタは 8 の倍数)。
const FIRST_HANDLE: u32 = 0x0200_0000;
/// ポインタの番号の間隔。
const STRIDE: u32 = 8;
/// 最初に渡す起動の印。
pub const FIRST_TOKEN: u32 = 0x0001_0001;

/// `made` 個の物を渡した後で、次に渡すポインタ。
///
/// # 契約
/// - 拒む: 番号が 32 ビットを超えれば `None`
/// - 後: 0 でない 8 の倍数で、`made` ごとに違う @kani(gdiplus_matrix_handles_differ)
#[must_use]
pub const fn next_handle(made: u32) -> Option<u32> {
    match made.checked_mul(STRIDE) {
        Some(offset) => FIRST_HANDLE.checked_add(offset),
        None => None,
    }
}

/// `made` 個の印を渡した後で、次に渡す印。
///
/// # 契約
/// - 拒む: 番号が 32 ビットを超えれば `None`
/// - 後: [`FIRST_TOKEN`] に `made` を足した番号で、0 にならず、`made` ごとに違う @kani(gdiplus_tokens_differ)
#[must_use]
pub const fn next_token(made: u32) -> Option<u32> {
    FIRST_TOKEN.checked_add(made)
}

/// 渡した書体の族の数と、機械の族の数。
#[derive(Clone, Copy, Debug)]
pub struct Families {
    /// 渡した書体の族の数。
    pub given: usize,
    /// 機械の族の数。
    pub machine: usize,
}

impl Families {
    /// 合わせた数。
    #[must_use]
    pub const fn total(self) -> usize {
        self.given.saturating_add(self.machine)
    }
}

/// `units` 個の UTF-16 の単位の文章のバイトの数。負の数は 0 個。
#[must_use]
pub fn utf16_bytes(units: i32) -> u32 {
    units.max(0).cast_unsigned().saturating_mul(2)
}
