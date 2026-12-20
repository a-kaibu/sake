//! 最上位のウィンドウの列挙 (user32 の `EnumWindows`)、名前で探す (`FindWindowA`)、ウィンドウの持ち主
//! (`GetWindowThreadProcessId`)。
//!
//! `FindWindowA` を Windows 実機 (guest/findwin.golden、一つのクラスの隠れた三つのポップアップ) で測った規則:
//! - クラスは名前 (大文字と小文字を区別しない) かアトム、NULL なら全て。題は NULL なら全て、空の文字列は空の題の
//!   ウィンドウだけ、他は大文字と小文字を区別せずに全体が等しいもの (前の部分だけでは当たらない)。
//! - 当たるウィンドウのうち新しく作ったもの (Z 順の上) を返す。無ければ 0。登録していないクラスでも 0 で、
//!   どの場合も最後のエラーは変えない。
//! - 題の大文字と小文字は、名前の照合と同じ大文字の表 ([`crate::host::fold_unit`]) で UTF-16 の単位ごとに畳んで比べる
//!   (測ったのは ASCII の題)。
//!
//! Windows 実機 (guest/krkrmisc.golden、隠れた三つのポップアップ) で測った規則:
//! - 呼び返しを (ウィンドウ、データ) で、新しく作ったウィンドウから順 (Z 順) に呼ぶ。
//! - 呼び返しが 0 を返せばそこで止めて FALSE、全て呼べば TRUE。どちらも最後のエラーは変えない。
//! - 壊したウィンドウは来ない。sake のプロセスの外のウィンドウは無いので、このプロセスのウィンドウだけを数える。
//!
//! 測っていない使い方 (見えるウィンドウのある列挙: 活性化で Z 順が変わる、作成か破棄の途中のウィンドウ、
//! 呼び返しの中で壊されて次に来るはずのウィンドウ) は `Unsupported`。

use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::abi::{self, Guest};
use kome::ThreadId;

use super::{Hwnd, Life, class_key};
use crate::run::CodePage;
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::error::WinError;
use crate::win::{Reply, state};

#[cfg(kani)]
mod proofs;

/// 最上位のウィンドウの列挙の関数。
pub static APIS: [Api; 3] = [
    api!(User32, "EnumWindows", enum_windows),
    api!(User32, "FindWindowA", find_window_a, crate::win::api::FirstUse::CALLED),
    api!(User32, "GetWindowThreadProcessId", get_window_thread_process_id),
];

const API: &str = "EnumWindows";

/// 途中の列挙: 呼び返し、データ、まだ呼んでいないウィンドウ (次に呼ぶものが最後)。
#[derive(Debug)]
pub struct Enumeration {
    proc_addr: u32,
    data: u32,
    rest: Vec<Hwnd>,
}

/// 次のウィンドウの呼び返し、無ければ TRUE。
///
/// # 契約
/// - 拒む: 次に呼ぶウィンドウが壊されていれば `Unsupported`
/// - 後: 残りが在れば次のウィンドウで呼び返しを呼び (列挙を `thread` の列に戻す)、無ければ TRUE @test(sake::guests krkrmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を外した後で止まる
fn next(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, mut enumeration: Enumeration) -> Result<Reply, End> {
    let Some(hwnd) = enumeration.rest.pop() else {
        return Ok(Reply::Return(TRUE));
    };
    if !ctx.dll().windows.contains_key(&hwnd) {
        return Err(unsupported(API, User32Case::WindowDestroyedInCallback));
    }
    let args = vec![Arg::Value(hwnd.0), Arg::Value(enumeration.data)];
    let target = enumeration.proc_addr;
    ctx.dll_mut().enumerations.entry(thread).or_default().push(enumeration);
    Ok(Reply::Call(Callback { target, args, then: Then::Enumerate }))
}

/// # 契約
/// - 拒む: 見えるウィンドウ、作成か破棄の途中のウィンドウがあれば `Unsupported`
/// - 後: このプロセスのウィンドウを新しい順に呼び返しへ渡す (無ければ呼ばずに TRUE)。最後のエラーは変えない @test(sake::guests krkrmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn enum_windows(ctx: &mut Ctx<'_, '_, User>, (proc_addr, data): (u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    // ハンドルは作った順に大きくなるので、小さい順に並べて後ろから取ると新しい順。
    let mut rest = Vec::with_capacity(ctx.dll().windows.len());
    for (hwnd, window) in &ctx.dll().windows {
        // コンボボックスの開く一覧 (クラス ComboLBox) は Windows では親の無いウィンドウで、列挙に現れる。
        if let super::Role::Control(super::control::Control { kind: super::control::Kind::ComboBox { .. }, .. }) = window.role {
            return Err(unsupported(API, User32Case::ComboListWindow));
        }
        if !super::family::listed(window.family) {
            continue;
        }
        if window.visible {
            return Err(unsupported(API, User32Case::EnumWithVisible));
        }
        if window.life != Life::Alive {
            return Err(unsupported(API, User32Case::EnumWithDyingWindow));
        }
        rest.push(*hwnd);
    }
    next(ctx, at.thread, Enumeration { proc_addr, data, rest })
}

/// 呼び返しが戻った後。
///
/// # 契約
/// - 拒む: `thread` に途中の列挙が無ければ `End`。`next` の拒むもの
/// - 後: 呼び返しが 0 なら列挙を終えて FALSE、他は次のウィンドウへ @test(sake::guests krkrmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を外した後で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, ThreadId, u32) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, result: u32) -> Result<Reply, End> {
    let enumeration = ctx.dll_mut().enumerations.get_mut(&thread).and_then(Vec::pop).ok_or(state("途中の列挙が無い"))?;
    if result == 0 {
        return Ok(Reply::Return(FALSE));
    }
    next(ctx, thread, enumeration)
}

/// # 契約
/// - 拒む: 書けないプロセスの番号の出力は `Unsupported`
/// - 後: ウィンドウを作ったスレッドの番号を返し、出力が NULL でなければプロセスの番号を書く。最後のエラーは変えない。無いウィンドウ (壊したもの、NULL を含む) は出力に触れず ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests wndthread::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_window_thread_process_id(ctx: &mut Ctx<'_, '_, User>, (hwnd, process): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetWindowThreadProcessId";
    let Some(window) = ctx.dll().windows.get(&Hwnd(hwnd)) else {
        return ctx.fail(WinError::INVALID_WINDOW_HANDLE, 0);
    };
    let id = ctx.core().threads.get(&window.thread).map(|entry| entry.id).ok_or(state("ウィンドウのスレッドの状態が無い"))?;
    if process != 0 && abi::write_u32(ctx.core().process, ctx.env(), Va::new(process), crate::win::PROCESS_ID).or_fault()?.is_err() {
        return Err(unsupported(API, User32Case::UnwritableProcessIdOut));
    }
    Ok(Reply::Return(id))
}

/// 題を比べるための形: 既定の ANSI コードページから UTF-16 にし、名前の照合の大文字の表で畳んだ単位。
///
/// # 契約
/// - 拒む: 1252 で ASCII でない題は `None`
/// - 後: 932 は MultiByteToWideChar(932, 0) と同じ単位 (変換できない組は置き換える)、1252 は ASCII のまま広げた単位を、
///   `fold_unit` で畳んだもの @test(sake::guests findwin::the_default_host_matches_windows) @kani(findwin_title_fold)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], CodePage) -> Option<Vec<u16>>)]
fn folded_title(text: &[u8], code_page: CodePage) -> Option<Vec<u16>> {
    let units: Vec<u16> = match code_page {
        CodePage::Western if text.is_ascii() => text.iter().map(|byte| u16::from(*byte)).collect(),
        CodePage::Western => return None,
        CodePage::Japanese => crate::win::kernel32::codepage::cp932::decode(text, crate::win::kernel32::codepage::cp932::Invalid::Replace).ok()?,
    };
    Some(units.into_iter().map(crate::host::fold_unit).collect())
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

/// # 契約
/// - 拒む: 256 バイトを超える名前、HIWORD が 0 で 0 でない題、1252 で ASCII でない題、作成か破棄の途中のウィンドウ、当たる見えるウィンドウがあれば `Unsupported`。名前を読めなければ access violation
/// - 後: このプロセスの最上位のウィンドウのうちクラス (名前は大文字と小文字を区別しない、アトム、NULL は全て) と題 (NULL は全て、他は畳んだ単位の全体が等しい) の当たる最も新しいものを返し、無ければ 0。最後のエラーは変えない @test(sake::guests findwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn find_window_a(ctx: &mut Ctx<'_, '_, User>, (class_name, window_name): (u32, u32)) -> Result<Reply, End> {
    const FIND: &str = "FindWindowA";
    let class = match super::api::name(ctx, FIND, class_name)? {
        Ok(Ok(text)) => ClassWanted::Key(class_key(&text)),
        Ok(Err(0)) => ClassWanted::Any,
        Ok(Err(atom)) => ClassWanted::Atom(atom),
        Err(reply) => return Ok(reply),
    };
    let code_page = ctx.core().code_page;
    let title = match super::api::name(ctx, FIND, window_name)? {
        Ok(Ok(text)) => Some(folded_title(&text, code_page).ok_or(unsupported(FIND, User32Case::FindTitleNonAsciiIn1252))?),
        Ok(Err(0)) => None,
        Ok(Err(_)) => return Err(unsupported(FIND, User32Case::NameOver256Bytes)),
        Err(reply) => return Ok(reply),
    };
    let user = ctx.dll();
    let mut found = None;
    // ハンドルは作った順に大きくなるので、後ろから見ると新しい順。
    for (hwnd, window) in user.windows.iter().rev() {
        if let super::Role::Control(super::control::Control { kind: super::control::Kind::ComboBox { .. }, .. }) = window.role {
            return Err(unsupported(FIND, User32Case::ComboListWindow));
        }
        if !super::family::listed(window.family) {
            continue;
        }
        if window.life != Life::Alive {
            return Err(unsupported(FIND, User32Case::FindWithDyingWindow));
        }
        let class_matches = match &class {
            ClassWanted::Any => true,
            ClassWanted::Atom(atom) => window.atom == *atom,
            ClassWanted::Key(key) => user.classes.get(&window.atom).is_some_and(|registered| registered.key == *key),
        };
        let title_matches = match &title {
            None => true,
            Some(wanted) => folded_title(&window.text, code_page).ok_or(unsupported(FIND, User32Case::FindTitleNonAsciiIn1252))? == *wanted,
        };
        if class_matches && title_matches {
            if window.visible {
                return Err(unsupported(FIND, User32Case::FindAmongVisible));
            }
            found = found.or(Some(*hwnd));
        }
    }
    Ok(Reply::Return(found.map_or(0, |hwnd| hwnd.0)))
}
