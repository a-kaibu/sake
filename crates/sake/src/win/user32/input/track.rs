//! マウスの離れの追跡: TrackMouseEvent。
//!
//! SDL 1.2 は WM_MOUSEMOVE のたびに TME_LEAVE を頼み、WM_MOUSELEAVE でマウスのフォーカスを失う
//! (guest/track.golden)。追跡するのはデスクトップに一つのウィンドウで、ポインタがそのウィンドウを
//! 出れば WM_MOUSELEAVE を積んで追跡を終える ([`leave`])。

#[cfg(kani)]
mod proofs;

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use crate::win::user32::Hwnd;
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, access_violation};
use super::{Kind, queue_input};

/// 離れの追跡の関数。
pub static APIS: [Api; 1] = [
    api!(User32, "TrackMouseEvent", track_mouse_event),
];

/// TRACKMOUSEEVENT の大きさ。
const SIZE: u32 = 16;
/// TME_LEAVE・TME_QUERY。
const TME_LEAVE: u32 = 0x0000_0002;
const TME_QUERY: u32 = 0x4000_0000;

/// 離れを追跡しているウィンドウがカーソルの下に無ければ、追跡を終えて WM_MOUSELEAVE (0, 0) を積む (TrackMouseEvent の
/// TME_LEAVE を頼んだ時。Windows 実機: ポインタがどのウィンドウの上になくても直ぐに積む)。
///
/// # 契約
/// - 拒む: `queue_input` の拒むもの
/// - 後: 追跡しているウィンドウがカーソルの下の最も前のウィンドウでなければ、追跡を終えてそのウィンドウへ WM_MOUSELEAVE を積む。他は何もしない @test(the_track_scenario_translated_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 追跡を終えた後で `queue_input` が止まる
fn leave(user: &mut User, env: &mut Env<'_>) -> Result<(), End> {
    let Some(tracked) = user.desktop.tracking else { return Ok(()) };
    if user.window_at(user.desktop.cursor) == Some(tracked) {
        return Ok(());
    }
    user.desktop.tracking = None;
    queue_input(user, env, tracked, (WM_MOUSELEAVE, 0, 0), Kind::Leave, 0)
}

/// WM_MOUSELEAVE。
const WM_MOUSELEAVE: u32 = 0x02A3;

/// ポインタが動いた後の離れ: 追跡しているウィンドウから、このアプリの別のウィンドウの上へ出たなら追跡を終えて
/// WM_MOUSELEAVE を積む。どのウィンドウの上でもない所へ出たなら、追跡を終えて離れを届けずに覚える ([`super::Desktop::leaving`])。
///
/// # 契約
/// - 拒む: `queue_input` の拒むもの
/// - 後: 追跡しているウィンドウがカーソルの下に無ければ追跡を終え、下にこのアプリの別のウィンドウがあれば WM_MOUSELEAVE を積み、無ければ届けていない離れとして覚える @test(the_track_scenario_translated_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 追跡を終えた後で `queue_input` が止まる
pub(super) fn moved_out(user: &mut User, env: &mut Env<'_>) -> Result<(), End> {
    let Some(tracked) = user.desktop.tracking else { return Ok(()) };
    match user.window_at(user.desktop.cursor) {
        Some(hwnd) if hwnd == tracked => Ok(()),
        Some(_) => {
            user.desktop.tracking = None;
            queue_input(user, env, tracked, (WM_MOUSELEAVE, 0, 0), Kind::Leave, 0)
        }
        None => {
            user.desktop.tracking = None;
            user.desktop.leaving = Some(tracked);
            Ok(())
        }
    }
}

/// 届けていない離れがあれば、その WM_MOUSELEAVE を積む (このアプリのウィンドウがマウスのメッセージを受ける前)。
///
/// # 契約
/// - 拒む: `queue_input` の拒むもの
/// - 後: 届けていない離れを消し、あればそのウィンドウへ WM_MOUSELEAVE を積む @test(the_track_scenario_translated_matches_windows)
/// - 変える: env, user
/// - 失敗: 変えうる env, user — 離れを消した後で `queue_input` が止まる
pub(super) fn deliver_leaving(user: &mut User, env: &mut Env<'_>) -> Result<(), End> {
    match user.desktop.leaving.take() {
        Some(left) => queue_input(user, env, left, (WM_MOUSELEAVE, 0, 0), Kind::Leave, 0),
        None => Ok(()),
    }
}

/// TRACKMOUSEEVENT の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    /// 大きさが違う。
    BadSize,
    /// 今の追跡を問う (TME_QUERY)。
    Query,
    /// ウィンドウの離れを追跡する (TME_LEAVE)。
    Leave(u32),
    /// 他の旗。
    Other,
}

impl Asked {
    /// TRACKMOUSEEVENT の 16 バイト `bytes` の頼み。
    ///
    /// # 契約
    /// - 後: 大きさが 16 でなければ旗によらず `BadSize`、他は旗がちょうど TME_QUERY か TME_LEAVE のときだけその頼み @kani(track_mouse_asked) @test(sake::guests track::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どのバイトの並びでも (分けるだけ)
    #[flux_rs::spec(fn([u8; 16]) -> Self)]
    const fn of(bytes: [u8; 16]) -> Self {
        let [s0, s1, s2, s3, f0, f1, f2, f3, h0, h1, h2, h3, _, _, _, _] = bytes;
        if u32::from_le_bytes([s0, s1, s2, s3]) != SIZE {
            return Asked::BadSize;
        }
        match u32::from_le_bytes([f0, f1, f2, f3]) {
            TME_QUERY => Asked::Query,
            TME_LEAVE => Asked::Leave(u32::from_le_bytes([h0, h1, h2, h3])),
            _ => Asked::Other,
        }
    }
}

/// 追跡しているウィンドウ `tracked` を TME_QUERY に答える四つの語。
///
/// # 契約
/// - 後: 大きさ 16、追跡していれば TME_LEAVE とそのウィンドウ (していなければ 0 と NULL)、hover 0 @kani(track_mouse_asked) @test(sake::guests track::the_default_host_matches_windows)
///
/// 篩型で絞らない: ウィンドウはどの値でも (写すだけ)
#[flux_rs::spec(fn(Option<Hwnd>) -> [u32; 4])]
const fn told(tracked: Option<Hwnd>) -> [u32; 4] {
    match tracked {
        Some(hwnd) => [SIZE, TME_LEAVE, hwnd.0, 0],
        None => [SIZE, 0, 0, 0],
    }
}

/// `TrackMouseEvent(event)`。comctl32 の `_TrackMouseEvent` も同じ (guest/trackcc.golden)。
///
/// # 契約
/// - 拒む: TME_LEAVE と TME_QUERY 以外の旗、無いか別のスレッドのウィンドウの TME_LEAVE、kome の失敗なら `End`
/// - 後: 大きさが 16 でなければ ERROR_INVALID_PARAMETER で FALSE。TME_QUERY は大きさ 16、追跡していれば TME_LEAVE とそのウィンドウ (していなければ 0 と NULL)、hover 0 を書いて TRUE。TME_LEAVE はウィンドウを追跡し、ポインタがそのウィンドウの上に無ければ直ぐに WM_MOUSELEAVE を積んで追跡を終え、TRUE (最後のエラーは変えない)。読み書きできなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 追跡を替えた後で WM_MOUSELEAVE を積む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win) fn track_mouse_event(ctx: &mut Ctx<'_, '_, User>, (event,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "TrackMouseEvent";
    let base = Va::new(event);
    let mut bytes = [0u8; 16];
    if let Err(fault) = abi::read_into(ctx.core().process, ctx.env(), base, &mut bytes).or_fault()? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    match Asked::of(bytes) {
        Asked::BadSize => ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        Asked::Query => {
            let bytes: Vec<u8> = crate::guest::le_bytes(&told(ctx.dll().desktop.tracking));
            if let Err(reply) = ctx.write_or_raise(base, &bytes)? {
                return Ok(reply);
            }
            Ok(Reply::Return(TRUE))
        }
        Asked::Leave(hwnd) => {
            if ctx.dll().window(hwnd).is_none_or(|window| window.thread != at.thread) {
                return Err(unsupported(API, User32Case::TrackLeaveMissingOrForeign));
            }
            ctx.dll_mut().desktop.tracking = Some(Hwnd(hwnd));
            let (user, _, env) = ctx.parts();
            leave(user, env)?;
            Ok(Reply::Return(TRUE))
        }
        Asked::Other => Err(unsupported(API, User32Case::OtherTrackFlags)),
    }
}
