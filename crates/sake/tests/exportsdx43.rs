//! 再頒布の d3dx9_43.dll の export の名前 (guest/exportsdx43.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSDX43_GOLDEN;

/// golden は d3dx9_43.dll の一つの DLL の行だけを持ち、その names= の数 (329) だけ、重なりの無い名前の行が続く。
#[test]
fn only_d3dx9_43_is_listed_with_its_declared_names() -> Result<(), String> {
    sake_testkit::exports::lists_one_dll("exportsdx43", EXPORTSDX43_GOLDEN, "d3dx9_43.dll", (329, 329))
}
