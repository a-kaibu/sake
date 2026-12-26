//! テンプレートの読み方の証明: 名前 (無い・番号・文字) の読みは止まらずに答え、読んだ分だけ進む。

use super::{Name, Reader};

/// 8 バイトのどの位置から読む名前も、パニックせずに答える。読めれば位置は進んで切れ端の中、番号は 4 バイト、無い名前は 2 バイト。
#[kani::proof]
#[kani::unwind(6)]
fn user_dialog_template_names() {
    let bytes: [u8; 8] = kani::any();
    let start: usize = kani::any();
    kani::assume(start <= 8);
    let mut reader = Reader { bytes: &bytes, at: start };
    match reader.name() {
        Ok(None) => assert_eq!(reader.at, start + 2),
        Ok(Some(Name::Id(_))) => assert_eq!(reader.at, start + 4),
        Ok(Some(Name::Text(text))) => {
            assert!(!text.is_empty());
            assert_eq!(reader.at, start + 2 * (text.len() + 1));
            assert!(reader.at <= 8);
        }
        Err(_) => assert!(reader.at <= 8),
    }
}
