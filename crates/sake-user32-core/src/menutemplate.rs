//! メニューの雛形の項目の語と、雛形を読む位置の計算。

#[cfg(test)]
mod tests;

/// 古い形の項目の印: サブメニュー (MF_POPUP)。
const MF_POPUP: u32 = 0x0010;
/// 項目の印: その段の最後の項目 (MF_END)。
const MF_END: u32 = 0x0080;
/// 拡張の形の項目の印: サブメニュー。
const HAS_SUBMENU: u32 = 0x0001;
/// ビットマップの種類。
const MFT_BITMAP: u32 = 0x0004;
/// 右寄せの種類。
const MFT_RIGHTJUSTIFY: u32 = 0x4000;

/// 古い形の旗のうち、種類と状態として読むビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Masks {
    /// 種類のビット。
    pub kinds: u32,
    /// 状態のビット。
    pub states: u32,
}

/// 項目の印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marks {
    /// サブメニューの項目か。
    pub popup: bool,
    /// 段の最後の項目か。
    pub last: bool,
}

/// 古い形の項目の旗を分けたもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Old {
    /// 種類のビット。
    pub kind: u32,
    /// 状態のビット。
    pub state: u32,
    /// 印。
    pub marks: Marks,
}

/// 古い形の項目の旗 `flags` を分ける。
///
/// # 契約
/// - 拒む: 種類・状態・MF_POPUP・MF_END の他のビットは `None`
/// - 後: 旗の種類・状態・印 @test(item_words_split_into_their_bits)
#[must_use]
pub const fn old(flags: u32, Masks { kinds, states }: Masks) -> Option<Old> {
    if flags & !(kinds | states | MF_POPUP | MF_END) != 0 {
        return None;
    }
    Some(Old { kind: flags & kinds, state: flags & states, marks: Marks { popup: flags & MF_POPUP != 0, last: flags & MF_END != 0 } })
}

/// 拡張の形の項目の印の語 `info`。
///
/// # 契約
/// - 拒む: サブメニューと MF_END の他のビットは `None`
/// - 後: 印 @test(item_words_split_into_their_bits)
#[must_use]
pub const fn extended(info: u32) -> Option<Marks> {
    if info & !(HAS_SUBMENU | MF_END) != 0 {
        return None;
    }
    Some(Marks { popup: info & HAS_SUBMENU != 0, last: info & MF_END != 0 })
}

/// 雛形の種類のビット `kind` の、ビットマップの種類のビットを右寄せと読んだもの。
///
/// # 契約
/// - 後: ビットマップのビットがあれば右寄せに置き換え、他は変えない @test(item_words_split_into_their_bits)
#[must_use]
pub const fn justified(kind: u32) -> u32 {
    let right = if kind & MFT_BITMAP == 0 { 0 } else { MFT_RIGHTJUSTIFY };
    kind & !MFT_BITMAP | right
}

/// 次の 4 バイトの境。
///
/// # 契約
/// - 後: `at` 以上の 4 の倍数で、4 以上は進まない (端では下の倍数) @test(reading_positions_advance)
#[must_use]
pub const fn aligned(at: usize) -> usize {
    at.saturating_add(3) & !3
}

/// 版の後の、読み飛ばすバイトの先。
///
/// # 契約
/// - 後: `at` に `skip` を足したもの (端で止まる) @test(reading_positions_advance)
#[must_use]
pub fn skipped(at: usize, skip: u16) -> usize {
    at.saturating_add(usize::from(skip))
}
