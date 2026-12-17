//! C のランタイムが送った、対応外の組の判定。

use super::unsupported_pair;
use crate::end::{Broken, End, Unsupported};

#[kani::proof]
#[kani::unwind(64)]
fn crt_read_unsupported_matches_the_exact_pair() {
    let reason = if kani::any() { "通常のファイル以外の番号" } else { "NULL のバッファか INT_MAX を超える長さ" };
    let api = "_read";
    match unsupported_pair(api.as_bytes(), reason.as_bytes()) {
        End::Unsupported(Unsupported::Api { api: found_api, case }) => {
            assert_eq!(found_api, api);
            assert_eq!(case, reason);
        }
        _ => panic!("registered reason did not stop as Unsupported"),
    }
    let byte: usize = kani::any();
    let mask: u8 = kani::any();
    kani::assume(mask != 0);
    let wrong_api = kani::any();
    let wrong = if wrong_api {
        kani::assume(byte < api.len());
        let mut changed = *b"_read";
        changed[byte] ^= mask;
        unsupported_pair(&changed, reason.as_bytes())
    } else {
        kani::assume(byte < reason.len());
        let mut changed = [0; 50];
        changed[..reason.len()].copy_from_slice(reason.as_bytes());
        changed[byte] ^= mask;
        unsupported_pair(api.as_bytes(), &changed[..reason.len()])
    };
    assert!(matches!(wrong, End::Broken(Broken::State(_))));
}
