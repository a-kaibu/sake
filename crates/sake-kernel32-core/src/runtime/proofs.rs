//! C のランタイムが送った、対応外の組の判定。

use super::cases::CrtCase;
use super::{Known, known};

/// 範囲: CrtUnsupported の _read の二つの記録済みの理由と、関数名か理由の任意の一バイトだけを変えた照合。ゲストの文字列の読み込みと C の判定を除く。
#[kani::proof]
#[kani::unwind(96)]
fn crt_read_unsupported_matches_the_exact_pair() {
    let (api, chosen) = if kani::any() { ("_read", CrtCase::NonRegularFile) } else { ("fopen", CrtCase::OpenModeCoding) };
    let reason = chosen.text();
    assert_eq!(known(api.as_bytes(), reason.as_bytes()), Some(&Known { api, case: chosen }));
    let byte: usize = kani::any();
    let mask: u8 = kani::any();
    kani::assume(mask != 0);
    let wrong_api = kani::any();
    let wrong = if wrong_api {
        kani::assume(byte < api.len());
        let mut changed = [0; 5];
        changed.copy_from_slice(api.as_bytes());
        changed[byte] ^= mask;
        known(&changed, reason.as_bytes())
    } else {
        kani::assume(byte < reason.len());
        let mut changed = [0; 50];
        changed[..reason.len()].copy_from_slice(reason.as_bytes());
        changed[byte] ^= mask;
        known(api.as_bytes(), &changed[..reason.len()])
    };
    assert!(wrong.is_none());
}

/// _setmbcp の扱わない使い方 (_MB_CP_OEM・_MB_CP_LOCALE) の記録の理由は、その組のときだけ見つかる。
#[kani::proof]
#[kani::unwind(96)]
fn crt_setmbcp_unsupported_matches_the_pair() {
    let reason = CrtCase::MbCpOemOrLocale.text();
    assert_eq!(known(b"_setmbcp", reason.as_bytes()), Some(&Known { api: "_setmbcp", case: CrtCase::MbCpOemOrLocale }));
    let byte: usize = kani::any();
    kani::assume(byte < reason.len());
    let mask: u8 = kani::any();
    kani::assume(mask != 0);
    let mut changed = [0; 50];
    changed[..reason.len()].copy_from_slice(reason.as_bytes());
    changed[byte] ^= mask;
    assert!(known(b"_setmbcp", &changed[..reason.len()]).is_none());
}
