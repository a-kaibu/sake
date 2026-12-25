//! WM_SETCURSOR の既定の処理が選ぶカーソルの、任意の様式と引数についての性質。

use super::{Choice, choice};

/// 向きの矢印は HTLEFT から HTBOTTOMRIGHT の当たりだけで、題名の欄だけのウィンドウには出ない。クラスのカーソルはマウスのメッセージの
/// ある HTCLIENT だけ。拒むのは、半端な枠のウィンドウの大きさを変える当たりだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_pointed_cursor() {
    let (style, lparam): (u32, u32) = (kani::any(), kani::any());
    let hit = lparam & 0xFFFF;
    let sizing = (10..=17).contains(&hit);
    let frame = style & 0x00C4_0000;
    match choice(style, lparam) {
        Ok(Choice::Sizing(arrow)) => {
            assert!(sizing && (frame == 0 || frame == 0x00C4_0000));
            // 向かい合う当たりは同じ矢印: 左右、上下、斜め。
            let expected = [32644, 32644, 32645, 32642, 32643, 32645, 32643, 32642];
            assert!(expected.get(hit as usize - 10) == Some(&arrow));
        }
        Ok(Choice::Class) => assert!(hit == 1 && lparam > 0xFFFF),
        Ok(Choice::Arrow) => assert!(!(hit == 1 && lparam > 0xFFFF) && (!sizing || frame == 0x00C0_0000)),
        Err(_) => assert!(sizing && frame != 0 && frame != 0x00C0_0000 && frame != 0x00C4_0000),
    }
}
