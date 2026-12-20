//! ホストへの要求の形の Kani の証明。

use super::{FileToken, Transfer};

/// 長さを変える要求 (SetEndOfFile) はバイトを運ばない: 続きは何も済んでいないときだけ同じ要求で、少しでも済んだ後の
/// 続きは無い。任意のファイル・長さ・済んだ量。
#[kani::proof]
#[kani::unwind(1)]
fn host_resize_has_no_continuation() {
    let (file, len, done): (u64, u64, u64) = (kani::any(), kani::any(), kani::any());
    let transfer = Transfer::Resize { file: FileToken(file), len };
    match transfer.after(done) {
        Some(Transfer::Resize { file: rest_file, len: rest_len }) => {
            assert_eq!(done, 0);
            assert_eq!((rest_file.0, rest_len), (file, len));
        }
        Some(Transfer::Read { .. } | Transfer::Write { .. }) => panic!("長さを変える要求の続きが別の向き"),
        None => assert!(done != 0),
    }
}
