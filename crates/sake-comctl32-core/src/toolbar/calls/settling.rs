//! 帯が自分で大きさを決める。

use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;

use super::{Bar, Function, Next, Procedure, Request, Seen, ask, done, held, lacking};
use super::super::{Counted, Rows, top};

/// SWP_NOZORDER | SWP_NOACTIVATE。
const PLACING: u32 = 0x0014;

/// 帯が自分で大きさを決めるなら SetWindowPos を呼び、戻ったら `answer`。
///
/// # 契約
/// - 後: ウィンドウの問い @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) const fn settle(hwnd: Hwnd, counted: Counted, answer: u32) -> Procedure {
    ask(Request::Seen(hwnd), Next::Settling(hwnd, counted, answer))
}

/// ウィンドウが分かったので高さを決める。
///
/// # 契約
/// - 拒む: 無いウィンドウ、状態の無い帯、親の無い帯
/// - 後: CCS_NORESIZE なら `answer`、他は親のクライアントの問い @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn tall(bars: &mut BTreeMap<u32, Bar>, hwnd: Hwnd, (counted, answer): (Counted, u32), seen: Option<Seen>) -> Procedure {
    let seen = seen.ok_or_else(lacking)?;
    let Some(height) = held(bars, hwnd)?.state.height(seen.style, counted) else {
        return done(answer);
    };
    let parent = seen.parent.ok_or_else(lacking)?;
    ask(Request::Client(parent), Next::Placing(hwnd, answer, seen.style, height))
}

/// 親の大きさが分かったので置く。
///
/// # 契約
/// - 拒む: 無い親、大きすぎる値
/// - 後: 親の幅と `height` の大きさに置く SetWindowPos @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn placed(hwnd: Hwnd, (answer, style, height): (u32, u32, i32), client: Option<sake_geom::Size<u32>>) -> Procedure {
    let sake_geom::Size { width, height: rows } = client.ok_or_else(lacking)?;
    let room = Rows { parent: i32::try_from(rows).map_err(|_| lacking())?, tall: height };
    let y = top(style, room).cast_unsigned();
    let height = u32::try_from(height).map_err(|_| lacking())?;
    ask(Request::Call(Function::SetPos, vec![hwnd.0, 0, 0, y, width, height, PLACING]), Next::Answered(answer))
}
