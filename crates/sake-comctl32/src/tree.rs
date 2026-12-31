//! SysTreeView32 の手続き (sakecomctl32 の TreeProc) の頼みの運び方。メッセージの扱いは
//! [`sake_comctl32_core::tree::control`] が持つ。

use core::fmt::Debug;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::Dll;
use sake::win::callback::{Arg, Callback, Then};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_comctl32_core::tree::control::{Call, Facts, Forward, Replied, View};
use sake_save::Save;
use sake_user32::{Family, User};
use sake_winapi::guest::Guest;

use crate::Comctl32;

mod draw;

const API: &str = "TreeProc";
/// PAINTSTRUCT の大きさ。
const PAINTSTRUCT: usize = 64;
/// WM_NOTIFY。
const WM_NOTIFY: u32 = 0x004E;
/// MSG の大きさ。
const MSG: usize = 28;
/// PM_REMOVE。
const PM_REMOVE: u32 = 0x0001;
/// SB_VERT。
const SB_VERT: u32 = 1;

/// 木の一覧の手続きの借りるもの。
pub(crate) fn tree_view<'a>(ctx: &'a mut Ctx<'_, '_, Comctl32>) -> View<'a> {
    let process = ctx.process();
    let (own, _, _, env) = ctx.layers();
    View { trees: &mut own.trees, guest: Guest::new(env, process) }
}

/// ウィンドウ `hwnd` の様子。無いウィンドウは `None`。
fn facts(ctx: &Ctx<'_, '_, Comctl32>, hwnd: sake::win::args::Hwnd) -> Option<Facts> {
    let user = &ctx.under().user;
    let window = user.window(hwnd.0)?;
    let input = sake_user32::controls::input(user, hwnd)?;
    let (parent, id) = match window.family {
        Family::Child { parent, id } => (Some(parent), id),
        Family::Top | Family::Owned { .. } => (None, 0),
    };
    let size = crate::status::extent(window.client());
    Some(Facts { parent, id, style: window.style, client: (size.width, size.height), focused: input.focused, control: input.control, time: input.time })
}

/// user32 の関数 `name` を `args` で呼び、戻ったら `then`。
fn call(ctx: &mut Ctx<'_, '_, Comctl32>, name: &str, args: Vec<Arg>, then: Then) -> Result<Reply, End> {
    let target = ctx.whole().0.api_gate(Dll::User32, name)?;
    Ok(Reply::Call(Callback { target, args, then }))
}

impl Carry<Comctl32> for Call {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Comctl32>, keep: Keep<N>) -> Result<Carried<Replied, N>, End> {
        let value = |value| Replied::Value(value);
        let reply = match self {
            Self::Facts(hwnd) => Replied::Facts(facts(ctx, hwnd)),
            Self::Font => value(sake_user32::controls::create(&mut ctx.on::<User>())?.0),
            Self::Measure { font, text } => {
                let (width, _) = sake_user32::controls::size(&mut ctx.on::<User>(), API, sake_gdi32::Hgdi(font), &text)?;
                value(width.cast_unsigned())
            }
            Self::Scrollbar { hwnd, shown } => {
                let args = vec![Arg::Value(hwnd.0), Arg::Value(SB_VERT), Arg::Value(u32::from(shown))];
                return call(ctx, "ShowScrollBar", args, keep.then()).map(Carried::Later);
            }
            Self::Tall(font) => {
                let (tall, _) = sake_user32::controls::tall_and_leading(&mut ctx.on::<User>(), API, sake_gdi32::Hgdi(font))?;
                value(tall.cast_unsigned())
            }
            Self::BeginPaint(hwnd) => {
                let args = vec![Arg::Value(hwnd.0), Arg::Block(vec![0; PAINTSTRUCT])];
                return call(ctx, "BeginPaint", args, keep.then()).map(Carried::Later);
            }
            Self::EndPaint { hwnd, block } => {
                let args = vec![Arg::Value(hwnd.0), Arg::Block(block)];
                return call(ctx, "EndPaint", args, keep.then()).map(Carried::Later);
            }
            Self::ImageSize(list) => {
                let size = crate::imagelist::shaping::size(ctx, API, list)?;
                value(size)
            }
            Self::Invalidate(hwnd) => {
                let args = vec![Arg::Value(hwnd.0), Arg::Value(0), Arg::Value(0)];
                return call(ctx, "InvalidateRect", args, keep.then()).map(Carried::Later);
            }
            Self::Draw(canvas) => {
                draw::draw(ctx, &canvas)?;
                value(0)
            }
            Self::Focus(hwnd) => return call(ctx, "SetFocus", vec![Arg::Value(hwnd.0)], keep.then()).map(Carried::Later),
            Self::Capture(hwnd) => return call(ctx, "SetCapture", vec![Arg::Value(hwnd.0)], keep.then()).map(Carried::Later),
            Self::Release => return call(ctx, "ReleaseCapture", Vec::new(), keep.then()).map(Carried::Later),
            Self::Wait => return call(ctx, "WaitMessage", Vec::new(), keep.then()).map(Carried::Later),
            Self::MessagePos => return call(ctx, "GetMessagePos", Vec::new(), keep.then()).map(Carried::Later),
            Self::Peek => {
                let args = vec![Arg::Block(vec![0; MSG]), Arg::Value(0), Arg::Value(0), Arg::Value(0), Arg::Value(PM_REMOVE)];
                return call(ctx, "PeekMessageW", args, keep.then()).map(Carried::Later);
            }
            Self::Dispatch(block) => return call(ctx, "DispatchMessageW", vec![Arg::Block(block)], keep.then()).map(Carried::Later),
            Self::Quit(block) => {
                let code = block.get(8..).and_then(|rest| rest.first_chunk::<4>()).map(|bytes| u32::from_le_bytes(*bytes)).ok_or_else(|| state("WM_QUIT の MSG が短い"))?;
                return call(ctx, "PostQuitMessage", vec![Arg::Value(code)], keep.then()).map(Carried::Later);
            }
            Self::Screen { hwnd, at } => {
                let block = [at.x.to_le_bytes(), at.y.to_le_bytes()].concat();
                return call(ctx, "ClientToScreen", vec![Arg::Value(hwnd.0), Arg::Block(block)], keep.then()).map(Carried::Later);
            }
            Self::Delete(font) => {
                sake_user32::controls::delete(&mut ctx.on::<User>(), sake_gdi32::Hgdi(font));
                value(0)
            }
            Self::Tell { parent, id, block } => {
                let args = vec![Arg::Value(parent.0), Arg::Value(WM_NOTIFY), Arg::Value(id), Arg::Block(block)];
                return call(ctx, "SendMessageA", args, keep.then()).map(Carried::Later);
            }
            Self::Send { to, hwnd, message, wparam, lparam } => {
                let name = match to {
                    Forward::Send => "SendMessageA",
                    Forward::Default => "DefWindowProcA",
                };
                let args = vec![Arg::Value(hwnd.0), Arg::Value(message), Arg::Value(wparam), Arg::Value(lparam)];
                return call(ctx, name, args, keep.then()).map(Carried::Later);
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Replied, End> {
        match arrived {
            Arrived::Long(..) => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
            Arrived::Returned(result, blocks) => Ok(match blocks.first() {
                Some(block) => Replied::Told { result, block: block.clone() },
                None => Replied::Value(result),
            }),
            Arrived::Woken(_) => Err(state("手続きの戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}
