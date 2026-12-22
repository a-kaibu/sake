//! 再頒布の d3dx9_35.dll の export の名前 (guest/exportsdx35.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSDX35_GOLDEN;
use sake_testkit::exports::lists_only;

/// golden は d3dx9_35.dll の一つの DLL の行だけを持ち、その names= の数 (334) だけ、重なりの無い名前の行が続く。
#[test]
fn only_d3dx9_35_is_listed_with_its_declared_names() -> Result<(), String> {
    lists_only("exportsdx35", EXPORTSDX35_GOLDEN, "d3dx9_35.dll functions=0x0000014e names=0x0000014e")
}
