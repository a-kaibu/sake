//! set_thread_area と get_thread_area。

use sake_cpu::Cpu;
use sake_guestmem::region::Region;
use crate::end::Case;
use crate::errno::Errno;
use crate::mman::{Failure, ProcessMemory};
use crate::segments::{RECORD, Reloaded, Segments, UserDesc};

/// set_thread_area(2)。
///
/// # 契約
/// - 拒む: 読めない番地か、選んだ番号を書けない番地なら EFAULT。記述子が正しくないか番号が範囲の外なら EINVAL、空きが無ければ ESRCH。読み直したセグメントが番地の全てを同じに読み書きできなければ扱わない使い方
/// - 後: `at` の user_desc の記述子を書く。番号が -1 なら空きを選んで `at` へ書く @test(thread_areas_match_linux)
/// - 失敗: 変えうる cpu, memory, segments — スタックを伸ばすか番号を書いた後で断り、記述子を書いた後で止まる
#[flux_rs::spec(fn<R>(&mut Cpu, &mut Segments, &mut ProcessMemory<R>, u64) -> Result<u64, Failure>)]
pub(super) fn set_thread_area<R: Region>(cpu: &mut Cpu, segments: &mut Segments, memory: &mut ProcessMemory<'_, R>, at: u64) -> Result<u64, Failure> {
    let mut bytes = [0; RECORD];
    if memory.copy_in(at, &mut bytes)? < RECORD {
        return Err(Errno::BadAddress.into());
    }
    let desc = UserDesc::read(&bytes);
    let entry = segments.choose(desc)?;
    if entry != desc.entry && memory.copy_out(at, &entry.to_le_bytes())? < 4 {
        return Err(Errno::BadAddress.into());
    }
    match segments.write(cpu, entry, desc)? {
        Reloaded::Whole => Ok(0),
        Reloaded::Partial => Err(Failure::Unsupported(Case::PartialSegment)),
    }
}

/// get_thread_area(2)。
///
/// # 契約
/// - 拒む: 番号を読めないか答えを書けない番地なら EFAULT、番号が範囲の外なら EINVAL
/// - 後: `at` の番号の記述子を `at` へ書く @test(thread_areas_match_linux)
/// - 失敗: 変えうる memory — 前の部分を書いた後で断る
#[flux_rs::spec(fn<R>(&Segments, &mut ProcessMemory<R>, u64) -> Result<u64, Failure>)]
pub(super) fn get_thread_area<R: Region>(segments: &Segments, memory: &mut ProcessMemory<'_, R>, at: u64) -> Result<u64, Failure> {
    let mut entry = [0; 4];
    if memory.copy_in(at, &mut entry)? < entry.len() {
        return Err(Errno::BadAddress.into());
    }
    let desc = segments.read(u32::from_le_bytes(entry))?;
    if memory.copy_out(at, &desc.bytes())? < RECORD { Err(Errno::BadAddress.into()) } else { Ok(0) }
}
