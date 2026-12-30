//! USER の、メッセージの待ち行列とのやり取り。

use sake::end::End;
use sake::guest::Va;
use sake::win::api::Dll::User32;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::win16::Win16;
use sake_win16::message::{Wide, answers_handle};
use sake_win16_core::records::{self, Posted};
use sake_win16_core::stack::Arg;
use sake_win16_core::system::AfterFlat;

use crate::gate::{Call16, Flat, Reply16, Returned};
use crate::{guest, window};
use crate::message::unshaped;

/// タイマーのメッセージ。
const WM_TIMER: u32 = 0x0113;

/// MSG を 16 ビットの形で書く。PeekMessage が無いと答えたら書かない。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: MSG を 16 ビットの形で書く。PeekMessage が無いと答えたら書かない @test(sake::win16gui messages_travel_through_the_queue)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16, &str) -> Result<Reply16, End>)]
pub(super) fn take_message(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16, name: &'static str) -> Result<Reply16, End> {
    let (&[far, hwnd, first, last], rest) = call.args.split_first_chunk::<4>().ok_or(state("引数の数"))?;
    let mut args = vec![Arg::Bytes(vec![0; records::MESSAGE]), Arg::Value(guest::wide(ctx, hwnd)?), Arg::Value(first), Arg::Value(last)];
    args.extend(rest.iter().copied().map(Arg::Value));
    let peek = u32::from(!rest.is_empty());
    Ok(Reply16::Flat(Flat { dll: User32, name, args, back: AfterFlat::Message, keep: vec![far, peek] }))
}

/// 取り出した MSG を 16 ビットの形で書く。PeekMessage が無いと答えたら書かない。
///
/// # 契約
/// - 拒む: 写しを読めないか、書けなければ `End`
/// - 後: 取り出した MSG を 16 ビットの形で書く。PeekMessage が無いと答えたら書かない @test(sake::win16gui messages_travel_through_the_queue)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Returned) -> Result<u32, End>)]
pub(crate) fn message_back(ctx: &mut Ctx<'_, '_, Win16>, returned: &Returned) -> Result<u32, End> {
    let (&[to, peek], Some(&at)) = (&returned.keep[..], returned.scratch.first()) else { return Err(state("MSG")) };
    if peek == 1 && returned.value == 0 {
        return Ok(0);
    }
    let wide: [u8; records::MESSAGE] = guest::array(ctx, at)?;
    let [hwnd, message, word, long, time, x, y] = records::words(&wide)[..] else { return Err(state("MSG")) };
    // WM_TIMER の lParam はタイマーの手続き。16 ビットの側へは far の番地で渡す。
    let long = if message == WM_TIMER { window::far_procedure(ctx, long)? } else { long };
    let thin = sake_win16::message::narrow(&mut guest::seen(ctx)?, Wide { message, word, long }).map_err(unshaped)?;
    let hwnd = guest::narrow(ctx, hwnd)?;
    let to = Va::new(guest::far(ctx, to)?);
    guest::put(ctx, to, &records::message(Posted { hwnd, time, place: [x, y] }, thin))?;
    Ok(returned.value)
}

/// MSG を 32 ビットの形にして `name` を呼ぶ。
///
/// # 契約
/// - 拒む: 引数の数が違うか、読み書きできない番地か、kome の失敗なら `End`
/// - 後: MSG を 32 ビットの形にして `name` を呼ぶ @test(sake::win16gui messages_travel_through_the_queue)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Call16, &str) -> Result<Reply16, End>)]
pub(super) fn pass_message(ctx: &mut Ctx<'_, '_, Win16>, call: &Call16, name: &'static str) -> Result<Reply16, End> {
    let at = Va::new(guest::far(ctx, call.only()?)?);
    let (Posted { hwnd, time, place: [x, y] }, thin) = records::thin_message(&guest::array(ctx, at)?);
    let wide = sake_win16::message::widen(&guest::seen(ctx)?, thin).map_err(unshaped)?;
    let long = if wide.message == WM_TIMER { window::flat_procedure(ctx, wide.long)? } else { wide.long };
    let fields = [guest::wide(ctx, u32::from(hwnd))?, wide.message, wide.word, long, time, x, y];
    // DispatchMessage の答えは手続きの答え。TranslateMessage は BOOL。
    let back = if name == "DispatchMessageA" && answers_handle(wide.message) { AfterFlat::Handle } else { AfterFlat::Plain };
    Ok(Reply16::Flat(Flat { dll: User32, name, args: vec![Arg::Bytes(records::bytes(&fields))], back, keep: Vec::new() }))
}
