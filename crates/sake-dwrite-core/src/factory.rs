//! DWriteCreateFactory の処理 (Windows 実機 guest/dwfactory.golden)。工場の区画と面を決めるのは殻で、[`Wanted`] で頼む。

pub mod layouts;
pub mod makers;
pub mod substitution;
pub mod system;
#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_winapi::args::ValueType;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

/// S_OK。
const S_OK: u32 = 0;
/// DWRITE_FACTORY_TYPE_SHARED。
const SHARED: u32 = 0;
/// DWRITE_FACTORY_TYPE_ISOLATED。
const ISOLATED: u32 = 1;

/// 工場の借りる状態。
pub struct Factories<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 殻への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 知らない種類: 投げて失敗する (`Err` が返る)。
    Unknown,
    /// `iid` に答える工場。共有の種類はプロセスで一つ、独立の種類 (`isolated`) は毎回新しい。
    Factory {
        /// 答える IID。
        iid: [u8; 16],
        /// 独立の種類か。
        isolated: bool,
    },
}

impl Ask for Wanted {
    /// 工場のポインタか、作らない訳の HRESULT。
    type Reply = Result<u32, u32>;
}

/// 工場を頼んだ後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Made {
    /// ポインタの出力先。
    out: WordOut,
}

/// `HRESULT DWriteCreateFactory(DWRITE_FACTORY_TYPE type, REFIID iid, IUnknown **factory)`。
pub struct CreateFactory;

impl Operation for CreateFactory {
    type Args = (ValueType, Va, WordOut);
    type State<'a> = Factories<'a>;
    type Ask = Wanted;
    type Next = Made;

    /// # 契約
    /// - 後: まず出力先を NULL にする。知らない種類は投げる頼み、他は IID を読んで工場を頼む @test(sake::guests dwfactory::the_default_host_matches_windows) @test(sake::guests x64dwbasic::the_default_host_matches_windows)
    fn start(mut state: Factories<'_>, (kind, iid, out): Self::Args) -> Result<Step<Wanted, Made>, Halt> {
        state.guest.write(out.at(), &out.encoded(0))?;
        let wanted = match kind.0 {
            SHARED | ISOLATED => Wanted::Factory { iid: state.guest.read::<16>(iid)?, isolated: kind.0 == ISOLATED },
            _ => Wanted::Unknown,
        };
        Ok(Step::Ask(wanted, Made { out }))
    }

    fn resume(mut state: Factories<'_>, made: Made, reply: Result<u32, u32>) -> Result<Step<Wanted, Made>, Halt> {
        Ok(Step::Done(Answer::new(match reply {
            Ok(address) => {
                state.guest.write(made.out.at(), &made.out.encoded(address))?;
                S_OK
            }
            Err(failure) => failure,
        })))
    }
}
