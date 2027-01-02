//! STACKFRAME64 の、StackWalk64 が読み書きする欄。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::cases::ImagehlpCase;

/// AddrModeFlat。
const FLAT: u32 = 3;
/// AddrPC・AddrReturn・AddrFrame・AddrStack の位置。
const ADDRESSES: [u32; 4] = [0, 16, 32, 48];
const TABLE_ENTRY: u32 = 80;
const PARAMS: u32 = 88;
const FAR: u32 = 120;
const VIRTUAL: u32 = 124;

/// 一つのフレーム。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StackFrame {
    pub(super) pc: u64,
    pub(super) back: u64,
    pub(super) frame: u64,
    pub(super) stack: u64,
    pub(super) params: [u64; 4],
    /// 前の呼び出しが書いたフレームか (Virtual)。
    pub(super) walked: bool,
}

impl StackFrame {
    /// 番地 `at` の欄を読む。初めの呼び出しの番地は平らでなければ断る。
    pub(super) fn read(guest: &mut Guest<'_>, at: Va) -> Result<Self, Halt> {
        let mut addresses = [0; 4];
        let [walked] = guest.words(at.wrapping_add(VIRTUAL))?;
        for (address, offset) in addresses.iter_mut().zip(ADDRESSES) {
            *address = u64::from_le_bytes(guest.read(at.wrapping_add(offset))?);
            // AddrReturn は呼ぶ側が埋めない。
            let [mode] = guest.words(at.wrapping_add(offset).wrapping_add(12))?;
            if walked == 0 && offset != 16 && mode != FLAT {
                return Err(Halt::Refused(ImagehlpCase::SegmentedAddress.into()));
            }
        }
        let [pc, back, frame, stack] = addresses;
        Ok(Self { pc, back, frame, stack, params: [0; 4], walked: walked != 0 })
    }

    /// 番地 `at` へ書く。FuncTableEntry と Far は 0、Virtual は TRUE。
    pub(super) fn write(&self, guest: &mut Guest<'_>, at: Va) -> Result<(), Halt> {
        for (value, offset) in [self.pc, self.back, self.frame, self.stack].into_iter().zip(ADDRESSES) {
            guest.write(at.wrapping_add(offset), &value.to_le_bytes())?;
            guest.write(at.wrapping_add(offset).wrapping_add(12), &FLAT.to_le_bytes())?;
        }
        guest.write_words(at.wrapping_add(TABLE_ENTRY), &[0, 0])?;
        for (param, offset) in self.params.into_iter().zip(0_u32..) {
            guest.write(at.wrapping_add(PARAMS).wrapping_add(offset.wrapping_mul(8)), &param.to_le_bytes())?;
        }
        guest.write_words(at.wrapping_add(FAR), &[0, 1])
    }
}
