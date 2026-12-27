//! D2D1CreateFactory の処理 (Windows 実機 guest/d2dbasic.golden・d2dfact.golden・d2derriid.golden・d2derrlevel.golden)。
//! 工場の区画を作るのは殻で、[`NewFactory`] で頼む。

#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_winapi::args::ValueType;
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_mem::guest::Va;

use crate::arguments::{Factory, known_factory, succeeds_quietly};
use crate::cases::D2d1Case;
use crate::interfaces::{Class, Wanted, wanted};

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;

/// 工場の借りる状態。
pub struct Factories<'a> {
    /// D2D1CreateFactory が一度でも失敗したか (最初の失敗の後だけ最後のエラーが違う)。
    pub refused: &'a mut bool,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 参照 1 の工場を作り、`iid` に答えるポインタを返す頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewFactory {
    /// 答える IID。
    pub iid: [u8; 16],
}

impl Ask for NewFactory {
    type Reply = u32;
}

/// 工場を作った後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Made {
    /// ポインタの出力先。
    #[save(1)]
    out: WordOut,
    /// 最後のエラー。
    #[save(2)]
    error: WinError,
}

/// 種類 `kind`、度合い `level` の D2D1CreateFactory の後の最後のエラー。`first` はプロセスで最初の失敗か。
///
/// # 契約
/// - 後: [`succeeds_quietly`] なら ERROR_SUCCESS、他は ERROR_FILE_NOT_FOUND @test(sake::guests d2derriid::the_default_host_matches_windows) @test(sake::guests d2derrlevel::the_default_host_matches_windows)
const fn error_after(factory: Factory, first: bool) -> WinError {
    if succeeds_quietly(factory, first) { WinError::SUCCESS } else { WinError::FILE_NOT_FOUND }
}

/// 出力先に NULL を書いて `failure` を返す。以後の最初でない失敗として覚える。
fn refuse(state: &mut Factories<'_>, factory: Factory, out: WordOut, failure: u32) -> Result<Step<NewFactory, Made>, Halt> {
    let first = !*state.refused;
    *state.refused = true;
    state.guest.write(out.at(), &out.encoded(0))?;
    Ok(Step::Done(Answer::fail(error_after(factory, first), failure)))
}

/// `HRESULT D2D1CreateFactory(D2D1_FACTORY_TYPE type, REFIID riid, const D2D1_FACTORY_OPTIONS *options, void **factory)`。
pub struct CreateFactory;

impl Operation for CreateFactory {
    type Args = (ValueType, Va, Va, WordOut);
    type State<'a> = Factories<'a>;
    type Ask = NewFactory;
    type Next = Made;

    /// # 契約
    /// - 拒む: NULL の IID か出力先、測っていない IID なら止まる
    /// - 後: 知らない種類と度合いは E_INVALIDARG、工場の答えない IID は E_NOINTERFACE で、どちらも出力先に NULL を書く。他は工場を頼む @test(sake::guests d2dfact::the_default_host_matches_windows) @test(sake::guests x64d2dbasic::the_default_host_matches_windows)
    fn start(mut state: Factories<'_>, (kind, iid, options, out): Self::Args) -> Result<Step<NewFactory, Made>, Halt> {
        if iid.get() == 0 || out.at().get() == 0 {
            return Err(Halt::Refused(D2d1Case::NullPointer.into()));
        }
        let level = if options.get() == 0 { 0 } else { u32::from_le_bytes(state.guest.read::<4>(options)?) };
        let iid = state.guest.read::<16>(iid)?;
        let factory = Factory { kind: kind.0, level };
        if !known_factory(factory) {
            return refuse(&mut state, factory, out, E_INVALIDARG);
        }
        match wanted(Class::Factory, iid).map_err(|what| Halt::Refused(D2d1Case::from(what).into()))? {
            Wanted::Refused => refuse(&mut state, factory, out, E_NOINTERFACE),
            Wanted::Face(_) => Ok(Step::Ask(NewFactory { iid }, Made { out, error: error_after(factory, false) })),
        }
    }

    fn resume(mut state: Factories<'_>, made: Made, address: u32) -> Result<Step<NewFactory, Made>, Halt> {
        state.guest.write(made.out.at(), &made.out.encoded(address))?;
        Ok(Step::Done(Answer::fail(made.error, S_OK)))
    }
}
