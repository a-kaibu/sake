//! 再頒布の d3dx9_43.dll の export の名前 (guest/exportsdx43.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSDX43_GOLDEN;
use sake_testkit::exports::lists_only;

/// golden は d3dx9_43.dll の一つの DLL の行だけを持ち、その names= の数 (329) だけ、重なりの無い名前の行が続く。
#[test]
fn only_d3dx9_43_is_listed_with_its_declared_names() -> Result<(), String> {
    lists_only("exportsdx43", EXPORTSDX43_GOLDEN, "d3dx9_43.dll functions=0x00000149 names=0x00000149")
}
