//! 送ったメッセージの手続きが戻った後の確かめ。

use std::collections::VecDeque;

use kome::ThreadId;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use sake_user32_core::answered::Contents;

use super::coords::window_bounds;
use super::focus::settle;
use super::param::Lent;
use super::{API, Check, Done, Step, answers, calc, next};
use crate::User;
use crate::cases::User32Case;
use crate::sent::Sender;

/// 送ったメッセージの手続きが戻った。
///
/// # 契約
/// - 拒む: 送っている列か送った記録が無い、確かめる値が 0、または手続きが WINDOWPOS を書き換えれば `End`
/// - 後: 送った DC を消し、結果を確かめて (消去の印を書き) 次の段を処理する @test(the_gui_scenario_matches_windows)
/// - 失敗: 変えうる ctx — 送った記録を取り出した後で止まる @test(an_unmappable_host_failure_stops_the_run)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
    let mut sent = sequence.sent.take().ok_or(state("送ったメッセージの記録が無い"))?;
    let first = contents.first().map(Vec::as_slice);
    match sent.check {
        Check::Nothing => {}
        Check::Succeed => ctx.set_last_error(sake::win::error::WinError::SUCCESS)?,
        Check::Answer => {
            if let Some(Step::Dialog { answer, .. } | Step::List { answer, .. } | Step::Tab { answer, .. }) = sequence.steps.front_mut() {
                *answer = result;
            }
        }
        Check::ListText(image, wanted) => answers::listed(ctx, thread, first, (image, wanted))?,
        Check::DefaultMinMax(hwnd) => {
            let window = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
            let era = crate::frame::era(API, ctx.core())?;
            let sent = crate::frame::min_max(ctx.dll().desktop.screen(), crate::frame::window_insets(API, era, window, ctx.dll().roles.of(hwnd))?);
            if first != Some(sent.as_slice()) {
                return Err(unsupported(API, User32Case::MaximizeSizeChanged));
            }
        }
        Check::FramePainted(hwnd) => {
            if let Some(paint) = ctx.dll_mut().paints.get_mut(hwnd) {
                paint.border.painted();
            }
            settle(ctx, hwnd)?;
        }
        Check::Fill { hwnd, dc } => {
            if ctx.dll().window(hwnd.0).is_some() {
                let area = window_bounds(ctx, hwnd)?;
                let side = |length: i64| i32::try_from(length).map_err(|_| state("クライアントの長さが 32 ビットに収まらない"));
                crate::needs::erase_background(ctx, dc, sake_gdi32::ClassBrush::Handle(result), side(area.right)?, side(area.bottom)?)?;
            }
        }
        Check::Measured(list) => crate::derived::list::measured(ctx, list, first.ok_or(state("MEASUREITEMSTRUCT"))?)?,
        Check::Colored { hwnd, dc } => crate::control::scrollbar::colored(ctx, hwnd, dc, result)?,
        Check::Track(hwnd) => {
            let rect = ctx.dll().placing.get(&hwnd).copied().ok_or(state("移す先の長方形が無い"))?;
            let tracked = first.and_then(|info| crate::frame::tracked(rect, info)).ok_or(state("WM_GETMINMAXINFO の MINMAXINFO"))?;
            ctx.dll_mut().placing.insert(hwnd, tracked);
        }
        Check::CalcSize(hwnd) => {
            let (rect, client) = calc::calculated(ctx, hwnd, first)?;
            let (user, surfaces, _) = crate::needs::surfaces(ctx);
            user.windows.place(surfaces, hwnd, rect, client).ok_or(state("移すウィンドウが無い"))?;
        }
        Check::BatchCalc(hwnd) => {
            let (rect, client) = calc::calculated(ctx, hwnd, first)?;
            let front = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).and_then(|sequence| sequence.steps.front_mut());
            let Some(Step::Postpone(commit)) = front else {
                return Err(state("束の大きさの答えを受ける段が無い"));
            };
            commit.change = crate::defer::Change::Place { hwnd, rect, client };
        }
        Check::Resize(hwnd) => {
            let (rect, client) = calc::calculated(ctx, hwnd, first)?;
            crate::reshape::resize(ctx, hwnd, rect, client)?;
        }
        Check::Expect(expect) => expect.accept(result).map_err(|case| unsupported(API, case))?,
        Check::Requested(hwnd) | Check::Batched(hwnd) => {
            let batched = matches!(sent.check, Check::Batched(_));
            let asked = first.ok_or(state("WM_WINDOWPOSCHANGING の WINDOWPOS"))?;
            let (sent, _) = sent.fixed.ok_or(state("WM_WINDOWPOSCHANGING の WINDOWPOS"))?;
            let mut steps = crate::place::requested(ctx, hwnd, &sent, asked)?;
            if batched {
                steps = crate::defer::held(ctx.dll_mut(), steps)?;
            }
            let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
            for step in steps.into_iter().rev() {
                sequence.steps.push_front(step);
            }
            return next(ctx, thread);
        }
        Check::MenuInit(hwnd) => crate::menu::init::check_init(ctx.dll(), hwnd, result)?,
        Check::ParentHandles => if result != 0 {
            (sequence.done, sequence.steps) = (Done::Value(sake::win::api::TRUE), VecDeque::new());
        },
        Check::Icon { hwnd, kind } => {
            if let Some(step) = crate::caption::answered(ctx.dll_mut(), hwnd, kind, result) {
                let sequence = ctx.dll_mut().sequences.get_mut(&thread).and_then(|stack| stack.last_mut()).ok_or(state("送っている列が無い"))?;
                sequence.steps.push_front(step);
            }
        }
        Check::Reply(sender) => {
            let replied = crate::msg::queue(ctx.dll_mut(), thread)?.replying.end(Sender::Waiting(sender)).ok_or(state("返った手続きの送り手が一番内側の送り手でない"))?;
            // ReplyMessage で先に答えた送り手は、もう待っていない。
            if !replied {
                let (user, _, env) = ctx.parts();
                crate::sent::answer(user, env, sender, result)?;
            }
        }
        Check::Notify => {
            crate::msg::queue(ctx.dll_mut(), thread)?.replying.end(Sender::Notify).ok_or(state("返った手続きの知らせが一番内側の送り手でない"))?;
        }
        Check::Erase(hwnd) => {
            if let Some(paint) = ctx.dll_mut().paints.get_mut(hwnd) {
                paint.erase = false;
                paint.unerased = result == 0;
            }
        }
        Check::Control { control, part } => {
            let Some(Lent::Dc(dc)) = sent.lent else { return Err(state("コントロールの DC が無い")) };
            crate::control::paint::draw(ctx, control, part, dc, result)?;
            // 中の Edit の背景を描いた DC は、文字の問いまで持っておく ([`crate::control::tinted`])。
            if crate::control::tinted::holds(ctx.dll(), control, dc) {
                sent.lent = None;
            }
        }
    }
    // 描く確かめが使い終わってから消す。
    match sent.lent {
        Some(Lent::Dc(dc)) => crate::needs::discard_dc(ctx, dc),
        Some(Lent::Region(region)) => crate::needs::discard_region(ctx, region),
        None => {}
    }
    if let Some((bytes, fixed)) = sent.fixed {
        fixed.unchanged(Contents { sent: &bytes, got: first }).map_err(|case| unsupported(API, case))?;
    }
    next(ctx, thread)
}
