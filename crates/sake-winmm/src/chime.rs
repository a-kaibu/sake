//! PlaySound と sndPlaySound: 処理の順は [`sake_winmm_core::chime::calls`]。ここは頼まれたことをして、鳴っている音を進める。
//!
//! 別名の音は Windows では HKCU\AppEvents\Schemes の登録から引く。sake のレジストリはその下のキーを作れないので登録は無く、
//! Windows のサウンドの設定を「サウンドなし」にしたときと同じ答えになる (docs/measured/winmm.md)。

use core::fmt::Debug;

use kome::{Deadline, Instant, SignalMode, SignalOp, SignalSpec, WaitMode};
use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_kernel32::folders::Chars;
use sake_kernel32::resname::{ascii_key, readable_key};
use sake_pe::Key;
use sake_save::Save;
use sake_winapi::encoding::Encoding;
use sake_winapi::wait::{Signals, Wait};
use sake_winfiles::whole::Unread;
use sake_winmm_core::chime::calls::{PlayArgs, PlaySound, SoundArgs, Told, Wanting};
use sake_winmm_core::chime::ring::Chime;
use sake_winmm_core::effect::{Effect, Effects};
use sake_winmm_core::wave::clip::Clip;

use super::{Winmm, mciwave, needs};

/// 実装している winmm の関数。
pub static APIS: [Api; 4] = [
    api!(Winmm, "PlaySoundA", step(nothing) PlaySound<false, PlayArgs>),
    api!(Winmm, "PlaySoundW", step(nothing) PlaySound<true, PlayArgs>),
    api!(Winmm, "sndPlaySoundA", step(nothing) PlaySound<false, SoundArgs>),
    api!(Winmm, "sndPlaySoundW", step(nothing) PlaySound<true, SoundArgs>),
];

/// 処理の関数は状態を借りない。
const fn nothing(_: &mut Ctx<'_, '_, Winmm>) {}

/// メモリと資源の WAVE の大きさの上限 (これを超える音は読めないものにする)。
const LARGEST: u32 = 1 << 28;

/// 鳴っている音を今まで進める。
///
/// # 契約
/// - 拒む: 後にすることができなければ `End`
/// - 後: 次に進める時刻。鳴っていなければ `None` @test(sake::guests playsound::the_default_host_matches_windows)
pub(super) fn advance(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Option<Instant>, End> {
    let now = ctx.now();
    let mut effects = Effects::default();
    let next = match ctx.dll_mut().chime.take().and_then(|chime| chime.advance(now, &mut effects)) {
        Some((chime, next)) => {
            ctx.dll_mut().chime = Some(chime);
            Some(next)
        }
        None => None,
    };
    mciwave::apply(ctx, effects)?;
    Ok(next)
}

/// 鳴っている音を止める。
fn silence(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
    let now = ctx.now();
    let mut effects = Effects::default();
    if let Some(chime) = ctx.dll_mut().chime.take() {
        chime.stop(now, &mut effects);
    }
    mciwave::apply(ctx, effects)
}

/// プロセスの終わりに、鳴っている音の流れを閉じる。
///
/// # 契約
/// - 後: 音の知らせだけを出し、鳴っている音が無い @test(sake::guests playsound::the_default_host_matches_windows)
pub(super) fn release(winmm: &mut Winmm, now: Instant) -> Effects {
    let mut effects = Effects::default();
    if let Some(chime) = winmm.chime.take() {
        chime.stop(now, &mut effects);
    }
    effects.0.retain(|effect| matches!(effect, Effect::Sound(_)));
    effects
}

/// `clip` を鳴らす。待つ呼び出しなら、鳴り終わるか止まるときに立つ資源を答える。
fn play(ctx: &mut Ctx<'_, '_, Winmm>, clip: Clip, looping: bool, wait: bool) -> Result<Told, End> {
    silence(ctx)?;
    let ended = if wait {
        let process = ctx.process();
        let signal = or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1)))?.map_err(End::Limit)?;
        ctx.env().kernel.signal(process, signal, SignalOp::Set(0))?;
        Some(signal)
    } else {
        None
    };
    let (owner, now) = (ctx.thread(), ctx.now());
    let mut effects = Effects::default();
    let chime = Chime::begin(owner, clip, looping, ended, now, &mut effects);
    ctx.dll_mut().chime = Some(chime);
    mciwave::apply(ctx, effects)?;
    Ok(Told::Played(ended))
}

/// ゲストのメモリの `at` から `len` バイト。読めないか大きすぎれば、無いもの。
fn bytes(ctx: &mut Ctx<'_, '_, Winmm>, at: u32, len: u32) -> Result<Result<Vec<u8>, Unread>, End> {
    if len > LARGEST {
        return Ok(Err(Unread::TooLarge));
    }
    let process = ctx.process();
    let read = abi::read_vec(process, ctx.env(), Va::new(at), sake_num::host_len(len)).or_fault()?;
    Ok(read.map_err(|_| Unread::Missing))
}

/// メモリの上の WAVE (RIFF の大きさの分)。
fn memory(ctx: &mut Ctx<'_, '_, Winmm>, at: u32) -> Result<Result<Vec<u8>, Unread>, End> {
    let head = match bytes(ctx, at, 8)? {
        Ok(head) => head,
        Err(unread) => return Ok(Err(unread)),
    };
    let Some(size) = head.last_chunk::<4>().map(|size| u32::from_le_bytes(*size)) else { return Ok(Err(Unread::Empty)) };
    bytes(ctx, at, size.saturating_add(8))
}

/// モジュール `module` の、名前 `name` の "WAVE" の資源。
fn resource(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, module: u32, (chars, name): (Encoding, u32)) -> Result<Result<Vec<u8>, Unread>, End> {
    let name: Key = readable_key(ctx.process(), ctx.env(), api, (chars, name))?;
    let kind = ascii_key(api, b"WAVE", sake_kernel32::resname::Hash::Number)?;
    match sake_kernel32::findres::lookup_neutral(ctx.core(), api, module, (&kind, &name))? {
        Ok(found) => bytes(ctx, found.content(), found.data.size),
        Err(_) => Ok(Err(Unread::Missing)),
    }
}

impl Carry<Winmm> for Wanting {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Winmm>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        let api = keep.api();
        let told = match self {
            Wanting::Busy => {
                advance(ctx)?;
                Told::Busy(ctx.dll().chime.is_some())
            }
            Wanting::Name { at, wide } => match needs::command_text(ctx, api, at.get(), chars(wide))? {
                Ok(name) => Told::Name(name),
                Err(raised) => return Ok(Carried::Later(raised)),
            },
            Wanting::Memory(at) => Told::Bytes(memory(ctx, at.get())?),
            Wanting::Resource { module, name, wide } => {
                let width = if wide { Encoding::Wide } else { Encoding::Ansi };
                Told::Bytes(resource(ctx, api, module, (width, name.get()))?)
            }
            // 登録は無い (上の説明)。
            Wanting::Scheme { .. } => Told::Scheme(None),
            Wanting::Resolve(name) => Told::Path(needs::wave_file(ctx, api, &name)?.0),
            Wanting::Read(read) => {
                return Ok(match read.carry(ctx, keep)? {
                    Carried::Now(read, keep) => Carried::Now(Told::Bytes(read), keep),
                    Carried::Later(reply) => Carried::Later(reply),
                });
            }
            Wanting::Stop => {
                silence(ctx)?;
                Told::Done
            }
            Wanting::Play { clip, looping, wait } => play(ctx, clip, looping, wait)?,
            Wanting::Wait(signal) => {
                let wait = Wait { signals: Signals::One(signal), mode: WaitMode::Any, deadline: Deadline::Never, alertable: false };
                return Ok(match wait.carry(ctx, keep)? {
                    Carried::Now(_, keep) => Carried::Now(Told::Done, keep),
                    Carried::Later(reply) => Carried::Later(reply),
                });
            }
        };
        Ok(Carried::Now(told, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Told, End> {
        match arrived {
            Arrived::Woken(_) => Ok(Told::Done),
            Arrived::Whole(read) => Ok(Told::Bytes(read.map(<[u8]>::to_vec))),
            Arrived::Returned(..) | Arrived::Long(..) => Err(state("PlaySound が頼んでいない手続きの戻り")),
        }
    }
}

/// A 版か W 版の文字の形。
const fn chars(wide: bool) -> Chars {
    if wide { Chars::Wide } else { Chars::Ansi }
}
