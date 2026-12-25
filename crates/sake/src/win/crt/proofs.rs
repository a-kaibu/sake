//! C のランタイムが送った、対応外の組の判定。

use crate::win::cases::CrtCase;
use super::unsupported_pair;
use crate::end::{Broken, End, Unsupported};

/// 範囲: CrtUnsupported の _read の二つの記録済みの理由と、関数名か理由の任意の一バイトだけを変えた照合。ゲストの文字列の読み込みと C の判定を除く。
#[kani::proof]
#[kani::unwind(96)]
fn crt_read_unsupported_matches_the_exact_pair() {
    let (api, chosen) = if kani::any() { ("_read", CrtCase::NonRegularFile) } else { ("fopen", CrtCase::OpenModeCoding) };
    let reason = chosen.text();
    match unsupported_pair(api.as_bytes(), reason.as_bytes()) {
        End::Unsupported(Unsupported::Api { api: found_api, case }) => {
            assert_eq!(found_api, api);
            assert_eq!(case, chosen.into());
        }
        _ => panic!("registered reason did not stop as Unsupported"),
    }
    let byte: usize = kani::any();
    let mask: u8 = kani::any();
    kani::assume(mask != 0);
    let wrong_api = kani::any();
    let wrong = if wrong_api {
        kani::assume(byte < api.len());
        let mut changed = [0; 5];
        changed.copy_from_slice(api.as_bytes());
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

/// _setmbcp の扱わない使い方 (_MB_CP_OEM・_MB_CP_LOCALE) の記録の理由は、その組のときだけ Unsupported になる。
#[kani::proof]
#[kani::unwind(96)]
fn crt_setmbcp_unsupported_matches_the_pair() {
    let reason = CrtCase::MbCpOemOrLocale.text();
    match unsupported_pair(b"_setmbcp", reason.as_bytes()) {
        End::Unsupported(Unsupported::Api { api, case }) => {
            assert_eq!(api, "_setmbcp");
            assert_eq!(case, CrtCase::MbCpOemOrLocale.into());
        }
        _ => panic!("registered reason did not stop as Unsupported"),
    }
    let byte: usize = kani::any();
    kani::assume(byte < reason.len());
    let mask: u8 = kani::any();
    kani::assume(mask != 0);
    let mut changed = [0; 50];
    changed[..reason.len()].copy_from_slice(reason.as_bytes());
    changed[byte] ^= mask;
    assert!(matches!(unsupported_pair(b"_setmbcp", &changed[..reason.len()]), End::Broken(Broken::State(_))));
}
