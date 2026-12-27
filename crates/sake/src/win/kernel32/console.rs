//! コンソールの制御の知らせ (kernel32 の `SetConsoleCtrlHandler`)。
//!
//! 登録した関数の並びと、Ctrl+C を無視する印をプロセスが持つ。同じ関数を重ねて登録でき、外すときは
//! 後から登録したものを一つ外す。登録していない関数は外せない (ERROR_INVALID_PARAMETER)。sake は
//! コンソールの出来事 (Ctrl+C・Ctrl+Break・閉じること) を起こさないので、登録した関数は呼ばれない
//! (guest/signal.golden)。
//!
//! コンソールのサブシステムのプログラムはコンソールを持ち、入力と出力のコードページは地域の設定の OEM コードページで
//! 始まる (guest/concode.golden)。親がコンソールを持てば、子は同じコンソールを使うので、変えたコードページは互いに見える
//! (guest/conshare.golden)。GUI のプログラムはコンソールを持たず、コードページを聞くと 0 (guest/nocon.golden)。

use sake_save::Save;
use crate::run::CodePage;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::args::{Bool32, CodePageNumber};
use crate::win::cases::Kernel32Case;
use crate::win::error::WinError;
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::codepage::valid::measured_validity;

/// コンソールの制御の関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "SetConsoleCtrlHandler", set_console_ctrl_handler),
    api!(Kernel32, "GetConsoleCP", get_console_cp),
    api!(Kernel32, "GetConsoleOutputCP", portable get_console_output_cp),
    api!(Kernel32, "SetConsoleCP", set_console_cp),
    api!(Kernel32, "SetConsoleOutputCP", set_console_output_cp),
    api!(Kernel32, "GetOEMCP", portable get_oem_cp),
];

/// プロセスのコンソールの制御の知らせの状態。
#[derive(Debug, Default, Save)]
pub(in crate::win) struct Console {
    /// 登録した関数 (登録の順)。
    #[save(1)]
    handlers: Vec<Va>,
    /// `SetConsoleCtrlHandler(NULL, TRUE)` で立てた、Ctrl+C を無視する印。
    #[save(2)]
    ignore_ctrl_c: bool,
    /// プロセスに付いているコンソール。
    #[save(3)]
    attached: Option<ConsoleId>,
}

/// コンソールの番号 ([`Consoles`] の並びの位置)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
struct ConsoleId(usize);

/// 全てのプロセスの使うコンソール (作った順)。
#[derive(Debug, Default, Save)]
#[save(transparent)]
pub(in crate::win) struct Consoles(Vec<ConsolePages>);

/// 一つのコンソールのコードページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct ConsolePages {
    /// 入力のコードページ。
    #[save(1)]
    input: u32,
    /// 出力のコードページ。
    #[save(2)]
    output: u32,
}

/// コンソールの側。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    /// 入力。
    Input,
    /// 出力。
    Output,
}

impl ConsolePages {
    /// 作ったばかりのコンソール。
    ///
    /// # 契約
    /// - 後: 入力も出力も、地域の設定 `region` の OEM コードページ @kani(console_pages) @test(sake::guests concode::the_default_host_matches_windows)
    const fn new(region: CodePage) -> ConsolePages {
        ConsolePages { input: region.oem(), output: region.oem() }
    }

    /// `side` のコードページ。
    ///
    /// # 契約
    /// - 後: 最後に [`ConsolePages::set`] で置いた番号 @kani(console_pages)
    ///
    /// 篩型で絞らない: 欄を返すだけ
    const fn page(self, side: Side) -> u32 {
        match side {
            Side::Input => self.input,
            Side::Output => self.output,
        }
    }

    /// `side` のコードページを `page` にする。
    ///
    /// # 契約
    /// - 後: `side` だけが `page` になる @kani(console_pages) @test(sake::guests conpages::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, Side, u32))]
    const fn set(&mut self, side: Side, page: u32) {
        match side {
            Side::Input => self.input = page,
            Side::Output => self.output = page,
        }
    }
}

/// `IsValidCodePage` の測った番号の他の、コンソールが使えないと測った番号 (guest/conpages.golden)。
const REFUSED_PAGES: [u32; 5] = [42, 12000, 99999, 0x101F4, u32::MAX];

/// コンソールがコードページ `page` を使えるか。
///
/// # 契約
/// - 拒む: Windows で測っていない番号なら `None`
/// - 後: `IsValidCodePage` の測った答えと同じで、[`REFUSED_PAGES`] は偽 @kani(console_page_validity) @test(sake::guests conpages::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn usable(page: u32) -> Option<bool> {
    if REFUSED_PAGES.contains(&page) { Some(false) } else { measured_validity(page) }
}

/// `IMAGE_SUBSYSTEM_WINDOWS_CUI`。
const CONSOLE_SUBSYSTEM: u16 = 3;

impl Console {
    /// 子のプロセスの始めの状態。
    ///
    /// # 契約
    /// - 後: 同じコンソールが付き、登録した関数は無い @test(sake::guests conshare::the_default_host_matches_windows)
    pub(in crate::win) const fn inherited(&self) -> Console {
        Console { handlers: Vec::new(), ignore_ctrl_c: false, attached: self.attached }
    }

    /// サブシステム `subsystem` の実行ファイルのプロセスを始める。コンソールのサブシステムなら、受け継いだコンソールか、無ければ新しいコンソールを付ける。
    ///
    /// # 契約
    /// - 後: コンソールのサブシステム (3) のときだけ、コンソールが付いている。新しいコンソールは `consoles` に地域の設定 `region` で足す @test(sake::guests concode::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows) @test(sake::guests conshare::the_default_host_matches_windows)
    /// - 変える: self, consoles
    ///
    /// 篩型で絞らない: サブシステムはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u16, &mut Consoles, CodePage))]
    pub(in crate::win) fn begin(&mut self, subsystem: u16, consoles: &mut Consoles, region: CodePage) {
        self.attached = match (subsystem, self.attached) {
            (CONSOLE_SUBSYSTEM, Some(shared)) => Some(shared),
            (CONSOLE_SUBSYSTEM, None) => {
                consoles.0.push(ConsolePages::new(region));
                consoles.0.len().checked_sub(1).map(ConsoleId)
            }
            (_, _) => None,
        };
    }

    /// 関数を登録するか外す。外せたか (登録はいつも成功)。
    ///
    /// # 契約
    /// - 後: `add` なら `handler` を並びの最後に足して true。外すなら、並びの最後から探した同じ関数を一つ除いて true、無ければ並びを変えずに false @test(sake::guests signal::the_default_host_matches_windows)
    /// - 変える: self
    fn set(&mut self, handler: Va, add: bool) -> bool {
        if add {
            self.handlers.push(handler);
            return true;
        }
        match self.handlers.iter().rposition(|&registered| registered == handler) {
            Some(index) => {
                self.handlers.remove(index);
                true
            }
            None => false,
        }
    }
}

/// 関数を登録するか外す。関数が NULL なら、Ctrl+C を無視する印を立てるか下ろす。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ失敗
/// - 後: NULL なら印を `add` にして TRUE。登録は TRUE。登録していない関数を外せば FALSE と ERROR_INVALID_PARAMETER。成功は最後のエラーを変えない @test(sake::guests signal::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Bool32)) -> Result<Reply, End>)]
fn set_console_ctrl_handler(ctx: &mut Ctx<'_, '_, Kernel32>, (handler, add): (Va, Bool32)) -> Result<Reply, End> {
    let add = add.0 != 0;
    if handler.get() == 0 {
        ctx.dll_mut().console.ignore_ctrl_c = add;
        return Ok(Reply::Return(TRUE));
    }
    if ctx.dll_mut().console.set(handler, add) {
        return Ok(Reply::Return(TRUE));
    }
    ctx.fail(WinError::INVALID_PARAMETER, FALSE)
}

/// 呼んだプロセスのコンソールのコードページ。
fn attached_pages<'c>(ctx: &'c mut Ctx<'_, '_, Kernel32>) -> Option<&'c mut ConsolePages> {
    let kernel32 = ctx.dll_mut();
    let ConsoleId(at) = kernel32.console.attached?;
    kernel32.consoles.0.get_mut(at)
}

/// コンソールの `side` のコードページを返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ失敗
/// - 後: コンソールがあればコードページ (最後のエラーは変えない)。無ければ 0 と ERROR_INVALID_HANDLE @test(sake::guests conpages::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Side) -> Result<Reply, End>)]
fn answer_page(ctx: &mut Ctx<'_, '_, Kernel32>, side: Side) -> Result<Reply, End> {
    match attached_pages(ctx) {
        Some(pages) => Ok(Reply::Return(pages.page(side))),
        None => ctx.fail(WinError::INVALID_HANDLE, 0),
    }
}

/// `SetConsoleOutputCP` の成功が残す最後のエラー (ERROR_SEM_NOT_FOUND、guest/conpages.golden)。
const OUTPUT_LEAVES: WinError = WinError::SEM_NOT_FOUND;

/// コンソールの `side` のコードページを変える関数 `api` の返事。
///
/// # 契約
/// - 拒む: コンソールがあって、使えるかを測っていない番号なら `Unsupported`。最後のエラーを書けなければ `End`
/// - 後: コンソールが無ければ番号に依らず ERROR_INVALID_HANDLE、使えない番号は ERROR_INVALID_PARAMETER で、どちらも FALSE で何も変えない。他は `side` だけを `page` にして TRUE で、入力は最後のエラーを変えず、出力は [`OUTPUT_LEAVES`] にする @test(sake::guests conpages::the_default_host_matches_windows) @test(sake::guests noconset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Side, u32) -> Result<Reply, End>)]
fn set_page(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, side: Side, page: u32) -> Result<Reply, End> {
    let Some(pages) = attached_pages(ctx) else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    match usable(page) {
        None => return Err(unsupported(api, Kernel32Case::UnmeasuredCodePage)),
        Some(false) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        Some(true) => pages.set(side, page),
    }
    match side {
        Side::Input => {}
        Side::Output => ctx.set_last_error(OUTPUT_LEAVES)?,
    }
    Ok(Reply::Return(TRUE))
}

/// コンソールの入力のコードページを変える。
///
/// # 契約
/// - 拒む: [`set_page`] の拒むもの
/// - 後: 入力の [`set_page`] の返事 @test(sake::guests conpages::the_default_host_matches_windows) @test(sake::guests noconset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (CodePageNumber,)) -> Result<Reply, End>)]
fn set_console_cp(ctx: &mut Ctx<'_, '_, Kernel32>, (page,): (CodePageNumber,)) -> Result<Reply, End> {
    set_page(ctx, "SetConsoleCP", Side::Input, page.0)
}

/// コンソールの出力のコードページを変える。
///
/// # 契約
/// - 拒む: [`set_page`] の拒むもの
/// - 後: 出力の [`set_page`] の返事 @test(sake::guests conpages::the_default_host_matches_windows) @test(sake::guests noconset::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (CodePageNumber,)) -> Result<Reply, End>)]
fn set_console_output_cp(ctx: &mut Ctx<'_, '_, Kernel32>, (page,): (CodePageNumber,)) -> Result<Reply, End> {
    set_page(ctx, "SetConsoleOutputCP", Side::Output, page.0)
}

/// コンソールの入力のコードページ。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ失敗
/// - 後: コンソールがあれば入力のコードページ、無ければ 0 と ERROR_INVALID_HANDLE @test(sake::guests concode::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_console_cp(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    answer_page(ctx, Side::Input)
}

/// コンソールの出力のコードページ。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ失敗
/// - 後: コンソールがあれば出力のコードページ、無ければ 0 と ERROR_INVALID_HANDLE @test(sake::guests concode::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn get_console_output_cp(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    answer_page(ctx, Side::Output)
}

/// 既定の OEM コードページ。
///
/// # 契約
/// - 拒む: なし
/// - 後: 実行の設定の地域の OEM コードページ (932 か 437) @test(sake::guests concode::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
const fn get_oem_cp(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.core().code_page.oem()))
}

#[cfg(kani)]
mod proofs;
