//! 最上位のウィンドウの列挙 (user32 の `EnumWindows`)、名前で探す (`FindWindowA`)、ウィンドウの持ち主
//! (`GetWindowThreadProcessId`)、ウィンドウか (`IsWindow`)。
//!
//! `FindWindowA` を Windows 実機 (guest/findwin.golden、一つのクラスの隠れた三つのポップアップ) で測った規則:
//! - クラスは名前 (大文字と小文字を区別しない) かアトム、NULL なら全て。題は NULL なら全て、空の文字列は空の題の
//!   ウィンドウだけ、他は大文字と小文字を区別せずに全体が等しいもの (前の部分だけでは当たらない)。
//! - 当たるウィンドウのうち新しく作ったもの (Z 順の上) を返す。無ければ 0。登録していないクラスでも 0 で、
//!   どの場合も最後のエラーは変えない。
//! - 題の大文字と小文字は、名前の照合と同じ大文字の表 ([`sake::host::fold_unit`]) で UTF-16 の単位ごとに畳んで比べる
//!   (測ったのは ASCII の題)。
//!
//! Windows 実機 (guest/krkrmisc.golden、隠れた三つのポップアップ) で測った規則:
//! - 呼び返しを (ウィンドウ、データ) で、新しく作ったウィンドウから順 (Z 順) に呼ぶ。
//! - 呼び返しが 0 を返せばそこで止めて FALSE、全て呼べば TRUE。どちらも最後のエラーは変えない。
//! - 見えるウィンドウがあれば、`EnumThreadWindows` と同じ Z 順 (808、guest/wizlist.ja-golden)。
//! - 壊したウィンドウは来ない。sake のプロセスの外のウィンドウは無いので、このプロセスのウィンドウだけを数える。
//!
//! `EnumThreadWindows` を Windows 実機 (808、guest/wizlong.ja-golden、見える組のあるスレッド) で測った規則:
//! - そのスレッドの最上位のウィンドウを Z 順に渡し、一番後ろに、IME のためにシステムがスレッドごとに作る二つの隠れた止まったウィンドウ
//!   ([`super::imewnd::listed`]) を渡す。隠れた持ち主は、持たれるフォームのすぐ後ろにある。前面でない組の中で見せただけのフォームは持ち主のすぐ後ろ。
//! - 呼び返しが 0 を返せばそこで止めて FALSE、全て呼べば TRUE。どちらも最後のエラーは呼び返しの残したまま。
//! - 無いスレッドの番号では一度も呼ばずに TRUE で、最後のエラーは ERROR_INVALID_PARAMETER。
//!
//! `FindWindowExA` を Windows 実機 (808、guest/comboedit.golden、隠れたダイアログの WM_INITDIALOG の中) で測った規則:
//! - 親の直の子だけを Z 順 (子の並び) に見る (ダイアログから探しても ComboBox の中の Edit は当たらない)。`after` が NULL なら
//!   最初の子から、子なら次の子から。クラスと題は `FindWindowA` と同じ照合で、最初に当たる子を返し、無ければ 0。
//! - 当たっても当たらなくても最後のエラーは変えず、ダイアログの手続きには何も送らない。
//! - CBS_DROPDOWN の ComboBox の子は中の Edit (番号 1001、クラス Edit、題は空) だけ。
//!
//! 測っていない使い方 (Z 順を測っていないウィンドウまで進む列挙、作成か破棄の途中のウィンドウ) は `Unsupported`。

use sake_save::Save;
use sake::win::WinError;
use sake::win::args::{Param, ThreadNumber};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::abi::{self, Guest};
use kome::ThreadId;

use super::{Hwnd, Life, Role, Window};
use sake::run::CodePage;
use sake::end::End;
use sake::guest::Va;
use sake::win::leaf::called;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use crate::then::UserThen;
use sake_user32_core::findwindow;
use sake::win::callback::{Arg, Callback};
use sake::win::{Reply, state};

/// 最上位のウィンドウの列挙の関数。
pub static APIS: [Api; 8] = [
    row!(User32, "EnumWindows", enum_windows),
    row!(User32, "EnumThreadWindows", enum_thread_windows),
    row!(User32, "FindWindowA", narrow pure(finding) findwindow::find_window::<false>, crate::frame::FirstUse::CALLED),
    row!(User32, "FindWindowW", pure(finding) findwindow::find_window::<true>),
    row!(User32, "FindWindowExA", narrow pure(finding) findwindow::find_window_ex::<false>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "FindWindowExW", narrow pure(finding) findwindow::find_window_ex::<true>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetWindowThreadProcessId", portable get_window_thread_process_id),
    row!(User32, "IsWindow", pure(crate::place::states::window_state) sake_user32_core::windowstate::is_window),
];

/// 途中の列挙: 呼び返し、データ、まだ呼んでいないウィンドウ (次に呼ぶものが最後)。
#[derive(Debug, Save)]
pub struct Enumeration {
    proc_addr: u32,
    data: u32,
    rest: Vec<Hwnd>,
    /// 残りの後ろに Z 順を測っていないウィンドウがあれば、列挙を始めた API。
    beyond: Option<&'static Api>,
}

/// 次のウィンドウの呼び返し、無ければ `answer`。
///
/// # 契約
/// - 拒む: 残りの後ろに Z 順を測っていないウィンドウがあれば `Unsupported`
/// - 後: 残りのうち次のまだ在るウィンドウ (IME の窓は常に在る) で呼び返しを呼び (列挙を `thread` の列に戻す)、無ければ `answer`。呼び返しが壊したウィンドウは飛ばす @test(sake::guests krkrmisc::the_default_host_matches_windows) @test(sake::guests wintree::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列挙を外した後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, Enumeration, u32) -> Result<Reply, End>)]
fn next(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, mut enumeration: Enumeration, answer: u32) -> Result<Reply, End> {
    while let Some(hwnd) = enumeration.rest.pop() {
        if !ctx.dll().windows.contains_key(&hwnd) && ctx.dll().ime_windows.owner(hwnd.0).is_none() {
            continue;
        }
        let args = vec![Arg::Value(hwnd.0), Arg::Value(enumeration.data)];
        let target = enumeration.proc_addr;
        ctx.dll_mut().enumerations.entry(thread).or_default().push(enumeration);
        return Ok(Reply::Call(Callback { target, args, then: UserThen::Enumerate.then() }));
    }
    match enumeration.beyond {
        Some(api) => Err(unsupported(api.name, User32Case::EnumUnmeasuredOrder)),
        None => Ok(Reply::Return(answer)),
    }
}

/// ウィンドウの並び `rest` (次に呼ぶものが最後、`beyond` ならその後ろに Z 順を測っていないウィンドウ) を呼び返し `proc_addr` へ渡す列挙を始める。並びが空なら `empty`。
///
/// # 契約
/// - 拒む: 残りの後ろに Z 順を測っていないウィンドウがあれば、呼び返しがそこまで進むと `Unsupported`
/// - 後: 並びの後ろから順に呼び返しを呼ぶ列挙を始める。並びが空なら呼ばずに `empty` @test(sake::guests krkrmisc::the_default_host_matches_windows) @test(sake::guests wintree::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列挙を外した後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Param), (Vec<Hwnd>, Option<&Api>), u32) -> Result<Reply, End>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, User>, (proc_addr, data): (Va, Param), (rest, beyond): (Vec<Hwnd>, Option<&'static Api>), empty: u32) -> Result<Reply, End> {
    let thread = ctx.thread();
    next(ctx, thread, Enumeration { proc_addr: proc_addr.get(), data: data.0, rest, beyond }, empty)
}

/// ウィンドウ `window` が最上位のウィンドウの並び (列挙と FindWindow) に現れるか。
///
/// # 契約
/// - 拒む: コンボボックスか、並びに現れる作成か破棄の途中のウィンドウ (`dying`) なら `api` の `Unsupported`
/// - 後: 最上位のウィンドウなら真 @test(sake::guests findwin::the_default_host_matches_windows) @test(sake::guests wintree::the_default_host_matches_windows)
fn listed_top(window: &Window, role: &Role, api: &'static str, dying: User32Case) -> Result<bool, End> {
    // コンボボックスの開く一覧 (クラス ComboLBox) は Windows では親の無いウィンドウで、列挙に現れる。
    if role.combo_list() {
        return Err(unsupported(api, User32Case::ComboListWindow));
    }
    if !super::family::listed(window.family) {
        return Ok(false);
    }
    if window.life != Life::Alive {
        return Err(unsupported(api, dying));
    }
    Ok(true)
}

/// 開く一覧のウィンドウ (ComboLBox) が無いか。
///
/// # 契約
/// - 拒む: 引き継いだコンボボックスの開く一覧があれば `api` の `Unsupported`
/// - 後: 無ければ `Ok(())` @test(sake::guests krkrmisc::the_default_host_matches_windows)
fn refuse_lists(user: &User, api: &'static str) -> Result<(), End> {
    if super::inherited::has_list(user) { Err(unsupported(api, User32Case::ComboListWindow)) } else { Ok(()) }
}

/// 最上位のウィンドウの列挙が渡すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reach {
    /// 最上位のウィンドウだけ (`EnumWindows` と、親が NULL の `EnumChildWindows`)。
    Tops,
    /// 最上位のウィンドウごとに、その後にその子孫も (親がデスクトップの `EnumChildWindows`)。
    Descendants,
}

/// 最上位のウィンドウの列挙 (`EnumWindows` と、親が NULL かデスクトップの `EnumChildWindows`) を始める。
///
/// # 契約
/// - 拒む: 作成か破棄の途中のウィンドウか ComboBox があるか、見えるウィンドウがあって子孫も渡すなら `api` の `Unsupported`。見えるウィンドウがあってウィンドウを持つスレッドが二つ以上なら、呼び返しが IME のウィンドウまで進むと `Unsupported`
/// - 後: このプロセスのウィンドウを新しい順に ([`Reach::Descendants`] なら、それぞれの子孫も親が先の深さ優先で) 呼び返しへ渡す (無ければ呼ばずに TRUE)。見えるウィンドウがあれば重なりの順 ([`User::listing`]) に渡し、ウィンドウを持つスレッドが一つだけなら IME のウィンドウ ([`super::imewnd::listed`]) を終わりに渡す。最後のエラーは変えない @test(sake::guests krkrmisc::the_default_host_matches_windows) @test(sake::guests wintree::the_default_host_matches_windows) @test(sake::guests japan::wizlist::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 列挙を外した後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Va, Param), Reach) -> Result<Reply, End>)]
pub(super) fn every(ctx: &mut Ctx<'_, '_, User>, api: &'static str, asked: (Va, Param), reach: Reach) -> Result<Reply, End> {
    // ハンドルは作った順に大きくなるので、小さい順に並べて後ろから取ると新しい順。
    let mut rest = Vec::with_capacity(ctx.dll().windows.len());
    refuse_lists(ctx.dll(), api)?;
    let (mut visible, mut owner, mut shared) = (false, None, false);
    for (hwnd, window) in &ctx.dll().windows {
        if !listed_top(window, ctx.dll().roles.of(*hwnd), api, User32Case::EnumWithDyingWindow)? {
            continue;
        }
        if window.visible() && reach == Reach::Descendants {
            return Err(unsupported(api, User32Case::EnumWithVisible));
        }
        visible |= window.visible();
        shared |= owner.is_some_and(|thread| thread != window.thread);
        owner = Some(window.thread);
        rest.push(*hwnd);
    }
    if visible {
        let mut found: Vec<Hwnd> = ctx.dll().listing().into_iter().filter(|hwnd| rest.contains(hwnd)).collect();
        if let (false, Some(thread)) = (shared, owner) {
            let japanese = ctx.core().code_page == CodePage::Japanese;
            found.extend(super::imewnd::listed(ctx.dll_mut(), thread, japanese)?);
        }
        found.reverse();
        rest = found;
    }
    if reach == Reach::Descendants {
        let mut order: Vec<Hwnd> = rest.iter().rev().flat_map(|top| core::iter::once(*top).chain(ctx.dll().windows.descendants(*top))).collect();
        order.reverse();
        rest = order;
    }
    let beyond = if visible && shared { Some(called(super::TABLES, api)?) } else { None };
    begin(ctx, asked, (rest, beyond), TRUE)
}

/// # 契約
/// - 拒む: [`every`] の拒むもの
/// - 後: [`every`] の列挙を始める @test(sake::guests krkrmisc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列挙を外した後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Param)) -> Result<Reply, End>)]
fn enum_windows(ctx: &mut Ctx<'_, '_, User>, asked: (Va, Param)) -> Result<Reply, End> {
    every(ctx, "EnumWindows", asked, Reach::Tops)
}

/// `EnumThreadWindows(スレッドの番号, 呼び返し, データ)`。
///
/// Windows 実機 (guest/enumthread.golden) で測った規則:
/// - スレッドの最上位のウィンドウ (隠れたもの、持ち主のあるものも) を重なりの順 ([`super::stacking`]) に渡し、IME のウィンドウ ([`super::imewnd::listed`]) を終わりに渡す。
/// - 始めの並びのうち、呼び返しが壊したものは飛ばす。呼び返しが 0 を返せばそこで止めて 0、他は最後の呼び返しの答えのまま。
/// - ウィンドウの無いスレッドは呼ばずに TRUE。無い番号と終わったスレッドと、ウィンドウもメッセージの列も持たないスレッドは
///   ERROR_INVALID_PARAMETER を立てて TRUE。他は最後のエラーを変えない。
///
/// # 契約
/// - 拒む: スレッドの番号 0 (Windows で測っていない)、[`listed_top`] と [`refuse_lists`] の拒むもの。ハンドルが尽きれば `Limit`
/// - 後: 上の規則 @test(sake::guests enumthread::the_default_host_matches_windows) @test(sake::guests japan::wizlong::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (ThreadNumber, Va, Param)) -> Result<Reply, End>)]
fn enum_thread_windows(ctx: &mut Ctx<'_, '_, User>, (id, proc_addr, data): (ThreadNumber, Va, Param)) -> Result<Reply, End> {
    const API: &str = "EnumThreadWindows";
    if id.0 == 0 {
        return Err(unsupported(API, User32Case::EnumThreadZero));
    }
    let Some(thread) = ctx.thread_numbered(id.0).filter(|thread| *thread == ctx.thread() || ctx.dll().queues.contains(thread) || ctx.dll().windows.values().any(|window| window.thread == *thread)) else {
        return ctx.fail(WinError::INVALID_PARAMETER, TRUE);
    };
    let user = ctx.dll();
    refuse_lists(user, API)?;
    let mut order = Vec::with_capacity(user.desktop.stack.front_first().len().saturating_add(1));
    for hwnd in user.listing() {
        let window = user.window(hwnd.0).ok_or(state("重なりの順のウィンドウが無い"))?;
        if window.thread == thread && listed_top(window, user.roles.of(hwnd), API, User32Case::EnumWithDyingWindow)? {
            order.push(hwnd);
        }
    }
    let japanese = ctx.core().code_page == CodePage::Japanese;
    order.extend(super::imewnd::listed(ctx.dll_mut(), thread, japanese)?);
    order.reverse();
    begin(ctx, (proc_addr, data), (order, None), TRUE)
}

/// 呼び返しが戻った後。
///
/// # 契約
/// - 拒む: `thread` に途中の列挙が無ければ `End`
/// - 後: 呼び返しが 0 なら列挙を終えて FALSE、他は次のウィンドウへ。次が無ければ呼び返しの答え @test(sake::guests krkrmisc::the_default_host_matches_windows) @test(sake::guests wintree::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中の列挙が無いと分かって止まる
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, u32) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, result: u32) -> Result<Reply, End> {
    let enumeration = ctx.dll_mut().enumerations.get_mut(&thread).and_then(Vec::pop).ok_or(state("途中の列挙が無い"))?;
    if result == 0 {
        return Ok(Reply::Return(FALSE));
    }
    next(ctx, thread, enumeration, result)
}

/// # 契約
/// - 拒む: 書けないプロセスの番号の出力は `Unsupported`
/// - 後: ウィンドウを作ったスレッドの番号を返し、出力が NULL でなければそのスレッドのプロセス (別のプロセスのウィンドウも) の番号を書く。IME のウィンドウ ([`super::imewnd`]) もそのスレッドの番号。最後のエラーは変えない。無いウィンドウ (壊したもの、NULL を含む) は出力に触れず ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests wndthread::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn get_window_thread_process_id(ctx: &mut Ctx<'_, '_, User>, (hwnd, process): (Hwnd, Va)) -> Result<Reply, End> {
    const API: &str = "GetWindowThreadProcessId";
    let own = ctx.dll().window(hwnd.0).map(|window| window.thread);
    let Some(thread) = own.or_else(|| ctx.dll().ime_windows.owner(hwnd.0)) else { return super::imewnd::missing(ctx, hwnd.0, crate::imewnd::Answer(0)) };
    let (pid, id) = ctx.guest_ids(thread)?;
    if process.get() != 0 && abi::write_u32(ctx.core().process, ctx.env(), process, pid).or_fault()?.is_err() {
        return Err(unsupported(API, User32Case::UnwritableProcessIdOut));
    }
    Ok(Reply::Return(id))
}

/// 名前でウィンドウを探す関数の借りる状態。
fn finding<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> findwindow::View<'a> {
    let process = ctx.process();
    let (user, _, core, env) = ctx.layers();
    let user: &User = user;
    let guest = sake::win::step::Guest::new(env, process);
    findwindow::View { windows: &user.windows, facts: user, code_page: core.code_page, guest }
}

impl findwindow::Facts for User {
    fn combo_list_window(&self, hwnd: Hwnd) -> bool {
        self.roles.of(hwnd).combo_list()
    }

    fn edits_text(&self, hwnd: Hwnd) -> bool {
        super::control::edits_text(self.roles.of(hwnd))
    }

    fn class_key(&self, atom: u16) -> Option<&[u8]> {
        self.local.classes.get(&atom).map(|class| &*class.key)
    }

    fn registered(&self, key: &[u8]) -> bool {
        self.local.classes.values().any(|class| *class.key == *key)
    }
}

/// `hwnd` が在るウィンドウ (ウィンドウ・デスクトップ・自分の既定の IME のウィンドウ) か。
///
/// # 契約
/// - 拒む: 他のスレッドの既定の IME のウィンドウと、引き継いだコンボボックスの開く一覧の番号 ([`super::inherited::refuse_list`]) と、文字の入力のためのウィンドウなら `Unsupported`
/// - 後: ウィンドウかデスクトップか既定の IME のウィンドウなら真 @test(sake::guests desktopwin::the_default_host_matches_windows) @test(sake::guests immwnd::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd) -> Result<bool, End>)]
pub(super) fn exists(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<bool, End> {
    super::inherited::refuse_list(ctx.dll(), hwnd)?;
    Ok(hwnd.0 == super::desktop::DESKTOP || ctx.dll().window(hwnd.0).is_some() || super::imewnd::is_own(ctx, hwnd.0)?)
}

/// ウィンドウのハンドルが指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// ゲストの作った最上位のウィンドウ。
    TopLevel,
    /// ゲストの作った子のウィンドウ。
    Child,
    /// デスクトップ。
    Desktop,
    /// ゲストの作ったウィンドウの表に無い。
    Missing,
}

/// `hwnd` が指すもの。
///
/// # 契約
/// - 後: 上の通り @test(sake::guests dwmattr::the_default_host_matches_windows)
#[must_use]
pub fn target(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Target {
    match ctx.dll().window(hwnd.0) {
        Some(window) if window.style & super::family::WS_CHILD != 0 => Target::Child,
        Some(_) => Target::TopLevel,
        None if hwnd.0 == super::desktop::DESKTOP => Target::Desktop,
        None => Target::Missing,
    }
}
