//! 帯の画面の絵の順 (Windows 実機 guest/rebarshow.golden・rebarshow6.golden)。
//!
//! - WM_PAINT (wParam 0) は BeginPaint し、親へ NM_CUSTOMDRAW (CDDS_PREPAINT、矩形は塗り直す範囲) を送って EndPaint する。
//!   帯の絵は BeginPaint が送る WM_ERASEBKGND が描く。
//! - WM_ERASEBKGND は親へ NM_CUSTOMDRAW (CDDS_PREERASE、矩形は 0) を送ってから地を描く。
//! - WM_NCPAINT は WS_BORDER の帯の枠を描く。
//! - WM_RBUTTONUP は親へ NM_RELEASEDCAPTURE を送ってから DefWindowProcW に渡す。
//! - WM_NCHITTEST は親へ NM_NCHITTEST を送り、親の答えが 0 でなければそれ、0 なら HTCLIENT。

use sake_geom::Point;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;

use super::{Function, Next, Procedure, Rebars, Request, Seen, Told, ask, done, held, lacking, mismatched, refused};
use super::super::{Rebar, frame, framed, hit, notices};
use crate::cases::Comctl32Case;

const WM_NOTIFY: u32 = 0x004E;
const WM_NCPAINT: u32 = 0x0085;
const WM_RBUTTONUP: u32 = 0x0205;
/// HTCLIENT。
const HTCLIENT: u32 = 1;
/// PAINTSTRUCT の大きさと、その中の rcPaint の位置。
const PAINTSTRUCT: usize = 64;
const PAINTED: u32 = 8;

/// 知らせの後ですること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Then {
    /// 地を描く。値は DC。
    Erase(u32),
    /// EndPaint する。値は PAINTSTRUCT の番地と DC。
    EndPaint(u32, u32),
    /// WM_RBUTTONUP を DefWindowProcW に渡す。値は wParam と lParam。
    Default(u32, u32),
    /// WM_NCHITTEST の点 (画面の座標の lParam) を知らせる。
    Test(u32),
    /// WM_NCHITTEST の答え。
    Answer(u32),
}

/// 親へ知らせ (NM_CUSTOMDRAW か NM_RELEASEDCAPTURE) を送る途中の帯。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Announcing {
    /// 帯。
    pub hwnd: Hwnd,
    /// 塗り直す範囲。
    pub rect: [u32; 4],
    /// 後ですること。
    pub then: Then,
}

/// 画面の絵の途中の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Screen {
    /// PAINTSTRUCT を置いた。
    Allocated(Hwnd),
    /// BeginPaint が戻った。値は帯と PAINTSTRUCT の番地。
    Began(Hwnd, u32),
    /// 帯の親と番号を尋ねた。
    Asking(Announcing),
    /// 知らせの構造体を置いた。値は親と番号。
    Blocked(Announcing, Hwnd, u32),
    /// 親が知らせに答えた。値は構造体の番地。
    Answered(Announcing, u32),
    /// 知らせの構造体を返した。
    Returned(Announcing),
    /// EndPaint が戻った。値は PAINTSTRUCT の番地。
    Ended(u32),
    /// PAINTSTRUCT を返した。
    Finished,
    /// WM_NCPAINT の帯の様子を尋ねた。値は帯、wParam、lParam。
    Framing(Hwnd, u32, u32),
    /// 枠を描いた。
    Framed,
}

const fn next(screen: Screen) -> Next {
    Next::Screen(screen)
}

/// WM_PAINT (wParam 0)。
///
/// # 契約
/// - 拒む: 状態の無い帯
/// - 後: PAINTSTRUCT を置く問い @test(sake::guests rebarshow::the_default_host_matches_windows)
pub(super) fn paint(bars: &mut sake_ordered::BTreeMap<u32, Rebar>, hwnd: Hwnd) -> Procedure {
    held(bars, hwnd)?;
    ask(Request::Block(vec![0; PAINTSTRUCT]), next(Screen::Allocated(hwnd)))
}

/// WM_ERASEBKGND (wParam の DC `dc`)。
///
/// # 契約
/// - 拒む: 状態の無い帯
/// - 後: 親と番号を尋ねる問い @test(sake::guests rebarshow::the_default_host_matches_windows)
pub(super) fn erase(bars: &mut sake_ordered::BTreeMap<u32, Rebar>, hwnd: Hwnd, dc: u32) -> Procedure {
    held(bars, hwnd)?;
    ask(Request::Seen(hwnd), next(Screen::Asking(Announcing { hwnd, rect: [0; 4], then: Then::Erase(dc) })))
}

/// WM_NCPAINT。
///
/// # 契約
/// - 拒む: 状態の無い帯
/// - 後: 帯の様子を尋ねる問い @test(sake::guests rebarshow::the_default_host_matches_windows)
pub(super) fn border(bars: &mut sake_ordered::BTreeMap<u32, Rebar>, hwnd: Hwnd, (wparam, lparam): (u32, u32)) -> Procedure {
    held(bars, hwnd)?;
    ask(Request::Seen(hwnd), next(Screen::Framing(hwnd, wparam, lparam)))
}

/// WM_RBUTTONUP。
///
/// # 契約
/// - 拒む: 状態の無い帯
/// - 後: 親と番号を尋ねる問い @test(sake::guests rebarshow::the_default_host_matches_windows)
pub(super) fn released(bars: &mut sake_ordered::BTreeMap<u32, Rebar>, hwnd: Hwnd, (wparam, lparam): (u32, u32)) -> Procedure {
    held(bars, hwnd)?;
    ask(Request::Seen(hwnd), next(Screen::Asking(Announcing { hwnd, rect: [0; 4], then: Then::Default(wparam, lparam) })))
}

/// WM_NCHITTEST。
///
/// # 契約
/// - 拒む: 状態の無い帯
/// - 後: 親と番号を尋ねる問い @test(sake::guests rebarshow::the_default_host_matches_windows)
pub(super) fn tested(bars: &mut sake_ordered::BTreeMap<u32, Rebar>, hwnd: Hwnd, lparam: u32) -> Procedure {
    held(bars, hwnd)?;
    ask(Request::Seen(hwnd), next(Screen::Asking(Announcing { hwnd, rect: [0; 4], then: Then::Test(lparam) })))
}

/// 画面の点 `packed` (下の語が x、上の語が y の符号付き) の、ウィンドウ `seen` の帯のクライアントの座標。
fn client_point(seen: Seen, packed: u32) -> Point<i32> {
    let [x0, x1, y0, y1] = packed.to_le_bytes();
    let client = framed(seen.window, seen.style);
    let side = |low, high| i32::from(i16::from_le_bytes([low, high]));
    Point { x: side(x0, x1).saturating_sub(client.left), y: side(y0, y1).saturating_sub(client.top) }
}

/// 画面の絵と知らせの途中の一手。
///
/// # 契約
/// - 拒む: DC の無い BeginPaint、親の無い帯、0 でない NM_CUSTOMDRAW の答え
/// - 失敗: 読めない番地
/// - 後: 次の手。WM_PAINT は 0、WM_ERASEBKGND は地を描く問い @test(sake::guests rebarshow::the_default_host_matches_windows) @test(sake::guests rebarshow6::the_default_host_matches_windows)
pub(super) fn step(state: &mut Rebars<'_>, screen: Screen, reply: Told) -> Procedure {
    match (screen, reply) {
        (Screen::Allocated(hwnd), Told::Value(paint)) => ask(Request::Call(Function::BeginPaint, vec![hwnd.0, paint]), next(Screen::Began(hwnd, paint))),
        (Screen::Began(hwnd, paint), Told::Value(dc)) => {
            if dc == 0 {
                return Err(refused(Comctl32Case::ScreenDc));
            }
            let rect = state.guest.words::<4>(Va::new(paint.wrapping_add(PAINTED)))?;
            ask(Request::Seen(hwnd), next(Screen::Asking(Announcing { hwnd, rect, then: Then::EndPaint(paint, dc) })))
        }
        (Screen::Asking(job), Told::Seen(seen)) => {
            let seen = seen.ok_or_else(lacking)?;
            let Seen { parent, id, .. } = seen;
            let notice = notices::Notice { from: job.hwnd.0, id };
            let drawn = |stage, dc| notices::custom_draw(notice, notices::Drawing { stage, dc, rect: job.rect }).to_vec();
            let words = match job.then {
                Then::Erase(dc) => drawn(notices::PREERASE, dc),
                Then::EndPaint(_, dc) => drawn(notices::PREPAINT, dc),
                Then::Default(..) => notices::released_capture(notice).to_vec(),
                Then::Test(packed) => {
                    let at = client_point(seen, packed);
                    let bar = held(state.bars, job.hwnd)?;
                    let found = hit(&bar.place(bar.laid), at);
                    notices::mouse(notice, found, at).to_vec()
                }
                Then::Answer(_) => return Err(mismatched()),
            };
            let bytes = words.into_iter().flat_map(u32::to_le_bytes).collect();
            ask(Request::Block(bytes), next(Screen::Blocked(job, parent, id)))
        }
        (Screen::Blocked(job, parent, id), Told::Value(header)) => ask(Request::Call(Function::Send, vec![parent.0, WM_NOTIFY, id, header]), next(Screen::Answered(job, header))),
        (Screen::Answered(job, header), Told::Value(answer)) => {
            let then = match job.then {
                Then::Test(_) => Then::Answer(if answer == 0 { HTCLIENT } else { answer }),
                Then::Erase(_) | Then::EndPaint(..) if answer != 0 => return Err(refused(Comctl32Case::RebarDraw)),
                then @ (Then::Erase(_) | Then::EndPaint(..) | Then::Default(..) | Then::Answer(_)) => then,
            };
            ask(Request::Return(header), next(Screen::Returned(Announcing { then, ..job })))
        }
        (Screen::Returned(job), Told::Done) => match job.then {
            Then::Erase(dc) => ask(Request::Client(job.hwnd), Next::Erasing(job.hwnd, dc)),
            Then::EndPaint(paint, _) => ask(Request::Call(Function::EndPaint, vec![job.hwnd.0, paint]), next(Screen::Ended(paint))),
            Then::Answer(value) => done(value),
            Then::Test(_) => Err(mismatched()),
            Then::Default(wparam, lparam) => ask(Request::Call(Function::DefaultProcedure, vec![job.hwnd.0, WM_RBUTTONUP, wparam, lparam]), Next::Defaulted),
        },
        (Screen::Ended(paint), Told::Value(_)) => ask(Request::Return(paint), next(Screen::Finished)),
        (Screen::Finished | Screen::Framed, Told::Done) => done(0),
        (Screen::Framing(hwnd, wparam, lparam), Told::Seen(seen)) => {
            let seen = seen.ok_or_else(lacking)?;
            match frame::etched(seen.window, seen.style) {
                Some(fills) => ask(Request::Frame { hwnd, fills }, next(Screen::Framed)),
                None => ask(Request::Call(Function::DefaultProcedure, vec![hwnd.0, WM_NCPAINT, wparam, lparam]), Next::Defaulted),
            }
        }
        _ => Err(mismatched()),
    }
}
