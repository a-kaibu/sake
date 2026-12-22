//! カーソル: CreateCursor・DestroyCursor・GetCursor・SetCursor・ShowCursor と、ポインタの位置を比べる PtInRect。
//!
//! 今のカーソルはスレッドごとに持つ (guest/cursor.golden の Windows 実機: 始めの GetCursor は NULL で
//! ない、作ったカーソルとは違うカーソル。今のカーソルの DestroyCursor は FALSE で、選ばれなくなったときに
//! 消え、それを外す SetCursor は NULL を返す)。カーソルの形は覚えるが、ホストの画面のポインタには映さない。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::user32::hit::HTCLIENT;
use crate::win::abi::{self, Guest};
use std::collections::{BTreeMap, BTreeSet};

use kome::ThreadId;

use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;

#[cfg(kani)]
mod proofs;

/// カーソルの関数。
pub static APIS: [Api; 6] = [
    api!(User32, "CreateCursor", create_cursor),
    api!(User32, "ShowCursor", show_cursor),
    api!(User32, "DestroyCursor", destroy_cursor),
    api!(User32, "GetCursor", get_cursor),
    api!(User32, "SetCursor", set_cursor, crate::win::api::FirstUse::CALLED),
    api!(User32, "PtInRect", pt_in_rect),
];

/// WM_SETCURSOR の既定の処理が選ぶ、LoadCursorA(NULL, 番号) の共有のカーソル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shared {
    /// IDC_ARROW。
    Arrow,
    /// IDC_IBEAM。
    IBeam,
    /// IDC_SIZENWSE。
    SizeNwse,
    /// IDC_SIZENESW。
    SizeNesw,
    /// IDC_SIZEWE。
    SizeWe,
    /// IDC_SIZENS。
    SizeNs,
}

impl Shared {
    /// LoadCursorA(NULL, 番号) に渡す番号。
    ///
    /// # 契約
    /// - 後: winuser.h の IDC_* の番号 @test(sake::guests classcursor::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: 32512 <= v && v <= 32645})]
    pub const fn number(self) -> u32 {
        match self {
            Shared::Arrow => 32512,
            Shared::IBeam => 32513,
            Shared::SizeNwse => 32642,
            Shared::SizeNesw => 32643,
            Shared::SizeWe => 32644,
            Shared::SizeNs => 32645,
        }
    }
}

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
}

/// 導いた `Clone` (組の欄の `clone`) は Flux が止まるので、写せる欄は写して作る。
impl Clone for Cursor {
    fn clone(&self) -> Cursor {
        Cursor { hot: self.hot, size: self.size, and: self.and.clone(), xor: self.xor.clone() }
    }
}

/// CreateIcon の白黒のアイコン。
#[derive(Debug, PartialEq, Eq)]
pub struct Mono {
    /// 幅と高さ。
    pub size: (u32, u32),
    /// AND の面と XOR の面 (行は 2 バイトの境へ揃える)。
    pub planes: [Vec<u8>; 2],
}

/// 導いた `Clone` (組の欄の `clone`) は Flux が止まるので、写せる欄は写して作る。
impl Clone for Mono {
    fn clone(&self) -> Mono {
        Mono { size: self.size, planes: self.planes.clone() }
    }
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
    /// LoadIconA が資源のアイコンの組に振った共有のハンドル: (モジュール, 名前) から。カーソルと同じハンドルの並び。
    /// 像を選ぶのは像を使うとき (組の中の選び方は、像を読む関数とともに測る)。ハンドルは [`Cursors::insert_icon`] だけが振る。
    icons: BTreeMap<(u32, crate::pe::Key), Hcursor>,
    /// CreateIcon と ExtractIconA のアイコン。カーソルと同じハンドルの並び。ハンドルは [`Cursors::create_icon`] だけが振る。
    pub created: BTreeMap<Hcursor, super::picture::Picture>,
    /// WM_SETICON が大きいアイコンから作った小さいアイコン。ハンドルは [`Cursors::make_icon`] だけが振る。
    made: BTreeSet<Hcursor>,
    /// 小さいアイコンを作ったクラスが使ううちに DestroyIcon したアイコンと、その後にそのクラスのウィンドウを作ったか。
    held: BTreeMap<Hcursor, bool>,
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

/// WM_SETCURSOR の既定の処理が選ぶもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointed {
    /// クラスのカーソルにして 0 を返す。
    Class(Hcursor),
    /// IDC_ARROW の共有のカーソルにして 0 を返す。
    Arrow,
    /// 大きさを変える枠の共有のカーソルにして TRUE を返す。
    Sizing(Shared),
    /// 今のカーソルのまま 0 を返す。
    Keep,
}

/// クラスのカーソル `class` (無ければ 0) のウィンドウの、当たった場所 `hit` の WM_SETCURSOR の既定の処理が選ぶもの。
///
/// Windows 実機 (guest/classcursor.golden) では、クラスのカーソルを使うのはクライアントだけで、カーソルの無いクラスは今のまま。
/// 大きさを変える枠 (HTLEFT から HTBOTTOMRIGHT) は、枠の無いウィンドウでも、向きのカーソルにして TRUE を返す。
///
/// # 契約
/// - 拒む: HTSIZE・HTHSCROLL・HTOBJECT か、HTCLOSE より大きく HTERROR より小さい場所 (Windows で測っていない) か、下の 16 ビットに収まらない場所なら `None`
/// - 後: クライアントはクラスのカーソル (無ければ今のまま)、大きさを変える枠は向きのカーソル、他の場所は IDC_ARROW @test(sake::guests classcursor::the_default_host_matches_windows) @kani(user_pointed_cursor)
///
/// 篩型で絞らない: ハンドルと場所はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> Option<Pointed>)]
pub const fn pointed(class: u32, hit: u32) -> Option<Pointed> {
    match (class, hit) {
        (0, HTCLIENT) => Some(Pointed::Keep),
        (_, HTCLIENT) => Some(Pointed::Class(Hcursor(class))),
        // HTLEFT・HTRIGHT。
        (_, 10 | 11) => Some(Pointed::Sizing(Shared::SizeWe)),
        // HTTOP・HTBOTTOM。
        (_, 12 | 15) => Some(Pointed::Sizing(Shared::SizeNs)),
        // HTTOPLEFT・HTBOTTOMRIGHT。
        (_, 13 | 17) => Some(Pointed::Sizing(Shared::SizeNwse)),
        // HTTOPRIGHT・HTBOTTOMLEFT。
        (_, 14 | 16) => Some(Pointed::Sizing(Shared::SizeNesw)),
        // HTNOWHERE・HTCAPTION・HTSYSMENU・HTMENU・HTVSCROLL・HTMINBUTTON・HTMAXBUTTON・HTBORDER・HTCLOSE・HTERROR・HTTRANSPARENT。
        (_, 0 | 2 | 3 | 5 | 7 | 8 | 9 | 18 | 20 | 0xFFFE | 0xFFFF) => Some(Pointed::Arrow),
        _ => None,
    }
}

impl Cursors {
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

    /// (モジュール, 名前) に振った共有の資源のアイコン。
    ///
    /// # 契約
    /// - 拒む: その組にまだ振っていなければ `None`
    /// - 後: その組に [`Cursors::insert_icon`] が振ったハンドル @test(the_resicon_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self, u32, &crate::pe::Key) -> Option<Hcursor>)]
    pub fn shared_icon(&self, module: u32, name: &crate::pe::Key) -> Option<Hcursor> {
        self.icons.get(&(module, name.clone())).copied()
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
    /// - 後: 次の奇数のハンドルを (モジュール, 名前) の共有のアイコンにして返す @test(the_resicon_scenario_translated_matches_windows)
    /// - 変える: self.icons, self.next
    /// - 失敗: 何も変えない @test(the_resicon_scenario_translated_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, crate::pe::Key) -> Option<Hcursor>)]
    pub fn insert_icon(&mut self, module: u32, name: crate::pe::Key) -> Option<Hcursor> {
        let handle = self.take()?;
        self.icons.insert((module, name), handle);
        Some(handle)
    }

    /// CreateIcon か ExtractIconA のアイコンを新しいハンドルで置く。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 次の奇数のハンドルで置いて返す @test(sake::guests iconown::the_default_host_matches_windows)
    /// - 変える: self.created, self.next
    /// - 失敗: 何も変えない @test(the_cursor_scenario_translated_matches_windows)
    pub fn create_icon(&mut self, icon: super::picture::Picture) -> Option<Hcursor> {
        let handle = self.take()?;
        self.created.insert(handle, icon);
        Some(handle)
    }

    /// クラスが使ううちに DestroyIcon したアイコンを覚える。
    ///
    /// # 契約
    /// - 後: `icon` は、その後にウィンドウを作っていないものになる @test(sake::guests iconclass::the_default_host_matches_windows)
    /// - 変える: self.held
    pub fn hold(&mut self, icon: Hcursor) {
        self.held.insert(icon, false);
    }

    /// クラスが使ううちに DestroyIcon したアイコンなら、その後にそのクラスのウィンドウを作ったか。
    ///
    /// # 契約
    /// - 拒む: [`Cursors::hold`] したアイコンでなければ `None`
    /// - 後: [`Cursors::window_uses`] の後なら真 @test(sake::guests iconclass::the_default_host_matches_windows)
    #[must_use]
    pub fn held(&self, icon: Hcursor) -> Option<bool> {
        self.held.get(&icon).copied()
    }

    /// 大きいアイコンが `icon` のクラスのウィンドウを作る。
    ///
    /// # 契約
    /// - 後: `icon` が [`Cursors::hold`] したものなら、ウィンドウを作ったと覚える @test(sake::guests iconclass::the_default_host_matches_windows)
    /// - 変える: self.held
    pub fn window_uses(&mut self, icon: Hcursor) {
        if let Some(used) = self.held.get_mut(&icon) {
            *used = true;
        }
    }

    /// CreateIcon のアイコンを ([`Cursors::hold`] したものも) 忘れる。
    ///
    /// # 契約
    /// - 後: `icon` はどの種類でもないハンドルになる @test(sake::guests iconclass::the_default_host_matches_windows)
    /// - 変える: self.created, self.held
    pub fn release(&mut self, icon: Hcursor) {
        self.created.remove(&icon);
        self.held.remove(&icon);
    }

    /// WM_SETICON が大きいアイコンから作る小さいアイコンを新しいハンドルで置く。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 次の奇数のハンドルで置いて返す @test(sake::guests seticon::the_default_host_matches_windows)
    /// - 変える: self.made, self.next
    /// - 失敗: 何も変えない @test(the_cursor_scenario_translated_matches_windows)
    pub fn make_icon(&mut self) -> Option<Hcursor> {
        let handle = self.take()?;
        self.made.insert(handle);
        Some(handle)
    }

    /// WM_SETICON が大きいアイコンから作った小さいアイコンのハンドルか。
    ///
    /// # 契約
    /// - 後: [`Cursors::make_icon`] が振ったハンドルなら真 @test(sake::guests iconown::the_default_host_matches_windows)
    #[must_use]
    pub fn is_made(&self, handle: Hcursor) -> bool {
        self.made.contains(&handle)
    }

    /// CreateCursor か資源から作ったカーソルのハンドルか。
    ///
    /// # 契約
    /// - 後: [`Cursors::insert`] が振って消えていないハンドルなら真 @test(sake::guests iconown::the_default_host_matches_windows)
    #[must_use]
    pub fn is_created_cursor(&self, handle: Hcursor) -> bool {
        self.cursors.contains_key(&handle)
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
    fn of(&self, thread: ThreadId) -> Option<Hcursor> {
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

/// 白黒の面 `plane` (幅 `width`、行は 2 バイトの境へ揃える) の (`x`, `y`) のビット。
///
/// # 契約
/// - 拒む: 幅の右か、面の外の位置なら `None`
/// - 後: 行の左の画素がバイトの上のビット @test(sake::guests seldir::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも (外は `None`)
#[flux_rs::spec(fn(&[u8], u32, u32, u32) -> Option<bool>)]
pub(super) fn plane_bit(plane: &[u8], width: u32, x: u32, y: u32) -> Option<bool> {
    let at = plane_len(width, 1).checked_mul(y)?.checked_add(x / 8).filter(|_| x < width)?;
    plane.get(usize::try_from(at).ok()?).map(|byte| byte << (x % 8) & 0x80 != 0)
}

/// 白黒の AND の面と XOR の面を `at` の番地から読む。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 二つの面。触れられなければ access violation の答え @test(the_cursor_scenario_translated_matches_windows) @test(sake::guests iconown::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 面を読むために借りる
///
/// 篩型で絞らない: 番地や大きさはどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32), [u32; 2]) -> Result<Result<[Vec<u8>; 2], Reply>, End>)]
pub(super) fn read_planes(ctx: &mut Ctx<'_, '_, User>, (width, height): (u32, u32), [and, xor]: [u32; 2]) -> Result<Result<[Vec<u8>; 2], Reply>, End> {
    let at = ctx.at();
    let len = crate::guest::host_len(plane_len(width, height));
    let mut planes = [vec![0u8; len], vec![0u8; len]];
    let [and_plane, xor_plane] = &mut planes;
    let read = abi::read_into(ctx.core().process, ctx.env(), Va::new(and), and_plane).and_then(|()| abi::read_into(ctx.core().process, ctx.env(), Va::new(xor), xor_plane));
    Ok(match read.or_raise(at)? {
        Ok(()) => Ok(planes),
        Err(reply) => Err(reply),
    })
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
    const API: &str = "CreateCursor";
    if width.cast_signed() <= 0 || height.cast_signed() <= 0 {
        return Err(unsupported(API, User32Case::NonPositiveSize));
    }
    let [and, xor] = match read_planes(ctx, (width, height), [and, xor])? {
        Ok(planes) => planes,
        Err(reply) => return Ok(reply),
    };
    let cursor = Cursor { hot: (x.cast_signed(), y.cast_signed()), size: (width, height), and, xor: Xor::Mono(xor) };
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
    if cursors.is_current(handle) {
        cursors.doomed.insert(handle);
        return Ok(Reply::Return(FALSE));
    }
    cursors.cursors.remove(&handle);
    Ok(Reply::Return(TRUE))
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
/// - 拒む: 作っていないか消える印のついたカーソル (LoadCursorA の共有のカーソルは選べる) なら `End`
/// - 後: 呼んだスレッドの今のカーソルを替え (NULL なら無くし)、前のカーソル (無ければ NULL) を返す。前のカーソルに消える印がついていて、どのスレッドも選ばなくなれば消して NULL を返す
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn set_cursor(ctx: &mut Ctx<'_, '_, User>, (cursor,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    let next = (cursor != 0).then_some(Hcursor(cursor));
    if let Some(next) = next
        && next != ARROW
        && !super::icons::is_shared_cursor(next)
        && (!ctx.dll().cursors.cursors.contains_key(&next) || ctx.dll().cursors.doomed.contains(&next))
    {
        return Err(unsupported("SetCursor", User32Case::UncreatedOrDyingCursor));
    }
    let previous = ctx.dll_mut().cursors.select(at.thread, next);
    Ok(Reply::Return(previous.map_or(0, |cursor| cursor.0)))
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
