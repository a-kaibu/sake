//! スレッドの、活性・フォーカス・捕まえ・挿入点の欄 (user32 の `GetGUIThreadInfo`) と、最後に活性だった持たれるウィンドウ
//! (`GetLastActivePopup`)。
//!
//! Windows 実機 (guest/wininfo.golden・guest/guiinfo.golden・guest/lastpopup.golden・guest/threadinfo.golden) で測った規則:
//! - GetGUIThreadInfo は cbSize が 48 でないか、番号のスレッドが無いか、メッセージの列をまだ持たない
//!   別のスレッドなら、何も書かずに ERROR_INVALID_PARAMETER で FALSE。
//! - 挿入点の長方形は最後に置いた位置からの大きさで、0 の幅と高さは 1。挿入点が無ければ全て 0。
//! - 最後に活性だったウィンドウは、持ち主を辿った一番上のウィンドウだけが覚える。持たれるウィンドウは、さらに持つウィンドウが
//!   活性でも自分を返す。覚えたウィンドウが壊れればその持ち主に替わり、隠れただけでは変わらない。

#[cfg(kani)]
mod proofs;

use std::collections::BTreeMap;

use kome::ThreadId;

use crate::end::End;
use crate::guest::{Va, le_bytes};
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;

use super::{Family, Hwnd};

/// スレッドの欄の関数。
pub static APIS: [Api; 2] = [
    api!(User32, "GetGUIThreadInfo", get_gui_thread_info),
    api!(User32, "GetLastActivePopup", get_last_active_popup),
];

/// 拒む使い方を伝えるときの名前。
const API: &str = "GetGUIThreadInfo";

/// GUITHREADINFO の cbSize。
const INFO_SIZE: u32 = 48;

/// 持ち主を辿った一番上のウィンドウごとの、最後に活性だった持たれるウィンドウ (一番上のウィンドウ自身なら入れない)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Popups(BTreeMap<Hwnd, Hwnd>);

/// 最後に活性だったウィンドウとして覚え終わったウィンドウ。[`Popups::activated`] だけが作り、ウィンドウを活性にする
/// `Activation::activate` と `Activation::activate_behind` はこれしか受けないので、覚えずに活性にする所は書けない。
///
/// ```compile_fail,E0423
/// let _ = sake::win::user32::threadinfo::Noted(sake::win::user32::Hwnd(1));
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Noted(Hwnd);

impl Noted {
    /// 覚えたウィンドウ。
    ///
    /// # 契約
    /// - 後: 活性になるウィンドウ @kani(user_activation_changes)
    #[must_use]
    #[flux_rs::spec(fn(Noted) -> Hwnd)]
    pub const fn hwnd(self) -> Hwnd {
        self.0
    }
}

impl Popups {
    /// 一番上の持ち主が `root` のウィンドウ `hwnd` が活性になった。
    ///
    /// # 契約
    /// - 後: `root` の答えは `hwnd`。覚えた印を返す @test(sake::guests guiinfo::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Popups, Hwnd, Hwnd) -> Noted)]
    pub(super) fn activated(&mut self, root: Hwnd, hwnd: Hwnd) -> Noted {
        if root == hwnd {
            self.0.remove(&root);
        } else {
            self.0.insert(root, hwnd);
        }
        Noted(hwnd)
    }

    /// 持ち主 `root` の、最後に活性だったウィンドウ。
    ///
    /// # 契約
    /// - 後: 覚えたウィンドウ、無ければ `root` @test(sake::guests guiinfo::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Popups, Hwnd) -> Hwnd)]
    fn last(&self, root: Hwnd) -> Hwnd {
        self.0.get(&root).copied().unwrap_or(root)
    }

    /// 持ち主 `owner` に持たれる (持ち主が無ければ `None`) ウィンドウ `hwnd` が無くなった。
    ///
    /// # 契約
    /// - 後: 一番上の持ち主としての `hwnd` を忘れ、最後に活性だったのが `hwnd` なら `owner` とする (隠れただけでは変わらない) @test(sake::guests lastpopup::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Popups, Hwnd, Option<Hwnd>))]
    pub fn forget(&mut self, hwnd: Hwnd, owner: Option<Hwnd>) {
        self.0.retain(|root, last| {
            let left = left(*root, *last, (hwnd, owner));
            *last = left.unwrap_or(*last);
            left.is_some()
        });
    }
}

/// 一番上のウィンドウ `root` の最後に活性だったウィンドウ `last` が、`owner` に持たれるウィンドウ `gone` の無くなった後に替わるもの。
///
/// # 契約
/// - 拒む: 答えが `root` 自身になるか、`root` が無くなれば `None`
/// - 後: `last` が `gone` ならその持ち主、他は `last` @kani(user_popup_after_loss)
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(Hwnd, Hwnd, (Hwnd, Option<Hwnd>)) -> Option<Hwnd>)]
fn left(root: Hwnd, last: Hwnd, (gone, owner): (Hwnd, Option<Hwnd>)) -> Option<Hwnd> {
    let next = if last == gone { owner? } else { last };
    (root != gone && next != root).then_some(next)
}

impl User {
    /// ウィンドウ `hwnd` を活性にする (`behind` なら前面は他のアプリのまま)。活性にする所は全てここを通る。
    ///
    /// # 契約
    /// - 後: 活性のウィンドウは `hwnd` で、`behind` なら前面でない。持ち主を辿った一番上のウィンドウの、最後に活性だったウィンドウも `hwnd` @test(sake::guests guiinfo::the_default_host_matches_windows)
    /// - 変える: self.desktop
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut User, Hwnd, bool))]
    pub(super) fn activate(&mut self, hwnd: Hwnd, behind: bool) {
        let mut root = hwnd;
        while let Some(Family::Owned { owner }) = self.windows.get(&root).map(|window| window.family) {
            root = owner;
        }
        let noted = self.desktop.popups.activated(root, hwnd);
        if behind {
            self.desktop.activation.activate_behind(noted);
        } else {
            self.desktop.activation.activate(noted);
        }
    }
}

/// `hwnd` をスレッド `thread` が作っていればそのハンドル、他は 0。
///
/// # 契約
/// - 後: `thread` の作ったウィンドウならハンドル、他は 0 @test(sake::guests guiinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, ThreadId, Option<Hwnd>) -> u32)]
fn owned_by(user: &User, thread: ThreadId, hwnd: Option<Hwnd>) -> u32 {
    hwnd.filter(|hwnd| user.window(hwnd.0).is_some_and(|window| window.thread == thread)).map_or(0, |hwnd| hwnd.0)
}

/// このプロセスの番号 `id` のスレッド。
///
/// # 契約
/// - 拒む: 無いか、呼んだスレッドの他でメッセージの列をまだ持たなければ `None`
/// - 後: 番号 `id` のスレッド @test(sake::guests threadinfo::the_default_host_matches_windows) @test(sake::guests queuestat::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, u32) -> Option<ThreadId>)]
pub(super) fn thread_with_queue(ctx: &Ctx<'_, '_, User>, id: u32) -> Option<ThreadId> {
    let found = ctx.core().threads.iter().find(|(_, entry)| entry.id == id).map(|(thread, _)| *thread);
    found.filter(|thread| *thread == ctx.thread() || ctx.dll().queues.get(thread).is_some())
}

/// 番号 `id` のスレッド (0 は前面のウィンドウのスレッド)。
///
/// # 契約
/// - 拒む: 番号 0 で、別のスレッドのウィンドウが前面へ来る途中か、このアプリのウィンドウが前面でなければ `Unsupported`
/// - 後: このプロセスの番号 `id` のスレッド。無いか、呼んだスレッドの他でメッセージの列をまだ持たなければ `None` @test(sake::guests threadinfo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, u32) -> Result<Option<ThreadId>, End>)]
fn asked_thread(ctx: &Ctx<'_, '_, User>, id: u32) -> Result<Option<ThreadId>, End> {
    if id != 0 {
        return Ok(thread_with_queue(ctx, id));
    }
    let activation = &ctx.dll().desktop.activation;
    if activation.coming().is_some() {
        return Err(unsupported(API, User32Case::ForegroundComing));
    }
    let front = activation.foreground().and_then(|hwnd| ctx.dll().window(hwnd.0));
    front.map(|window| Some(window.thread)).ok_or(unsupported(API, User32Case::OtherAppWindowForeground))
}

/// # 契約
/// - 拒む: [`asked_thread`] の拒むもの、スレッドのキャレットをコントロールが持つか、kome の失敗か、最後のエラーを書けなければ `End`
/// - 後: 番号のスレッドの印 (0)、活性・フォーカス・捕まえのウィンドウ、メニューと動かし中のウィンドウ (NULL)、挿入点のウィンドウと長方形を cbSize の後ろへ書いて TRUE。cbSize が 48 でないか、番号のスレッドが無ければ、何も書かずに ERROR_INVALID_PARAMETER で FALSE。読み書きできなければ access violation @test(sake::guests guiinfo::the_default_host_matches_windows) @test(sake::guests threadinfo::the_default_host_matches_windows) @test(sake::guests wininfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 欄を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_gui_thread_info(ctx: &mut Ctx<'_, '_, User>, (id, info): (u32, u32)) -> Result<Reply, End> {
    let size = match ctx.read_or_raise::<u32>(Va::new(info))? {
        Ok(size) => size,
        Err(reply) => return Ok(reply),
    };
    if size != INFO_SIZE {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let Some(thread) = asked_thread(ctx, id)? else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    let user = ctx.dll();
    let active = owned_by(user, thread, user.desktop.activation.active());
    let capture = owned_by(user, thread, user.desktop.capture);
    let focus = user.queues.get(&thread).and_then(|queue| queue.focus.hwnd()).map_or(0, |hwnd| hwnd.0);
    let (caret, [left, top, right, bottom]) = super::caret::own(user, thread, API)?.bounds().map_err(|case| unsupported(API, case))?.map_or((0, [0; 4]), |(owner, rect)| (owner.0, rect));
    let fields = le_bytes(&[0, active, focus, capture, 0, 0, caret, left, top, right, bottom]);
    match ctx.write_or_raise(Va::new(info).wrapping_add(4), &fields)? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`Popups::last`] (持ち主のあるウィンドウと子とデスクトップは自分)。最後のエラーは変えない。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で NULL @test(sake::guests lastpopup::the_default_host_matches_windows) @test(sake::guests guiinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_last_active_popup(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    if hwnd == super::desktop::DESKTOP {
        return Ok(Reply::Return(hwnd));
    }
    if let Err(reply) = super::api::window_or_fail(ctx, hwnd, 0)? {
        return Ok(reply);
    }
    Ok(Reply::Return(ctx.dll().desktop.popups.last(Hwnd(hwnd)).0))
}
