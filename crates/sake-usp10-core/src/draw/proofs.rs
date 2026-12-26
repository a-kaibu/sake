use super::{Joint, joint};

/// 札の要る種類は五つの札のどれかを持ち、書体に無い数字 (0) は札によらず別で、空白と制御文字は札が要らないこと。
#[kani::proof]
#[kani::unwind(6)]
fn usp10_joints_follow_the_letters() {
    let script: u16 = kani::any();
    match joint(script) {
        Joint::Always => assert!(matches!(script, 1 | 23 | 88 | 195)),
        Joint::Tag(tag) => {
            assert!([*b"latn", *b"grek", *b"cyrl", *b"kana", *b"hani"].map(u32::from_be_bytes).contains(&tag));
            assert_eq!(tag == u32::from_be_bytes(*b"latn"), (2..=6).contains(&script));
        }
        Joint::Never => assert!(script == 0 || script > 8),
    }
}
