//! `LoadIconWithScaleDown(モジュール, 名前, 幅, 高さ, 受け取り先)` (comctl32 6、序数 381)。
//!
//! Windows 実機 (guest/iconscale.golden) で測った決まり: 成功は `S_OK` で最後のエラーは 0。無い組は 0x80070715 と
//! `ERROR_RESOURCE_TYPE_NOT_FOUND` で、受け取り先は NULL。

use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{Extent, Hinstance};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{HandleOut, Portable as _};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::Word;

use crate::cases::Comctl32Case;

#[cfg(test)]
mod tests;

/// `S_OK`。
const S_OK: u32 = 0;
/// 無い資源の HRESULT (`HRESULT_FROM_WIN32(ERROR_RESOURCE_TYPE_NOT_FOUND)`)。
const NOT_FOUND: u32 = 0x8007_0715;

/// user32 にアイコンの資源を大きさ `size` で読ませる頼み。答えは新しいアイコン (資源が無ければ `None`)。
#[derive(Debug, PartialEq, Eq)]
pub struct LoadScaled {
    /// モジュール。
    pub module: Hinstance,
    /// 資源の名前。
    pub name: Va,
    /// 大きさ。
    pub size: Size<u32>,
}

impl Ask for LoadScaled {
    type Reply = Option<u32>;
}

/// 受け取り先 (続きに書ける形)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Receiving {
    at: u32,
    wide: bool,
}

/// `LoadIconWithScaleDown`。受け取り先に新しいアイコンを書いて `S_OK` (最後のエラーは 0)。無い組は NULL を書いて [`NOT_FOUND`]。
/// 負の大きさは扱わない。
pub struct LoadIconWithScaleDown;

impl Operation for LoadIconWithScaleDown {
    type Args = (Hinstance, Va, Extent, Extent, HandleOut);
    type State<'a> = Guest<'a>;
    type Ask = LoadScaled;
    type Next = Receiving;

    fn start(_: Guest<'_>, (module, name, width, height, out): Self::Args) -> Result<Step<LoadScaled, Receiving>, Halt> {
        let (Ok(width), Ok(height)) = (u32::try_from(width.0), u32::try_from(height.0)) else {
            return Err(Halt::Refused(Comctl32Case::IconSide.into()));
        };
        let receiving = Receiving { at: out.at().get(), wide: !out.is_narrow() };
        Ok(Step::Ask(LoadScaled { module, name, size: Size { width, height } }, receiving))
    }

    fn resume(mut guest: Guest<'_>, Receiving { at, wide }: Receiving, loaded: Option<u32>) -> Result<Step<LoadScaled, Receiving>, Halt> {
        let width = if wide { Word::Wide } else { Word::Narrow };
        let out = HandleOut::from_slot(u64::from(at), width).map_err(|_| Halt::Broken(sake_core::end::Broken::State("受け取り先の番地が幅に収まらない")))?;
        guest.write(out.at(), &out.encoded(loaded.absent(Absent::NotFound, 0)))?;
        Ok(Step::Done(match loaded {
            Some(_) => Answer::fail(WinError::SUCCESS, S_OK),
            None => Answer::fail(WinError::RESOURCE_TYPE_NOT_FOUND, NOT_FOUND),
        }))
    }
}
