//! 列挙の三つの関数。

use core::marker::PhantomData;

use kome::ThreadId;
use sake_winapi::args::{Hwnd, Param, ThreadNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::{EnumAsk, EnumReply, Next, Reach, View, Walk, advance, broken, every, listed_top, refuse_lists, refused, returned, top_reach};
use crate::cases::User32Case;
use crate::stray::missing;

/// 列挙の始め方。
pub trait Opening {
    /// 引数。
    type Args: PortableArgs;

    /// 並びを作る。呼ばずに答えるなら `Err` の中の答え。
    ///
    /// # Errors
    /// 扱わない使い方。
    fn open(view: &mut View<'_>, args: Self::Args) -> Result<Result<(Walk, u32), Answer>, Halt>;
}

/// 始め方 `O` で並びを作り、呼び返しを順に呼ぶ列挙。
pub struct Listing<O>(PhantomData<O>);

impl<O: Opening> Operation for Listing<O> {
    type Args = O::Args;
    type State<'a> = View<'a>;
    type Ask = EnumAsk;
    type Next = Next;

    fn start(mut view: View<'_>, args: O::Args) -> Result<Step<EnumAsk, Next>, Halt> {
        match O::open(&mut view, args)? {
            Ok((walk, empty)) => advance(&view, walk, empty),
            Err(answer) => Ok(Step::Done(answer)),
        }
    }

    fn resume(view: View<'_>, next: Next, reply: EnumReply) -> Result<Step<EnumAsk, Next>, Halt> {
        returned(&view, next, reply)
    }
}

/// `EnumWindows` の始め方。
pub struct TopLevel;

impl Opening for TopLevel {
    type Args = (Va, Param);

    fn open(view: &mut View<'_>, (proc, data): (Va, Param)) -> Result<Result<(Walk, u32), Answer>, Halt> {
        let (rest, beyond) = every(view, Reach::Tops)?;
        Ok(Ok((Walk { proc: proc.get(), data: data.0, rest, beyond }, TRUE)))
    }
}

/// `EnumChildWindows` の始め方。
pub struct Children;

impl Opening for Children {
    type Args = (Hwnd, Va, Param);

    fn open(view: &mut View<'_>, (parent, proc, data): (Hwnd, Va, Param)) -> Result<Result<(Walk, u32), Answer>, Halt> {
        let (rest, beyond, empty) = if let Some(reach) = top_reach(parent.0) {
            let (rest, beyond) = every(view, reach)?;
            (rest, beyond, TRUE)
        } else {
            if !view.catalog.windows().contains_key(&parent) {
                return Ok(Err(missing(view.catalog, parent, FALSE)?));
            }
            let mut rest = view.catalog.windows().descendants(parent);
            rest.reverse();
            (rest, false, FALSE)
        };
        Ok(Ok((Walk { proc: proc.get(), data: data.0, rest, beyond }, empty)))
    }
}

/// `EnumWindows`。
pub type EnumWindows = Listing<TopLevel>;
/// `EnumChildWindows`。
pub type EnumChildWindows = Listing<Children>;

/// `EnumThreadWindows`。
pub struct EnumThreadWindows;

impl Operation for EnumThreadWindows {
    type Args = (ThreadNumber, Va, Param);
    type State<'a> = View<'a>;
    type Ask = EnumAsk;
    type Next = Next;

    fn start(_: View<'_>, (id, proc, data): (ThreadNumber, Va, Param)) -> Result<Step<EnumAsk, Next>, Halt> {
        if id.0 == 0 {
            return Err(refused(User32Case::EnumThreadZero));
        }
        Ok(Step::Ask(EnumAsk::Thread(id.0), Next::Thread { proc: proc.get(), data: data.0 }))
    }

    fn resume(view: View<'_>, next: Next, reply: EnumReply) -> Result<Step<EnumAsk, Next>, Halt> {
        let (Next::Thread { proc, data }, EnumReply::Thread(found)) = (&next, reply) else {
            return returned(&view, next, reply);
        };
        let (proc, data) = (*proc, *data);
        let known = |thread: &ThreadId| *thread == view.thread || view.catalog.queued(*thread) || view.catalog.windows().values().any(|window| window.thread == *thread);
        let Some(thread) = found.filter(known) else {
            return Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, TRUE)));
        };
        refuse_lists(view.catalog)?;
        let mut order = Vec::new();
        for hwnd in view.catalog.listing() {
            let window = view.catalog.windows().get(&hwnd).ok_or_else(broken)?;
            if window.thread == thread && listed_top(view.catalog, hwnd)? {
                order.push(hwnd);
            }
        }
        order.extend(view.catalog.ime_listed(thread, view.japanese)?);
        order.reverse();
        advance(&view, Walk { proc, data, rest: order, beyond: false }, TRUE)
    }
}
