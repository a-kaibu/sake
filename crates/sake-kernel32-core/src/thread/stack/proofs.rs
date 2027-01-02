//! スタックの予約の大きさの証明。

use sake_winapi::args::Flags;
use super::{Asked, reservation};
use sake_pe::StackSizes;
use sake_winapi::error::WinError;

/// 任意の大きさとフラグで、0x10000 のビットだけが読み方を決め、大きさは変わらないこと。
#[kani::proof]
#[kani::unwind(1)]
fn stack_asked() {
    let size: u32 = kani::any();
    let flags: u32 = kani::any();
    match Asked::of(size, Flags(flags)) {
        Asked::Commit(commit) => assert!(commit == size && (flags >> 16) & 1 == 0),
        Asked::Reserve(reserve) => assert!(reserve == size && (flags >> 16) & 1 == 1),
    }
}

/// 任意のヘッダの大きさと頼まれた大きさで、答えが 64 ビットで求めた大きさと等しく、入らない大きさのエラーが境の通りであること。
#[kani::proof]
#[kani::unwind(1)]
fn stack_reservation() {
    let image = StackSizes { reserve: kani::any(), commit: kani::any() };
    let size: u32 = kani::any();
    let reserving: bool = kani::any();
    let got = reservation(image, if reserving { Asked::Reserve(size) } else { Asked::Commit(size) });

    let header = if image.reserve == 0 { 1 << 20 } else { u64::from(image.reserve) };
    let reserve = if reserving && size != 0 { u64::from(size) } else { header };
    let commit = if !reserving && size != 0 { u64::from(size) } else { u64::from(image.commit) };
    let whole = if commit >= reserve { (commit + 0xF_FFFF) & !0xF_FFFF } else { (reserve + 0xFFFF) & !0xFFFF };
    match got {
        Ok(len) => assert!(u64::from(len.get()) == whole && whole <= 0x7FFE_0000 && whole >= reserve && whole >= commit),
        Err(error) if whole == 0x7FFF_0000 => assert!(error == WinError::INVALID_ADDRESS),
        Err(error) => assert!(error == WinError::INVALID_PARAMETER && whole >= 0x8000_0000),
    }
}
