//! [`super`] の証明。

use super::{Fault, Method, text};

/// 名前は初めの NUL の前。NUL が無ければ名前は無い。
#[kani::proof]
#[kani::unwind(7)]
fn a_name_ends_at_the_first_nul() {
    let bytes: [u8; 5] = kani::any();
    match text(&bytes) {
        Some(name) => {
            assert!(name.len() < bytes.len() && bytes[name.len()] == 0);
            assert!(name.iter().all(|&byte| byte != 0));
        }
        None => assert!(bytes.iter().all(|&byte| byte != 0)),
    }
}

/// どの方式の置き場も、入力と出力の二つを持ち、出力は 32 KiB。
#[kani::proof]
fn every_method_has_input_and_output() {
    for method in [Method::Stored, Method::MsZip] {
        let work = method.work();
        assert!(work.len() >= 2 && work[0] >= 0x8000 && work[1] == 0x8000);
    }
}

/// 失敗の番号は元の失敗に戻る。
#[kani::proof]
fn a_fault_number_gives_the_fault_back() {
    let code: u32 = kani::any();
    if let Some(fault) = Fault::from_code(code) {
        assert_eq!(fault as u32, code);
    }
}
