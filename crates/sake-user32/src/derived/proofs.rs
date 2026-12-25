//! 受け継いだクラスの手続きの番号の Kani の検証。

use super::application;

/// アプリの番号は WM_APP から 0xBFFF までで、システムと WM_USER の番号と、登録したメッセージの番号を含まない。
#[kani::proof]
#[kani::unwind(1)]
fn user_application_messages() {
    let message: u32 = kani::any();
    assert!(application(message) == (message >> 14 == 2));
}
