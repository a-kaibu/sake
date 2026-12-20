//! マウスの離れの追跡: TrackMouseEvent。
//!
//! SDL 1.2 は WM_MOUSEMOVE のたびに TME_LEAVE を頼み、WM_MOUSELEAVE でマウスのフォーカスを失う
//! (guest/track.golden)。追跡するのはデスクトップに一つのウィンドウで、ポインタがそのウィンドウを
//! 出れば WM_MOUSELEAVE を積んで追跡を終える ([`crate::win::user32::input::leave`])。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use crate::win::user32::Hwnd;
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Reply, access_violation};

/// 離れの追跡の関数。
pub static APIS: [Api; 1] = [
    api!(User32, "TrackMouseEvent", track_mouse_event),
];

/// TRACKMOUSEEVENT の大きさ。
const SIZE: u32 = 16;
/// TME_LEAVE・TME_QUERY。
const TME_LEAVE: u32 = 0x0000_0002;
const TME_QUERY: u32 = 0x4000_0000;

/// # 契約
/// - 拒む: TME_LEAVE と TME_QUERY 以外の旗、無いか別のスレッドのウィンドウの TME_LEAVE、kome の失敗なら `End`
/// - 後: 大きさが 16 でなければ ERROR_INVALID_PARAMETER で FALSE。TME_QUERY は大きさ 16、追跡していれば TME_LEAVE とそのウィンドウ (していなければ 0 と NULL)、hover 0 を書いて TRUE。TME_LEAVE はウィンドウを追跡し、ポインタがそのウィンドウの上に無ければ直ぐに WM_MOUSELEAVE を積んで追跡を終え、TRUE (最後のエラーは変えない)。読み書きできなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 追跡を替えた後で WM_MOUSELEAVE を積む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn track_mouse_event(ctx: &mut Ctx<'_, '_, User>, (event,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "TrackMouseEvent";
    let base = Va::new(event);
    let mut bytes = [0u8; 16];
    if let Err(fault) = abi::read_into(ctx.core().process, ctx.env(), base, &mut bytes).or_fault()? {
        return Ok(Reply::Raise(access_violation(at.eip, fault)));
    }
    let [s0, s1, s2, s3, f0, f1, f2, f3, h0, h1, h2, h3, _, _, _, _] = bytes;
    let (size, flags, hwnd) = (u32::from_le_bytes([s0, s1, s2, s3]), u32::from_le_bytes([f0, f1, f2, f3]), u32::from_le_bytes([h0, h1, h2, h3]));
    if size != SIZE {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    match flags {
        TME_QUERY => {
            let tracked = ctx.dll().desktop.tracking;
            let words = [SIZE, if tracked.is_some() { TME_LEAVE } else { 0 }, tracked.map_or(0, |hwnd| hwnd.0), 0];
            let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
            if let Err(fault) = abi::write_bytes(ctx.core().process, ctx.env(), base, &bytes).or_fault()? {
                return Ok(Reply::Raise(access_violation(at.eip, fault)));
            }
            Ok(Reply::Return(TRUE))
        }
        TME_LEAVE => {
            if ctx.dll().window(hwnd).is_none_or(|window| window.thread != at.thread) {
                return Err(unsupported(API, User32Case::TrackLeaveMissingOrForeign));
            }
            ctx.dll_mut().desktop.tracking = Some(Hwnd(hwnd));
            let (user, core, env) = ctx.parts();
            crate::win::user32::input::leave(user, core.process, env)?;
            Ok(Reply::Return(TRUE))
        }
        _ => Err(unsupported(API, User32Case::OtherTrackFlags)),
    }
}
