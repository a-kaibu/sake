//! 文字の挿入点 (`CreateCaret`・`SetCaretPos`・`GetCaretPos`・`HideCaret`・`ShowCaret`・`DestroyCaret`) の状態と処理。
//!
//! 挿入点はメッセージの列 (スレッド) に一つで、作り直すと前のものに替わる。位置はスレッドが覚え、壊しても作り直しても変わらない (Windows 実機
//! guest/caret.golden の destroy.hidden と create の後の位置)。見せる `ShowCaret` は無いので、画面には何も描かない。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Coord, Hwnd};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use crate::cases::User32Case;

/// スレッドの挿入点。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Caret {
    /// 持つウィンドウ (挿入点が無ければ `None`)。
    #[save(1)]
    owner: Option<Hwnd>,
    /// 最後に置いた位置 (ウィンドウのクライアントの左上から)。挿入点が無くても残る。コントロール (Edit) が自分のキャレットを
    /// 置いてからゲストが置き直すまでは、ゲストに見える位置が決まっていないので `None`。
    #[save(2)]
    at: Option<Point<i32>>,
    /// `CreateCaret` の幅と高さ。システムのコントロールの置いた挿入点は、大きさを測っていないので `None` (挿入点が無ければ使わない)。
    #[save(3)]
    size: Option<(u32, u32)>,
}

impl Default for Caret {
    /// 一度も置いていない挿入点。
    ///
    /// # 契約
    /// - 後: 持つウィンドウは無く、位置は (0, 0) @test(a_fresh_thread_has_no_caret)
    fn default() -> Self {
        Self { owner: None, at: Some(Point { x: 0, y: 0 }), size: None }
    }
}

impl Caret {
    /// 持つウィンドウ。
    #[must_use]
    pub const fn owner(&self) -> Option<Hwnd> {
        self.owner
    }

    /// 最後に置いた位置。コントロールが置いたままなら `None`。
    #[must_use]
    pub const fn at(&self) -> Option<Point<i32>> {
        self.at
    }

    /// 挿入点の長方形 (左・上・右・下、持つウィンドウのクライアントの左上から) の語。
    ///
    /// # 契約
    /// - 拒む: 挿入点があって、コントロールの置いたものか、コントロールが置いてから置き直していないものなら `ControlCaret` @test(bounds_start_at_the_place)
    /// - 後: 挿入点が無ければ `None`。あれば位置と、位置に大きさを足した右下。0 の幅と高さは 1 とする @kani(user_caret_bounds) @test(bounds_start_at_the_place) @test(sake::guests guiinfo::the_default_host_matches_windows)
    pub fn bounds(&self) -> Result<Option<(Hwnd, [u32; 4])>, User32Case> {
        let Some(owner) = self.owner else { return Ok(None) };
        let (Some(at), Some((width, height))) = (self.at, self.size) else { return Err(User32Case::ControlCaret) };
        let (x, y) = (at.x.cast_unsigned(), at.y.cast_unsigned());
        let (cx, cy) = (width.max(1), height.max(1));
        Ok(Some((owner, [x, y, x.wrapping_add(cx), y.wrapping_add(cy)])))
    }
}

/// スレッドごとの挿入点。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Carets(BTreeMap<ThreadId, Caret>);

impl Carets {
    /// スレッド `thread` の挿入点。置いたことが無ければ一度も置いていないもの。
    ///
    /// # 契約
    /// - 後: そのスレッドの挿入点の写し @test(a_fresh_thread_has_no_caret)
    #[must_use]
    pub fn of(&self, thread: ThreadId) -> Caret {
        self.0.get(&thread).copied().absent_default(Absent::Unset)
    }

    /// ウィンドウ `hwnd` の挿入点を持つスレッドがあるか。
    ///
    /// # 契約
    /// - 後: どれかのスレッドの挿入点の持つウィンドウが `hwnd` なら真 @test(a_window_takes_its_carets_with_it)
    #[must_use]
    pub fn owned_by(&self, hwnd: Hwnd) -> bool {
        self.0.values().any(|caret| caret.owner == Some(hwnd))
    }

    /// スレッド `thread` の挿入点を、位置を変えずに、渡した大きさの `owner` のものに作り直す。
    ///
    /// # 契約
    /// - 後: 持つウィンドウは `owner`、大きさは渡したもので、位置は変わらない @test(operations_keep_the_place)
    pub fn create(&mut self, thread: ThreadId, owner: Hwnd, Size { width, height }: Size<u32>) {
        let caret = self.0.entry(thread).or_default();
        caret.owner = Some(owner);
        caret.size = Some((width, height));
    }

    /// スレッド `thread` の挿入点を `at` へ動かす。
    ///
    /// # 契約
    /// - 後: 挿入点があれば動かして真。無ければ何も変えずに偽 @test(operations_keep_the_place)
    pub fn place(&mut self, thread: ThreadId, at: Point<i32>) -> bool {
        match self.0.get_mut(&thread) {
            Some(caret) if caret.owner.is_some() => {
                caret.at = Some(at);
                true
            }
            Some(_) | None => false,
        }
    }

    /// スレッド `thread` の挿入点を壊す。
    ///
    /// # 契約
    /// - 後: 挿入点があれば消して真、無ければ偽。位置は変わらない @test(operations_keep_the_place)
    pub fn destroy(&mut self, thread: ThreadId) -> bool {
        self.0.get_mut(&thread).is_some_and(|caret| caret.owner.take().is_some())
    }

    /// スレッド `thread` の挿入点を、システムのコントロール `owner` のものに作り直して `at` に置く。
    ///
    /// # 契約
    /// - 後: 持つウィンドウは `owner`、位置は `at` で、大きさは測っていないもの @test(operations_keep_the_place)
    pub fn show(&mut self, thread: ThreadId, owner: Hwnd, at: Point<i32>) {
        self.0.insert(thread, Caret { owner: Some(owner), at: Some(at), size: None });
    }

    /// コントロールが自分のキャレットを置くので、スレッド `thread` の挿入点を渡す。
    ///
    /// # 契約
    /// - 後: 挿入点は無くなり、位置も決まらない @test(operations_keep_the_place) @test(sake::guests dlgstart::the_default_host_matches_windows)
    pub fn yield_to_control(&mut self, thread: ThreadId) {
        self.0.insert(thread, Caret { owner: None, at: None, size: None });
    }

    /// 壊れるウィンドウ `hwnd` の挿入点を、どのスレッドのものも消す。
    ///
    /// # 契約
    /// - 後: `hwnd` の挿入点は無くなり、他のウィンドウの挿入点と位置は変わらない @test(a_window_takes_its_carets_with_it) @test(sake::guests caret::the_default_host_matches_windows)
    pub fn forget_window(&mut self, hwnd: Hwnd) {
        for caret in self.0.values_mut() {
            if caret.owner == Some(hwnd) {
                caret.owner = None;
            }
        }
    }

    /// スレッド `thread` の挿入点がウィンドウ `hwnd` のものか。
    ///
    /// # 契約
    /// - 拒む: 挿入点が無ければ `None` (Windows で測っていない) @test(a_window_takes_its_carets_with_it)
    /// - 後: 持つウィンドウが `hwnd` なら真 @test(a_window_takes_its_carets_with_it) @test(sake::wizard wizlong_matches_japanese_windows)
    #[must_use]
    pub fn held(&self, thread: ThreadId, hwnd: Hwnd) -> Option<bool> {
        self.0.get(&thread).and_then(|caret| caret.owner).map(|owner| owner == hwnd)
    }

    /// 終わったスレッド `thread` の挿入点を忘れる。
    pub fn exited(&mut self, thread: ThreadId) {
        self.0.remove(&thread);
    }
}

/// 呼んだスレッドの、ゲストの置く挿入点。
pub struct Own<'a> {
    /// 挿入点。
    pub carets: &'a mut Carets,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// そのスレッドのキャレットを Edit か RICHEDIT が持っているか。
    pub controlled: bool,
}

impl Own<'_> {
    /// 挿入点を扱えるか。
    ///
    /// # 契約
    /// - 拒む: コントロールがキャレットを持っていれば `ControlCaret` @test(a_control_caret_refuses_the_guest)
    pub fn guest(self) -> Result<Self, Halt> {
        if self.controlled {
            return Err(Halt::Refused(User32Case::ControlCaret.into()));
        }
        Ok(self)
    }
}

/// `SetCaretPos(x, y)`。
///
/// # 契約
/// - 拒む: コントロールがキャレットを持っていれば `ControlCaret` @test(a_control_caret_refuses_the_guest)
/// - 後: 呼んだスレッドの挿入点があれば動かして TRUE (最後のエラーは変えない)、無ければ `ERROR_ACCESS_DENIED` で FALSE @test(the_functions_answer_by_whether_a_caret_exists) @test(sake::guests caret::the_default_host_matches_windows)
pub fn set_caret_pos(own: Own<'_>, (x, y): (Coord, Coord)) -> Result<Answer, Halt> {
    let Own { carets, thread, .. } = own.guest()?;
    Ok(if carets.place(thread, Point { x: x.0, y: y.0 }) { Answer::new(TRUE) } else { Answer::fail(WinError::ACCESS_DENIED, FALSE) })
}

/// `DestroyCaret()`。
///
/// # 契約
/// - 拒む: コントロールがキャレットを持っていれば `ControlCaret` @test(a_control_caret_refuses_the_guest)
/// - 後: 呼んだスレッドの挿入点があれば位置を残して消して TRUE (最後のエラーは変えない)、無ければ `ERROR_ACCESS_DENIED` で FALSE @test(the_functions_answer_by_whether_a_caret_exists) @test(sake::guests caret::the_default_host_matches_windows)
pub fn destroy_caret(own: Own<'_>, (): ()) -> Result<Answer, Halt> {
    let Own { carets, thread, .. } = own.guest()?;
    Ok(if carets.destroy(thread) { Answer::new(TRUE) } else { Answer::fail(WinError::ACCESS_DENIED, FALSE) })
}
