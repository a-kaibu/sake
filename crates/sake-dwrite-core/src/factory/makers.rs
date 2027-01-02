//! IDWriteFactory の、描画の設定と数字の置き換えを作る方法。オブジェクトと、投げて失敗するときの準備は [`Wanted`] で殻に頼む。

#[cfg(test)]
pub(crate) mod tests;

use crate::analysis::numbers::rules::Digits;
use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::args::{ComObject, EnumNumber, Hmonitor, SingleBits};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::portable::{PortableArgs, WordOut};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::DwriteCase;
use crate::first::Work;
use crate::locales::names::Found;
use crate::real;
use crate::rendering::{MACHINE, Modes, Params};

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 無効な HMONITOR の失敗 (HRESULT_FROM_WIN32(ERROR_INVALID_MONITOR_HANDLE))。
const BAD_MONITOR: u32 = 0x8007_05B5;

/// オブジェクトの表と、NLS の覚えた名前。
pub trait Table {
    /// ポインタ `this` が工場か。
    fn is_factory(&self, this: ComObject) -> bool;
    /// 名前を NLS に尋ねる。
    fn find_name(&mut self, name: &[u16]) -> Found;
}

/// 方法が借りるもの。
pub struct Makers<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Table,
    /// 画面の HMONITOR。
    pub primary: u32,
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
}

/// 殻への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// この仕事の準備をして、新しい描画の設定を作る。
    Params(Work, Params),
    /// 新しい数字の置き換えを作る。
    Substitution(Digits),
    /// 新しい文字の分析を作る。
    Analyzer,
    /// 代わりの書体を渡す準備をして、工場の参照を一つ持つ新しい代わりの書体の決まりを作る。
    Fallback(ComObject),
    /// 工場の GDI との行き来。生きていれば参照を足し、無ければ工場の参照を一つ持つものを作る。
    Interop(ComObject),
    /// 最後のエラーを (あれば) 変えてから、投げる仕組みの準備をする。
    Thrown(Option<WinError>),
}

impl Ask for Wanted {
    /// 作ったオブジェクトのポインタ (準備だけの頼みは 0)。
    type Reply = u32;
}

/// 頼みが済んだ後。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Made {
    /// ポインタを `out` へ書いて S_OK。最後のエラーを (あれば) 変える。
    Written(WordOut, Option<WinError>),
    /// この値を返す。
    Answered(u32),
}

/// 頼みが済んだ後の続き。
pub(super) fn resumed(mut makers: Makers<'_>, made: Made, address: u32) -> Result<Step<Wanted, Made>, Halt> {
    Ok(Step::Done(match made {
        Made::Written(out, error) => {
            makers.guest.write(out.at(), &out.encoded(address))?;
            Answer { error, ..Answer::new(S_OK) }
        }
        Made::Answered(value) => Answer::new(value),
    }))
}

/// `this` が工場であることを確かめ、出力先を NULL にする。
pub(super) fn begun(makers: &mut Makers<'_>, this: ComObject, out: WordOut) -> Result<(), Halt> {
    if !makers.table.is_factory(this) {
        return Err(Halt::Refused(DwriteCase::NotObject.into()));
    }
    makers.guest.write(out.at(), &out.encoded(0))
}

pub(super) const fn done(value: u32) -> Step<Wanted, Made> {
    Step::Done(Answer::new(value))
}

const fn params(work: Work, params: Params, out: WordOut) -> Step<Wanted, Made> {
    Step::Ask(Wanted::Params(work, params), Made::Written(out, None))
}

pub(super) const fn thrown(error: Option<WinError>, value: u32) -> Step<Wanted, Made> {
    Step::Ask(Wanted::Thrown(error), Made::Answered(value))
}

/// `Operation` の形の方法を一つ。
macro_rules! operation {
    ($(#[$doc:meta])* $name:ident($args:ty) = $start:ident) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Makers<'a>;
            type Ask = Wanted;
            type Next = Made;

            fn start(makers: Makers<'_>, args: $args) -> Result<Step<Wanted, Made>, Halt> {
                $start(makers, args)
            }

            fn resume(makers: Makers<'_>, made: Made, address: u32) -> Result<Step<Wanted, Made>, Halt> {
                resumed(makers, made, address)
            }
        }
    };
}
pub(super) use operation;

operation! {
    /// IDWriteFactory::CreateRenderingParams。
    ///
    /// 後: 機械の既定の値の描画の設定。描画の設定を初めて作るなら最後のエラーは 0。
    CreateRenderingParams((ComObject, WordOut)) = rendering
}

/// # 契約
/// - 後: 既定の値の描画の設定を頼む @test(tests::the_machine_values_are_wanted) @test(sake::guests dwparams::the_default_host_matches_windows)
fn rendering(mut makers: Makers<'_>, (this, out): (ComObject, WordOut)) -> Result<Step<Wanted, Made>, Halt> {
    begun(&mut makers, this, out)?;
    Ok(params(Work::Params, MACHINE, out))
}

operation! {
    /// IDWriteFactory::CreateMonitorRenderingParams。
    ///
    /// 後: 画面の HMONITOR か NULL なら、機械の既定の値の描画の設定。画面のものを初めて作るなら最後のエラーは 0。他のハンドルは投げて失敗し、
    /// HRESULT_FROM_WIN32(ERROR_INVALID_MONITOR_HANDLE) で、最後のエラーもその番号 (プロセスで初めて投げるなら 0)。
    CreateMonitorRenderingParams((ComObject, Hmonitor, WordOut)) = monitor
}

/// # 契約
/// - 後: 画面と NULL は既定の値、他は投げる頼み @test(tests::the_machine_values_are_wanted) @test(sake::guests dwparams::the_default_host_matches_windows) @test(sake::guests dwfirst::the_default_host_matches_windows)
fn monitor(mut makers: Makers<'_>, (this, monitor, out): (ComObject, Hmonitor, WordOut)) -> Result<Step<Wanted, Made>, Halt> {
    begun(&mut makers, this, out)?;
    Ok(if monitor.0 == 0 {
        params(Work::Params, MACHINE, out)
    } else if monitor.0 == makers.primary {
        params(Work::Monitor, MACHINE, out)
    } else {
        thrown(Some(WinError::INVALID_MONITOR_HANDLE), BAD_MONITOR)
    })
}

/// 版ごとの、渡された値の並べ方。
pub trait Custom {
    /// 引数の組。
    type Args: PortableArgs;

    /// 工場、出力先、値の組と、描画の方法の並び。
    fn given(args: Self::Args) -> (ComObject, WordOut, Params, Modes);
}

/// IDWriteFactory から IDWriteFactory3 の CreateCustomRenderingParams。
///
/// 後: 受けない値の組 ([`Params::accepted`]) は出力先を NULL にして E_INVALIDARG で、最後のエラーは変えない。他は渡された値の描画の設定。
pub struct CreateCustom<V>(PhantomData<V>);

impl<V: Custom> Operation for CreateCustom<V> {
    type Args = V::Args;
    type State<'a> = Makers<'a>;
    type Ask = Wanted;
    type Next = Made;

    /// # 契約
    /// - 後: 受ける値なら描画の設定を頼む @test(tests::the_given_values_are_wanted) @test(sake::guests dwparams::the_default_host_matches_windows)
    fn start(mut makers: Makers<'_>, args: V::Args) -> Result<Step<Wanted, Made>, Halt> {
        let (this, out, given, modes) = V::given(args);
        begun(&mut makers, this, out)?;
        Ok(if given.accepted(modes) { params(Work::Params, given, out) } else { done(E_INVALIDARG) })
    }

    fn resume(makers: Makers<'_>, made: Made, address: u32) -> Result<Step<Wanted, Made>, Halt> {
        resumed(makers, made, address)
    }
}

/// IDWriteFactory の版: 灰色のコントラストが 1、合わせ方が既定 (0)。
pub struct First;

impl Custom for First {
    type Args = (ComObject, SingleBits, SingleBits, SingleBits, EnumNumber, EnumNumber, WordOut);

    fn given((this, gamma, contrast, level, geometry, mode, out): Self::Args) -> (ComObject, WordOut, Params, Modes) {
        (this, out, Params { gamma: gamma.0, contrast: contrast.0, gray: real::ONE, level: level.0, geometry: geometry.0, mode: mode.0, fit: 0 }, Modes::Old)
    }
}

/// IDWriteFactory1 の版: 合わせ方が既定 (0)。
pub struct Gray;

impl Custom for Gray {
    type Args = (ComObject, SingleBits, SingleBits, SingleBits, SingleBits, EnumNumber, EnumNumber, WordOut);

    fn given((this, gamma, contrast, gray, level, geometry, mode, out): Self::Args) -> (ComObject, WordOut, Params, Modes) {
        (this, out, Params { gamma: gamma.0, contrast: contrast.0, gray: gray.0, level: level.0, geometry: geometry.0, mode: mode.0, fit: 0 }, Modes::Old)
    }
}

/// IDWriteFactory2 と 3 の、全ての値を受ける引数。
type Fitted = (ComObject, SingleBits, SingleBits, SingleBits, SingleBits, EnumNumber, EnumNumber, EnumNumber, WordOut);

const fn fitted((this, gamma, contrast, gray, level, geometry, mode, fit, out): Fitted, modes: Modes) -> (ComObject, WordOut, Params, Modes) {
    (this, out, Params { gamma: gamma.0, contrast: contrast.0, gray: gray.0, level: level.0, geometry: geometry.0, mode: mode.0, fit: fit.0 }, modes)
}

/// IDWriteFactory2 の版: 描画の方法は古い並び。
pub struct Grid;

impl Custom for Grid {
    type Args = Fitted;

    fn given(args: Self::Args) -> (ComObject, WordOut, Params, Modes) {
        fitted(args, Modes::Old)
    }
}

/// IDWriteFactory3 の版: 描画の方法は新しい並び (0 から 7)。
pub struct Downsampled;

impl Custom for Downsampled {
    type Args = Fitted;

    fn given(args: Self::Args) -> (ComObject, WordOut, Params, Modes) {
        fitted(args, Modes::New)
    }
}

operation! {
    /// IDWriteFactory2::GetSystemFontFallback。
    ///
    /// 後: 工場の参照を一つ持つ、呼ぶたびに新しいオブジェクトを書いて S_OK。プロセスで初めてなら最後のエラーは 0。
    GetSystemFontFallback((ComObject, WordOut)) = system_fallback
}

/// # 契約
/// - 後: 工場の代わりの書体の決まりを頼む @test(tests::the_fallback_is_wanted_of_a_factory) @test(sake::guests dwfall::the_default_host_matches_windows)
fn system_fallback(mut makers: Makers<'_>, (this, out): (ComObject, WordOut)) -> Result<Step<Wanted, Made>, Halt> {
    begun(&mut makers, this, out)?;
    Ok(Step::Ask(Wanted::Fallback(this), Made::Written(out, None)))
}

operation! {
    /// IDWriteFactory::CreateTextAnalyzer。
    ///
    /// 後: 工場の参照を持たない、呼ぶたびに新しいオブジェクトを書いて S_OK。
    CreateTextAnalyzer((ComObject, WordOut)) = text_analyzer
}

/// # 契約
/// - 後: 文字の分析を頼む @test(tests::the_analyzer_is_wanted_of_a_factory) @test(sake::guests dwlbr::the_default_host_matches_windows)
fn text_analyzer(mut makers: Makers<'_>, (this, out): (ComObject, WordOut)) -> Result<Step<Wanted, Made>, Halt> {
    begun(&mut makers, this, out)?;
    Ok(Step::Ask(Wanted::Analyzer, Made::Written(out, None)))
}

operation! {
    /// IDWriteFactory::GetGdiInterop。
    ///
    /// 後: 工場ごとに一つの GDI との行き来を、参照を一つ足して書いて S_OK。
    GetGdiInterop((ComObject, WordOut)) = gdi_interop
}

/// # 契約
/// - 後: 工場の GDI との行き来を頼む @test(tests::the_interop_is_wanted_of_a_factory) @test(sake::guests dwgdi::the_default_host_matches_windows)
fn gdi_interop(mut makers: Makers<'_>, (this, out): (ComObject, WordOut)) -> Result<Step<Wanted, Made>, Halt> {
    begun(&mut makers, this, out)?;
    Ok(Step::Ask(Wanted::Interop(this), Made::Written(out, None)))
}
