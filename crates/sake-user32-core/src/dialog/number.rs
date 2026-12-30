//! ダイアログの項目の数の読み書き (GetDlgItemInt・SetDlgItemInt)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 文字 `text` (終わりの 0 まで) を GetDlgItemInt が読んだ値と、読み切れた印。
///
/// 先の空白 (タブは含まない) を飛ばし、`signed` なら続く
/// '-' の一つごとに符号を反転して ('+' は数字でない字)、数字でない字で止まる。止まった先に字があれば、そこまでの値で印は偽。数字が
/// 無ければ (0, 偽)。`signed` なら絶対値は 2147483647 まで、そうでなければ 4294967295 までで、超えれば (0, 偽)。ただし
/// -2147483648 は (0x80000000, 偽) (Windows 実機 guest/dlgitem.golden)。
///
/// # 契約
/// - 後: 値の 32 ビット (負の数は 2 の補数) と、文字の全てが数だったか @kani(user_dialog_item_number) @test(a_written_number_reads_back) @test(sake::guests dlgitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[u8], bool) -> (u32, bool))]
#[must_use]
pub fn number(text: &[u8], signed: bool) -> (u32, bool) {
    const FAILED: (u32, bool) = (0, false);
    let mut rest = text;
    // 切れ端の並びの型は Flux が受けないので、先頭を split_first で分ける。
    while let Some((b' ', tail)) = rest.split_first() {
        rest = tail;
    }
    let mut negative = false;
    while signed && let Some((b'-', tail)) = rest.split_first() {
        negative = !negative;
        rest = tail;
    }
    let mut value = 0_u32;
    let mut digits = false;
    while let Some((digit @ b'0'..=b'9', tail)) = rest.split_first() {
        let Some(next) = value.checked_mul(10).and_then(|tens| tens.checked_add(u32::from(digit.saturating_sub(b'0')))) else { return FAILED };
        value = next;
        digits = true;
        rest = tail;
    }
    let whole = digits && matches!(rest.first(), None | Some(0));
    if signed && value > i32::MAX.unsigned_abs() {
        return if negative && value == i32::MIN.unsigned_abs() { (value, false) } else { FAILED };
    }
    (if negative { value.wrapping_neg() } else { value }, whole)
}

/// SetDlgItemInt が項目へ書く数の、'-' を付けるかと数字の値。符号付きの -2147483648 は "-0" (Windows 実機 guest/dlgitem.golden)。
///
/// # 契約
/// - 後: '-' の印と、続けて 10 進で書く値 @kani(user_dialog_item_spelling) @test(a_written_number_reads_back) @test(sake::guests dlgitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32, bool) -> (bool, u32))]
#[must_use]
pub const fn spelled(value: u32, signed: bool) -> (bool, u32) {
    let negative = signed && value.cast_signed() < 0;
    let digits = if value.cast_signed() == i32::MIN && signed {
        0
    } else if negative {
        value.wrapping_neg()
    } else {
        value
    };
    (negative, digits)
}
