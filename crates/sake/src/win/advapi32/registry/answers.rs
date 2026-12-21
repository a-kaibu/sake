//! レジストリの関数の答えの決め方 (ゲストのメモリやキーの木に触らない部分)。

use super::{NO_MORE_ITEMS, PREDEFINED_FIRST};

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

/// RegEnumValueA の答え (値の数 `values` のキー)。
///
/// # 契約
/// - 拒む: 値があれば `None` (値の並びを Windows で測っていない)
/// - 後: 値が無ければ ERROR_NO_MORE_ITEMS (guest/regopen.golden の d3d.values_end) @kani(registry_open_answers)
///
/// 篩型で絞らない: 数はどの値でも (0 と比べるだけ)
#[flux_rs::spec(fn(usize) -> Option<u32>)]
pub(super) const fn value_listing(values: usize) -> Option<u32> {
    if values == 0 { Some(NO_MORE_ITEMS) } else { None }
}
