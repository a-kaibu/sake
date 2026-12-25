//! コンソールでないハンドルへの答えの種類分け (`refusal`)。Windows 実機との照合は guest/conhandle.c の縦断試験。

use super::{Asked, refusal};
use crate::host::Stream;
use crate::svc::files::FileKey;
use crate::win::cases::Kernel32Case;
use crate::win::error::WinError;
use crate::win::handles::{Object, ThreadRef};

/// 装置の読み書きは 1、ファイルから読むのは 87、他は無いハンドルも 6。他の DLL のものは断る。
#[kani::proof]
#[kani::unwind(4)]
fn console_refusals() {
    let value: u32 = kani::any();
    for asked in [Asked::Screen, Asked::Write, Asked::Read] {
        let device = if asked == Asked::Screen { WinError::INVALID_HANDLE } else { WinError::INVALID_FUNCTION };
        assert_eq!(refusal(Some(Object::Null), asked), Ok(device));
        assert_eq!(refusal(Some(Object::ConsoleOutput(Stream::Out)), asked), Ok(device));
        let file = if asked == Asked::Read { WinError::INVALID_PARAMETER } else { WinError::INVALID_HANDLE };
        assert_eq!(refusal(Some(Object::File(FileKey::proof(value))), asked), Ok(file));
        assert_eq!(refusal(Some(Object::Thread(ThreadRef { id: value, access: value })), asked), Ok(WinError::INVALID_HANDLE));
        assert_eq!(refusal(None, asked), Ok(WinError::INVALID_HANDLE));
        assert_eq!(refusal(Some(Object::Station), asked), Err(Kernel32Case::RegistryKeyHandle));
    }
}
