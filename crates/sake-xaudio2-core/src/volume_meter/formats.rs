//! 音量メーターが受ける形式の問い合わせと、登録の性質。答えの列はプロセスのヒープ (CoTaskMemAlloc と同じ) に取る。

use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::portable::PortableArgs;
use sake_winapi::alloc::Allocate;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::format::EXTENSIBLE;
use crate::meter::{Asked, Extended, Other, Support, registration, supports};

use super::{Calls, MeterCase, S_OK, UNSUPPORTED_FORMAT};

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;

/// 番地の WAVEFORMATEX (拡張形式なら後ろの欄も)。
pub(super) fn asked_at(guest: &mut Guest<'_>, at: Va) -> Result<Asked, Halt> {
    let [t0, t1, c0, c1, r0, r1, r2, r3, a0, a1, a2, a3, l0, l1, b0, b1] = guest.read::<16>(at)?;
    let mut asked = Asked {
        tag: u16::from_le_bytes([t0, t1]),
        channels: u16::from_le_bytes([c0, c1]),
        rate: u32::from_le_bytes([r0, r1, r2, r3]),
        average: u32::from_le_bytes([a0, a1, a2, a3]),
        align: u16::from_le_bytes([l0, l1]),
        bits: u16::from_le_bytes([b0, b1]),
        extended: None,
    };
    if asked.tag == EXTENSIBLE {
        let [x0, x1, _, _, m0, m1, m2, m3] = guest.read::<8>(at.wrapping_add(16))?;
        let subtype = guest.read::<16>(at.wrapping_add(24))?;
        asked.extended = Some(Extended { extra: u16::from_le_bytes([x0, x1]), mask: u32::from_le_bytes([m0, m1, m2, m3]), subtype });
    }
    Ok(asked)
}

/// 答えの列を取った後の続き。
#[derive(Clone, Debug, Save)]
pub struct Writing {
    /// 取ったブロックに書くバイト。
    bytes: Vec<u8>,
    /// ブロックの番地を書く先。
    out: u32,
    /// 書き終えた後の答え。
    code: u32,
}

/// `bytes` の大きさのブロックを頼む。
fn hand_out(bytes: Vec<u8>, out: Va, code: u32) -> Result<Step<Allocate, Writing>, Halt> {
    let size = u32::try_from(bytes.len()).map_err(|_| Halt::Broken(sake_core::end::Broken::State("XAudio2 の形式の大きさ")))?;
    Ok(Step::Ask(Allocate(vec![size]), Writing { bytes, out: out.get(), code }))
}

/// 取れたブロックに書いて、番地を出力先に書く。取れなければ E_OUTOFMEMORY。
fn written(mut guest: Guest<'_>, next: &Writing, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Writing>, Halt> {
    let Some(&block) = reply.as_deref().and_then(<[u32]>::first) else { return Ok(Step::Done(Answer::new(E_OUTOFMEMORY))) };
    guest.write(Va::new(block), &next.bytes)?;
    guest.write(Va::new(next.out), &block.to_le_bytes())?;
    Ok(Step::Done(Answer::new(next.code)))
}

/// 答えの列を作る頼み。
pub trait Request {
    /// 引数の組。
    type Args: PortableArgs;

    /// 引数を読み、答えるか、答えの列のブロックを頼む。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn begin(calls: Calls<'_>, args: Self::Args) -> Result<Step<Allocate, Writing>, Halt>;
}

/// 答えの列をブロックに書いて渡すメソッド。
///
/// # 契約
/// - 後: [`Request::begin`] の答えか、取ったブロックに答えの列を書いて番地を出力先に書いた答え。取れなければ E_OUTOFMEMORY @test(prop_registration_is_written_to_a_new_block) @test(prop_formats_are_offered_the_nearest)
pub struct Handing<R>(PhantomData<R>);

impl<R: Request> Operation for Handing<R> {
    type Args = R::Args;
    type State<'a> = Calls<'a>;
    type Ask = Allocate;
    type Next = Writing;

    fn start(calls: Calls<'_>, args: R::Args) -> Result<Step<Allocate, Writing>, Halt> {
        R::begin(calls, args)
    }

    fn resume(calls: Calls<'_>, next: Writing, reply: Option<Vec<u32>>) -> Result<Step<Allocate, Writing>, Halt> {
        written(calls.guest, &next, reply)
    }
}

/// GetRegistrationProperties。
///
/// # 契約
/// - 後: 登録の性質を渡して S_OK @test(prop_registration_is_written_to_a_new_block) @test(sake::guests xaudiometer::the_default_host_matches_windows)
pub struct Registration;

impl Request for Registration {
    type Args = (ComObject, Va);

    fn begin(calls: Calls<'_>, (this, out): (ComObject, Va)) -> Result<Step<Allocate, Writing>, Halt> {
        calls.meters.owner(this.0)?;
        hand_out(registration(), out, S_OK)
    }
}

/// IsInputFormatSupported と IsOutputFormatSupported。
///
/// # 契約
/// - 拒む: Windows で測っていない形式
/// - 後: 受ける形式は S_OK、形でなければ E_INVALIDARG、他は XAPO_E_FORMAT_UNSUPPORTED で、`near` に番地があれば近い形式を渡す @test(prop_formats_are_offered_the_nearest) @test(sake::guests xaudiometer::the_default_host_matches_windows)
pub struct FormatSupport;

impl Request for FormatSupport {
    type Args = (ComObject, Va, Va, Va);

    fn begin(mut calls: Calls<'_>, (this, other, asked, near): (ComObject, Va, Va, Va)) -> Result<Step<Allocate, Writing>, Halt> {
        calls.meters.owner(this.0)?;
        let other = asked_at(&mut calls.guest, other)?;
        let asked = asked_at(&mut calls.guest, asked)?;
        let answer = |code| Ok(Step::Done(Answer::new(code)));
        match supports(asked, Other { channels: other.channels, rate: other.rate }) {
            Support::Supported => answer(S_OK),
            Support::Invalid => answer(E_INVALIDARG),
            Support::Unmeasured => Err(Halt::Refused(MeterCase::MeterFormat.into())),
            Support::Nearest(bytes) if near.get() != 0 => hand_out(bytes, near, UNSUPPORTED_FORMAT),
            Support::Nearest(_) => answer(UNSUPPORTED_FORMAT),
        }
    }
}
