//! shlwapi が他の DLL とプロセス全体に頼むこと。shlwapi の処理の関数が自分の状態 ([`super::Shlwapi`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use kome::ThreadId;

use sake::end::End;
use sake::win::companions::Deed;
use sake::win::error::WinError;
use sake::win::ctx::Ctx;
use sake_winapi::encoding::Encoding;
use sake_kernel32::look::{Looked, look};
use sake_kernel32::compare;
use sake::win::args::Hwnd;

use sake_winapi::guest::Guest;

use super::Shlwapi;
use sake_shlwapi_core::view::Texts;
use sake_shlwapi_core::blocks::calls::Sharing;
use sake_shlwapi_core::identity::Caller;
use sake_winapi::word::Word;
use sake_shlwapi_core::memstream::calls::Streams;

/// 呼んだプロセスのメモリの口。
pub(super) fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Shlwapi>) -> Guest<'a> {
    let process = ctx.process();
    let (_, _, _, env) = ctx.layers();
    Guest::new(env, process)
}

/// 状態もメモリも使わない関数の借りるもの。
pub(super) const fn stateless(_: &mut Ctx<'_, '_, Shlwapi>) {}

/// スレッド `thread` が COM を初期化しているか (ole32 の CoInitialize の回数)。
///
/// # 契約
/// - 後: 回数が 0 でなければ真 @test(sake::guests comboedit::the_default_host_matches_windows)
pub(super) fn com_initialized(ctx: &Ctx<'_, '_, Shlwapi>, thread: ThreadId) -> bool {
    ctx.view().com_initialized(thread)
}

/// ウィンドウ `hwnd` がこのスレッド `thread` の Edit のコントロール (ComboBox の中の Edit を含む) か。
///
/// # 契約
/// - 拒む: 無いウィンドウ、他のスレッドのウィンドウ、Edit でないウィンドウは偽
/// - 後: `thread` が作った生きた Edit のコントロールなら真 @test(sake::guests comboedit::the_default_host_matches_windows)
pub(super) fn own_edit(ctx: &Ctx<'_, '_, Shlwapi>, hwnd: Hwnd, thread: ThreadId) -> bool {
    ctx.under().user.edit_control(hwnd, thread)
}

/// プロセスで初めて字を比べるなら、最後のエラーを 0 にする (kernel32 の並べ方の準備。CompareStringA・lstrcmpiA と同じもの)。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 並べ方が準備済みになる。準備していなかったなら最後のエラーは 0 で、答えは真 @test(sake::guests strgrid::the_default_host_matches_windows)
pub(super) fn first_compare(ctx: &mut Ctx<'_, '_, Shlwapi>) -> Result<bool, End> {
    compare::first_compare(&mut ctx.base())
}

/// 名前 `name` の属性 (`wide` なら UTF-16 の名前。kernel32 の GetFileAttributes と同じ見方)。
///
/// # 契約
/// - 拒む: [`look`] の拒むもの
/// - 後: [`look`] の答え @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoinw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str, u32, bool) -> Result<Looked, End>)]
pub(super) fn file_look(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str, name: u32, wide: bool) -> Result<Looked, End> {
    look(&mut ctx.base(), api, name, if wide { Encoding::Wide } else { Encoding::Ansi })
}

/// A の関数 `api` が文字列の字を歩くために、user32 を遅れて読み込む。
///
/// # 契約
/// - 拒む: [`sake::win::Windows::load_late`] の拒むもの
/// - 後: user32 が先に読み込まれていれば `None`、他は user32 の初期化が最後のエラーに書く値 @test(sake::guests delaymods::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`sake::win::Windows::load_late`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str) -> Result<Option<WinError>, End>)]
pub(super) fn walk_characters(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str) -> Result<Option<WinError>, End> {
    ctx.whole().0.load_late(api, "user32", Deed::CharacterWalk)
}

/// 関数 `api` がメモリの上の流れを作るために、shcore と combase を遅れて読み込む。
///
/// # 契約
/// - 拒む: [`sake::win::Windows::load_late`] の拒むもの
/// - 後: combase が先に読み込まれていれば `None`、他は combase の初期化が最後のエラーに書く値 @test(sake::guests delaymods::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`sake::win::Windows::load_late`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, &str) -> Result<Option<WinError>, End>)]
pub(super) fn load_streams(ctx: &mut Ctx<'_, '_, Shlwapi>, api: &'static str) -> Result<Option<WinError>, End> {
    ctx.whole().0.load_late(api, "combase", Deed::MemoryStream)
}

/// IsOS に問うた種類。
pub(super) fn asked<'a>(ctx: &'a mut Ctx<'_, '_, Shlwapi>) -> Caller<'a> {
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    Caller { asked: &mut ctx.dll_mut().asked, word }
}

/// 文字列を読む関数の借りるもの。
pub(super) fn texts<'a>(ctx: &'a mut Ctx<'_, '_, Shlwapi>) -> Texts<'a> {
    let code_page = ctx.core().code_page;
    Texts { guest: guest(ctx), code_page }
}

/// 共有のブロックの関数の借りるもの。
pub(super) fn sharing<'a>(ctx: &'a mut Ctx<'_, '_, Shlwapi>) -> Sharing<'a> {
    let pid = ctx.core().pid;
    let process = ctx.process();
    let (shlwapi, _, env) = ctx.parts();
    Sharing { guest: Guest::new(env, process), blocks: &mut shlwapi.shared, pid }
}

/// 流れの関数の借りるもの。
pub(super) fn streams<'a>(ctx: &'a mut Ctx<'_, '_, Shlwapi>) -> Streams<'a> {
    let process = ctx.process();
    let (shlwapi, _, env) = ctx.parts();
    Streams { guest: Guest::new(env, process), streams: &mut shlwapi.memory }
}
