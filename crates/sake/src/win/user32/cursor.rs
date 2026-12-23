//! カーソル: CreateCursor・DestroyCursor・GetCursor・SetCursor・ShowCursor と、ポインタの位置を比べる PtInRect。
//!
//! 今のカーソルはスレッドごとに持つ (guest/cursor.golden の Windows 実機: 始めの GetCursor は NULL で
//! ない、作ったカーソルとは違うカーソル。今のカーソルの DestroyCursor は FALSE で、選ばれなくなったときに
//! 消え、それを外す SetCursor は NULL を返す)。カーソルの形は覚えるが、ホストの画面のポインタには映さない。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use std::collections::{BTreeMap, BTreeSet};

use kome::ThreadId;

use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;

/// カーソルの関数。
pub static APIS: [Api; 6] = [
    api!(User32, "CreateCursor", create_cursor),
    api!(User32, "ShowCursor", show_cursor),
    api!(User32, "DestroyCursor", destroy_cursor),
    api!(User32, "GetCursor", get_cursor),
    api!(User32, "SetCursor", set_cursor, crate::win::api::FirstUse::CALLED),
    api!(User32, "PtInRect", pt_in_rect),
];

/// カーソルのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hcursor(pub u32);

/// 始めの今のカーソル (システムの矢印)。
pub const ARROW: Hcursor = Hcursor(0x0001_0003);

/// 最初のカーソルのハンドル (奇数で、ウィンドウのハンドルと重ならない範囲)。
const FIRST_CURSOR: u32 = 0x0003_0001;

/// CreateCursor か資源のカーソル。
#[derive(Debug, PartialEq, Eq)]
pub struct Cursor {
    /// ホットスポット。
    pub hot: (i32, i32),
    /// 幅と高さ。
    pub size: (u32, u32),
    /// AND の面 (行は 2 バイトの境へ揃える)。
    pub and: Vec<u8>,
    /// XOR の面。
    pub xor: Xor,
}

/// カーソルの XOR の面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Xor {
    /// 白黒 (行は 2 バイトの境へ揃える)。
    Mono(Vec<u8>),
    /// 色 (0x00RRGGBB、上の行から)。
    Color(Vec<u32>),
    /// アルファを持つ色 (見える画素は 0xFFRRGGBB、他は 0。上の行から)。
    Solid(Vec<u32>),
}

/// 導いた `Clone` (組の欄の `clone`) は Flux が止まるので、写せる欄は写して作る。
impl Clone for Cursor {
    fn clone(&self) -> Cursor {
        Cursor { hot: self.hot, size: self.size, and: self.and.clone(), xor: self.xor.clone() }
    }
}

/// 資源のアイコンを読むときに求めた大きさ。同じ組でも大きさが違えば別の共有のハンドル (Windows 実機 guest/bgiwin.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum IconSize {
    /// SM_CXICON・SM_CYICON (LoadIconA・LoadIconW)。
    Default,
    /// SM_CXSMICON・SM_CYSMICON の 16x16 (LoadImageA)。
    Small,
}

/// カーソルの表。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cursors {
    /// 作ったカーソル。ハンドルは [`Cursors::insert`] だけが振る (資源のアイコンと同じ並び)。
    cursors: BTreeMap<Hcursor, Cursor>,
    /// スレッドごとの今のカーソル (`None` は NULL。表に無いスレッドは [`ARROW`])。
    pub current: BTreeMap<ThreadId, Option<Hcursor>>,
    /// 今のカーソルのうちに DestroyCursor したカーソル (選ばれなくなったときに消える)。
    pub doomed: BTreeSet<Hcursor>,
    /// LoadCursorA が資源から作った共有のカーソル: (モジュール, 名前) から。
    pub loaded: BTreeMap<(u32, crate::pe::Key), Hcursor>,
    /// LoadIconA と LoadImageA が資源のアイコンの組に振った共有のハンドル: (モジュール, 名前, 大きさ) から。カーソルと同じハンドルの並び。
    /// 像を選ぶのは像を使うとき (組の中の選び方は、像を読む関数とともに測る)。ハンドルは [`Cursors::insert_icon`] だけが振る。
    icons: BTreeMap<(u32, crate::pe::Key, IconSize), Hcursor>,
    /// WM_SETICON の大きいアイコンからウィンドウごとに作った小さいアイコン (WM_GETICON の ICON_SMALL2)。ハンドルは同じ並び。
    derived: BTreeMap<super::Hwnd, Hcursor>,
    /// ExtractIconA が作った、共有でない資源のアイコン: ハンドルから像の組の (モジュール, 名前)。カーソルと同じハンドルの並び。
    extracted: BTreeMap<Hcursor, (u32, crate::pe::Key)>,
    /// [`Cursors::extracted`] のうち、題名の欄のあるウィンドウのクラスのアイコンに使ったもの。
    captioned: BTreeSet<Hcursor>,
    next: u32,
    /// スレッドごとのカーソルの表示の数 (ShowCursor)。表に無いスレッドは [`FIRST_SHOWN`]。
    shown: BTreeMap<ThreadId, i32>,
}

/// カーソルの表示の数の始め (Windows 実機 guest/showcursor.golden: 最初の ShowCursor(FALSE) は -2)。
pub const FIRST_SHOWN: i32 = -1;

/// ShowCursor の後の表示の数: 見せるなら 1 増やし、隠すなら 1 減らす (32 ビットで回る)。
///
/// # 契約
/// - 拒む: なし
/// - 後: `show` なら `count + 1`、他は `count - 1` (32 ビットで回る) @kani(user_cursor_shown_after)
///
/// 篩型で絞らない: 数はどの値でも (回る足し算だけ)
#[flux_rs::spec(fn(i32, bool) -> i32)]
pub const fn shown_after(count: i32, show: bool) -> i32 {
    if show { count.wrapping_add(1) } else { count.wrapping_sub(1) }
}

impl Cursors {
    /// スレッド `thread` の表示の数 (ShowCursor の数える数)。
    ///
    /// # 契約
    /// - 後: 最後の ShowCursor の答え。呼んでいなければ [`FIRST_SHOWN`] @test(sake::guests cursorinfo_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 数はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, ThreadId) -> i32)]
    pub(super) fn count(&self, thread: ThreadId) -> i32 {
        self.shown.get(&thread).copied().unwrap_or(FIRST_SHOWN)
    }

    /// 作ったか資源から読んだカーソル `handle` の面。
    ///
    /// # 契約
    /// - 拒む: 作っていないか消したカーソルなら `None`
    /// - 後: 作ったときの面と熱点 @test(sake::guests iconinfo::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, Hcursor) -> Option<&Cursor>)]
    pub(super) fn drawn(&self, handle: Hcursor) -> Option<&Cursor> {
        self.cursors.get(&handle)
    }

    /// `handle` が、像を読まずに振ったアイコンのハンドルか。
    ///
    /// # 契約
    /// - 後: 資源のアイコンの共有のハンドルか、ウィンドウのために作った小さいアイコンか、ExtractIconA のアイコンなら真 @test(undrawn_pictures_are_refused)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, Hcursor) -> bool)]
    pub(super) fn undrawn(&self, handle: Hcursor) -> bool {
        self.is_shared_icon(handle) || self.is_extracted(handle) || self.derived.values().any(|icon| *icon == handle)
    }

    /// スレッド `thread` の今のカーソルを `next` に替え、前のカーソルを返す。
    ///
    /// # 契約
    /// - 拒む: 前のカーソルが無いか、消したなら `None`
    /// - 後: 今のカーソルは `next`、答えは前のカーソル (無ければ `None`)。前のカーソルに消える印がついていて、どのスレッドも選ばなくなれば消して `None` @test(the_cursor_scenario_translated_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, ThreadId, Option<Hcursor>) -> Option<Hcursor>)]
    pub fn select(&mut self, thread: ThreadId, next: Option<Hcursor>) -> Option<Hcursor> {
        let previous = self.of(thread);
        self.current.insert(thread, next);
        let gone = previous.filter(|cursor| self.doomed.contains(cursor) && !self.is_current(*cursor));
        if let Some(gone) = gone {
            self.doomed.remove(&gone);
            self.cursors.remove(&gone);
            return None;
        }
        previous
    }

    /// 作ったカーソル `handle` を消す。
    ///
    /// # 契約
    /// - 後: どのスレッドも選んでいなければ消して真。選んでいれば、選ばれなくなったときに消える印を付けて偽 @test(the_cursor_scenario_translated_matches_windows) @test(sake::guests d3d8cursor::the_default_host_matches_windows)
    /// - 変える: self.cursors, self.doomed
    pub(in crate::win) fn destroy(&mut self, handle: Hcursor) -> bool {
        if self.is_current(handle) {
            self.doomed.insert(handle);
            return false;
        }
        self.cursors.remove(&handle);
        true
    }

    /// スレッド `thread` のカーソルを矢印にする (ダイアログのクラスのカーソル)。
    ///
    /// # 契約
    /// - 後: 今のカーソルは矢印 @test(sake::guests dxclick::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) fn show_arrow(&mut self, thread: ThreadId) {
        self.select(thread, Some(ARROW));
    }

    /// カーソルを新しいハンドルで置く。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 次の奇数のハンドルで置いて返す @test(the_cursor_scenario_translated_matches_windows) @test(the_rescursor_scenario_translated_matches_windows)
    /// - 変える: self.cursors, self.next
    /// - 失敗: 何も変えない @test(the_cursor_scenario_translated_matches_windows)
    pub fn insert(&mut self, cursor: Cursor) -> Option<Hcursor> {
        let handle = self.take()?;
        self.cursors.insert(handle, cursor);
        Some(handle)
    }

    /// (モジュール, 名前, 大きさ) に振った共有の資源のアイコン。
    ///
    /// # 契約
    /// - 拒む: その組にまだ振っていなければ `None`
    /// - 後: その組に [`Cursors::insert_icon`] が振ったハンドル @test(the_resicon_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32, &crate::pe::Key, IconSize) -> Option<Hcursor>)]
    pub fn shared_icon(&self, module: u32, name: &crate::pe::Key, size: IconSize) -> Option<Hcursor> {
        self.icons.get(&(module, name.clone(), size)).copied()
    }

    /// 共有の資源のアイコンのハンドルか。
    ///
    /// # 契約
    /// - 後: [`Cursors::insert_icon`] が振ったハンドルなら真 @test(the_resicon_scenario_translated_matches_windows)
    #[must_use]
    pub fn is_shared_icon(&self, handle: Hcursor) -> bool {
        self.icons.values().any(|shared| *shared == handle)
    }

    /// 資源のアイコンの組を、カーソルと同じ並びの新しいハンドルで覚える。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 次の奇数のハンドルを (モジュール, 名前, 大きさ) の共有のアイコンにして返す @test(the_resicon_scenario_translated_matches_windows)
    /// - 変える: self.icons, self.next
    /// - 失敗: 何も変えない @test(the_resicon_scenario_translated_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, crate::pe::Key, IconSize) -> Option<Hcursor>)]
    pub fn insert_icon(&mut self, module: u32, name: crate::pe::Key, size: IconSize) -> Option<Hcursor> {
        let handle = self.take()?;
        self.icons.insert((module, name, size), handle);
        Some(handle)
    }

    /// ウィンドウ `hwnd` の、WM_SETICON の大きいアイコンから作った小さいアイコン。まだ無ければ作る。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: ウィンドウごとに、[`Cursors::forget_derived_icon`] まで同じハンドル @test(sake::guests qlieform::the_default_host_matches_windows)
    /// - 変える: self.derived, self.next
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, super::Hwnd) -> Option<Hcursor>)]
    pub(super) fn derived_icon(&mut self, hwnd: super::Hwnd) -> Option<Hcursor> {
        if let Some(icon) = self.derived.get(&hwnd) {
            return Some(*icon);
        }
        let handle = self.take()?;
        self.derived.insert(hwnd, handle);
        Some(handle)
    }

    /// ウィンドウ `hwnd` の、大きいアイコンから作った小さいアイコンを消す (大きいアイコンを替えたか、ウィンドウを壊した)。
    ///
    /// # 契約
    /// - 後: 次の [`Cursors::derived_icon`] は新しいハンドル
    /// - 変える: self.derived
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, super::Hwnd))]
    pub(super) fn forget_derived_icon(&mut self, hwnd: super::Hwnd) {
        self.derived.remove(&hwnd);
    }

    /// 資源のアイコンの組から、共有でない新しいアイコンを作る。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 次の奇数のハンドルを (モジュール, 名前) のアイコンにして返す @test(sake::guests dxutwin::the_default_host_matches_windows)
    /// - 変える: self.extracted, self.next
    /// - 失敗: 何も変えない @test(the_resicon_scenario_translated_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表に入れるだけ)
    #[flux_rs::spec(fn(&mut Self, u32, crate::pe::Key) -> Option<Hcursor>)]
    pub fn extract_icon(&mut self, module: u32, name: crate::pe::Key) -> Option<Hcursor> {
        let handle = self.take()?;
        self.extracted.insert(handle, (module, name));
        Some(handle)
    }

    /// ExtractIconA が作ったアイコンか。
    ///
    /// # 契約
    /// - 後: [`Cursors::extract_icon`] が振ったハンドルなら真 @test(sake::guests dxutwin::the_default_host_matches_windows)
    #[must_use]
    pub fn is_extracted(&self, handle: Hcursor) -> bool {
        self.extracted.contains_key(&handle)
    }

    /// 次のハンドルを取る。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 次の奇数のハンドル (最初は FIRST_CURSOR) @test(the_cursor_scenario_translated_matches_windows)
    /// - 変える: self.next
    /// - 失敗: 何も変えない @test(the_cursor_scenario_translated_matches_windows)
    fn take(&mut self) -> Option<Hcursor> {
        let handle = Hcursor(if self.next == 0 { FIRST_CURSOR } else { self.next });
        self.next = handle.0.checked_add(2)?;
        Some(handle)
    }

    /// スレッドの今のカーソル。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 表にあればその値、無ければ [`ARROW`] @test(the_cursor_scenario_translated_matches_windows)
    pub(in crate::win) fn of(&self, thread: ThreadId) -> Option<Hcursor> {
        self.current.get(&thread).copied().unwrap_or(Some(ARROW))
    }

    /// どれかのスレッドの今のカーソルか。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 表のどれかのスレッドの今のカーソルが `cursor` なら真 @test(the_cursor_scenario_translated_matches_windows)
    fn is_current(&self, cursor: Hcursor) -> bool {
        self.current.values().any(|current| *current == Some(cursor))
    }
}

/// 白黒の面の長さ (行は 2 バイトの境へ揃える)。
///
/// # 契約
/// - 後: 2 バイトへ揃えた行の長さ × 高さ (あふれは飽和) @test(the_cursor_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32) -> u32)]
const fn plane_len(width: u32, height: u32) -> u32 {
    (width.saturating_add(15) / 16).saturating_mul(2).saturating_mul(height)
}

/// # 契約
/// - 拒む: 正でない大きさ、ハンドルが尽きたなら `End`
/// - 後: AND と XOR の面を読んでカーソルを作り、ハンドルを返す (最後のエラーは変えない)。読めなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn create_cursor(ctx: &mut Ctx<'_, '_, User>, (_instance, x, y, width, height, and, xor): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "CreateCursor";
    if width.cast_signed() <= 0 || height.cast_signed() <= 0 {
        return Err(unsupported(API, User32Case::NonPositiveSize));
    }
    let len = crate::guest::host_len(plane_len(width, height));
    let (mut and_plane, mut xor_plane) = (vec![0u8; len], vec![0u8; len]);
    let read = abi::read_into(ctx.core().process, ctx.env(), Va::new(and), &mut and_plane).and_then(|()| abi::read_into(ctx.core().process, ctx.env(), Va::new(xor), &mut xor_plane));
    if let Err(reply) = read.or_raise(at)? {
        return Ok(reply);
    }
    let cursor = Cursor { hot: (x.cast_signed(), y.cast_signed()), size: (width, height), and: and_plane, xor: Xor::Mono(xor_plane) };
    let handle = ctx.dll_mut().cursors.insert(cursor).ok_or(unsupported(API, User32Case::CursorHandlesExhausted))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: 始めの今のカーソル ([`ARROW`])、kome の失敗なら `End`
/// - 後: LoadCursorA の共有のカーソル (システムのものと資源のもの) は今のカーソルでも消さずに TRUE (guest/icons.golden・guest/rescursor.golden)。どのスレッドも選んでいない作ったカーソルなら消して TRUE。今のカーソルなら消さずに、選ばれなくなったときに消える印をつけて FALSE (最後のエラーは変えない)。無いカーソルか NULL は ERROR_INVALID_CURSOR_HANDLE で FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn destroy_cursor(ctx: &mut Ctx<'_, '_, User>, (cursor,): (u32,)) -> Result<Reply, End> {
    let handle = Hcursor(cursor);
    if handle == ARROW {
        return Err(unsupported("DestroyCursor", User32Case::SystemCursor));
    }
    if super::icons::is_shared_cursor(handle) || super::rescursor::is_loaded(ctx.dll(), handle) {
        return Ok(Reply::Return(TRUE));
    }
    let cursors = &mut ctx.dll_mut().cursors;
    if !cursors.cursors.contains_key(&handle) {
        return ctx.fail(WinError::INVALID_CURSOR_HANDLE, FALSE);
    }
    Ok(Reply::Return(if cursors.destroy(handle) { TRUE } else { FALSE }))
}

/// # 契約
/// - 拒む: なし
/// - 後: 呼んだスレッドの表示の数を [`shown_after`] で変えて新しい数を返す。最後のエラーは変えない (Windows 実機 guest/showcursor.golden) @test(sake::guests showcursor::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn show_cursor(ctx: &mut Ctx<'_, '_, User>, (show,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    let count = ctx.dll_mut().cursors.shown.entry(at.thread).or_insert(FIRST_SHOWN);
    *count = shown_after(*count, show != 0);
    Ok(Reply::Return(count.cast_unsigned()))
}

/// # 契約
/// - 拒む: なし
/// - 後: 呼んだスレッドの今のカーソル (無ければ NULL)
/// - 変える: なし
/// - 失敗: 何も変えない
fn get_cursor(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let at = ctx.at();
    Ok(Reply::Return(ctx.dll().cursors.of(at.thread).map_or(0, |cursor| cursor.0)))
}

/// # 契約
/// - 拒む: [`select`] の拒むカーソルなら `End`
/// - 後: 呼んだスレッドの今のカーソルを替え (NULL なら無くし)、[`select`] の答えを返す
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn set_cursor(ctx: &mut Ctx<'_, '_, User>, (cursor,): (u32,)) -> Result<Reply, End> {
    select(ctx, "SetCursor", cursor).map(Reply::Return)
}

/// 呼んだスレッドの今のカーソルを替える (`cursor` が 0 なら無くす)。`api` は止まるときの関数の名前。
///
/// # 契約
/// - 拒む: 作っていないか消える印のついたカーソル (LoadCursorA の共有のカーソルは選べる) なら `End`
/// - 後: 前のカーソル (無ければ 0)。前のカーソルに消える印がついていて、どのスレッドも選ばなくなれば消して 0 @test(the_cursor_scenario_translated_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<u32, End>)]
pub(super) fn select(ctx: &mut Ctx<'_, '_, User>, api: &'static str, cursor: u32) -> Result<u32, End> {
    let at = ctx.at();
    let next = (cursor != 0).then_some(Hcursor(cursor));
    if let Some(next) = next
        && next != ARROW
        && !super::icons::is_shared_cursor(next)
        && (!ctx.dll().cursors.cursors.contains_key(&next) || ctx.dll().cursors.doomed.contains(&next))
    {
        return Err(unsupported(api, User32Case::UncreatedOrDyingCursor));
    }
    let previous = ctx.dll_mut().cursors.select(at.thread, next);
    Ok(previous.map_or(0, |cursor| cursor.0))
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 点が長方形の中 (左と上の辺を含み、右と下の辺を含まない) なら TRUE、外か空の長方形か NULL なら FALSE。読めなければ access violation
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 長方形を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn pt_in_rect(ctx: &mut Ctx<'_, '_, User>, (rect, x, y): (u32, u32, u32)) -> Result<Reply, End> {
    if rect == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let area = match ctx.read_or_raise::<super::Rect>(Va::new(rect))? {
        Ok(rect) => rect,
        Err(reply) => return Ok(reply),
    };
    let point = super::Point { x: x.cast_signed(), y: y.cast_signed() };
    Ok(Reply::Return(u32::from(area.contains(point.x, point.y))))
}
