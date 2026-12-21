//! レジストリの関数の答えの決め方 (ゲストのメモリやキーの木に触らない部分)。

use super::{HKEY_LOCAL_MACHINE, NO_MORE_ITEMS, PREDEFINED_FIRST};

/// KEY_WOW64_64KEY
pub(super) const KEY_WOW64_64KEY: u32 = 0x100;
/// KEY_WOW64_32KEY
pub(super) const KEY_WOW64_32KEY: u32 = 0x200;

/// 開くキーの見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum View {
    /// 渡したキーのまま (32 ビットのプロセスの既定の見え方)。
    Own,
    /// 64 ビットの見え方の HKEY_LOCAL_MACHINE。
    Machine64,
    /// 両方の印は選べない (ERROR_INVALID_PARAMETER)。
    Both,
}

/// `access` の選ぶ、キー `key` の見え方。
///
/// # 契約
/// - 拒む: HKEY_LOCAL_MACHINE 以外のキーへの印なら `None` (Windows で測っていない)
/// - 後: 印が無いか KEY_WOW64_32KEY なら渡したキーのまま、KEY_WOW64_64KEY なら 64 ビットの見え方、両方なら選べない @kani(registry_open_answers) @test(sake::guests wincurver::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<View>)]
pub(super) const fn view_of(key: u32, access: u32) -> Option<View> {
    let wide = access & KEY_WOW64_64KEY != 0;
    let narrow = access & KEY_WOW64_32KEY != 0;
    match (wide, narrow) {
        (false, false) => Some(View::Own),
        _ if key != HKEY_LOCAL_MACHINE => None,
        (true, true) => Some(View::Both),
        (true, false) => Some(View::Machine64),
        (false, true) => Some(View::Own),
    }
}

/// RegOpenKeyA の空か NULL の名前で、`*result` に書くハンドル。
///
/// # 契約
/// - 拒む: 予め決まったキー (0x80000000 以上) でなければ `None` (開いたキーの空の名前は Windows で測っていない)
/// - 後: 予め決まったキーそのもの (guest/regopen.golden の open.null_name・open.empty_name・open.user_null) @kani(registry_open_answers)
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<u32>)]
pub(super) const fn empty_name_handle(key: u32) -> Option<u32> {
    if key >= PREDEFINED_FIRST { Some(key) } else { None }
}

/// RegEnumValueA の、値を書かずに決まる答え (値の数 `values`、番号 `index`、並びを測ったキーか `ordered`)。
///
/// # 契約
/// - 後: 値が無いか、並びを測ったキーで番号が値の数以上なら ERROR_NO_MORE_ITEMS (guest/regopen.golden の d3d.values_end・guest/wincurver.golden の最後の enum)。並びを測っていないキーに値があれば `Some(None)`。書く値があれば `None` @kani(registry_open_answers)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, bool) -> Option<Option<u32>>)]
pub(super) const fn value_listing(values: u32, index: u32, ordered: bool) -> Option<Option<u32>> {
    if values == 0 {
        Some(Some(NO_MORE_ITEMS))
    } else if !ordered {
        Some(None)
    } else if index >= values {
        Some(Some(NO_MORE_ITEMS))
    } else {
        None
    }
}
