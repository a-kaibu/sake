//! 後から測った d3d8.dll の export の名前 (guest/exportsd3d8.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSD3D8_GOLDEN;

/// golden は d3d8.dll の一つの DLL の行と、その names= の数の名前の行だけを持ち、guest/exports.golden の DLL を持たない。
#[test]
fn only_d3d8_is_listed_with_its_declared_names() -> Result<(), String> {
    sake_testkit::exports::lists_one_dll("exportsd3d8", EXPORTSD3D8_GOLDEN, "d3d8.dll", (5, 5))
}
