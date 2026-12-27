//! 手続きが戻った後と、待ちが解けた後と、ファイルを読み終えた後の、user32 の続き。
//!
//! 土台は、どの DLL の続きかだけを知っていて、中身は user32 だけが読む ([`sake::win::leaf`])。

use sake_num::{Absent, OrAbsent};
use crate::hook::HookAfter;
use kome::{ThreadId, WaitOutcome};
use sake_save::Save;

use super::clipboard::ClipStep;
use super::create::CreateStep;
use super::derived::stream::Streaming;
use super::dialog::DialogStep;
use super::msgwait::MsgWait;
use super::paint::PaintSender;
use super::props::PropWalk;
use super::retrieve::{Out, Retrieve};
use super::wintext::other::Text;
use super::{Destruction, Filter, Hwnd, Point, User};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::Dll;
use sake::win::callback::Then;
use super::desk::Desk;
use sake::win::ctx::Ctx;
use sake::win::gui::Beneath;
use sake::win::leaf::{Continues, Continuing, Hooks, Leaf, Proceed, Reads, Waits, enter, then};
use sake::win::{Pending, Reply, state};

/// 続きと待ちとファイルの読み込みを user32 に渡す定め。
pub static LEAF: Leaf = Leaf {
    dll: Dll::User32,
    tables: super::TABLES,
    entries: &super::display::fullscreen::ENTRIES,
    reads: Some(Reads {
        settled: |loans, process, at, finished| super::curfile::settled(&mut enter(loans, process, at)?, finished.file, finished.outcome, finished.data),
        resumed: None,
        forget: |_, _, _| Ok(()),
    }),
    interfaces: &[],
    classes: &[],
    hooks: Hooks {
        waits: Some(Waits {
            woken: |loans, process, at, outcome| woken(&mut enter(loans, process, at)?, outcome),
            forget: |loans, win, thread| {
                <Desk as Beneath>::lend(loans.gui(), win.process()).ok_or(state("user32 の状態"))?.user.waits.remove(&thread);
                Ok(())
            },
        }),
        release_host: Some(|loans, process, env| {
            if let Some(desk) = <Desk as Beneath>::lend(loans.gui(), process) {
                super::page::closed(&mut desk.user, process, env);
            }
        }),
        ..Hooks::NONE
    },
    continues: Some(Proceed::of::<User>()),
};

impl Continuing for User {
    const DLL: Dll = Dll::User32;

    type Next = UserThen;
}

/// 手続きが戻った後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum UserThen {
    /// DispatchMessageA と UpdateWindow が送った WM_PAINT の続き ([`super::paint`])。
    #[save(1)]
    Painted {
        /// 描き直すウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 送った者。
        #[save(2)]
        sender: PaintSender,
    },
    /// CreateWindowExA の続き。
    #[save(2)]
    Create {
        /// 作っているウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 戻ってきたメッセージ。
        #[save(2)]
        step: CreateStep,
    },
    /// WindowFromPoint の送った WM_NCHITTEST の答え ([`super::frompoint`])。
    #[save(3)]
    FromPoint {
        /// 尋ねたウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 画面の点。
        #[save(2)]
        pt: Point,
    },
    /// クリップボードの関数の続き ([`super::clipboard`])。
    #[save(4)]
    Clipboard(#[save(1)] ClipStep),
    /// EnumWindows の次のウィンドウ ([`super::enumerate`])。
    #[save(5)]
    Enumerate,
    /// RICHEDIT の EM_STREAMIN が文書の呼び返しを呼んだ続き ([`super::derived::stream::returned`])。
    #[save(6)]
    Stream(#[save(1)] Streaming),
    /// 順に送るメッセージの列の続き ([`super::seq`])。
    #[save(7)]
    Sequence,
    /// メッセージの取り出しの続き (WM_NCHITTEST・WM_SETCURSOR の戻り)。
    #[save(8)]
    Retrieve(#[save(1)] Retrieve),
    /// DialogBoxParamA の続き ([`super::dialog::step`])。
    #[save(9)]
    Dialog {
        /// 作っているダイアログ。
        #[save(1)]
        hwnd: Hwnd,
        /// 戻ってきたメッセージ。
        #[save(2)]
        step: DialogStep,
    },
    /// DefDlgProcA がダイアログの手続きを呼んだ続き ([`super::dialog::def_dlg_returned`])。
    #[save(10)]
    DefDlg {
        /// ダイアログ。
        #[save(1)]
        hwnd: Hwnd,
        /// メッセージ。
        #[save(2)]
        message: u32,
        /// 引数。
        #[save(3)]
        wparam: u32,
        /// 引数。
        #[save(4)]
        lparam: u32,
        /// DefDlgProcW から呼んだ (既定の処理は W 版)。
        #[save(5, absent = false)]
        wide: bool,
    },
    /// DestroyWindow の続き。
    #[save(11)]
    Destroy(#[save(1)] Box<Destruction>),
    /// EnumPropsA・EnumPropsW・EnumPropsExA・EnumPropsExW の次のプロパティ ([`super::props`])。
    #[save(12)]
    Props(#[save(1)] PropWalk),
    /// GetDlgItemInt の WM_GETTEXT の続き ([`super::dialog::checks`])。
    #[save(13)]
    DialogInt {
        /// 翻訳できた印を書く番地 (NULL なら書かない)。
        #[save(1)]
        translated: Va,
        /// 符号付きで読むか。
        #[save(2)]
        signed: bool,
    },
    /// ウィンドウのフックの関数の戻り ([`super::hook::returned`])。
    #[save(14)]
    Hook(#[save(1)] HookAfter),
    /// 開いたメニューの追跡の輪が送ったメッセージの戻り ([`super::menu::tracking::advance`])。
    #[save(15)]
    MenuLoop,
    /// SendMessageTimeoutA・W の手続きの戻り ([`super::msg::timeout_returned`])。
    #[save(16)]
    Timeout {
        /// 手続きの答えを書く番地 (NULL なら書かない)。
        #[save(1)]
        out: Va,
    },
    /// ボタンが離れるのを待つ一覧の輪が配ったメッセージの戻り。
    #[save(17)]
    PressLoop(#[save(1)] Hwnd),
    /// 一覧の像のリストのために comctl32 を呼んだ戻り ([`super::inherited::listview`])。
    #[save(18)]
    ListImages(#[save(1)] super::inherited::listview::ImageThen),
}

impl UserThen {
    /// 呼び出しの記録に入れる形。
    #[must_use]
    pub fn then(&self) -> Then {
        then::<User>(self)
    }
}

impl Continues for User {
    #[flux_rs::spec(fn(&mut Ctx<User>, UserThen, u32, &[Vec<u8>]) -> Result<Reply, End>)]
    fn returned(ctx: &mut Ctx<'_, '_, User>, next: UserThen, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        let thread = ctx.thread();
        match next {
            UserThen::Painted { hwnd, sender } => super::paint::painted(ctx, hwnd, sender, result),
            UserThen::Create { hwnd, step } => super::create::create_step(ctx, thread, hwnd, step, result, contents),
            UserThen::FromPoint { hwnd, pt } => super::frompoint::answered(ctx, hwnd, pt, result),
            UserThen::Clipboard(step) => super::clipboard::returned(ctx, step),
            UserThen::Enumerate => super::enumerate::returned(ctx, thread, result),
            UserThen::Stream(streaming) => super::derived::stream::returned(ctx, streaming, result, contents),
            UserThen::Sequence => super::seq::returned(ctx, thread, result, contents),
            UserThen::Retrieve(retrieve) => super::retrieve::returned(ctx, thread, retrieve, result),
            UserThen::Dialog { hwnd, step } => super::dialog::step(ctx, thread, hwnd, step, result),
            UserThen::DefDlg { hwnd, message, wparam, lparam, wide } => super::dialog::def_dlg_returned(ctx, wide, hwnd, message, wparam, lparam, result),
            UserThen::Hook(after) => super::hook::returned(ctx, thread, after, result),
            UserThen::MenuLoop => super::menu::tracking::advance(ctx, thread),
            UserThen::PressLoop(hwnd) => super::inherited::listview::awaiting(ctx, thread, hwnd),
            UserThen::ListImages(then) => super::inherited::listview::images_returned(ctx, then, result),
            UserThen::Destroy(it) => super::destroy::resume(ctx, it),
            UserThen::Props(walk) => super::props::returned(ctx, walk, result),
            UserThen::DialogInt { translated, signed } => super::dialog::checks::int_returned(ctx, (translated, signed), contents.first().map(Vec::as_slice).absent(Absent::Empty, &[])),
            UserThen::Timeout { out } => super::msg::timeout_returned(ctx, out, result),
        }
    }
}

/// 関数の中で待っているスレッドの続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Wait {
    /// 別のスレッドのウィンドウへ送った SendMessageA の答えの待機 ([`super::sent`])。受け手が手続きから戻るか終わると解ける。
    #[save(1)]
    Reply,
    /// 別のスレッドのウィンドウへ列の段が送ったメッセージの答えの待機 ([`super::sent::send_step`])。解けると、答えを確かめて列の
    /// 次の段へ進む。
    #[save(2)]
    StepReply,
    /// 別のスレッドのウィンドウの題名を読む GetWindowTextA の答えの待機 ([`super::wintext::other`])。解けると題名を呼ぶ側の入れ物へ写す。
    #[save(3)]
    Text(#[save(1)] Text),
    /// MsgWaitForMultipleObjects と WaitMessage の待機 ([`super::msgwait`])。対象か列の合図か期限で解け、確かめ直す。
    #[save(4)]
    Queue(#[save(1)] MsgWait),
    /// GetMessageA の待機。列に何か入るか、次のタイマの期限で解け、取り出し直す。
    #[save(5)]
    Message {
        /// 取り出したメッセージの渡し先。
        #[save(1)]
        out: Out,
        /// 取り出すメッセージの選び方。
        #[save(2)]
        filter: Filter,
    },
}

impl Wait {
    /// 呼び出したスレッドがこの待ちで止まったと覚え、止まる答えにする。
    ///
    /// # 契約
    /// - 後: 待ちが解けたら [`woken`] がこの待ちを続ける @test(sake::guests msgwait::the_default_host_matches_windows)
    pub(super) fn block(self, ctx: &mut Ctx<'_, '_, User>) -> Reply {
        let thread = ctx.thread();
        ctx.dll_mut().waits.insert(thread, self);
        Reply::Block(Pending::Leaf(Dll::User32))
    }
}

/// 待ちが `outcome` で解けた。
///
/// # 契約
/// - 拒む: 覚えた待ちが無ければ内部の不変条件の違反。続きの拒むもの
/// - 後: [`Wait`] の種類ごとの続きの答え @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests msgwait::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 待ちを外した後で止まる
fn woken(ctx: &mut Ctx<'_, '_, User>, outcome: WaitOutcome) -> Result<Reply, End> {
    let thread = ctx.thread();
    match ctx.dll_mut().waits.remove(&thread).ok_or(state("user32 の待ちの続きが無い"))? {
        Wait::Reply => answered(ctx, thread).map(Reply::Return),
        Wait::StepReply => {
            let value = answered(ctx, thread)?;
            super::seq::returned(ctx, thread, value, &[])
        }
        Wait::Text(text) => {
            let value = answered(ctx, thread)?;
            super::wintext::other::answered(ctx, text, value)
        }
        Wait::Queue(wait) => super::msgwait::woken(ctx, thread, wait, outcome),
        Wait::Message { .. } if outcome == WaitOutcome::Interrupted => Err(state("中断を受け付けない待機が中断された")),
        Wait::Message { out, filter } => super::msg::retrieve(ctx, thread, out, filter),
    }
}

/// 受け手の答え。
fn answered(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId) -> Result<u32, End> {
    let (user, _, env) = ctx.parts();
    super::sent::answered(user, env, thread)
}

#[cfg(test)]
mod tests;
