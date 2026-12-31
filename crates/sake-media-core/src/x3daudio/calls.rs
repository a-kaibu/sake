//! X3DAudioInitialize と X3DAudioCalculate の関数 (cdecl)。ゲストのメモリと呼んだスレッドの CPU の状態を借りて、計算は [`super`]。

use core::convert::Infallible;

use sake_core::end::Broken;
use sake_cpu::Cpu;
use sake_float::Floats;
use sake_winapi::args::{Flags, SingleBits};
use sake_winapi::guest::{Access, Cause, Guest, MemFault, Va};
use sake_winapi::portable::{DspSettingsAt, EmitterAt, ListenerAt};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::Word;

use super::build::Build;
use super::calculate::{Arguments, Setup};
use super::{Memory, Stop, calculate};

#[cfg(test)]
mod tests;

sake_core::cases! {
    /// X3DAudio の、扱わない使い方。
    X3daudioCase {
        HugeAngle = "三角関数の範囲を越える大きさの角 (チャンネルの方位・内側の角・円錐の角)",
        FarPointer = "構造体の番地の欄が 4 GiB より上",
        MaskedOff = "隠していない浮動小数点の例外",
    }
}

/// X3DAudio の関数の借りる状態。
pub struct X3d<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだスレッドの CPU の状態。スレッドの状態が無ければ `None`。
    pub cpu: Option<&'a mut Cpu>,
}

/// 計算に貸すゲストのメモリ。
struct Lent<'a, 'b>(&'a mut Guest<'b>);

impl Memory for Lent<'_, '_> {
    type Fault = Halt;

    fn read<const N: usize>(&mut self, at: u32) -> Result<[u32; N], Halt> {
        self.0.words(Va::new(at))
    }

    fn write(&mut self, at: u32, word: u32) -> Result<(), Halt> {
        self.0.write_words(Va::new(at), &[word])
    }
}

/// X3DAudioInitialize のハンドルの 20 バイトを書く。
fn initialized(mut state: X3d<'_>, build: Build, (mask, speed, handle): (Flags, SingleBits, Va)) -> Result<Answer, Halt> {
    let words = Setup { mask: mask.0, speed: speed.0 }.handle().map(u32::to_le_bytes);
    state.guest.write(handle, words.as_flattened())?;
    Ok(Answer::new(match build {
        Build::X87 => handle.get(),
        Build::Sse2 => 0,
    }))
}

/// X3DAudioCalculate の計算をして、起きた例外の旗をスレッドに残す。
fn calculated(state: X3d<'_>, build: Build, (handle, listener, emitter, flags, settings): (Va, ListenerAt, EmitterAt, Flags, DspSettingsAt)) -> Result<Answer, Halt> {
    let width = settings.width();
    // x64 の DLL は x87 を持たず、SSE の単精度で計算する。
    let build = match width {
        Word::Narrow => build,
        Word::Wide => Build::Sse2,
    };
    let X3d { mut guest, cpu } = state;
    let cpu = cpu.ok_or(Halt::Broken(Broken::State("計算の関数を呼んだスレッドの状態が無い")))?;
    let floats = Floats::of(cpu).ok_or(Halt::Refused(X3daudioCase::MaskedOff.into()))?;
    let asked = Arguments { handle: handle.get(), listener: listener.at().get(), emitter: emitter.at().get(), flags: flags.0, settings: settings.at().get(), width };
    let (done, seen) = calculate(&mut Lent(&mut guest), build, floats, asked);
    seen.settle(cpu);
    match done {
        Ok(()) => Ok(Answer::new(0)),
        Err(Stop::Memory(halt)) => Err(halt),
        Err(Stop::Angle(_)) => Err(Halt::Refused(X3daudioCase::HugeAngle.into())),
        Err(Stop::Outside(addr)) => Err(Halt::Fault(MemFault { addr, access: Access::Write, cause: Cause::NotPresent })),
        Err(Stop::Far) => Err(Halt::Refused(X3daudioCase::FarPointer.into())),
    }
}

/// 作りを型で選ぶ cdecl の関数。何も頼まずに一手で終わる。
macro_rules! x3d {
    ($(#[$doc:meta])* $name:ident, $args:ty, $run:ident) => {
        $(#[$doc])*
        pub struct $name<const SSE2: bool>;

        impl<const SSE2: bool> Operation for $name<SSE2> {
            type Args = $args;
            type State<'a> = X3d<'a>;
            type Ask = Infallible;
            type Next = ();

            fn start(state: X3d<'_>, args: $args) -> Result<Step<Infallible, ()>, Halt> {
                let build = if SSE2 { Build::Sse2 } else { Build::X87 };
                $run(state, build, args).map(Step::Done)
            }

            fn resume(_: X3d<'_>, (): (), reply: Infallible) -> Result<Step<Infallible, ()>, Halt> {
                match reply {}
            }
        }
    };
}

x3d!(
    /// `X3DAudioInitialize(SpeakerChannelMask, SpeedOfSound, Instance)`。`SSE2` が真なら SSE2 の作り。
    ///
    /// # 契約
    /// - 拒む: ハンドルに書けなければ access violation @test(prop_initialize_writes_the_handle)
    /// - 後: ハンドルに五つの語 ([`Setup::handle`]) を書いた。答えは、x87 の作りはハンドルの番地、SSE2 の作りは 0 @test(prop_initialize_writes_the_handle) @test(sake::guests x3dplace::the_default_host_matches_windows)
    Initialize,
    (Flags, SingleBits, Va),
    initialized
);

x3d!(
    /// `X3DAudioCalculate(Instance, pListener, pEmitter, Flags, pDSPSettings)`。`SSE2` が真なら SSE2 の作り。
    ///
    /// # 契約
    /// - 拒む: 隠していない浮動小数点の例外か三角関数の範囲の外の角は扱わない。構造体か並びに触れられなければ access violation @test(prop_calculate_refuses_unmasked_exceptions)
    /// - 後: 距離はいつも、他は頼まれた欄だけを書いた。計算で起きた例外の旗がスレッドに残る @test(sake::guests x3dplace::the_default_host_matches_windows) @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 失敗: 変えうる state — 前の欄を書いた後で止まる
    Calculate,
    (Va, ListenerAt, EmitterAt, Flags, DspSettingsAt),
    calculated
);
