//! ウィンドウの高さを決まりの高さに直し、中のコンボボックスと Edit を置く。

use sake_geom::Rect;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;

use super::{Finish, Function, Held, Next, Procedure, Request, Sizing, ask, default, done, held, lacking};
use super::super::{edit_rect, height};
use crate::rebar::{outer_size, tall};

/// SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE。
const SIZING: u32 = 0x0016;

/// ウィンドウの高さが決まりの高さでなければ SetWindowPos で直し、`why` の通りに続ける。
///
/// # 契約
/// - 拒む: 状態の無いウィンドウと、無いウィンドウ
/// - 後: 高さだけを変える呼び出しか、直さないときの続き @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn measured(combos: &mut BTreeMap<u32, Held>, hwnd: Hwnd, why: Sizing, window: Option<Rect<i32>>) -> Procedure {
    let look = held(combos, hwnd)?.look();
    let window = window.ok_or_else(lacking)?;
    let wanted = height(look);
    if tall(window) == wanted {
        let finish = match why {
            Sizing::Created => Finish::Answer(0),
            Sizing::Moved(message, wparam, lparam) => Finish::Default(hwnd, message, wparam, lparam),
            Sizing::Images(old) => Finish::Answer(old),
        };
        return layout(hwnd, finish);
    }
    let [width, height] = outer_size(window, wanted, 0);
    ask(Request::Call(Function::SetPos, vec![hwnd.0, 0, 0, 0, width, height, SIZING]), Next::Sized(hwnd, why))
}

/// [`measured`] の SetWindowPos が戻った。
///
/// # 契約
/// - 後: 作成は中を置いて 0、他は答え @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) const fn sized(hwnd: Hwnd, why: Sizing) -> Procedure {
    match why {
        Sizing::Created => layout(hwnd, Finish::Answer(0)),
        Sizing::Moved(..) => done(0),
        Sizing::Images(old) => done(old),
    }
}

/// 中のコンボボックスと Edit を今の幅に合わせて置き、`finish`。
///
/// # 契約
/// - 後: 幅の問い @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) const fn layout(hwnd: Hwnd, finish: Finish) -> Procedure {
    ask(Request::Width(hwnd), Next::Widening(hwnd, finish))
}

/// 幅が分かったので中を置く。
///
/// # 契約
/// - 拒む: 無いウィンドウと、状態の無いウィンドウ
/// - 後: コンボボックスは全体、Edit は [`edit_rect`] @test(sake::guests comboex::the_default_host_matches_windows) @test(sake::guests comboex6::the_default_host_matches_windows)
pub(super) fn widened(combos: &mut BTreeMap<u32, Held>, hwnd: Hwnd, finish: Finish, width: Option<u32>) -> Procedure {
    let width = width.ok_or_else(lacking)?.cast_signed();
    let held = held(combos, hwnd)?;
    let look = held.look();
    let whole = Rect { left: 0, top: 0, right: width, bottom: height(look) };
    ask(Request::Seat { combo: (held.combo, whole), edit: (held.edit, edit_rect(width, look)) }, Next::Seated(finish))
}

/// 中を置いた後。
///
/// # 契約
/// - 後: 答えか DefWindowProcW @test(sake::guests comboex::the_default_host_matches_windows)
pub(super) fn seated(finish: Finish) -> Procedure {
    match finish {
        Finish::Answer(value) => done(value),
        Finish::Default(hwnd, message, wparam, lparam) => default(hwnd, message, wparam, lparam),
    }
}
