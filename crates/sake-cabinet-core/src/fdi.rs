//! cabinet の FDI (書庫の展開) の関数の処理と、その状態。
//!
//! Windows 実機 (guest/fdiopen.golden・guest/fdicopy.golden) で測った。どの関数も呼び出し元が引数を捨てる (cdecl)。最後のエラーは変えない。
//! - FDICreate は ERF が NULL なら何も呼ばずに NULL。他は pfnalloc(0x804) の番地を HFDI にする。NULL が返れば ERF を
//!   FDIERROR_ALLOC_FAIL にして NULL。他の関数の NULL と cpuType はここでは確かめない。
//! - FDIIsCabinet は、ファイルの今の位置から pfnread で 36 バイトを一度だけ読む。36 バイト読めないか書庫でなければ FALSE で ERF を
//!   変えない。版が 1.3 でなければ ERF を FDIERROR_UNKNOWN_CABINET_VERSION と版にして FALSE。
//! - FDIDestroy は FDICopy が取った置き場と HFDI を pfnfree で返して TRUE。NULL なら何も呼ばずに FALSE。
//! - NULL の HFDI の FDICopy は何も呼ばずに FALSE (ERF も変えない)。

pub mod cases;
mod copying;
mod handles;
#[cfg(test)]
mod tests;

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Invoke;
use sake_winapi::step::{Halt, Step, refuse_fault};

pub use copying::{Copy, Copying};
pub use handles::{Create, Destroy, Freeing, IsCabinet, Reading};

use crate::copy::Buffers;
use cases::CabinetCase;

/// 一つの HFDI の、ゲストの関数と ERF。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Fdi {
    /// pfnalloc。
    alloc: u32,
    /// pfnfree。
    free: u32,
    /// pfnopen。
    open: u32,
    /// pfnread。
    read: u32,
    /// pfnwrite。
    write: u32,
    /// pfnclose。
    close: u32,
    /// pfnseek。
    seek: u32,
    /// ERF の番地 (NULL でない)。
    erf: u32,
}

/// cabinet の状態。
#[derive(Debug, Default, Save)]
pub struct Cabinets {
    /// 開いた HFDI。
    opened: BTreeMap<u32, Fdi>,
    /// HFDI ごとの、FDICopy が呼び出しをまたいで持つ置き場。
    buffers: BTreeMap<u32, Buffers>,
}

/// 関数の借りる状態。
pub struct Unpacker<'a> {
    /// 開いた HFDI。
    pub cabinets: &'a mut Cabinets,
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
}

/// FDI の関数の一手。
type Unpacked<N> = Result<Step<Invoke, N>, Halt>;

impl Unpacker<'_> {
    /// 開いた HFDI。
    fn fdi(&self, hfdi: u32) -> Result<Fdi, Halt> {
        self.cabinets.opened.get(&hfdi).copied().ok_or(refused(CabinetCase::UnknownHandle))
    }

    /// ゲストの `at` へ `bytes` を書く。書けなければ扱わない使い方。
    fn write(&mut self, at: u32, bytes: &[u8]) -> Result<(), Halt> {
        refuse_fault(self.guest.write(Va::new(at), bytes), CabinetCase::Unwritable)
    }

    /// ERF に (erfOper, erfType, fError) を書く。
    fn report(&mut self, erf: u32, [oper, kind, error]: [u32; 3]) -> Result<(), Halt> {
        let [a, b, c, d] = oper.to_le_bytes();
        let [e, f, g, h] = kind.to_le_bytes();
        let [i, j, k, l] = error.to_le_bytes();
        self.write(erf, &[a, b, c, d, e, f, g, h, i, j, k, l])
    }
}

/// 扱わない使い方で止まる訳。
fn refused(case: CabinetCase) -> Halt {
    Halt::Refused(case.into())
}
