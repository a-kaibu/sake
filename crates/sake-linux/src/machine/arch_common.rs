//! arch_prctl(2) の、32 ビットと 64 ビットで同じ命令 (Linux の do_arch_prctl_common)。

use crate::errno::Errno;
use crate::mman::Failure;

/// ARCH_GET_CPUID。
const GET_CPUID: u32 = 0x1011;
/// ARCH_SET_CPUID。
const SET_CPUID: u32 = 0x1012;

/// 命令 `code` の答え。
///
/// # 契約
/// - 拒む: 知らない命令は EINVAL、CPUID を失敗させる指示は ENODEV (この CPU はできない)
/// - 後: GET_CPUID の答えは 1 @test(sake-linux::native arch_prctl_matches_linux)
pub(super) fn prctl(code: u32) -> Result<u64, Failure> {
    match code {
        GET_CPUID => Ok(1),
        SET_CPUID => Err(Errno::NoDevice.into()),
        _ => Err(Errno::Invalid.into()),
    }
}
