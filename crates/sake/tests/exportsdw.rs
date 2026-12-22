//! 後から測った dwrite.dll の export の名前 (guest/exportsdw.golden)。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSDW_GOLDEN;

/// dwrite.dll の export は DWriteCreateFactory の一つだけ。
#[test]
fn dwrite_exports_only_the_factory() {
    let expected = "exportsdw: start\r\ndwrite.dll functions=0x00000001 names=0x00000001\r\n DWriteCreateFactory\r\nexportsdw: end\r\n";
    assert_eq!(std::str::from_utf8(EXPORTSDW_GOLDEN), Ok(expected));
}
