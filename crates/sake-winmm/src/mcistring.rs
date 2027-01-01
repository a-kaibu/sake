//! winmm の MCI の文字列の命令 (`mciSendStringA`・`mciSendStringW`)。
//!
//! 命令を読む段の誤りは最後のエラーを変えず、装置へ届いた命令は (失敗も) 0 にする。開いていない別名への命令は、プロセスで
//! 初めてのものだけが 0 にする (guest/mcistring.golden・mciwave.golden)。

mod orders;
use self::orders::{auto_open, close_all, miss, open_text};
pub(super) use self::orders::{device};
use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::step::{Guest, ended};
use sake_winmm_core::answer::Buffer;
pub(super) use sake_winmm_core::answer::{Reading, Said, status_answer, truth};
use sake::win::leaf::called;
use sake::win::api::{Api, api};
use sake::win::args::DataLength;
use sake::win::ctx::Ctx;
use sake_kernel32::folders::Chars;
use sake::win::args::Hwnd;
use sake::win::Reply;

use super::Winmm;
use super::mci::settle;
use sake_winmm_core::code::Code;
use sake_winmm_core::words::Line;
use sake_winmm_core::route::{Devices, Route, route};
use super::needs;

/// 実装している MCI の文字列の関数。
pub static APIS: [Api; 2] = [
    api!(Winmm, "mciSendStringA", portable mci_send_string_a, loads Unmeasured),
    api!(Winmm, "mciSendStringW", portable mci_send_string_w, loads Unmeasured),
];

/// MCI_GETDEVCAPS_DEVICE_TYPE。
const CAPABILITY_TYPE: u32 = 4;

/// 文字列の命令の、呼ばれた関数と答えの入れ物。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Talk {
    api: &'static Api,
    chars: Chars,
    at: Va,
    /// 入れ物の文字数。
    size: u32,
    /// 最後のエラーを変えない (開いていないファイルの名前への命令)。
    silent: bool,
}

impl Talk {
    /// 答えの入れ物。
    /// この呼び出しの関数の名前。
    pub(super) const fn api(self) -> &'static str {
        self.api.name
    }

    const fn buffer(self) -> Buffer {
        Buffer { chars: self.chars, at: self.at, size: self.size }
    }

    /// 答えの入れ物を空の文字列にする ([`Buffer::clear`])。
    ///
    /// # 契約
    /// - 拒む: 書けない入れ物は `Unsupported`
    /// - 後: [`Buffer::clear`] のとおり @test(sake::guests mciwave::the_default_host_matches_windows)
    pub(super) fn clear(self, ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
        let process = ctx.process();
        let code_page = ctx.core().code_page;
        let mut guest = Guest::new(ctx.env(), process);
        self.buffer().clear(&mut guest, code_page).map_err(|halt| ended(self.api.name, halt))
    }

    /// `said` を答える ([`Buffer::answer`])。
    ///
    /// # 契約
    /// - 拒む: [`Buffer::answer`] の拒むもの
    /// - 後: [`Buffer::answer`] の結果を [`Talk::settle`] で答える @test(sake::guests mciwave::the_default_host_matches_windows)
    pub(super) fn answer(self, ctx: &mut Ctx<'_, '_, Winmm>, said: &Said) -> Result<Reply, End> {
        let process = ctx.process();
        let code_page = ctx.core().code_page;
        let mut guest = Guest::new(ctx.env(), process);
        let result = self.buffer().answer(&mut guest, code_page, said).map_err(|halt| ended(self.api.name, halt))?;
        self.settle(ctx, result)
    }

    /// 命令を読む段の誤りを答える。
    ///
    /// # 契約
    /// - 拒む: 書けない入れ物は `Unsupported`
    /// - 後: 入れ物を空にして `code`。最後のエラーは変えない @test(sake::guests mciwave::the_default_host_matches_windows)
    fn reject(self, ctx: &mut Ctx<'_, '_, Winmm>, code: Code) -> Result<Reply, End> {
        self.clear(ctx)?;
        Ok(Reply::Return(code.word()))
    }

    /// 装置の命令の結果を答える。
    ///
    /// # 契約
    /// - 拒む: 書けない入れ物は `Unsupported`
    /// - 後: 入れ物を空にして [`Talk::settle`] の答え @test(sake::guests mciwave::the_default_host_matches_windows)
    pub(super) fn done(self, ctx: &mut Ctx<'_, '_, Winmm>, result: Result<(), Code>) -> Result<Reply, End> {
        self.clear(ctx)?;
        self.settle(ctx, result)
    }

    /// 装置の命令の結果を、入れ物に触れずに答える。
    ///
    /// # 契約
    /// - 拒む: 最後のエラーを書けなければ `End`
    /// - 後: 0 か誤りの番号。最後のエラーは、開いていないファイルの名前への命令なら変えず、他は 0 @test(sake::guests mciwave::the_default_host_matches_windows)
    fn settle(self, ctx: &mut Ctx<'_, '_, Winmm>, result: Result<(), Code>) -> Result<Reply, End> {
        if !self.silent {
            return settle(ctx, result);
        }
        let word = match result {
            Ok(()) => 0,
            Err(code) => code.word(),
        };
        Ok(Reply::Return(word))
    }
}

/// mciSendStringA・W の処理。
///
/// # 契約
/// - 拒む: NULL か MAX_PATH を超える命令、測っていない命令や語、開いていない装置の種類の名前、別のスレッドが開いた装置、書けない答えの入れ物は `Unsupported`
/// - 後: 読む段の誤りはその番号で、最後のエラーを変えない。開いていない別名は MCIERR_INVALID_DEVICE_NAME (知らせを求めれば MCIERR_NOTIFY_ON_AUTO_OPEN) で、プロセスで初めてのものだけが最後のエラーを 0 にする。装置へ届いた命令は最後のエラーを 0 にして (ファイルの名前への play が開いた装置なら変えずに) [`device`] の答え @test(sake::guests mcistring::the_default_host_matches_windows) @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, Chars, (Va, Va, DataLength, Hwnd)) -> Result<Reply, End>)]
fn send_string(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, chars: Chars, (command, at, size, callback): (Va, Va, DataLength, Hwnd)) -> Result<Reply, End> {
    let talk = Talk { api: called(crate::TABLES, api)?, chars, at, size: size.0, silent: false };
    let text = match needs::command_text(ctx, api, command.get(), chars)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let winmm = ctx.dll();
    let devices = Devices { waves: &winmm.decks, movie_open: winmm.movies.any_open(), thread: ctx.thread() };
    match route(devices, Line::read(&text)).map_err(|halt| ended(api, halt))? {
        Route::Reject(code) => talk.reject(ctx, code),
        Route::Open { name, opening } => open_text(ctx, talk, name, opening),
        Route::CloseAll(ids) => close_all(ctx, talk, ids),
        Route::Device { id, opened_itself, order, wait, notify } => device(ctx, Talk { silent: opened_itself, ..talk }, id, &order, wait, notify.then_some(Hwnd(callback.0))),
        Route::AutoOpen { name, order, wait } => auto_open(ctx, talk, name, order, wait),
        Route::Miss => miss(ctx, talk),
    }
}

/// `mciSendStringA`。
///
/// # 契約
/// - 拒む: [`send_string`] の拒むもの
/// - 後: [`send_string`] のバイトの形 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`send_string`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, Va, DataLength, Hwnd)) -> Result<Reply, End>)]
fn mci_send_string_a(ctx: &mut Ctx<'_, '_, Winmm>, args: (Va, Va, DataLength, Hwnd)) -> Result<Reply, End> {
    send_string(ctx, "mciSendStringA", Chars::Ansi, args)
}

/// `mciSendStringW`。
///
/// # 契約
/// - 拒む: [`send_string`] の拒むもの
/// - 後: [`send_string`] の UTF-16 の形 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`send_string`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, Va, DataLength, Hwnd)) -> Result<Reply, End>)]
fn mci_send_string_w(ctx: &mut Ctx<'_, '_, Winmm>, args: (Va, Va, DataLength, Hwnd)) -> Result<Reply, End> {
    send_string(ctx, "mciSendStringW", Chars::Wide, args)
}
