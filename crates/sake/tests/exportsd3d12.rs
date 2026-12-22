//! 後から測った d3d12.dll の export の名前 (guest/exportsd3d12.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSD3D12_GOLDEN;

/// golden は d3d12.dll の一つの DLL の行と、names= の数の名前の行だけを持つ (入口の一つは序数だけ)。
#[test]
fn only_d3d12_is_listed_with_its_declared_names() -> Result<(), String> {
    sake_testkit::exports::lists_one_dll("exportsd3d12", EXPORTSD3D12_GOLDEN, "d3d12.dll", (0x13, 0x12))
}
