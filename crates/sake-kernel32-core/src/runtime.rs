//! C のランタイム (guest/crt/) が、扱わない使い方で実行を止める関数。

pub mod cases;
mod known;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_mem::guest::Va;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::thread::leaving::{Departure, Leave, Turn, away};
use cases::CrtCase;
use known::KNOWN;

/// 扱わない使い方の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Known {
    /// 止まる関数。
    api: &'static str,
    /// 使い方。
    case: CrtCase,
}

/// 組の文字の長さの上限。
const LIMIT: usize = 256;

/// 読み取ったバイト列の組。
fn known(api: &[u8], case: &[u8]) -> Option<&'static Known> {
    KNOWN.iter().find(|known| known.api.as_bytes() == api && known.case.text().as_bytes() == case)
}

/// `CrtUnsupported(関数, 使い方)`: C のランタイムが渡した関数と使い方の組を読み、その関数の扱わない使い方として実行を終える。
///
/// # 契約
/// - 拒む: 渡された組の使い方。読めない文字列と知らない組は内部の障害
/// - 後: 戻らない @test(only_a_known_pair_stops_as_unsupported)
pub struct CrtUnsupported;

impl Leave for CrtUnsupported {
    type Args = (Va, Va);
    type State<'a> = Guest<'a>;

    fn leave(mut guest: Guest<'_>, (api, case): (Va, Va)) -> Result<Turn, Halt> {
        let (Ok(Some(api)), Ok(Some(case))) = (guest.c_string(api, LIMIT), guest.c_string(case, LIMIT)) else {
            return Err(Halt::Broken(Broken::State("C のランタイムの扱わない使い方を読めない")));
        };
        let &Known { api, case } = known(&api, &case).ok_or(Halt::Broken(Broken::State("C のランタイムの知らない扱わない使い方")))?;
        Ok(away(Departure::Stop { api, case: case.into() }))
    }
}
