//! CreateIcon の大きさと DestroyIcon の答えの Kani の検証。

use sake_geom::Size;
use sake_winapi::error::WinError;

use super::{Sized, destroyed, sized};
use crate::cursors::Usage;

/// CreateIcon の大きさ: 負の高さは拒み、0 は ERROR_INVALID_PARAMETER、負の幅は最後のエラーを変えずに失敗、他はその大きさ。任意の幅と高さ。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_sized() {
    let (width, height): (i32, i32) = (kani::any(), kani::any());
    match sized(Size { width, height }) {
        None => assert!(height < 0),
        Some(Sized::Fail(Some(error))) => assert!(error == WinError::INVALID_PARAMETER && height >= 0 && (width == 0 || height == 0)),
        Some(Sized::Fail(None)) => assert!(width < 0 && height > 0),
        Some(Sized::Make(w, h)) => assert!(width > 0 && height > 0 && i64::from(w) == i64::from(width) && i64::from(h) == i64::from(height)),
    }
}

/// DestroyIcon の答え: クラスの使わないアイコンだけが初めから TRUE、覚えておくのは小さいアイコンを作ったクラスの最初の一度だけで、
/// ウィンドウを作った後の二度目は TRUE、他の二度目は拒む。全ての使われ方。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_destroyed() {
    let usage = match kani::any::<u8>() % 3 {
        0 => Usage::Free,
        1 => Usage::Registered,
        _ => Usage::Shown,
    };
    let held: Option<bool> = kani::any();
    match destroyed(usage, held) {
        Ok((gone, keep)) => {
            assert_eq!(gone, usage == Usage::Free || held.is_some());
            assert_eq!(keep, usage == Usage::Shown && held.is_none());
            assert!(held.is_none() || (usage == Usage::Shown && held == Some(true)));
        }
        Err(_) => assert!(held == Some(false) || (held.is_some() && usage != Usage::Shown)),
    }
}
