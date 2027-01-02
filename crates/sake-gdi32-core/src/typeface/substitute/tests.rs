//! 機械に無い書体の代わりの面の選び方。

use super::installed;
use sake_kernel32_core::codepage::CodePage;
use crate::typeface::system::tests::msgothic;
use crate::typeface::system::{Asked, Choice, SystemFace, find};
use sake_kernel32_core::codepage::wide;
use sake_kernel32_core::ctype::upper;

#[test]
fn a_name_missing_on_the_japanese_machine_stands_on_gothic() {
    let files = msgothic();
    let missing = |charset, pitch_and_family, code_page| find(&files, b"MS ????", Asked { charset, pitch_and_family, weight: 0, italic: false }, code_page);
    let mapped = |face| Some(SystemFace { file: 0, face, code_page: CodePage::Japanese, choice: Choice::Mapped });
    assert_eq!(missing(0x80, 0, CodePage::Japanese), mapped(2));
    assert_eq!(missing(1, 0, CodePage::Japanese), mapped(2));
    assert_eq!(missing(0x80, 0x30, CodePage::Japanese), mapped(0));
    assert_eq!(missing(0x80, 0x10, CodePage::Japanese), None);
    assert_eq!(missing(0x80, 0, CodePage::Western), None);
    assert_eq!(missing(0, 0, CodePage::Japanese), None);
    assert_eq!(find(&files, b"", Asked { charset: 0x80, pitch_and_family: 0, weight: 0, italic: false }, CodePage::Japanese), mapped(2));
}

#[test]
fn names_on_the_japanese_machine_keep_their_own_face() {
    // 機械のフォントを msgothic.ttc だけにすると、メイリオもこの機械に有って手元に無い書体になる。
    let files = msgothic();
    // 家族の英語の名前・日本語の名前・置き換えの名前 (縦書きも)・列挙にだけ有るビットマップの書体。
    let meiryo = [0x83, 0x81, 0x83, 0x43, 0x83, 0x8a, 0x83, 0x49];
    let gothic = [0x83, 0x53, 0x83, 0x56, 0x83, 0x62, 0x83, 0x4e];
    let known = |name: &[u8]| installed(&wide(name, CodePage::Japanese).unwrap().into_iter().map(upper).collect::<Vec<u16>>());
    let names: [&[u8]; 7] = [b"meiryo", &meiryo, &gothic, b"@Meiryo", b"Helv", b"arial ce", b"Terminal"];
    for name in names {
        assert!(known(name), "{name:?}");
        assert_eq!(find(&files, name, Asked { charset: 0x80, pitch_and_family: 0, weight: 0, italic: false }, CodePage::Japanese), None, "{name:?}");
    }
    assert!(!known(b""));
    assert!(!known(b"MS ????"));
}
