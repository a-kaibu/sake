//! `SendMessageA`・`SendMessageW` の引数の写しと送り。送り先の決め方は [`sake_user32_core::sending`]。
//!
//! x64 の手続きには WPARAM と LPARAM をそのまま渡す。32 ビットの手続きと user32 の中の処理には下の 32 ビットに収まる値だけを渡し、
//! LPARAM の指す構造体の形が幅で変わるメッセージは、32 ビットの形の中身を作って渡す。

use sake::end::{End, Unsupported};
use sake::win::args::{Lparam, MessageNumber, Wparam};
use sake::win::callback::{Arg, Then};
use sake::win::ctx::Ctx;
use sake::win::portable::{MessageWparam, ProcedureLparam};
use sake::win::word::Word;
use sake::win::{Reply, access_violation, state};
use sake_user32_core::message::narrow;
use sake_user32_core::message::passing::{Pointee, Raw, Receiver, Shape, pointee, read_by_user32, shape};
use sake_user32_core::control::SystemClass;
use crate::Hwnd;
use sake_save::Save;
use sake::win::abi::{self, Guest};

use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::args::Lresult as LResultReply;
use sake_user32_core::sending::{Letter, SendAsk};
use sake_user32_core::sending::notices::Deliver;
use sake_user32_core::sending::timeout::{Call, Timing};
use sake::win::api::TRUE;
use sake_user32_core::sending::calls::Sending;
use sake_user32_core::stray::Strays;
use core::fmt::Debug;

use super::send;
use crate::User;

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
    at: u64,
    message: u32,
    wparam: u64,
}

impl CopiedBack {
    /// 番地 `at` の、メッセージ `message` と `wparam` の構造体。
    #[must_use]
    pub const fn new(at: u64, message: MessageNumber, wparam: MessageWparam) -> Self {
        Self { at, message: message.0, wparam: wparam.0 }
    }
}

impl Passing {
    /// LPARAM の写しを作ったなら、書き戻し先。
    #[must_use]
    pub const fn copied(&self, message: MessageNumber, wparam: MessageWparam) -> Option<CopiedBack> {
        match self.lparam {
            Arg::Shaped { wide, narrow: Some(_) } => Some(CopiedBack { at: wide, message: message.0, wparam: wparam.0 }),
            Arg::Value(_) | Arg::Pointer(_) | Arg::Double(_) | Arg::Block(_) | Arg::Record(_) | Arg::Linked { .. } | Arg::Frame(_) | Arg::Cleared { .. } | Arg::Signed(_) | Arg::Exact(_) | Arg::Shaped { narrow: None, .. } => None,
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
pub fn procedure_words(ctx: &mut Ctx<'_, '_, User>, api: &'static str, to: Option<Hwnd>, number: MessageNumber, wparam: MessageWparam, lparam: ProcedureLparam) -> Result<Result<Passing, Reply>, End> {
    if lparam.width == Word::Narrow {
        let (wparam, lparam) = (word(api, wparam.0)?, word(api, lparam.value)?);
        return Ok(Ok(Passing { wparam: Arg::Value(wparam), lparam: Arg::Value(lparam), narrow: Ok((Wparam(wparam), Lparam(lparam))) }));
    }
    let raw = Raw { message: number.0, wparam: wparam.0, lparam: lparam.value };
    let themed = read_by_user32(raw).map_err(|_| state("x64 から渡すメッセージの中身の形"))?;
    let unread = || Err(state("x64 から渡すメッセージの中身の形"));
    let (passed, read) = match pointee(receiver(ctx.dll(), to), raw) {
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

/// メッセージを受けるウィンドウ `to` (無ければ IME) のクラス。
fn receiver(user: &User, to: Option<Hwnd>) -> Receiver {
    let class = to.and_then(|hwnd| user.window(hwnd.0)).and_then(|window| user.local.classes.get(&window.atom));
    match class {
        Some(class) if class.name == SystemClass::StatusBar.name() => Receiver::StatusBar,
        Some(class) if class.name == SystemClass::TreeView.name() => Receiver::TreeView,
        Some(class) if class.name == SystemClass::Toolbar.name() => Receiver::Toolbar,
        Some(_) | None => Receiver::Other,
    }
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

/// SendMessage の借りる状態。
pub(crate) fn sending<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Sending<'a> {
    let thread = ctx.thread();
    let (user, _, _, _) = ctx.layers();
    let user: &User = user;
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    Sending { thread, windows: &user.windows, roles: user, strays, ime: &user.ime_windows }
}

/// 頼み `ask` を果たす。引数を手続きの幅へ写して送り、手続きの答えを関数の答えにする (64 ビットの答えもそのまま返る)。
fn deliver(ctx: &mut Ctx<'_, '_, User>, ask: SendAsk) -> Result<Reply, End> {
    let (api, letter) = match ask {
        SendAsk::Ime { api, letter } | SendAsk::Window { api, letter, .. } => (api, letter),
    };
    let to = match ask {
        SendAsk::Ime { .. } => None,
        SendAsk::Window { hwnd, .. } => Some(hwnd),
    };
    let words = match procedure_words(ctx, api, to, letter.message, letter.wparam, letter.lparam)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    match ask {
        SendAsk::Ime { .. } => {
            let (wparam, lparam) = words.narrow?;
            crate::imewnd::sent(ctx, (letter.message, wparam, lparam))
        }
        SendAsk::Window { owner, hwnd, .. } if owner != ctx.thread() => {
            let (wparam, lparam) = words.narrow?;
            crate::sent::send_to_other_thread(ctx, api, owner, hwnd, letter.message.0, wparam.0, lparam.0)
        }
        SendAsk::Window { hwnd, .. } => send(ctx, hwnd, letter.message.0, words.wparam, words.lparam, Then::Result),
    }
}

impl Carry<User> for SendAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, _: Keep<N>) -> Result<Carried<LResultReply, N>, End> {
        deliver(ctx, self).map(Carried::Later)
    }

    fn received(arrived: Arrived<'_>) -> Result<LResultReply, End> {
        arrived.result().map(LResultReply)
    }
}

/// 送るものを手続きの幅へ写して、`act` で送る。写せなければその答え。
fn lettered<N>(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (to, letter): (Hwnd, Letter), act: impl FnOnce(&mut Ctx<'_, '_, User>, Passing) -> Result<Reply, End>) -> Result<Carried<LResultReply, N>, End> {
    match procedure_words(ctx, api, Some(to), letter.message, letter.wparam, letter.lparam)? {
        Ok(words) => act(ctx, words),
        Err(reply) => Ok(reply),
    }
    .map(Carried::Later)
}

impl Carry<User> for Deliver {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, _: Keep<N>) -> Result<Carried<LResultReply, N>, End> {
        let message = self.letter.message.0;
        lettered(ctx, self.api, (self.hwnd, self.letter), |ctx, words| {
            if self.owner == ctx.thread() {
                return send(ctx, self.hwnd, message, words.wparam, words.lparam, Then::Value(TRUE));
            }
            let (wparam, lparam) = words.narrow?;
            crate::sent::notify_other_thread(ctx, self.api, self.owner, self.hwnd, message, wparam.0, lparam.0)
        })
    }

    fn received(_: Arrived<'_>) -> Result<LResultReply, End> {
        Err(state("知らせは手続きの答えを待たない"))
    }
}

impl Carry<User> for Call {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<LResultReply, N>, End> {
        let then = keep.then();
        lettered(ctx, self.api, (self.hwnd, self.letter), |ctx, words| send(ctx, self.hwnd, self.letter.message.0, words.wparam, words.lparam, then))
    }

    fn received(arrived: Arrived<'_>) -> Result<LResultReply, End> {
        arrived.result().map(LResultReply)
    }
}

/// 呼んだスレッド、ユーザーの状態と、ゲストのメモリを、状態を変えずに借りる。
pub(crate) fn observed<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> (kome::ThreadId, &'a User, Strays<'a>, sake::win::step::Guest<'a>) {
    let thread = ctx.thread();
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    let user: &User = user;
    (thread, user, Strays { combo: &user.inherited, ime: &user.ime_windows }, sake::win::step::Guest::new(env, process))
}

/// SendMessageTimeout の借りる状態。
pub(crate) fn timing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Timing<'a> {
    let (thread, user, strays, guest) = observed(ctx);
    Timing { sending: Sending { thread, windows: &user.windows, roles: user, strays, ime: &user.ime_windows }, guest }
}
