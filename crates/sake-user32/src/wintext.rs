//! ウィンドウの題名を読み書きする関数 (user32 の `GetWindowTextA`・`SetWindowTextA` などと W 版) と、既定の手続きの
//! WM_GETTEXT・WM_GETTEXTLENGTH の処理 (guest/wintext.golden・widewin.golden)。
//!
//! 自分のスレッドのウィンドウへは WM_GETTEXT・WM_GETTEXTLENGTH を送り、手続きの答えを返す。既定の処理は
//! 覚えている題名を写す。

use sake_num::Clamped;
use sake::win::args::{DataLength, Lparam, Wparam};
use kome::ThreadId;

use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::guest::Va;
use sake::text::Wide;
use super::{Encoding, Hwnd};
use super::api::{WM_CREATE, WM_NCCREATE, name, send, window_or_fail};
use super::defproc::WM_SETTEXT;
use sake::end::End;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, unsupported};
use sake::win::callback::{Arg, Then};
use sake::win::kernel32::codepage::{self, cp932::Invalid};
use sake::win::{Reply, state};

pub mod other;
#[cfg(kani)]
mod proofs;

/// 題名を読み書きする関数。
pub static APIS: [Api; 7] = [
    row!(User32, "GetWindowTextA", portable get_window_text_a),
    row!(User32, "GetWindowTextW", portable get_window_text_w),
    row!(User32, "GetWindowTextLengthA", get_window_text_length_a),
    row!(User32, "GetWindowTextLengthW", portable get_window_text_length_w),
    row!(User32, "SetWindowTextA", set_window_text_a),
    row!(User32, "SetWindowTextW", portable set_window_text_w),
    row!(User32, "IsWindowUnicode", is_window_unicode),
];

/// WM_GETTEXT。
pub(super) const WM_GETTEXT: u32 = 0x000D;
/// WM_GETTEXTLENGTH。
pub(super) const WM_GETTEXTLENGTH: u32 = 0x000E;
/// 読む W 版の題名の単位の上限 (終わりの 0 を含める)。
const WIDE_TITLE_LIMIT: usize = 0x8000;

/// 文字か文字列 (か、その長さ) を運び、Windows が A 版と W 版の間で変えるメッセージか。題名のメッセージ、作成の
/// CREATESTRUCT、WM_WININICHANGE と WM_DEVMODECHANGE の名前、文字の入力 (WM_KEYFIRST の中の WM_CHAR から
/// WM_SYSDEADCHAR まで)、WM_IME_CHAR、WM_USER より下のコントロールのメッセージの範囲 (Edit の 0x00B0〜、ComboBox の 0x0140〜、
/// ListBox の 0x0180〜)。
///
/// # 契約
/// - 後: 上のメッセージなら真 @kani(user_text_messages)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
pub(crate) const fn carries_text(message: u32) -> bool {
    matches!(
        message,
        WM_SETTEXT | WM_GETTEXT | WM_GETTEXTLENGTH | WM_NCCREATE | WM_CREATE | 0x001A | 0x001B | 0x0102 | 0x0103 | 0x0106 | 0x0107 | 0x0286
            | 0x00B0..=0x00DF | 0x0140..=0x016F | 0x0180..=0x01BF
    )
}

/// 文字種 `encoding` の関数か手続き `api` が、ウィンドウ `handle` のメッセージ `message` を変えずに扱えるか確かめる。
///
/// # 契約
/// - 拒む: 文字を運ぶメッセージ ([`carries_text`]) で、ウィンドウの文字種が `encoding` と違えば `Unsupported` (変換を測っていない)
/// - 後: 無いウィンドウか、文字種の同じウィンドウか、文字を運ばないメッセージなら `Ok(())` @test(sake::guests widewin::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: メッセージの番号はどの値でも (比べるだけ)
pub(super) fn same_encoding(ctx: &Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, handle: Hwnd, message: u32) -> Result<(), End> {
    match ctx.dll().encoding(handle) {
        Some(own) if own != encoding && carries_text(message) => Err(unsupported(api, User32Case::OtherEncodingText)),
        Some(_) | None => Ok(()),
    }
}

/// 文字を運ぶメッセージを送る先: 文字種 `encoding` のウィンドウ `hwnd` か確かめる。
///
/// # 契約
/// - 拒む: 文字種の違うウィンドウなら `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: 送れるなら持ち主のスレッド。無いウィンドウは最後のエラーを ERROR_INVALID_WINDOW_HANDLE にして 0 を返す答え @test(sake::guests wintext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, u32) -> Result<Result<ThreadId, Reply>, End>)]
fn text_window_or_fail(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, hwnd: u32) -> Result<Result<ThreadId, Reply>, End> {
    let owner = match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window.thread,
        Err(reply) => return Ok(Err(reply)),
    };
    same_encoding(ctx, api, encoding, Hwnd(hwnd), WM_SETTEXT)?;
    Ok(Ok(owner))
}

/// `owner` のウィンドウ `hwnd` へ、文字を運ぶメッセージを送る。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウの [`super::sent::send_to_other_thread`] の拒むもの
/// - 後: 呼んだスレッドのウィンドウなら手続きを呼び、別のスレッドのウィンドウなら持ち主へ送って答えまで待つ。どちらも手続きの答えを返す @test(sake::guests wintext::the_default_host_matches_windows) @test(sake::guests othertext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 持ち主へ積む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, ThreadId, Hwnd, u32, (Wparam, Lparam)) -> Result<Reply, End>)]
fn send_text(ctx: &mut Ctx<'_, '_, User>, api: &'static str, owner: ThreadId, hwnd: Hwnd, message: u32, (wparam, lparam): (Wparam, Lparam)) -> Result<Reply, End> {
    if owner != ctx.thread() {
        return super::sent::send_to_other_thread(ctx, api, owner, hwnd, message, wparam.0, lparam.0);
    }
    send(ctx, hwnd, message, Arg::Value(wparam.0), Arg::Value(lparam.0), Then::Result)
}

/// # 契約
/// - 拒む: [`get_window_text`] の拒むもの
/// - 後: [`get_window_text`] の A 版 @test(sake::guests wintext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_window_text`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_window_text_a(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Va, DataLength)) -> Result<Reply, End> {
    get_window_text(ctx, "GetWindowTextA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`get_window_text`] の拒むもの
/// - 後: [`get_window_text`] の W 版 @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_window_text`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn get_window_text_w(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Va, DataLength)) -> Result<Reply, End> {
    get_window_text(ctx, "GetWindowTextW", Encoding::Wide, args)
}

/// # 契約
/// - 拒む: [`text_window_or_fail`] の拒むウィンドウ、0 でない大きさで NULL の入れ物、W 版で別のスレッドのウィンドウなら `Unsupported`
/// - 後: 大きさが 0 でなければ先に入れ物の先頭の一単位 (A 版はバイト、W 版は UTF-16 の単位) を 0 にする (書けなければアクセス違反)。大きさが 0 なら送らずに 0。他は (負でも) WM_GETTEXT (大きさ、入れ物) を送り、手続きの答えを返す。別のスレッドのウィンドウは [`other::read`]。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests wintext::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入れ物の先頭か最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, (Hwnd, Va, DataLength)) -> Result<Reply, End>)]
fn get_window_text(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, (hwnd, buffer, size): (Hwnd, Va, DataLength)) -> Result<Reply, End> {
    // 大きさが 0 でなければ、ウィンドウを確かめる前に入れ物の先頭を 0 にする (guest/wintext.golden の silent・gone)。
    if size.0 != 0 {
        if buffer.get() == 0 {
            return Err(unsupported(api, User32Case::NullBuffer));
        }
        if let Err(reply) = ctx.write_or_raise(buffer, encoding.terminator())? {
            return Ok(reply);
        }
    }
    let owner = match text_window_or_fail(ctx, api, encoding, hwnd.0)? {
        Ok(owner) => owner,
        Err(reply) => return Ok(reply),
    };
    // 大きさ 0 は送らずに 0 (guest/wintext.golden の own.zero)。
    if size.0 == 0 {
        return Ok(Reply::Return(0));
    }
    if owner == ctx.thread() {
        return send(ctx, hwnd, WM_GETTEXT, Arg::Value(size.0), Arg::Value(buffer.get()), Then::Result);
    }
    match encoding {
        Encoding::Ansi => other::read(ctx, owner, hwnd, buffer, size.0),
        Encoding::Wide => Err(unsupported(api, User32Case::OtherThreadsWindow)),
    }
}

/// # 契約
/// - 拒む: [`get_window_text_length`] の拒むもの
/// - 後: [`get_window_text_length`] の A 版 @test(sake::guests wintext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn get_window_text_length_a(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    get_window_text_length(ctx, "GetWindowTextLengthA", Encoding::Ansi, hwnd)
}

/// # 契約
/// - 拒む: [`get_window_text_length`] の拒むもの
/// - 後: [`get_window_text_length`] の W 版 @test(sake::guests wclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn get_window_text_length_w(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    get_window_text_length(ctx, "GetWindowTextLengthW", Encoding::Wide, hwnd)
}

/// # 契約
/// - 拒む: [`text_window_or_fail`] の拒むウィンドウなら `Unsupported`
/// - 後: WM_GETTEXTLENGTH を送り、手続きの答えを返す。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests wintext::the_default_host_matches_windows) @test(sake::guests wclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, Hwnd) -> Result<Reply, End>)]
fn get_window_text_length(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, hwnd: Hwnd) -> Result<Reply, End> {
    match text_window_or_fail(ctx, api, encoding, hwnd.0)? {
        Ok(owner) => send_text(ctx, api, owner, hwnd, WM_GETTEXTLENGTH, (Wparam(0), Lparam(0))),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`set_window_text`] の拒むもの
/// - 後: [`set_window_text`] の A 版 @test(sake::guests wintext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set_window_text`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
pub(super) fn set_window_text_a(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Va)) -> Result<Reply, End> {
    set_window_text(ctx, "SetWindowTextA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`set_window_text`] の拒むもの
/// - 後: [`set_window_text`] の W 版 @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set_window_text`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
pub(super) fn set_window_text_w(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Va)) -> Result<Reply, End> {
    set_window_text(ctx, "SetWindowTextW", Encoding::Wide, args)
}

/// # 契約
/// - 拒む: 関数と文字種の違うウィンドウ、別のスレッドのウィンドウの [`super::sent::send_to_other_thread`] の拒むもの
/// - 後: WM_SETTEXT (0、文字列) を (別のスレッドのウィンドウなら持ち主へ、答えまで待って) 送り、手続きの結果を返す (既定の処理は題名を替えて TRUE)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, (Hwnd, Va)) -> Result<Reply, End>)]
fn set_window_text(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, (hwnd, text): (Hwnd, Va)) -> Result<Reply, End> {
    match text_window_or_fail(ctx, api, encoding, hwnd.0)? {
        Ok(owner) => send_text(ctx, api, owner, hwnd, WM_SETTEXT, (Wparam(0), Lparam(text.get()))),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 無いウィンドウなら `Unsupported` (Windows で測っていない)
/// - 後: W で登録したクラスのウィンドウなら 1、A なら 0。最後のエラーは変えない @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn is_window_unicode(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    let encoding = ctx.dll().encoding(hwnd).ok_or(unsupported("IsWindowUnicode", User32Case::MissingWindow))?;
    Ok(Reply::Return(encoding.unicode()))
}

/// 題名の引数 `addr` (文字種 `encoding`。NULL なら空) を読む。
///
/// # 契約
/// - 拒む: 資源の番号の題名、256 バイトを超える A 版の題名、32767 単位を超える W 版の題名なら `End`
/// - 後: UTF-16 の題名。読めなければ access violation の答え @test(sake::guests wintext::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, u32) -> Result<Result<Wide, Reply>, End>)]
pub(super) fn read_title(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, addr: u32) -> Result<Result<Wide, Reply>, End> {
    let api = encoding.def_proc();
    if addr == 0 {
        return Ok(Ok(Wide::default()));
    }
    if addr >> 16 == 0 {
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
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
pub(super) fn title(ctx: &Ctx<'_, '_, User>, bytes: &[u8]) -> Result<Wide, End> {
    codepage::widen(bytes, ctx.core().code_page, Invalid::Replace).map(Wide::new).ok_or(state("置き換える変換の失敗"))
}

/// 題名 `text` の、既定の ANSI コードページのバイト (終わりの 0 を含めない)。
///
/// # 契約
/// - 拒む: 既定の ANSI コードページにできない題名なら `api` の `Unsupported`
/// - 後: 変えたバイト @test(sake::guests wintext::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 単位はどの値でも (変えられなければ断る)
#[flux_rs::spec(fn(&Ctx<User>, &str, &Wide) -> Result<Vec<u8>, End>)]
pub(super) fn ansi(ctx: &Ctx<'_, '_, User>, api: &'static str, text: &Wide) -> Result<Vec<u8>, End> {
    codepage::ansi(text.units(), ctx.core().code_page).ok_or(unsupported(api, User32Case::TitleNotAnsi))
}

/// 題名をゲストへ渡す単位の並び (終わりの 0 を含めない)。
///
/// # 契約
/// - 拒む: 既定の ANSI コードページにできない題名の A 版なら `Unsupported`
/// - 後: W 版は題名の単位、A 版は既定の ANSI コードページのバイト @test(sake::guests wintext::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
/// - 失敗: 何も変えない
fn held(ctx: &Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd) -> Result<Held, End> {
    let Some(window) = ctx.dll().window(handle.0) else { return Ok(Held::Wide(Vec::new())) };
    Ok(match encoding {
        Encoding::Ansi => Held::Ansi(ansi(ctx, encoding.def_proc(), &window.text)?),
        Encoding::Wide => Held::Wide(window.text.units().to_vec()),
    })
}

/// ゲストへ渡す形の題名。
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Held {
    /// 既定の ANSI コードページのバイト。
    Ansi(Vec<u8>),
    /// UTF-16 の単位。
    Wide(Vec<u16>),
}

impl Held {
    /// 文字の単位 (A 版はバイト、W 版は UTF-16 の単位) の数。
    ///
    /// # 契約
    /// - 後: 並びの長さ @test(titles_copy_a_prefix_and_a_terminator)
    ///
    /// 篩型で絞らない: 長さはどの値でも (数えるだけ)
    const fn len(&self) -> usize {
        match self {
            Held::Ansi(bytes) => bytes.len(),
            Held::Wide(units) => units.len(),
        }
    }

    /// 先頭の `count` 単位 (`count` は長さ以下) と終わりの 0 の、ゲストのメモリの形。
    ///
    /// # 契約
    /// - 拒む: 2 バイト文字を含む A 版の題名を切り詰めるなら、その場合 (Windows で測っていない)
    /// - 後: min(長さ, `count`) 単位と 0 一単位の小さい端のバイト @test(titles_copy_a_prefix_and_a_terminator)
    ///
    /// 篩型で絞らない: 数はどの値でも (長さで止める)
    pub(super) fn copied(&self, count: usize) -> Result<Vec<u8>, User32Case> {
        match self {
            Held::Ansi(bytes) => {
                if count != 0 && count < bytes.len() && !bytes.is_ascii() {
                    return Err(User32Case::TruncateDoubleByteTitle);
                }
                let mut copied = bytes.get(..count.min(bytes.len())).map_or_default(<[u8]>::to_vec);
                copied.push(0);
                Ok(copied)
            }
            Held::Wide(units) => {
                let mut copied = units.get(..count.min(units.len())).map_or_default(<[u16]>::to_vec);
                copied.push(0);
                Ok(copied.iter().flat_map(|unit| unit.to_le_bytes()).collect())
            }
        }
    }
}

/// 既定の手続きの WM_GETTEXT: 題名を `size` - 1 単位 (A 版はバイト、W 版は UTF-16 の単位) まで写して終わりの 0 を書き、
/// 写した単位の数を返す。
///
/// # 契約
/// - 拒む: [`held`] と [`Held::copied`] の拒む題名なら `Unsupported`
/// - 後: [`title_count`] が無ければ何も書かずに 0。他は題名の先頭のその数の単位と 0 を書き、その数。書けなければアクセス違反 @test(sake::guests wintext::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn default_get_text(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd, size: u32, buffer: u32) -> Result<Reply, End> {
    let held = held(ctx, encoding, handle)?;
    let Some(count) = title_count(encoding, u32::clamped(held.len()), size) else {
        return Ok(Reply::Return(0));
    };
    let copied = held.copied(sake::guest::host_len(count)).map_err(|case| unsupported(encoding.def_proc(), case))?;
    Ok(match ctx.write_or_raise(Va::new(buffer), &copied)? {
        Ok(()) => Reply::Return(count),
        Err(reply) => reply,
    })
}

/// `len` 単位の題名を `size` 単位の入れ物へ写す WM_GETTEXT が、終わりの 0 の前に写す単位の数。
///
/// # 契約
/// - 拒む: `size` が 0 なら (何も書かない) `None`
/// - 後: A 版で `size` が負なら 0 (終わりの 0 だけを書く。guest/wintext.golden の direct.negative)、他は `size` を符号の無い数として min(`len`, `size` - 1) (W 版は負でも全て写す。guest/widewin.golden の text_negative) @kani(user_title_count)
///
/// 篩型で絞らない: 長さと大きさはどの値でも (比べるだけ)
#[must_use]
pub(crate) const fn title_count(encoding: Encoding, len: u32, size: u32) -> Option<u32> {
    if size == 0 {
        return None;
    }
    if matches!(encoding, Encoding::Ansi) && size.cast_signed() < 0 {
        return Some(0);
    }
    let room = size.wrapping_sub(1);
    Some(if len < room { len } else { room })
}

/// 既定の手続きの WM_GETTEXTLENGTH: 題名の単位 (A 版はバイト、W 版は UTF-16 の単位) の数。
///
/// # 契約
/// - 拒む: [`held`] の拒む題名なら `Unsupported`
/// - 後: 題名の単位の数 (無いウィンドウは 0) @test(sake::guests wintext::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 長さはどの値でも (数えるだけ)
pub(super) fn default_text_length(ctx: &Ctx<'_, '_, User>, encoding: Encoding, handle: Hwnd) -> Result<u32, End> {
    Ok(u32::clamped(held(ctx, encoding, handle)?.len()))
}

#[cfg(test)]
mod tests {
    use super::{Held, User32Case};

    /// 先頭の単位と終わりの 0 だけを写す。2 バイト文字を含む A 版の題名は、途中で切るときだけ止める。
    #[test]
    fn titles_copy_a_prefix_and_a_terminator() {
        let wide = Held::Wide(vec![0x3055, 0x41]);
        assert_eq!(wide.len(), 2);
        assert_eq!(wide.copied(0), Ok(vec![0, 0]));
        assert_eq!(wide.copied(1), Ok(vec![0x55, 0x30, 0, 0]));
        assert_eq!(wide.copied(2), Ok(vec![0x55, 0x30, 0x41, 0, 0, 0]));
        assert_eq!(Held::Ansi(b"ab".to_vec()).copied(1), Ok(vec![b'a', 0]));
        let double = Held::Ansi(vec![0x82, 0xA0, b'x']);
        assert_eq!(double.len(), 3);
        assert_eq!(double.copied(0), Ok(vec![0]));
        assert_eq!(double.copied(2), Err(User32Case::TruncateDoubleByteTitle));
        assert_eq!(double.copied(3), Ok(vec![0x82, 0xA0, b'x', 0]));
    }
}
