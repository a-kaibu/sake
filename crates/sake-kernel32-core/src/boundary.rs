//! ゲストから互換層へ出る境界の入口の番地と、ゲストの関数を呼ぶ枠のスタックの計算。

#[cfg(test)]
mod tests;

/// 実行器から互換層へ出る境界の最初のアドレス。
pub const GATE_FIRST: u32 = 0x7FF0_0000;
/// 境界の最後のアドレス。
pub const GATE_LAST: u32 = 0x7FF0_FFFF;
/// 境界の一つの入口の幅。
pub const GATE_SLOT: u32 = 16;

/// 境界の入口の表の `index` 番目のアドレス。
///
/// # 契約
/// - 拒む: 境界の範囲を超えれば `None`
/// - 後: GATE_FIRST から GATE_SLOT ごとに並べた `index` 番目のアドレス @test(a_gate_and_its_index_name_each_other)
///
/// 篩型で絞らない: 番号はどの値でも
#[must_use]
pub fn gate_at(index: usize) -> Option<u32> {
    let offset = u32::try_from(index).ok()?.checked_mul(GATE_SLOT)?;
    GATE_FIRST.checked_add(offset).filter(|addr| *addr <= GATE_LAST)
}

/// 番地 `addr` が入口の先頭なら、その番号。
///
/// # 契約
/// - 拒む: GATE_FIRST より前か、入口の先頭でなければ `None`
/// - 後: [`gate_at`] の逆 (表の外の番号も返す) @test(a_gate_and_its_index_name_each_other)
///
/// 篩型で絞らない: 番地はどの値でも
#[must_use]
pub fn gate_index(addr: u32) -> Option<usize> {
    let offset = addr.checked_sub(GATE_FIRST)?;
    usize::try_from(offset / GATE_SLOT).ok().filter(|_| offset.is_multiple_of(GATE_SLOT))
}

/// 決まった番号の入口のアドレス (互換層が自分で使う入口)。
///
/// # 契約
/// - 後: GATE_FIRST から GATE_SLOT ごとの `index` 番目 (32 ビットで回る) @test(a_gate_and_its_index_name_each_other)
///
/// 篩型で絞らない: 番号はどの値でも
#[must_use]
pub const fn fixed_gate(index: u32) -> u32 {
    GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(index))
}

/// 4 バイトの境へ切り上げた長さ。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: `len` 以上の最も小さい 4 の倍数 @test(a_frame_lies_below_its_top)
///
/// 篩型で絞らない: 長さはどの値でも
#[must_use]
pub fn padded(len: usize) -> Option<u32> {
    u32::try_from(len).ok()?.checked_add(3).map(|len| len & !3)
}

/// スタックの上の番地と、その下に取るバイト数。
#[derive(Clone, Copy, Debug)]
pub struct Below {
    /// 上の番地。
    pub top: u32,
    /// バイト数。
    pub bytes: u32,
}

/// `top` の下に `bytes` を取った番地 (32 ビットで回る)。
///
/// # 契約
/// - 後: `top - bytes` @test(a_frame_lies_below_its_top)
///
/// 篩型で絞らない: 値はどれでも
#[must_use]
pub const fn below(Below { top, bytes }: Below) -> u32 {
    top.wrapping_sub(bytes)
}

/// 中身を置いた後の番地と、積む引数の数。
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    /// 引数の中身の一番下の番地。
    pub top: u32,
    /// 引数の語の数。
    pub words: u32,
}

/// 呼び出しの入口の ESP (戻り先と引数の語を `top` の下に積んだ番地)。
///
/// # 契約
/// - 後: `top - 4 * (words + 1)` (32 ビットで回る) @test(a_frame_lies_below_its_top)
///
/// 篩型で絞らない: 値はどれでも
#[must_use]
pub const fn entry_below(Entry { top, words }: Entry) -> u32 {
    top.wrapping_sub(words.wrapping_add(1).wrapping_mul(4))
}
