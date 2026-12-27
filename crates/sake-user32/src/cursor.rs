//! カーソル: CreateCursor・DestroyCursor・GetCursor・SetCursor・ShowCursor と、ポインタの位置を比べる PtInRect。
//!
//! 今のカーソルはスレッドごとに持つ (guest/cursor.golden の Windows 実機: 始めの GetCursor は NULL で
//! ない、作ったカーソルとは違うカーソル。今のカーソルの DestroyCursor は FALSE で、選ばれなくなったときに
//! 消え、それを外す SetCursor は NULL を返す)。カーソルの形は覚えるが、ホストの画面のポインタには映さない。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::win::args::{Bool32, Coord, Extent, Hicon, Hinstance};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use super::class::icon::Usage;
use sake::win::abi::{self, Guest};
use sake_ordered::{BTreeMap, BTreeSet};

use kome::ThreadId;

use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::error::WinError;
use sake::win::Reply;

/// カーソルの関数。
pub static APIS: [Api; 6] = [
    row!(User32, "CreateCursor", create_cursor),
    row!(User32, "ShowCursor", portable show_cursor),
    row!(User32, "DestroyCursor", portable destroy_cursor),
    row!(User32, "GetCursor", get_cursor),
    row!(User32, "SetCursor", portable set_cursor, crate::frame::FirstUse::CALLED),
    row!(User32, "PtInRect", pt_in_rect),
];

/// カーソルのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct Hcursor(pub u32);

/// 始めの今のカーソル (システムの矢印)。
pub const ARROW: Hcursor = Hcursor(0x0001_0003);

/// 最初のカーソルのハンドル (奇数で、ウィンドウのハンドルと重ならない範囲)。
const FIRST_CURSOR: u32 = 0x0003_0001;

/// CreateCursor か資源のカーソル。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Cursor {
    /// ホットスポット。
    #[save(1)]
    pub hot: (i32, i32),
    /// 幅と高さ。
    #[save(2)]
    pub size: (u32, u32),
    /// AND の面 (行は 2 バイトの境へ揃える)。
    #[save(3)]
    pub and: Vec<u8>,
    /// XOR の面。
    #[save(4)]
    pub xor: Xor,
    /// XOR の面に、高さの後の一行が続くか (CreateIconIndirect の、高さが奇数の白黒の面。GetIconInfo だけが見せる)。
    #[save(5, absent = false)]
    pub odd: bool,
}

/// カーソルの XOR の面。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Xor {
    /// 白黒 (行は 2 バイトの境へ揃える)。
    #[save(1)]
    Mono(#[save(1)] Vec<u8>),
    /// 色 (0x00RRGGBB、上の行から)。
    #[save(2)]
    Color(#[save(1)] Vec<u32>),
    /// アルファを持つ色 (0xAARRGGBB、上の行から)。
    #[save(3)]
    Solid(#[save(1)] Vec<u32>),
}

/// 導いた `Clone` (組の欄の `clone`) は Flux が止まるので、写せる欄は写して作る。
impl Clone for Cursor {
    fn clone(&self) -> Cursor {
        Cursor { hot: self.hot, size: self.size, and: self.and.clone(), xor: self.xor.clone(), odd: self.odd }
    }
}

/// CreateIcon の白黒のアイコン。
#[derive(Debug, PartialEq, Eq, Save)]
pub struct Mono {
    /// 幅と高さ。
    #[save(1)]
    pub size: (u32, u32),
    /// AND の面と XOR の面 (行は 2 バイトの境へ揃える)。
    #[save(2)]
    pub planes: [Vec<u8>; 2],
}

/// 導いた `Clone` (組の欄の `clone`) は Flux が止まるので、写せる欄は写して作る。
impl Clone for Mono {
    fn clone(&self) -> Mono {
        Mono { size: self.size, planes: self.planes.clone() }
    }
}

/// 資源のアイコンを読むときに求めた大きさ。同じ組でも大きさが違えば別の共有のハンドル (Windows 実機 guest/bgiwin.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum IconSize {
    /// SM_CXICON・SM_CYICON (LoadIconA・LoadIconW)。
    #[save(1)]
    Default,
    /// SM_CXSMICON・SM_CYSMICON の 16x16 (LoadImageA)。
    #[save(2)]
    Small,
}

/// CreateIcon と ExtractIconA のアイコンの今。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Own {
    /// 在る。
    #[save(1)]
    Alive(#[save(1)] super::picture::Picture),
    /// 小さいアイコンを作ったクラスが使ううちに DestroyIcon した。
    #[save(2)]
    Held {
        /// その後にそのクラスのウィンドウを作ったか。
        #[save(1)]
        used: bool,
    },
}

/// カーソルの表。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Cursors {
    /// 作ったカーソル。ハンドルは [`Cursors::insert`] だけが振る (資源のアイコンと同じ並び)。
    #[save(1)]
    cursors: BTreeMap<Hcursor, Cursor>,
    /// スレッドごとの今のカーソル (`None` は NULL。表に無いスレッドは [`ARROW`])。
    #[save(2)]
    pub current: BTreeMap<ThreadId, Option<Hcursor>>,
    /// 今のカーソルのうちに DestroyCursor したカーソル (選ばれなくなったときに消える)。
    #[save(3)]
    pub doomed: BTreeSet<Hcursor>,
    /// LoadCursorA が資源から作った共有のカーソル: (モジュール, 名前) から。
    #[save(4)]
    pub loaded: BTreeMap<(u32, sake::pe::Key), Hcursor>,
    /// LoadIconA と LoadImageA が資源のアイコンの組に振った共有のハンドル: (モジュール, 名前, 大きさ) から。カーソルと同じハンドルの並び。
    /// 像を選ぶのは像を使うとき (組の中の選び方は、像を読む関数とともに測る)。ハンドルは [`Cursors::insert_icon`] だけが振る。
    #[save(5)]
    icons: BTreeMap<(u32, sake::pe::Key, IconSize), Hcursor>,
    /// CreateIcon と ExtractIconA のアイコン。カーソルと同じハンドルの並び。ハンドルは [`Cursors::create_icon`] だけが振る。
    #[save(6)]
    created: BTreeMap<Hcursor, Own>,
    #[save(7)]
    next: u32,
    /// スレッドごとのカーソルの表示の数 (ShowCursor)。表に無いスレッドは [`FIRST_SHOWN`]。
    #[save(8)]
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
#[must_use]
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
    pub(super) fn count(&self, thread: ThreadId) -> i32 {
        self.shown.get(&thread).copied().absent(Absent::Unset, FIRST_SHOWN)
    }

    /// 作ったか資源から読んだカーソル `handle` の面。
    ///
    /// # 契約
    /// - 拒む: 作っていないか消したカーソルなら `None`
    /// - 後: 作ったときの面と熱点 @test(sake::guests iconinfo::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    pub(super) fn drawn(&self, handle: Hcursor) -> Option<&Cursor> {
        self.cursors.get(&handle)
    }

    /// `handle` が、[`Cursor`] の面を持たないアイコンのハンドルか。
    ///
    /// # 契約
    /// - 後: 資源のアイコンの共有のハンドルか、CreateIcon か ExtractIconA のアイコンなら真 @test(undrawn_pictures_are_refused)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    pub(super) fn undrawn(&self, handle: Hcursor) -> bool {
        self.is_shared_icon(handle) || self.picture(handle).is_some()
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
    pub fn destroy(&mut self, handle: Hcursor) -> bool {
        if self.is_current(handle) {
            self.doomed.insert(handle);
            return false;
        }
        self.cursors.remove(&handle);
        true
    }

    /// 作ったカーソルで、どのスレッドも選んでいず、資源の共有のものでもないか。
    ///
    /// # 契約
    /// - 後: すぐに消してよいカーソルなら真 @test(sake::guests iconmade::the_default_host_matches_windows)
    pub(super) fn removable(&self, handle: Hcursor) -> bool {
        self.cursors.contains_key(&handle) && !self.is_current(handle) && !self.loaded.values().any(|shared| *shared == handle)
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
    pub fn shared_icon(&self, module: u32, name: &sake::pe::Key, size: IconSize) -> Option<Hcursor> {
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
    #[flux_rs::spec(fn(&mut Self, u32, sake::pe::Key, IconSize) -> Option<Hcursor>)]
    pub fn insert_icon(&mut self, module: u32, name: sake::pe::Key, size: IconSize) -> Option<Hcursor> {
        let handle = self.take()?;
        self.icons.insert((module, name, size), handle);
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
        self.created.insert(handle, Own::Alive(icon));
        Some(handle)
    }

    /// CreateIcon か ExtractIconA のアイコンの像。
    ///
    /// # 契約
    /// - 拒む: [`Cursors::create_icon`] が振っていないか、DestroyIcon したアイコンなら `None`
    /// - 後: 作ったときの像 @test(sake::guests iconown::the_default_host_matches_windows)
    #[must_use]
    pub fn picture(&self, icon: Hcursor) -> Option<&super::picture::Picture> {
        match self.created.get(&icon)? {
            Own::Alive(picture) => Some(picture),
            Own::Held { .. } => None,
        }
    }

    /// クラスが使ううちに DestroyIcon したアイコンを覚える。
    ///
    /// # 契約
    /// - 後: `icon` は、その後にウィンドウを作っていないものになる @test(sake::guests iconclass::the_default_host_matches_windows)
    /// - 変える: self.created
    pub fn hold(&mut self, icon: Hcursor) {
        self.created.insert(icon, Own::Held { used: false });
    }

    /// クラスが使ううちに DestroyIcon したアイコンなら、その後にそのクラスのウィンドウを作ったか。
    ///
    /// # 契約
    /// - 拒む: [`Cursors::hold`] したアイコンでなければ `None`
    /// - 後: [`Cursors::window_uses`] の後なら真 @test(sake::guests iconclass::the_default_host_matches_windows)
    #[must_use]
    pub fn held(&self, icon: Hcursor) -> Option<bool> {
        match self.created.get(&icon)? {
            Own::Alive(_) => None,
            Own::Held { used } => Some(*used),
        }
    }

    /// 大きいアイコンが `icon` のクラスのウィンドウを作る。
    ///
    /// # 契約
    /// - 後: `icon` が [`Cursors::hold`] したものなら、ウィンドウを作ったと覚える @test(sake::guests iconclass::the_default_host_matches_windows)
    /// - 変える: self.created
    pub fn window_uses(&mut self, icon: Hcursor) {
        if let Some(Own::Held { used }) = self.created.get_mut(&icon) {
            *used = true;
        }
    }

    /// CreateIcon のアイコンを ([`Cursors::hold`] したものも) 忘れる。
    ///
    /// # 契約
    /// - 後: `icon` はどの種類でもないハンドルになる @test(sake::guests iconclass::the_default_host_matches_windows)
    /// - 変える: self.created
    pub fn release(&mut self, icon: Hcursor) {
        self.created.remove(&icon);
    }

    /// WM_SETICON が大きいアイコンから作る小さいアイコンに、カーソルと同じ並びの新しいハンドルを振る (持つのはウィンドウ、[`super::caption::made`])。
    ///
    /// # 契約
    /// - 拒む: ハンドルが尽きれば `None`
    /// - 後: 次の奇数のハンドル (共有のアイコンではない) @test(sake::guests seticon::the_default_host_matches_windows)
    /// - 変える: self.next
    /// - 失敗: 何も変えない @test(the_cursor_scenario_translated_matches_windows)
    pub fn make_icon(&mut self) -> Option<Hcursor> {
        self.take()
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
    #[must_use]
    pub fn of(&self, thread: ThreadId) -> Option<Hcursor> {
        self.current.get(&thread).copied().absent(Absent::Unset, Some(ARROW))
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
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32), [Va; 2]) -> Result<Result<[Vec<u8>; 2], Reply>, End>)]
pub(super) fn read_planes(ctx: &mut Ctx<'_, '_, User>, (width, height): (u32, u32), [and, xor]: [Va; 2]) -> Result<Result<[Vec<u8>; 2], Reply>, End> {
    let at = ctx.at();
    let len = sake::guest::host_len(plane_len(width, height));
    let mut planes = [vec![0u8; len], vec![0u8; len]];
    let [and_plane, xor_plane] = &mut planes;
    let read = abi::read_into(ctx.core().process, ctx.env(), and, and_plane).and_then(|()| abi::read_into(ctx.core().process, ctx.env(), xor, xor_plane));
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
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Coord, Coord, Extent, Extent, Va, Va)) -> Result<Reply, End>)]
fn create_cursor(ctx: &mut Ctx<'_, '_, User>, (_instance, x, y, width, height, and, xor): (Hinstance, Coord, Coord, Extent, Extent, Va, Va)) -> Result<Reply, End> {
    const API: &str = "CreateCursor";
    if width.0 <= 0 || height.0 <= 0 {
        return Err(unsupported(API, User32Case::NonPositiveSize));
    }
    let [and, xor] = match read_planes(ctx, (width.0.cast_unsigned(), height.0.cast_unsigned()), [and, xor])? {
        Ok(planes) => planes,
        Err(reply) => return Ok(reply),
    };
    let cursor = Cursor { hot: (x.0, y.0), size: (width.0.cast_unsigned(), height.0.cast_unsigned()), and, xor: Xor::Mono(xor), odd: false };
    let handle = ctx.dll_mut().cursors.insert(cursor).ok_or(unsupported(API, User32Case::CursorHandlesExhausted))?;
    Ok(Reply::Return(handle.0))
}

/// LoadCursorA の共有のカーソル (システムのものと資源のもの) は今のカーソルでも消さずに TRUE (guest/icons.golden・guest/rescursor.golden)。どのスレッドも選んでいない作ったカーソルなら消して TRUE。今のカーソルなら消さずに、選ばれなくなったときに消える印をつけて FALSE (最後のエラーは変えない)。クラスの使わない作ったアイコンも消して TRUE (guest/iconmade.golden)。無いカーソルか NULL は ERROR_INVALID_CURSOR_HANDLE で FALSE。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hicon,)) -> Result<Reply, End>)]
fn destroy_cursor(ctx: &mut Ctx<'_, '_, User>, (cursor,): (Hicon,)) -> Result<Reply, End> {
    const API: &str = "DestroyCursor";
    let handle = Hcursor(cursor.0);
    if handle == ARROW {
        return Err(unsupported(API, User32Case::SystemCursor));
    }
    if super::icons::is_shared_cursor(handle) || super::rescursor::is_loaded(ctx.dll(), handle) {
        return Ok(Reply::Return(TRUE));
    }
    if ctx.dll().cursors.picture(handle).is_some() {
        if super::class::icon::icon_usage(ctx.dll(), handle).map_err(|case| unsupported(API, case))? != Usage::Free {
            return Err(unsupported(API, User32Case::DestroyedClassIcon));
        }
        ctx.dll_mut().cursors.release(handle);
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
#[flux_rs::spec(fn(&mut Ctx<User>, (Bool32,)) -> Result<Reply, End>)]
fn show_cursor(ctx: &mut Ctx<'_, '_, User>, (show,): (Bool32,)) -> Result<Reply, End> {
    let at = ctx.at();
    let count = ctx.dll_mut().cursors.shown.entry(at.thread).or_insert(FIRST_SHOWN);
    *count = shown_after(*count, show.0 != 0);
    Ok(Reply::Return(count.cast_unsigned()))
}

/// 呼んだスレッドの今のカーソル (無ければ NULL)。
fn get_cursor(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let at = ctx.at();
    Ok(Reply::Return(ctx.dll().cursors.of(at.thread).map(|cursor| cursor.0).absent(Absent::Unset, 0)))
}

/// 呼んだスレッドの今のカーソルを替え (NULL なら無くし)、[`select`] の答えを返す。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hicon,)) -> Result<Reply, End>)]
fn set_cursor(ctx: &mut Ctx<'_, '_, User>, (cursor,): (Hicon,)) -> Result<Reply, End> {
    select(ctx, "SetCursor", cursor.0).map(Reply::Return)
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
    Ok(previous.map(|cursor| cursor.0).absent(Absent::Unset, 0))
}

/// 点が長方形の中 (左と上の辺を含み、右と下の辺を含まない) なら TRUE、外か空の長方形か NULL なら FALSE。読めなければ access violation。
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Coord, Coord)) -> Result<Reply, End>)]
fn pt_in_rect(ctx: &mut Ctx<'_, '_, User>, (rect, x, y): (Va, Coord, Coord)) -> Result<Reply, End> {
    if rect.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let area = match ctx.read_or_raise::<super::Rect>(rect)? {
        Ok(rect) => rect,
        Err(reply) => return Ok(reply),
    };
    let point = super::Point { x: x.0, y: y.0 };
    Ok(Reply::Return(u32::from(area.contains(point))))
}
