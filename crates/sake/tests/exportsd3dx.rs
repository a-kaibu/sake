//! 後から測った d3dx9_35.dll の export の名前 (guest/exportsd3dx.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSD3DX_GOLDEN;

/// golden は d3dx9_35.dll の一つの DLL の行だけを持ち、その names= の数だけ、重なりの無い名前の行が続く。
#[test]
fn only_d3dx9_35_is_listed_with_its_declared_names() -> Result<(), String> {
    sake_testkit::exports::lists_one_dll("exportsd3dx", EXPORTSD3DX_GOLDEN, "d3dx9_35.dll", (334, 334))
}
