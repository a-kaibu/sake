//! スレッドの、活性・フォーカス・捕まえ・挿入点の欄 (user32 の `GetGUIThreadInfo`)。
//!
//! Windows 実機 (guest/wininfo.golden・guest/guiinfo.golden・guest/threadinfo.golden) で測った規則:
//! - `cbSize` が 48 でないか、番号のスレッドが無いか、メッセージの列をまだ持たない別のスレッドなら、何も書かずに
//!   `ERROR_INVALID_PARAMETER` で FALSE。
//! - 挿入点の長方形は最後に置いた位置からの大きさで、0 の幅と高さは 1。挿入点が無ければ全て 0。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_kernel32_core::handles::ThreadIds;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Hwnd, ThreadNumber};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::caret::Caret;
use crate::cases::User32Case;
use crate::focus::Focused;
use crate::queue::Queues;
use crate::windows::Windows;

/// スレッドがメッセージの列を持つかを知る状態。
pub trait Queued {
    /// `thread` がメッセージの列を持つか。
    fn queued(&self, thread: ThreadId) -> bool;
}

impl<S> Queued for Queues<S> {
    fn queued(&self, thread: ThreadId) -> bool {
        self.contains(&thread)
    }
}

/// スレッドごとの状態。
pub trait Threads: Focused + Queued {
    /// `thread` のゲストの挿入点。コントロールがキャレットを持てば扱わない。
    ///
    /// # Errors
    /// コントロールの持つキャレット。
    fn caret(&self, thread: ThreadId) -> Result<Caret, User32Case>;
}

/// 処理の関数に貸す状態。
pub struct View<'a> {
    /// スレッドの番号。
    pub ids: &'a dyn ThreadIds,
    /// 呼んだスレッド。
    pub current: ThreadId,
    /// スレッドごとの状態。
    pub threads: &'a dyn Threads,
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 活性のウィンドウ。
    pub active: Option<Hwnd>,
    /// マウスを捕まえたウィンドウ。
    pub capture: Option<Hwnd>,
    /// 別のスレッドのウィンドウが前面へ来る途中か。
    pub coming: bool,
    /// このアプリの前面のウィンドウ。
    pub front: Option<Hwnd>,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// GUITHREADINFO の `cbSize`。
const INFO_SIZE: u32 = 48;

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

impl View<'_> {
    /// `hwnd` をスレッド `thread` が作っていればそのハンドル、他は 0。
    fn owned_by(&self, thread: ThreadId, hwnd: Option<Hwnd>) -> u32 {
        hwnd.filter(|hwnd| self.windows.get(hwnd).is_some_and(|window| window.thread == thread)).map(|hwnd| hwnd.0).absent(Absent::Unset, 0)
    }

    /// 番号 `id` のスレッド (0 は前面のウィンドウのスレッド)。
    fn asked(&self, id: u32) -> Result<Option<ThreadId>, Halt> {
        if id != 0 {
            return Ok(with_queue(self.ids, self.threads, self.current, id));
        }
        if self.coming {
            return Err(refused(User32Case::ForegroundComing));
        }
        let front = self.front.and_then(|hwnd| self.windows.get(&hwnd));
        front.map(|window| Some(window.thread)).ok_or(refused(User32Case::OtherAppWindowForeground))
    }
}

/// このプロセスの番号 `id` のスレッド。
///
/// # 契約
/// - 拒む: 無いか、`current` の他でメッセージの列をまだ持たなければ `None` @test(another_thread_needs_a_queue)
/// - 後: 番号 `id` のスレッド @test(another_thread_needs_a_queue) @test(sake::guests threadinfo::the_default_host_matches_windows) @test(sake::guests queuestat::the_default_host_matches_windows)
pub fn with_queue(ids: &dyn ThreadIds, queued: &dyn Queued, current: ThreadId, id: u32) -> Option<ThreadId> {
    let thread = ids.thread_with_id(id)?;
    (thread == current || queued.queued(thread)).then_some(thread)
}

/// `GetGUIThreadInfo`。
///
/// # Errors
///
/// 番号 0 で前面のウィンドウがこのアプリのものでないか来る途中、コントロールの持つキャレット、読み書きできない構造体。
///
/// # 契約
/// - 後: 番号のスレッドの印 (0)、活性・フォーカス・捕まえのウィンドウ、メニューと動かし中のウィンドウ (NULL)、挿入点のウィンドウと長方形を `cbSize` の後ろへ書いて TRUE。`cbSize` が 48 でないか、番号のスレッドが無ければ、何も書かずに `ERROR_INVALID_PARAMETER` で FALSE @test(the_fields_of_the_front_thread) @test(sake::guests guiinfo::the_default_host_matches_windows) @test(sake::guests threadinfo::the_default_host_matches_windows) @test(sake::guests wininfo::the_default_host_matches_windows)
pub fn get_gui_thread_info(mut view: View<'_>, (id, info): (ThreadNumber, Va)) -> Result<Answer, Halt> {
    let [size] = view.guest.words::<1>(info)?;
    if size != INFO_SIZE {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    }
    let Some(thread) = view.asked(id.0)? else {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    };
    let active = view.owned_by(thread, view.active);
    let capture = view.owned_by(thread, view.capture);
    let focus = view.threads.focus(thread).map(|hwnd| hwnd.0).absent(Absent::Unset, 0);
    let bounds = view.threads.caret(thread).map_err(refused)?.bounds().map_err(refused)?;
    let (caret, [left, top, right, bottom]) = bounds.map(|(owner, rect)| (owner.0, rect)).absent(Absent::Unset, (0, [0; 4]));
    let fields = [0, active, focus, capture, 0, 0, caret, left, top, right, bottom];
    let bytes: Vec<u8> = fields.iter().flat_map(|word| word.to_le_bytes()).collect();
    view.guest.write(info.wrapping_add(4), &bytes)?;
    Ok(Answer::new(TRUE))
}
