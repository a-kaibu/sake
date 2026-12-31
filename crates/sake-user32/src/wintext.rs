//! ウィンドウの題名を読み書きする関数 (user32 の `GetWindowTextA`・`SetWindowTextA` などと W 版) と、既定の手続きの
//! WM_GETTEXT・WM_GETTEXTLENGTH の処理 (guest/wintext.golden・widewin.golden)。
//!
//! 自分のスレッドのウィンドウへは WM_GETTEXT・WM_GETTEXTLENGTH を送り、手続きの答えを返す。既定の処理は
//! 覚えている題名を写す。

use core::fmt::Debug;

use sake_num::Clamped;
use sake_save::Save;
use sake_user32_core::stray::Strays;
use sake_user32_core::dialog::text::Cleared;
use sake_user32_core::wintext::calls::{self, Titles};
use sake_user32_core::wintext::{Held, Roles, Room, TitleAsk};
pub(crate) use sake_user32_core::wintext::{WM_GETTEXT, WM_GETTEXTLENGTH, converts, title_count};
use sake::win::args::MessageNumber;
use sake::win::portable::MessageWparam;
pub(crate) use sake_user32_core::wintext::Room as TitleRoom;
use sake::win::args::Lresult;

use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::guest::Va;
use sake::text::Wide;
use super::{Encoding, Hwnd};
use super::api::{name, send};
use sake::end::End;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, unsupported};
use sake::win::callback::{Arg, Then};
use sake::win::kernel32::codepage::{self, cp932::Invalid};
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::{Reply, state};
use sake::win::error::WinError;

pub mod other;

/// 読む W 版の題名の単位の上限 (終わりの 0 を含める)。
const WIDE_TITLE_LIMIT: usize = 0x8000;

/// 題名を読み書きする関数。
pub static APIS: [Api; 7] = [
    row!(User32, "GetWindowTextA", step(titles) calls::GetWindowTextA),
    row!(User32, "GetWindowTextW", step(titles) calls::GetWindowTextW),
    row!(User32, "GetWindowTextLengthA", step(titles) calls::GetWindowTextLengthA),
    row!(User32, "GetWindowTextLengthW", step(titles) calls::GetWindowTextLengthW),
    row!(User32, "SetWindowTextA", step(titles) calls::SetWindowTextA),
    row!(User32, "SetWindowTextW", step(titles) calls::SetWindowTextW),
    row!(User32, "IsWindowUnicode", pure(titles) calls::is_window_unicode),
];

impl Roles for User {
    fn encoding(&self, hwnd: Hwnd) -> Option<Encoding> {
        User::encoding(self, hwnd)
    }

    fn tab(&self, hwnd: Hwnd) -> bool {
        matches!(self.inherited.get(&hwnd), Some(crate::inherited::Inherited::Tab(_)))
    }
}

/// 題名の関数の借りる状態。
pub(crate) fn titles<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Titles<'a> {
    let (thread, process) = (ctx.thread(), ctx.process());
    let (user, _, _, env) = ctx.layers();
    let user: &User = user;
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    Titles { guest: sake::win::step::Guest::new(env, process), thread, windows: &user.windows, roles: user, strays }
}

impl Carry<User> for Cleared {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Lresult, N>, End> {
        ctx.set_last_error(WinError::SUCCESS)?;
        self.0.carry(ctx, keep)
    }

    fn received(arrived: Arrived<'_>) -> Result<Lresult, End> {
        arrived.result().map(Lresult)
    }
}

/// 頼み `ask` を果たす。手続きの答え (か別のスレッドから読んだ長さ) が関数の答えになる。
fn deliver(ctx: &mut Ctx<'_, '_, User>, ask: TitleAsk, then: Then) -> Result<Reply, End> {
    match ask {
        TitleAsk::Send { api, owner, hwnd, message, wparam, lparam } => {
            if owner != ctx.thread() {
                return super::sent::send_to_other_thread(ctx, api, owner, hwnd, message, wparam, lparam);
            }
            send(ctx, hwnd, message, Arg::Value(wparam), Arg::Value(lparam), then)
        }
        TitleAsk::ReadOther { owner, hwnd, buffer, size } => other::read(ctx, owner, hwnd, buffer, size),
    }
}

impl Carry<User> for TitleAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Lresult, N>, End> {
        deliver(ctx, self, keep.then()).map(Carried::Later)
    }

    fn received(arrived: Arrived<'_>) -> Result<Lresult, End> {
        arrived.result().map(Lresult)
    }
}

/// 文字種 `encoding` の関数か手続き `api` が、ウィンドウ `handle` のメッセージ `message` を変えずに扱えるか確かめる。
///
/// # 契約
/// - 拒む: 中身の変わるメッセージ ([`converts`]) で、ウィンドウの文字種が `encoding` と違えば `Unsupported` (変換を測っていない)
/// - 後: 無いウィンドウか、文字種の同じウィンドウか、中身の変わらないメッセージなら `Ok(())` @test(sake::guests widewin::the_default_host_matches_windows)
pub(super) fn same_encoding(ctx: &Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, handle: Hwnd, (message, wparam): (MessageNumber, MessageWparam)) -> Result<(), End> {
    match ctx.dll().encoding(handle) {
        Some(own) if own != encoding && converts(message, wparam) => Err(unsupported(api, User32Case::OtherEncodingText)),
        Some(_) | None => Ok(()),
    }
}

/// 題名の引数 `addr` (文字種 `encoding`。NULL なら空) を読む。
///
/// # 契約
/// - 拒む: 資源の番号の題名、256 バイトを超える A 版の題名、32767 単位を超える W 版の題名なら `End`
/// - 後: UTF-16 の題名。読めなければ access violation の答え @test(sake::guests wintext::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, u32) -> Result<Result<Wide, Reply>, End>)]
pub(super) fn read_title(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, addr: u32) -> Result<Result<Wide, Reply>, End> {
    let api = encoding.def_proc();
    if addr == 0 {
        return Ok(Ok(Wide::default()));
    }
    if sake_user32_core::masks::is_ordinal(addr) {
        return Err(unsupported(api, User32Case::ResourceIdTitle));
    }
    match encoding {
        Encoding::Ansi => match name(ctx, api, addr)? {
            Ok(Ok(text)) => title(ctx, &text).map(Ok),
            Ok(Err(_)) => Err(unsupported(api, User32Case::ResourceIdTitle)),
            Err(reply) => Ok(Err(reply)),
        },
        Encoding::Wide => {
            let at = ctx.at();
            match abi::read_wide(ctx.core().process, ctx.env(), Va::new(addr), WIDE_TITLE_LIMIT).or_raise(at)? {
                Ok(Some(text)) => Ok(Ok(text)),
                Ok(None) => Err(unsupported(api, User32Case::ControlTextTooLong)),
                Err(reply) => Ok(Err(reply)),
            }
        }
    }
}

/// A 版の題名のバイトを、ウィンドウの持つ UTF-16 の題名にする (変換できない組は MultiByteToWideChar と同じに置き換える)。
///
/// # 契約
/// - 拒む: なし (置き換える変換は必ず成功する。失敗は内部の不変条件の違反)
/// - 後: 既定の ANSI コードページから変えた題名 @test(sake::guests wintext::the_default_host_matches_windows)
pub(super) fn title(ctx: &Ctx<'_, '_, User>, bytes: &[u8]) -> Result<Wide, End> {
    codepage::widen(bytes, ctx.core().code_page, Invalid::Replace).map(Wide::new).ok_or(state("置き換える変換の失敗"))
}

/// 題名 `text` の、既定の ANSI コードページのバイト (終わりの 0 を含めない)。
///
/// # 契約
/// - 拒む: 既定の ANSI コードページにできない題名なら `api` の `Unsupported`
/// - 後: 変えたバイト @test(sake::guests wintext::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, &str, &Wide) -> Result<Vec<u8>, End>)]
pub(super) fn ansi(ctx: &Ctx<'_, '_, User>, api: &'static str, text: &Wide) -> Result<Vec<u8>, End> {
    codepage::ansi(text.units(), ctx.core().code_page).ok_or(unsupported(api, User32Case::TitleNotAnsi))
}

/// 題名をゲストへ渡す単位の並び (終わりの 0 を含めない)。
///
/// # 契約
/// - 拒む: 既定の ANSI コードページにできない題名の A 版なら `Unsupported`
/// - 後: W 版は題名の単位、A 版は既定の ANSI コードページのバイト @test(sake::guests wintext::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
fn held(ctx: &Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd) -> Result<Held, End> {
    let Some(window) = ctx.dll().window(handle.0) else { return Ok(Held::Wide(Vec::new())) };
    Ok(match encoding {
        Encoding::Ansi => Held::Ansi(ansi(ctx, encoding.def_proc(), &window.text)?),
        Encoding::Wide => Held::Wide(window.text.units().to_vec()),
    })
}

/// 既定の手続きの WM_GETTEXT: 題名を `size` - 1 単位 (A 版はバイト、W 版は UTF-16 の単位) まで写して終わりの 0 を書き、
/// 写した単位の数を返す。
///
/// # 契約
/// - 拒む: [`held`] と [`Held::copied`] の拒む題名なら `Unsupported`
/// - 後: [`title_count`] が無ければ何も書かずに 0。他は題名の先頭のその数の単位と 0 を書き、その数。書けなければアクセス違反 @test(sake::guests wintext::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn default_get_text(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd, size: u32, buffer: u32) -> Result<Reply, End> {
    let held = held(ctx, encoding, handle)?;
    let Some(count) = title_count(encoding, Room { len: u32::clamped(held.units()), size }) else {
        return Ok(Reply::Return(0));
    };
    let copied = held.copied(sake::guest::host_len(count)).map_err(|case| unsupported(encoding.def_proc(), case))?;
    Ok(match ctx.write_or_raise(Va::new(buffer), &copied)? {
        Ok(()) => Reply::Return(count),
        Err(reply) => reply,
    })
}

/// 既定の手続きの WM_GETTEXTLENGTH: 題名の単位 (A 版はバイト、W 版は UTF-16 の単位) の数。
///
/// # 契約
/// - 拒む: [`held`] の拒む題名なら `Unsupported`
/// - 後: 題名の単位の数 (無いウィンドウは 0) @test(sake::guests wintext::the_default_host_matches_windows)
pub(super) fn default_text_length(ctx: &Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd) -> Result<u32, End> {
    Ok(u32::clamped(held(ctx, encoding, handle)?.units()))
}
