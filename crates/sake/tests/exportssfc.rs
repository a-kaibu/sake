//! 後から測った sfc.dll の export の名前 (guest/exportssfc.golden) の全ての行を確かめる。名前と互換層の関数の表の突き合わせは
//! crates/sake/tests/exports.rs が guest/exports.golden と合わせて行う。

use sake_testkit::EXPORTSSFC_GOLDEN;

/// golden の行。
const LINES: &[&str] = &[
    "exportssfc: start",
    "sfc.dll functions=0x00000010 names=0x00000007",
    " SRSetRestorePoint",
    " SRSetRestorePointA",
    " SRSetRestorePointW",
    " SfcGetNextProtectedFile",
    " SfcIsFileProtected",
    " SfcIsKeyProtected",
    " SfpVerifyFile",
    "exportssfc: end",
];

#[test]
fn only_sfc_is_listed_with_its_declared_names() {
    assert_eq!(EXPORTSSFC_GOLDEN, LINES.iter().flat_map(|line| [line, "\r\n"]).collect::<String>().as_bytes());
}
