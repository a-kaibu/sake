//! WM_SETCURSOR の既定の処理が選ぶカーソルの証明。

use super::{Hcursor, Pointed, Shared, pointed};

/// WM_SETCURSOR の既定の処理は、クライアントだけでクラスのカーソル (無ければ今のまま)、左右・上下・二つの斜めの枠では向きの
/// カーソル、測った他の場所では IDC_ARROW を選び、測っていない場所は断る。メッセージが 0 なら
/// クライアントも IDC_ARROW で、枠は断る。任意のハンドル・場所・メッセージ。
#[kani::proof]
#[kani::unwind(1)]
fn user_pointed_cursor() {
    let class: u32 = kani::any();
    let hit: u32 = kani::any();
    let message: u32 = kani::any();
    let answer = pointed(class, hit, message);
    // 枠の場所 (10 から 17) の左右・上下の辺: 角はその二つの組。
    let (left, right) = (matches!(hit, 10 | 13 | 16), matches!(hit, 11 | 14 | 17));
    let (top, bottom) = (hit >= 12 && hit <= 14, hit >= 15 && hit <= 17);
    let wanted = if message == 0 && hit == 1 {
        Some(Pointed::Arrow)
    } else if message == 0 && hit >= 10 && hit <= 17 {
        None
    } else if hit == 1 {
        Some(if class == 0 { Pointed::Keep } else { Pointed::Class(Hcursor(class)) })
    } else if hit >= 10 && hit <= 17 {
        Some(Pointed::Sizing(match (left || right, top || bottom) {
            (true, true) => if left == top { Shared::SizeNwse } else { Shared::SizeNesw },
            (true, false) => Shared::SizeWe,
            (false, _) => Shared::SizeNs,
        }))
    } else if hit == 4 || hit == 6 || hit == 19 || (hit > 20 && hit < 0xFFFE) || hit > 0xFFFF {
        None
    } else {
        Some(Pointed::Arrow)
    };
    assert_eq!(answer, wanted);
}
