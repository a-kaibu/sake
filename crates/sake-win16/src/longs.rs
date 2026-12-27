//! Get/SetWindowLong と Get/SetWindowWord の番号と、ゲートのセグメントの中の入口の位置。
//!
//! 番号は Windows 3.1 の windows.h の GWL_・GWW_。手続きを指す番号の値は、16 ビットの側では far の番地になる。

#[cfg(test)]
mod tests;

/// 番号の指す欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// ウィンドウの手続き (GWL_WNDPROC)。値は手続きの番地。
    Procedure,
    /// モジュールの実体 (GWW_HINSTANCE)。値は実体のハンドル。
    Instance,
    /// 親か持ち主 (GWW_HWNDPARENT)。値はウィンドウのハンドル。
    Parent,
    /// 子の番号 (GWW_ID)。
    Id,
    /// 他 (様式と追加のバイト)。値は両方の幅で同じ。
    Plain,
}

/// 入口の一つが占めるバイト数。
pub const ENTRY_SLOT: u16 = 4;

/// 符号のある 16 ビットの番号 `index` (-4・-6・-8・-12) の指す欄。
///
/// # 契約
/// - 後: -4 は手続き、-6 は実体、-8 は親、-12 は子の番号、他は [`Field::Plain`] @test(the_indexes_name_their_fields)
#[must_use]
pub const fn field(index: u16) -> Field {
    match index {
        0xFFFC => Field::Procedure,
        0xFFFA => Field::Instance,
        0xFFF8 => Field::Parent,
        0xFFF4 => Field::Id,
        _ => Field::Plain,
    }
}

/// `index` 番目の入口のセグメントの中の位置。
///
/// # 契約
/// - 拒む: 位置が 16 ビットに収まらなければ `None`
/// - 後: [`ENTRY_SLOT`] ごとの位置 @test(an_entry_is_found_again_from_its_place)
#[must_use]
pub fn entry_offset(index: usize) -> Option<u16> {
    u16::try_from(index).ok()?.checked_mul(ENTRY_SLOT)
}

/// セグメントの中の位置 `offset` にある入口の番目。
///
/// # 契約
/// - 拒む: 入口の頭でなければ `None`
/// - 後: [`entry_offset`] の逆 @test(an_entry_is_found_again_from_its_place)
#[must_use]
pub fn entry_index(offset: u16) -> Option<usize> {
    if offset.is_multiple_of(ENTRY_SLOT) { offset.checked_div(ENTRY_SLOT).map(usize::from) } else { None }
}
