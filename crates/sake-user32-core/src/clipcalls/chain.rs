//! 閉じる・見る窓の鎖・空にする。

use core::marker::PhantomData;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::{Clip, ClipAsk, ClipReply, NOT_OPEN, WM_CHANGECBCHAIN, WM_DESTROYCLIPBOARD, WM_DRAWCLIPBOARD, opened, send, wrong_reply};
use super::cases::ClipboardCase;
use crate::cases::User32Case;
use crate::clipboard::{Notice, PlacedBlock};
use crate::stray::missing;

/// 知らせの途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Announcing {
    /// WM_DRAWCLIPBOARD を送った。
    Drawn {
        /// 知らせ。
        notice: Notice<Hwnd>,
        /// 知らせた後の答え。
        value: u32,
    },
    /// 投函した。
    Posted {
        /// 知らせた後の答え。
        value: u32,
    },
}

/// 中身が変わったことを知らせ、済めば `value` を返す。
///
/// # 契約
/// - 拒む: 別のスレッドの見る窓
/// - 後: 見る窓があれば WM_DRAWCLIPBOARD (wParam は持ち主) を送る。無ければ投函する @test(sake::guests clipboard2::the_default_host_matches_windows)
/// - 順序: 送ってから投函する
fn announce(clip: &Clip<'_>, notice: Notice<Hwnd>, value: u32) -> Result<Step<ClipAsk, Announcing>, Halt> {
    let Some(viewer) = notice.viewer else { return Ok(Step::Ask(ClipAsk::Post(notice), Announcing::Posted { value })) };
    let owner = notice.owner.map(|owner| owner.0).absent(Absent::Unset, 0);
    let ask = send(clip, viewer, WM_DRAWCLIPBOARD, (owner, 0))?;
    Ok(Step::Ask(ask, Announcing::Drawn { notice, value }))
}

/// 知らせの続き。
fn announced(next: Announcing, reply: ClipReply) -> Result<Step<ClipAsk, Announcing>, Halt> {
    match (next, reply) {
        (Announcing::Drawn { notice, value }, ClipReply::Value(_)) => Ok(Step::Ask(ClipAsk::Post(notice), Announcing::Posted { value })),
        (Announcing::Posted { value }, ClipReply::Done) => Ok(Step::Done(Answer::new(value))),
        (Announcing::Drawn { .. } | Announcing::Posted { .. }, ClipReply::Value(_) | ClipReply::Done | ClipReply::Block(_) | ClipReply::Moveable(_) | ClipReply::Made(_)) => wrong_reply(),
    }
}

/// 中身を変えて知らせる関数の、知らせる前の一手。
pub trait Begin {
    /// 引数。
    type Args: PortableArgs;

    /// 中身か見る窓を変え、知らせる。
    ///
    /// # Errors
    /// 拒む使い方。
    fn begin(clip: Clip<'_>, args: Self::Args) -> Result<Step<ClipAsk, Announcing>, Halt>;
}

/// `B` の一手の後に知らせる関数。
pub struct Announce<B>(PhantomData<B>);

impl<B: Begin> Operation for Announce<B> {
    type Args = B::Args;
    type State<'a> = Clip<'a>;
    type Ask = ClipAsk;
    type Next = Announcing;

    fn start(clip: Clip<'_>, args: B::Args) -> Result<Step<ClipAsk, Announcing>, Halt> {
        B::begin(clip, args)
    }

    fn resume(_: Clip<'_>, next: Announcing, reply: ClipReply) -> Result<Step<ClipAsk, Announcing>, Halt> {
        announced(next, reply)
    }
}

/// CloseClipboard の一手。
pub struct Closing;

impl Begin for Closing {
    type Args = ();

    fn begin(clip: Clip<'_>, (): ()) -> Result<Step<ClipAsk, Announcing>, Halt> {
        if !opened(&clip) {
            return Ok(Step::Done(Answer::fail(NOT_OPEN, FALSE)));
        }
        match clip.board.close() {
            Some(notice) => announce(&clip, notice, TRUE),
            None => Ok(Step::Done(Answer::new(TRUE))),
        }
    }
}

/// SetClipboardViewer の一手。
pub struct Joining;

impl Begin for Joining {
    type Args = (Hwnd,);

    fn begin(clip: Clip<'_>, (hwnd,): (Hwnd,)) -> Result<Step<ClipAsk, Announcing>, Halt> {
        if hwnd.0 != 0 {
            let Some(window) = clip.windows.get(&hwnd) else { return Ok(Step::Done(missing(&clip.strays, hwnd, 0)?)) };
            if window.thread != clip.thread {
                return Err(Halt::Refused(User32Case::OtherThreadsWindow.into()));
            }
        }
        let head = if hwnd.0 == 0 { None } else { Some(hwnd) };
        let previous = clip.board.set_viewer(head).map(|previous| previous.0).absent(Absent::Unset, 0);
        let notice = clip.board.notice();
        announce(&clip, notice, previous)
    }
}

/// CloseClipboard。
pub type CloseClipboard = Announce<Closing>;
/// SetClipboardViewer。
pub type SetClipboardViewer = Announce<Joining>;

/// ChangeClipboardChain の WM_CHANGECBCHAIN を送った。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Chained;

/// ChangeClipboardChain。
pub struct ChangeClipboardChain;

impl Operation for ChangeClipboardChain {
    type Args = (Hwnd, Hwnd);
    type State<'a> = Clip<'a>;
    type Ask = ClipAsk;
    type Next = Chained;

    fn start(clip: Clip<'_>, (removed, next): (Hwnd, Hwnd)) -> Result<Step<ClipAsk, Chained>, Halt> {
        if clip.windows.get(&removed).is_none() {
            return Ok(Step::Done(missing(&clip.strays, removed, FALSE)?));
        }
        if next.0 != 0 && clip.windows.get(&next).is_none() {
            return Err(Halt::Refused(User32Case::MissingWindow.into()));
        }
        match clip.board.viewer() {
            Some(head) if head == removed => {
                clip.board.set_viewer(if next.0 == 0 { None } else { Some(next) });
                Ok(Step::Done(Answer::new(TRUE)))
            }
            Some(head) => Ok(Step::Ask(send(&clip, head, WM_CHANGECBCHAIN, (removed.0, next.0))?, Chained)),
            None => Ok(Step::Done(Answer::new(FALSE))),
        }
    }

    fn resume(_: Clip<'_>, Chained: Chained, reply: ClipReply) -> Result<Step<ClipAsk, Chained>, Halt> {
        match reply {
            ClipReply::Value(value) => Ok(Step::Done(Answer::new(value))),
            ClipReply::Done | ClipReply::Block(_) | ClipReply::Moveable(_) | ClipReply::Made(_) => wrong_reply(),
        }
    }
}

/// 空にする途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Emptying {
    /// WM_DESTROYCLIPBOARD を送った。
    Told,
    /// 前の手を一つ解放した。残りは `rest`。
    Freed {
        /// 解放していない手。
        rest: Vec<PlacedBlock>,
    },
}

/// 残りの手を順に解放し、尽きれば TRUE。
///
/// # 契約
/// - 拒む: 別のプロセスの手
/// - 後: 先頭を解放する頼み、空なら TRUE @test(sake::guests clipboard::the_default_host_matches_windows)
fn freeing(clip: &Clip<'_>, mut rest: Vec<PlacedBlock>) -> Result<Step<ClipAsk, Emptying>, Halt> {
    let Some(first) = rest.pop() else { return Ok(Step::Done(Answer::new(TRUE))) };
    let Some(handle) = first.within(clip.process) else { return Err(Halt::Refused(ClipboardCase::OtherProcess.into())) };
    Ok(Step::Ask(ClipAsk::Free { handle }, Emptying::Freed { rest }))
}

/// 空にして、置いた手と作った手を解放する。
fn emptied(clip: &mut Clip<'_>) -> Result<Step<ClipAsk, Emptying>, Halt> {
    let mut rest = clip.board.empty();
    rest.reverse();
    freeing(clip, rest)
}

/// EmptyClipboard。
pub struct EmptyClipboard;

impl Operation for EmptyClipboard {
    type Args = ();
    type State<'a> = Clip<'a>;
    type Ask = ClipAsk;
    type Next = Emptying;

    fn start(mut clip: Clip<'_>, (): ()) -> Result<Step<ClipAsk, Emptying>, Halt> {
        if !opened(&clip) {
            return Ok(Step::Done(Answer::fail(NOT_OPEN, FALSE)));
        }
        match clip.board.owner() {
            Some(owner) => Ok(Step::Ask(send(&clip, owner, WM_DESTROYCLIPBOARD, (0, 0))?, Emptying::Told)),
            None => emptied(&mut clip),
        }
    }

    fn resume(mut clip: Clip<'_>, next: Emptying, reply: ClipReply) -> Result<Step<ClipAsk, Emptying>, Halt> {
        match (next, reply) {
            (Emptying::Told, ClipReply::Value(_)) => emptied(&mut clip),
            (Emptying::Freed { rest }, ClipReply::Done) => freeing(&clip, rest),
            (Emptying::Told | Emptying::Freed { .. }, ClipReply::Value(_) | ClipReply::Done | ClipReply::Block(_) | ClipReply::Moveable(_) | ClipReply::Made(_)) => wrong_reply(),
        }
    }
}
