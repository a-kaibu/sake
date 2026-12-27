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

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::win::WinError;
use sake::win::args::{Param, ThreadNumber};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::abi::{self, Guest};
use kome::ThreadId;

use super::{Encoding, Hwnd, Life, Window, class_key};
use sake::run::CodePage;
use sake::end::End;
use sake::guest::Va;
use sake::win::leaf::called;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use crate::then::UserThen;
use sake::win::callback::{Arg, Callback};
use sake::win::kernel32::codepage::{cp932::Invalid, widen};
use sake::win::{Reply, state};

#[cfg(kani)]
mod proofs;

/// 最上位のウィンドウの列挙の関数。
pub static APIS: [Api; 8] = [
    row!(User32, "EnumWindows", enum_windows),
    row!(User32, "EnumThreadWindows", enum_thread_windows),
    row!(User32, "FindWindowA", find_window_a, crate::frame::FirstUse::CALLED),
    row!(User32, "FindWindowW", portable find_window_w),
    row!(User32, "FindWindowExA", find_window_ex_a),
    row!(User32, "FindWindowExW", find_window_ex_w),
    row!(User32, "GetWindowThreadProcessId", portable get_window_thread_process_id),
    row!(User32, "IsWindow", portable is_window),
];

/// 途中の列挙: 呼び返し、データ、まだ呼んでいないウィンドウ (次に呼ぶものが最後)。
#[derive(Debug, Save)]
pub struct Enumeration {
    #[save(1)]
    proc_addr: u32,
    #[save(2)]
    data: u32,
    #[save(3)]
    rest: Vec<Hwnd>,
    /// 残りの後ろに Z 順を測っていないウィンドウがあれば、列挙を始めた API。
    #[save(4)]
    beyond: Option<&'static Api>,
}

/// 次のウィンドウの呼び返し、無ければ `answer`。
///
/// # 契約
/// - 拒む: 残りの後ろに Z 順を測っていないウィンドウがあれば `Unsupported`
/// - 後: 残りのうち次のまだ在るウィンドウ (IME の窓は常に在る) で呼び返しを呼び (列挙を `thread` の列に戻す)、無ければ `answer`。呼び返しが壊したウィンドウは飛ばす @test(sake::guests krkrmisc::the_default_host_matches_windows) @test(sake::guests wintree::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を外した後で止まる
///
/// 篩型で絞らない: 番号と答えはどの値でも (写すだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を外した後で止まる
///
/// 篩型で絞らない: 番地と番号はどの値でも (写すだけ)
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
///
/// 篩型で絞らない: 整数を受け取らず返さない
fn listed_top(window: &Window, api: &'static str, dying: User32Case) -> Result<bool, End> {
    // コンボボックスの開く一覧 (クラス ComboLBox) は Windows では親の無いウィンドウで、列挙に現れる。
    if window.role.combo_list() {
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
///
/// 篩型で絞らない: 整数を受け取らず返さない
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
/// - 後: このプロセスのウィンドウを新しい順に ([`Reach::Descendants`] なら、それぞれの子孫も親が先の深さ優先で) 呼び返しへ渡す (無ければ呼ばずに TRUE)。見えるウィンドウがあれば重なりの順 ([`User::listing`]) に渡し、ウィンドウを持つスレッドが一つだけなら IME のウィンドウ ([`super::imewnd::listed`]) を終わりに渡す。最後のエラーは変えない @test(sake::guests krkrmisc::the_default_host_matches_windows) @test(sake::guests wintree::the_default_host_matches_windows) @test(sake::wizard wizlist_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を外した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Va, Param), Reach) -> Result<Reply, End>)]
pub(super) fn every(ctx: &mut Ctx<'_, '_, User>, api: &'static str, asked: (Va, Param), reach: Reach) -> Result<Reply, End> {
    // ハンドルは作った順に大きくなるので、小さい順に並べて後ろから取ると新しい順。
    let mut rest = Vec::with_capacity(ctx.dll().windows.len());
    refuse_lists(ctx.dll(), api)?;
    let (mut visible, mut owner, mut shared) = (false, None, false);
    for (hwnd, window) in &ctx.dll().windows {
        if !listed_top(window, api, User32Case::EnumWithDyingWindow)? {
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
        let mut order: Vec<Hwnd> = rest.iter().rev().flat_map(|top| core::iter::once(*top).chain(super::family::descendants(ctx.dll(), *top))).collect();
        order.reverse();
        rest = order;
    }
    let beyond = if visible && shared { Some(called(super::TABLES, api)?) } else { None };
    begin(ctx, asked, (rest, beyond), TRUE)
}

/// # 契約
/// - 拒む: [`every`] の拒むもの
/// - 後: [`every`] の列挙を始める @test(sake::guests krkrmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を外した後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
/// - 後: 上の規則 @test(sake::guests enumthread::the_default_host_matches_windows) @test(sake::wizard wizlong_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 既定の IME のウィンドウのハンドルを取る途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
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
        if window.thread == thread && listed_top(window, API, User32Case::EnumWithDyingWindow)? {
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中の列挙が無いと分かって止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn get_window_thread_process_id(ctx: &mut Ctx<'_, '_, User>, (hwnd, process): (Hwnd, Va)) -> Result<Reply, End> {
    const API: &str = "GetWindowThreadProcessId";
    let own = ctx.dll().window(hwnd.0).map(|window| window.thread);
    let Some(thread) = own.or_else(|| ctx.dll().ime_windows.owner(hwnd.0)) else { return super::imewnd::missing(ctx, hwnd.0, 0) };
    let (pid, id) = ctx.guest_ids(thread)?;
    if process.get() != 0 && abi::write_u32(ctx.core().process, ctx.env(), process, pid).or_fault()?.is_err() {
        return Err(unsupported(API, User32Case::UnwritableProcessIdOut));
    }
    Ok(Reply::Return(id))
}

/// # 契約
/// - 拒む: NULL・HWND_MESSAGE・無い親、親の子でない `after`、見える親、作成か破棄の途中の子、登録もシステムのクラスでもない
///   クラスの名前、文字を持つ Edit の題との照合、`FindWindowA` の拒む名前と題は `Unsupported`。名前を読めなければ access violation
/// - 後: 親の直の子のうち `after` の後 (NULL なら最初) からクラスと題の当たる最初の子を返し、無ければ 0。最後のエラーは変えない @test(sake::guests comboedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Hwnd, Va, Va)) -> Result<Reply, End>)]
fn find_window_ex_a(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Hwnd, Va, Va)) -> Result<Reply, End> {
    find_window_ex(ctx, Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`find_window_ex`] の拒むもの
/// - 後: [`find_window_ex`] の W 版 @test(sake::guests dlgtextw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Hwnd, Va, Va)) -> Result<Reply, End>)]
fn find_window_ex_w(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Hwnd, Va, Va)) -> Result<Reply, End> {
    find_window_ex(ctx, Encoding::Wide, args)
}

/// FindWindowExA と FindWindowExW の共通。
///
/// # 契約
/// - 拒む: [`wanted`] の拒む名前と題、登録の無いクラス、親の無い検索、見える親、子でない `after`、破棄の途中の子、文字を持つ Edit の題なら `Unsupported`
/// - 後: `after` より後の子のうちクラスと題の当たる最初のもの。無ければ 0 @test(sake::guests comboedit::the_default_host_matches_windows) @test(sake::guests dlgtextw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, (Hwnd, Hwnd, Va, Va)) -> Result<Reply, End>)]
fn find_window_ex(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (parent, after, class_name, window_name): (Hwnd, Hwnd, Va, Va)) -> Result<Reply, End> {
    let find = encoding.pick("FindWindowExA", "FindWindowExW");
    let (class, title) = match wanted(ctx, find, encoding, class_name.get(), window_name.get())? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    if let ClassWanted::Key(key) = &class
        && !ctx.dll().local.classes.values().any(|registered| *registered.key == **key)
        && !super::api::SYSTEM_CLASSES.contains(&key.as_slice())
    {
        return Err(unsupported(find, User32Case::FindUnregisteredClass));
    }
    let user = ctx.dll();
    let Some(window) = user.window(parent.0) else {
        return Err(unsupported(find, User32Case::FindChildOfNoWindow));
    };
    if super::family::shown(user, parent) {
        return Err(unsupported(find, User32Case::FindAmongVisible));
    }
    let after_at = if after.0 == 0 {
        None
    } else {
        Some(window.children.iter().position(|child| child.0 == after.0).ok_or(unsupported(find, User32Case::FindAfterNotChild))?)
    };
    let start = search_start(after_at).ok_or(state("子の位置"))?;
    for hwnd in window.children.iter().skip(start) {
        let child = user.windows.get(hwnd).ok_or(state("子のウィンドウが無い"))?;
        if child.life != Life::Alive {
            return Err(unsupported(find, User32Case::FindWithDyingWindow));
        }
        let class_matches = class.matches(user, child);
        let title_matches = match &title {
            None => true,
            Some(wanted) => {
                // Edit は文字を自分で持つので、文字を持つ Edit の題 (ウィンドウの名前) は測っていない。
                if super::control::edits_text(&child.role) && !child.text.is_empty() {
                    return Err(unsupported(find, User32Case::FindEditTitle));
                }
                folded(child.text.units()) == *wanted
            }
        };
        if class_matches && title_matches {
            return Ok(Reply::Return(hwnd.0));
        }
    }
    Ok(Reply::Return(0))
}

/// FindWindowExA が見始める子の位置: `after` が NULL (`None`) なら最初の子、子 (並びの `at`) ならその次。
///
/// # 契約
/// - 拒む: 次の位置が usize を超えれば `None`
/// - 後: `None` は 0、`Some(at)` は `at + 1` @kani(find_child_start) @test(sake::guests comboedit::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置は子の並びの位置 (position が返す)
const fn search_start(after_at: Option<usize>) -> Option<usize> {
    match after_at {
        None => Some(0),
        Some(at) => at.checked_add(1),
    }
}

/// 題を比べるための形: 既定の ANSI コードページから UTF-16 にし、名前の照合の大文字の表で畳んだ単位。
///
/// # 契約
/// - 拒む: 932 の置き換える変換が失敗すれば `None`
/// - 後: 932 は MultiByteToWideChar(932, 0) と同じ単位 (変換できない組は置き換える)、1252 は MultiByteToWideChar(1252, 0) と同じ表の単位を、
///   `fold_unit` で畳んだもの @test(sake::guests findwin::the_default_host_matches_windows) @kani(findwin_title_fold)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn folded_title(text: &[u8], code_page: CodePage) -> Option<Vec<u16>> {
    widen(text, code_page, Invalid::Replace).map(|units| folded(&units))
}

/// 題の単位を、名前の照合の大文字の表で畳む。
///
/// # 契約
/// - 後: 各々の単位を `fold_unit` で畳んだ同じ長さの並び @test(sake::guests findwin::the_default_host_matches_windows) @kani(findwin_title_fold)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn folded(units: &[u16]) -> Vec<u16> {
    units.iter().copied().map(sake::host::fold_unit).collect()
}

/// 探すクラスと題 (畳んだ単位、NULL なら `None`) をゲストの引数から読む (`FindWindowA`・`FindWindowW`・`FindWindowExA`)。
///
/// # 契約
/// - 拒む: 256 単位を超える名前、HIWORD が 0 で 0 でない題、A 版の 1252 で ASCII でない題、W 版の ASCII でないクラスは `Unsupported`。名前を読めなければ access violation の `Err(reply)`
/// - 後: クラス (名前は大文字にした形、アトム、NULL は全て) と題 @test(sake::guests findwin::the_default_host_matches_windows) @test(sake::guests comboedit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, u32, u32) -> Result<Result<(ClassWanted, Option<Vec<u16>>), Reply>, End>)]
fn wanted(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, class_name: u32, window_name: u32) -> Result<Result<(ClassWanted, Option<Vec<u16>>), Reply>, End> {
    let class = match super::class::class_name(ctx, api, encoding, class_name)? {
        Ok(Ok(text)) => ClassWanted::Key(class_key(text)),
        Ok(Err(0)) => ClassWanted::Any,
        Ok(Err(atom)) => ClassWanted::Atom(atom),
        Err(reply) => return Ok(Err(reply)),
    };
    if encoding == Encoding::Wide && window_name >> 16 != 0 {
        let at = ctx.at();
        return Ok(match abi::read_wide(ctx.core().process, ctx.env(), Va::new(window_name), super::api::NAME_LIMIT).or_raise(at)? {
            Ok(Some(title)) => Ok((class, Some(folded(title.units())))),
            Ok(None) => return Err(unsupported(api, User32Case::NameOver256Bytes)),
            Err(reply) => Err(reply),
        });
    }
    let code_page = ctx.core().code_page;
    let title = match super::api::name(ctx, api, window_name)? {
        Ok(Ok(text)) => Some(folded_title(&text, code_page).ok_or(unsupported(api, User32Case::FindTitleNonAsciiIn1252))?),
        Ok(Err(0)) => None,
        Ok(Err(_)) => return Err(unsupported(api, User32Case::NameOver256Bytes)),
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(Ok((class, title)))
}

/// 探すクラス。
enum ClassWanted {
    /// 全てのクラス (NULL)。
    Any,
    /// アトム。
    Atom(u16),
    /// 名前 (`class_key` の形)。
    Key(Vec<u8>),
}

impl ClassWanted {
    /// ウィンドウ `window` のクラスが探すクラスか。
    fn matches(&self, user: &User, window: &super::Window) -> bool {
        match self {
            Self::Any => true,
            Self::Atom(atom) => window.atom == *atom,
            Self::Key(key) => user.local.classes.get(&window.atom).is_some_and(|registered| *registered.key == **key),
        }
    }
}

/// # 契約
/// - 拒む: 256 バイトを超える名前、HIWORD が 0 で 0 でない題、1252 で ASCII でない題、作成か破棄の途中のウィンドウ、当たる見えるウィンドウがあれば `Unsupported`。名前を読めなければ access violation
/// - 後: このプロセスの最上位のウィンドウのうちクラス (名前は大文字と小文字を区別しない、アトム、NULL は全て) と題 (NULL は全て、他は畳んだ単位の全体が等しい) の当たる最も新しいものを返し、無ければ 0。最後のエラーは変えない @test(sake::guests findwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Va)) -> Result<Reply, End>)]
fn find_window_a(ctx: &mut Ctx<'_, '_, User>, names: (Va, Va)) -> Result<Reply, End> {
    find_window(ctx, Encoding::Ansi, names)
}

/// # 契約
/// - 拒む: [`find_window`] の拒むもの
/// - 後: [`find_window`] の W 版 @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Va)) -> Result<Reply, End>)]
fn find_window_w(ctx: &mut Ctx<'_, '_, User>, names: (Va, Va)) -> Result<Reply, End> {
    find_window(ctx, Encoding::Wide, names)
}

/// FindWindowA と FindWindowW の共通。
///
/// # 契約
/// - 拒む: [`wanted`] の拒む名前と題、作成か破棄の途中のウィンドウ、当たる見えるウィンドウがあれば `Unsupported`。名前を読めなければ access violation
/// - 後: このプロセスの最上位のウィンドウのうちクラスと題の当たる最も新しいものを返し、無ければ 0。最後のエラーは変えない @test(sake::guests findwin::the_default_host_matches_windows) @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, (Va, Va)) -> Result<Reply, End>)]
fn find_window(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (class_name, window_name): (Va, Va)) -> Result<Reply, End> {
    let find = encoding.pick("FindWindowA", "FindWindowW");
    let (class, title) = match wanted(ctx, find, encoding, class_name.get(), window_name.get())? {
        Ok(wanted) => wanted,
        Err(reply) => return Ok(reply),
    };
    let user = ctx.dll();
    let mut found = None;
    // ハンドルは作った順に大きくなるので、後ろから見ると新しい順。
    for (hwnd, window) in user.windows.iter().rev() {
        if !listed_top(window, find, User32Case::FindWithDyingWindow)? {
            continue;
        }
        let class_matches = class.matches(user, window);
        let title_matches = match &title {
            None => true,
            Some(wanted) => folded(window.text.units()) == *wanted,
        };
        if class_matches && title_matches {
            if window.visible() {
                return Err(unsupported(find, User32Case::FindAmongVisible));
            }
            found = found.or(Some(*hwnd));
        }
    }
    Ok(Reply::Return(found.map(|hwnd| hwnd.0).absent(Absent::NotFound, 0)))
}

/// `hwnd` が在るウィンドウ (ウィンドウ・デスクトップ・自分の既定の IME のウィンドウ) か。
///
/// # 契約
/// - 拒む: 他のスレッドの既定の IME のウィンドウと、引き継いだコンボボックスの開く一覧の番号 ([`super::inherited::refuse_list`]) と、文字の入力のためのウィンドウなら `Unsupported`
/// - 後: ウィンドウかデスクトップか既定の IME のウィンドウなら真 @test(sake::guests desktopwin::the_default_host_matches_windows) @test(sake::guests immwnd::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: ハンドルはどの値でも (比べて引くだけ)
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

/// `IsWindow(ウィンドウ)`。
///
/// # 契約
/// - 拒む: [`exists`] の拒むもの
/// - 後: [`exists`] なら 1、無ければ 0 @test(sake::guests desktopwin::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn is_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    Ok(Reply::Return(u32::from(exists(ctx, hwnd)?)))
}
