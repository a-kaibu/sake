//! d3dcompiler_47.dll の export の名前 (guest/exportsd3dc.golden) の形を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSD3DC_GOLDEN;

/// golden は d3dcompiler_47.dll の一つの DLL の行と、names= の数 (0x1d) の重なりの無い名前の行だけを持つ。
#[test]
fn only_d3dcompiler_47_is_listed_with_its_declared_names() -> Result<(), String> {
    sake_testkit::exports::lists_one_dll("exportsd3dc", EXPORTSD3DC_GOLDEN, "d3dcompiler_47.dll", (29, 29))
}
