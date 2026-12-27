//! 文字の挿入点 (user32 の `CreateCaret`・`SetCaretPos`・`GetCaretPos`・`HideCaret`・`ShowCaret`・`DestroyCaret`)。
//!
//! 挿入点はメッセージの列 (スレッド) に一つで、作り直すと前のものに替わる。位置はスレッドが覚え、壊しても作り直しても変わらない (Windows 実機
//! guest/caret.golden の destroy.hidden と create の後の位置)。見せる ShowCaret は無いので、画面には何も描かない。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::win::args::{Coord, Extent, Hbitmap};
use sake_ordered::BTreeMap;

use kome::ThreadId;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use crate::User;
use super::{Hwnd, Point};

/// 挿入点の関数。
pub static APIS: [Api; 6] = [
    row!(User32, "CreateCaret", portable create_caret),
    row!(User32, "SetCaretPos", portable set_caret_pos),
    row!(User32, "GetCaretPos", get_caret_pos),
    row!(User32, "HideCaret", portable hide_caret),
    row!(User32, "ShowCaret", portable show_caret),
    row!(User32, "DestroyCaret", portable destroy_caret),
];

/// 灰色の挿入点を選ぶ hBitmap。
const GRAY: u32 = 1;

/// スレッドの挿入点。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Caret {
    /// 持つウィンドウ (挿入点が無ければ `None`)。
    #[save(1)]
    pub owner: Option<Hwnd>,
    /// 最後に置いた位置 (ウィンドウのクライアントの左上から)。挿入点が無くても残る。コントロール (Edit) が自分のキャレットを
    /// 置いてからゲストが置き直すまでは、ゲストに見える位置が決まっていないので `None`。
    #[save(2)]
    pub at: Option<Point>,
    /// CreateCaret の幅と高さ。システムのコントロールの置いた挿入点は、大きさを測っていないので `None` (挿入点が無ければ使わない)。
    #[save(3)]
    size: Option<(u32, u32)>,
}

impl Default for Caret {
    /// 一度も置いていない挿入点。
    ///
    /// # 契約
    /// - 後: 持つウィンドウは無く、位置は (0, 0) @test(sake::guests caret::the_default_host_matches_windows)
    fn default() -> Caret {
        Caret { owner: None, at: Some(Point { x: 0, y: 0 }), size: None }
    }
}

impl Caret {
    /// コントロールが自分のキャレットを置くので、挿入点を渡す。
    ///
    /// # 契約
    /// - 後: 挿入点は無くなり、位置も決まらない @kani(user_caret_keeps_its_place) @test(sake::guests dlgstart::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self))]
    pub const fn yield_to_control(&mut self) {
        *self = Caret { owner: None, at: None, size: None };
    }

    /// 挿入点を、幅と高さが `size` の `owner` のものに作り直す。
    ///
    /// # 契約
    /// - 後: 持つウィンドウは `owner`、大きさは `size` で、位置は変わらない @kani(user_caret_keeps_its_place)
    /// - 変える: self.owner, self.size
    ///
    /// 篩型で絞らない: ハンドルと大きさはどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd, (u32, u32)))]
    const fn create(&mut self, owner: Hwnd, size: (u32, u32)) {
        self.owner = Some(owner);
        self.size = Some(size);
    }

    /// 挿入点の長方形 (左・上・右・下、持つウィンドウのクライアントの左上から) の語。
    ///
    /// # 契約
    /// - 拒む: 挿入点があって、コントロールの置いたものか、コントロールが置いてから置き直していないものなら `ControlCaret`
    /// - 後: 挿入点が無ければ `None`。あれば位置と、位置に大きさを足した右下。0 の幅と高さは 1 とする @kani(user_caret_bounds) @test(sake::guests guiinfo::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数が無い
    pub fn bounds(&self) -> Result<Option<(Hwnd, [u32; 4])>, User32Case> {
        let Some(owner) = self.owner else { return Ok(None) };
        let (Some(at), Some((width, height))) = (self.at, self.size) else { return Err(User32Case::ControlCaret) };
        let (x, y) = (at.x.cast_unsigned(), at.y.cast_unsigned());
        let (cx, cy) = (width.max(1), height.max(1));
        Ok(Some((owner, [x, y, x.wrapping_add(cx), y.wrapping_add(cy)])))
    }

    /// 挿入点を `at` へ動かす。
    ///
    /// # 契約
    /// - 後: 挿入点があれば動かして真。無ければ何も変えずに偽 @kani(user_caret_keeps_its_place)
    /// - 変える: self.at
    ///
    /// 篩型で絞らない: 位置はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, Point) -> bool)]
    const fn place(&mut self, at: Point) -> bool {
        if self.owner.is_none() {
            return false;
        }
        self.at = Some(at);
        true
    }

    /// 挿入点を、システムのコントロール `owner` のものに作り直して `at` に置く。
    ///
    /// # 契約
    /// - 後: 持つウィンドウは `owner`、位置は `at` で、大きさは測っていないもの @kani(user_caret_keeps_its_place)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルと位置はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd, Point))]
    pub(super) const fn show(&mut self, owner: Hwnd, at: Point) {
        *self = Caret { owner: Some(owner), at: Some(at), size: None };
    }

    /// HideCaret と ShowCaret の答え: ウィンドウ `hwnd` の挿入点か。
    ///
    /// # 契約
    /// - 拒む: 挿入点が無ければ `None` (Windows で測っていない) @kani(user_caret_held)
    /// - 後: 持つウィンドウが `hwnd` なら真 @kani(user_caret_held) @test(sake::wizard wizlong_matches_japanese_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self, Hwnd) -> Option<bool>)]
    const fn held(self, hwnd: Hwnd) -> Option<bool> {
        match self.owner {
            Some(owner) => Some(owner.0 == hwnd.0),
            None => None,
        }
    }

    /// 挿入点を壊す。
    ///
    /// # 契約
    /// - 後: 挿入点があれば消して真、無ければ偽。位置は変わらない @kani(user_caret_keeps_its_place)
    /// - 変える: self.owner
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(&mut Self) -> bool)]
    const fn destroy(&mut self) -> bool {
        self.owner.take().is_some()
    }

    /// 壊れるウィンドウ `hwnd` の挿入点なら消す。
    ///
    /// # 契約
    /// - 後: `hwnd` の挿入点は無くなり、他のウィンドウの挿入点と位置は変わらない @kani(user_caret_keeps_its_place) @test(sake::guests caret::the_default_host_matches_windows)
    /// - 変える: self.owner
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, Hwnd))]
    pub fn forget(&mut self, hwnd: Hwnd) {
        if self.owner == Some(hwnd) {
            self.owner = None;
        }
    }
}

/// スレッド `thread` のキャレットをコントロールが持っていなければ、ゲストの挿入点。
///
/// # 契約
/// - 拒む: Edit か RICHEDIT が自分のキャレットを持っていれば `End`
/// - 後: そのスレッドの挿入点の写し (無ければ一度も置いていないもの) @test(sake::guests caret::the_default_host_matches_windows)
pub(super) fn own(user: &User, thread: ThreadId, api: &'static str) -> Result<Caret, End> {
    if user.blinks.contains_key(&thread) {
        return Err(unsupported(api, User32Case::ControlCaret));
    }
    Ok(user.carets.get(&thread).copied().absent_default(Absent::Unset))
}

/// スレッドごとの挿入点。
pub type Carets = BTreeMap<ThreadId, Caret>;

/// # 契約
/// - 拒む: NULL でない無いウィンドウ、別のスレッドのウィンドウ、ビットマップでない像、コントロールの持つキャレットなら `End`
/// - 後: 呼んだスレッドの挿入点を、位置を変えずに `hwnd` のものに作り直して TRUE (大きさは像のビットマップの大きさ、像が無いか灰色なら渡した大きさ。最後のエラーは変えない)。NULL なら前の挿入点を残して ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests caret::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Hbitmap, Extent, Extent)) -> Result<Reply, End>)]
fn create_caret(ctx: &mut Ctx<'_, '_, User>, (hwnd, bitmap, cx, cy): (Hwnd, Hbitmap, Extent, Extent)) -> Result<Reply, End> {
    const API: &str = "CreateCaret";
    if hwnd.0 == 0 {
        return super::imewnd::missing(ctx, hwnd.0, FALSE);
    }
    super::paint::own(ctx, API, hwnd.0)?;
    let thread = ctx.thread();
    let size = match bitmap.0 {
        0 | GRAY => (cx.0.cast_unsigned(), cy.0.cast_unsigned()),
        bitmap => super::needs::bitmap_size(ctx, Hgdi(bitmap)).ok_or(unsupported(API, User32Case::CaretWithoutBitmap))?,
    };
    let mut caret = own(ctx.dll(), thread, API)?;
    caret.create(hwnd, size);
    ctx.dll_mut().carets.insert(thread, caret);
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: コントロールがキャレットを持っているか、最後のエラーを書けなければ `End`
/// - 後: 呼んだスレッドの挿入点があれば動かして TRUE (最後のエラーは変えない)、無ければ ERROR_ACCESS_DENIED で FALSE @test(sake::guests caret::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Coord, Coord)) -> Result<Reply, End>)]
fn set_caret_pos(ctx: &mut Ctx<'_, '_, User>, (x, y): (Coord, Coord)) -> Result<Reply, End> {
    let at = Point { x: x.0, y: y.0 };
    let thread = ctx.thread();
    let mut caret = own(ctx.dll(), ctx.thread(), "SetCaretPos")?;
    if !caret.place(at) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    ctx.dll_mut().carets.insert(thread, caret);
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: コントロールがキャレットを持っているか、置いてからゲストが置き直していないか、kome の失敗なら `End`
/// - 後: 呼んだスレッドの最後に置いた位置 (挿入点が無くても。置いていなければ (0, 0)) を書いて TRUE (最後のエラーは変えない)。書けなければ access violation @test(sake::guests caret::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 位置を書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn get_caret_pos(ctx: &mut Ctx<'_, '_, User>, (out,): (Va,)) -> Result<Reply, End> {
    const API: &str = "GetCaretPos";
    let at = own(ctx.dll(), ctx.thread(), API)?.at.ok_or(unsupported(API, User32Case::ControlCaret))?;
    match ctx.write_or_raise(out, &sake::guest::le_bytes(&[at.x.cast_unsigned(), at.y.cast_unsigned()]))? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(reply) => Ok(reply),
    }
}

/// `HideCaret(hwnd)`。sake は挿入点を画素に描かないので、画面は変わらない。
///
/// # 契約
/// - 拒む: [`held_by`] の拒むもの
/// - 後: [`held_by`] の答え @test(sake::wizard wizlong_matches_japanese_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn hide_caret(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if crate::control::caret::hide(ctx, hwnd)? {
        return Ok(Reply::Return(TRUE));
    }
    held_by(ctx, "HideCaret", hwnd.0)
}

/// `ShowCaret(hwnd)`。sake は挿入点を画素に描かないので、画面は変わらない。
///
/// # 契約
/// - 拒む: [`held_by`] の拒むもの
/// - 後: [`held_by`] の答え @test(sake::wizard wizlong_matches_japanese_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn show_caret(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    if crate::control::caret::show(ctx, hwnd)? {
        return Ok(Reply::Return(TRUE));
    }
    held_by(ctx, "ShowCaret", hwnd.0)
}

/// 呼んだスレッドの挿入点がウィンドウ `hwnd` のものかの答え。
///
/// # 契約
/// - 拒む: NULL と、無いウィンドウか別のスレッドのウィンドウ、挿入点の無いスレッドなら `End`
/// - 後: `hwnd` のものなら TRUE、他は FALSE。どちらも最後のエラーを変えない @test(sake::wizard wizlong_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32) -> Result<Reply, End>)]
fn held_by(ctx: &Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<Reply, End> {
    let thread = ctx.thread();
    let window = ctx.dll().window(hwnd).ok_or(unsupported(api, User32Case::MissingWindow))?;
    if window.thread != thread {
        return Err(unsupported(api, User32Case::OtherThreadsWindow));
    }
    let held = ctx.dll().carets.get(&thread).and_then(|caret| caret.held(Hwnd(hwnd))).ok_or(unsupported(api, User32Case::NoCaretToHide))?;
    Ok(Reply::Return(if held { TRUE } else { FALSE }))
}

/// # 契約
/// - 拒む: コントロールがキャレットを持っているか、最後のエラーを書けなければ `End`
/// - 後: 呼んだスレッドの挿入点があれば位置を残して消して TRUE (最後のエラーは変えない)、無ければ ERROR_ACCESS_DENIED で FALSE @test(sake::guests caret::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn(&mut Ctx<User>, ()) -> Result<Reply, End>)]
fn destroy_caret(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    let mut caret = own(ctx.dll(), ctx.thread(), "DestroyCaret")?;
    if !caret.destroy() {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    ctx.dll_mut().carets.insert(thread, caret);
    Ok(Reply::Return(TRUE))
}
