//! x86-64 の arch_prctl と、FS・GS の基底。

use sake_guestmem::region::Region;
use sake_cpu::segmented::SegReg;
use sake_x64::Cpu;

use crate::errno::Errno;
use crate::mman::{Failure, ProcessMemory};

/// ARCH_SET_GS。
const SET_GS: u32 = 0x1001;
/// ARCH_SET_FS。
const SET_FS: u32 = 0x1002;
/// ARCH_GET_FS。
const GET_FS: u32 = 0x1003;
/// ARCH_GET_GS。
const GET_GS: u32 = 0x1004;
/// ARCH_GET_CPUID。
const GET_CPUID: u32 = 0x1011;
/// ARCH_SET_CPUID。
const SET_CPUID: u32 = 0x1012;
/// 利用者の番地の終わり (TASK_SIZE_MAX)。
const TASK_END: u64 = 0x7FFF_FFFF_F000;

/// 基底にする番地 `value`。
///
/// # 契約
/// - 拒む: 利用者の番地の終わり以上なら EPERM
/// - 後: `value` @test(sake-linux::native x86_64_programs_match_linux)
pub(super) fn base(value: u64) -> Result<u64, Failure> {
    if value >= TASK_END { Err(Errno::NotPermitted.into()) } else { Ok(value) }
}

/// arch_prctl(2) の命令 `code`。`at` は基底にする番地か、答えを書く番地。
///
/// # 契約
/// - 拒む: 知らない命令は EINVAL、基底にできない番地は EPERM、書けない番地は EFAULT、CPUID を失敗させる指示は ENODEV (この CPU はできない)
/// - 後: 基底を替えるか、基底を書いて 0。GET_CPUID の答えは 1 @test(sake-linux::native x86_64_programs_match_linux)
/// - 失敗: 変えうる memory — 前の部分を書いた後で断る
pub(super) fn prctl<R: Region>(cpu: &mut Cpu, memory: &mut ProcessMemory<'_, R>, code: u32, at: u64) -> Result<u64, Failure> {
    let held = match code {
        SET_FS => {
            cpu.set_segment_base(SegReg::Fs, base(at)?);
            return Ok(0);
        }
        SET_GS => {
            cpu.set_segment_base(SegReg::Gs, base(at)?);
            return Ok(0);
        }
        GET_FS => cpu.fs_base,
        GET_GS => cpu.gs_base,
        GET_CPUID => return Ok(1),
        SET_CPUID => return Err(Errno::NoDevice.into()),
        _ => return Err(Errno::Invalid.into()),
    };
    let bytes = held.to_le_bytes();
    if memory.copy_out(at, &bytes)? < bytes.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
}
