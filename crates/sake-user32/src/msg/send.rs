//! `SendMessageA`・`SendMessageW` ([`super`])。32 ビットと x64 で同じ処理。
//!
//! x64 の手続きには WPARAM と LPARAM をそのまま渡す。32 ビットの手続きと user32 の中の処理には下の 32 ビットに収まる値だけを渡し、
//! LPARAM の指す構造体の形が幅で変わるメッセージは、32 ビットの形の中身を作って渡す。

use sake::end::{End, Unsupported};
use sake::win::api::unsupported;
use sake::win::args::{Hwnd, Lparam, MessageNumber, Wparam};
use sake::win::callback::{Arg, Then};
use sake::win::ctx::Ctx;
use sake::win::portable::{MessageWparam, ProcedureLparam};
use sake::win::word::Word;
use sake::win::{Reply, access_violation, state};
use sake_user32_core::message::narrow;
use sake_user32_core::message::passing::{Pointee, Raw, Shape, pointee, read_by_user32, shape};
use sake_save::Save;
use sake::win::abi::{self, Guest};

use super::{HWND_BROADCAST, send, window_or_fail};
use crate::cases::User32Case;
use crate::{Encoding, User};

/// SendMessage の引数。
pub(crate) type SendArgs = (Hwnd, MessageNumber, MessageWparam, ProcedureLparam);

/// 手続きへ渡す引数と、32 ビットの処理が読む語。
pub struct Passing {
    /// 手続きへ渡す WPARAM。
    pub wparam: Arg,
    /// 手続きへ渡す LPARAM。
    pub lparam: Arg,
    narrow: Result<(Wparam, Lparam), End>,
}

/// 32 ビットの手続きへ写しを渡した構造体の、64 ビットの形の番地。
#[derive(Clone, Copy, Debug, Save)]
pub struct CopiedBack {
    #[save(1)]
    at: u64,
    #[save(2)]
    message: u32,
    #[save(3)]
    wparam: u64,
}

impl Passing {
    /// LPARAM の写しを作ったなら、書き戻し先。
    #[must_use]
    pub const fn copied(&self, message: MessageNumber, wparam: MessageWparam) -> Option<CopiedBack> {
        match self.lparam {
            Arg::Shaped { wide, narrow: Some(_) } => Some(CopiedBack { at: wide, message: message.0, wparam: wparam.0 }),
            Arg::Value(_) | Arg::Pointer(_) | Arg::Block(_) | Arg::Linked { .. } | Arg::Frame(_) | Arg::Cleared { .. } | Arg::Signed(_) | Arg::Exact(_) | Arg::Shaped { narrow: None, .. } => None,
        }
    }
}

/// 手続きが戻った後、32 ビットの手続きが読み書きした写し `bytes` を、64 ビットの構造体 `copied` へ書き戻す。
///
/// # 契約
/// - 拒む: 長さが違えば `End`。番地を読み書きできなければ access violation の返事
/// - 後: 欄は広げた値、欄の間は変えない @test(sake::guests x64subclass::the_default_host_matches_windows)
pub fn write_back(ctx: &mut Ctx<'_, '_, User>, api: &'static str, copied: CopiedBack, bytes: &[u8]) -> Result<Result<(), Reply>, End> {
    let shape = shape(Raw { message: copied.message, wparam: copied.wparam, lparam: copied.at }).ok_or(state("写した構造体の形"))?;
    let at = sake::guest::Va::new(word(api, copied.at)?);
    let len = shape.wide_len().ok_or(state("型の表に無い構造体"))?;
    let mut wide = match ctx.read_vec_or_raise(at, len)? {
        Ok(wide) => wide,
        Err(reply) => return Ok(Err(reply)),
    };
    shape.widened(bytes, &mut wide).map_err(|_| state("x64 の構造体へ書き戻せない"))?;
    Ok(match abi::write_bytes(ctx.core().process, ctx.env(), at, &wide).or_fault()? {
        Ok(()) => Ok(()),
        Err(fault) => Err(Reply::Raise(access_violation(ctx.at().eip, fault))),
    })
}

/// 値を 32 ビットの語にする。収まらなければ関数 `api` を名前を付けて `End`。
fn word(api: &'static str, value: u64) -> Result<u32, End> {
    narrow(value).map_err(|lost| End::Unsupported(Unsupported::Wide { api, lost }))
}

/// 呼んだ幅の `wparam` と `lparam` を、手続きへ渡す形にする。
///
/// # 契約
/// - 拒む: 64 ビットの呼び出しの LPARAM の構造体を読めなければ `Ok(Err(返事))`、写せなければ `End`
/// - 後: 32 ビットの呼び出しは値のまま。64 ビットの呼び出しは 64 ビットの手続きには値のまま、32 ビットの手続きには [`pointee`]
///   の形で写した中身 @test(sake::guests x64user::the_default_host_matches_windows) @test(sake::guests msgwide::the_default_host_matches_windows)
pub fn procedure_words(ctx: &mut Ctx<'_, '_, User>, api: &'static str, number: MessageNumber, wparam: MessageWparam, lparam: ProcedureLparam) -> Result<Result<Passing, Reply>, End> {
    if lparam.width == Word::Narrow {
        let (wparam, lparam) = (word(api, wparam.0)?, word(api, lparam.value)?);
        return Ok(Ok(Passing { wparam: Arg::Value(wparam), lparam: Arg::Value(lparam), narrow: Ok((Wparam(wparam), Lparam(lparam))) }));
    }
    let raw = Raw { message: number.0, wparam: wparam.0, lparam: lparam.value };
    let themed = read_by_user32(raw).map_err(|_| state("x64 から渡すメッセージの中身の形"))?;
    let unread = || Err(state("x64 から渡すメッセージの中身の形"));
    let (passed, read) = match pointee(raw) {
        Pointee::Same => (Arg::Exact(lparam.value), word(api, themed.lparam).map(Lparam)),
        Pointee::Copied(shape) => match narrowed(ctx, api, lparam.value, shape)? {
            Ok(bytes) => (Arg::Shaped { wide: lparam.value, narrow: Some(bytes) }, unread()),
            Err(reply) => return Ok(Err(reply)),
        },
        Pointee::Unpassable => (Arg::Shaped { wide: lparam.value, narrow: None }, unread()),
    };
    let narrow = read.and_then(|lparam| Ok((Wparam(word(api, themed.wparam)?), lparam)));
    Ok(Ok(Passing { wparam: Arg::Exact(wparam.0), lparam: passed, narrow }))
}

/// 番地 `at` の 64 ビットの構造体を、32 ビットの形で読む。
fn narrowed(ctx: &mut Ctx<'_, '_, User>, api: &'static str, at: u64, shape: Shape) -> Result<Result<Vec<u8>, Reply>, End> {
    let lost = |lost| End::Unsupported(Unsupported::Wide { api, lost });
    let len = shape.wide_len().ok_or(state("型の表に無い構造体"))?;
    match ctx.read_vec_or_raise(sake::guest::Va::new(word(api, at)?), len)? {
        Ok(bytes) => shape.narrowed(&bytes).map(Ok).map_err(lost),
        Err(reply) => Ok(Err(reply)),
    }
}

/// 既定の IME のウィンドウは [`crate::ime::control`]。無効なウィンドウは INVALID_WINDOW_HANDLE で 0。別のスレッドのウィンドウはそのスレッドが手続きを呼んだ答えまで待つ。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, MessageWparam, ProcedureLparam)) -> Result<Reply, End>)]
pub(crate) fn send_message_a(ctx: &mut Ctx<'_, '_, User>, args: SendArgs) -> Result<Reply, End> {
    send_message(ctx, Encoding::Ansi, args)
}

/// SendMessageA と SendMessageW の共通。
///
/// # 契約
/// - 拒む: HWND_BROADCAST、別のスレッドのウィンドウ、文字種の違うウィンドウへの文字を運ぶメッセージ、既定の IME のウィンドウへの測っていないメッセージ、32 ビットの処理へ渡せない 64 ビットの値なら `End`
/// - 後: 無効なウィンドウは INVALID_WINDOW_HANDLE で 0。既定の IME のウィンドウは [`crate::imewnd::sent`]。そうでなければ手続きを呼び、その値を返す @test(sake::guests msgwide::the_default_host_matches_windows) @test(sake::guests immwnd::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, (Hwnd, MessageNumber, MessageWparam, ProcedureLparam)) -> Result<Reply, End>)]
pub(crate) fn send_message(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (hwnd, message, wparam, lparam): SendArgs) -> Result<Reply, End> {
    let api = encoding.pick("SendMessageA", "SendMessageW");
    if hwnd.0 == HWND_BROADCAST {
        return Err(unsupported(api, User32Case::Broadcast));
    }
    if crate::imewnd::is_own(ctx, hwnd.0)? {
        let words = match procedure_words(ctx, api, message, wparam, lparam)? {
            Ok(words) => words,
            Err(reply) => return Ok(reply),
        };
        let (wparam, lparam) = words.narrow?;
        return crate::imewnd::sent(ctx, (message, wparam, lparam));
    }
    let thread = ctx.thread();
    let window = match window_or_fail(ctx, hwnd.0, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let owner = window.thread;
    crate::wintext::same_encoding(ctx, api, encoding, hwnd, message.0)?;
    let words = match procedure_words(ctx, api, message, wparam, lparam)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if owner != thread {
        let (wparam, lparam) = words.narrow?;
        return crate::sent::send_to_other_thread(ctx, api, owner, hwnd, message.0, wparam.0, lparam.0);
    }
    send(ctx, hwnd, message.0, words.wparam, words.lparam, Then::Result)
}
