//! 進み方の頼み一つを、ゲストのメモリで行うか、シェルへの頼みにする。

use sake_winapi::encoding::Encoding;
use sake_num::host_len;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::step::{Halt, refuse_fault};

use super::info::lparam;
use super::run::{Block, Handling, Job, Kernel, NAME_ROOM, Reach};
use super::want::{Answer, Disk, First, SEEK, Source, Want};
use super::{File, MmioCase};

/// 頼んだことを行った結果。
pub(super) enum Performed {
    /// 済んだ。
    Done(Answer),
    /// シェルに頼む。
    Reach(Reach),
}

/// 0 で終わるバイト `bytes` の、0 の前まで。
pub(super) fn text(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().copied().take_while(|byte| *byte != 0).collect()
}

/// 名前 `name` の、終わりの 0 を含む中身。`room` の大きさまで 0 で埋める。
pub(super) fn placed(name: &[u8], room: u32) -> Vec<u8> {
    let mut bytes = name.to_vec();
    bytes.push(0);
    if bytes.len() < host_len(room) {
        bytes.resize(host_len(room), 0);
    }
    bytes
}

/// 頼んだこと `want` を、今の状態 `file` で行うか、シェルへの頼みにする。
///
/// # 契約
/// - 拒む: 読めないか書けないゲストの番地は扱わない使い方
/// - 後: 行った答えか頼み。呼び手の手続きは MMIOINFO の写しと知らせと二つの引数で、kernel32 はその関数の引数で呼ぶ @test(prop_a_seek_answers_the_position) @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmiofile::the_default_host_matches_windows)
pub(super) fn perform(state: &mut Handling<'_>, job: &Job, file: &File, want: Want) -> Result<Performed, Halt> {
    let answer = match want {
        Want::Copy { to, from, count } => {
            let len = host_len(count);
            let bytes = match from {
                Source::Guest(at) => refuse_fault(state.guest.read_vec(Va::new(at), len), MmioCase::UnreadableMmioData)?,
                Source::Zero => vec![0; len],
            };
            refuse_fault(state.guest.write(Va::new(to), &bytes), MmioCase::UnwritableBuffer)?;
            Answer::one(0)
        }
        Want::Load { at } => Answer { words: refuse_fault(state.guest.words::<5>(Va::new(at)), MmioCase::UnreadableChunkInfo)?, file: None },
        Want::Store { at, value } => {
            refuse_fault(state.guest.write(Va::new(at), &value.to_le_bytes()), MmioCase::UnwritableChunkInfo)?;
            Answer::one(0)
        }
        Want::Tell { at } => {
            refuse_fault(state.guest.write(Va::new(at), &file.bytes(job.handle, state.word)), MmioCase::UnwritableMmioInfo)?;
            Answer::one(0)
        }
        Want::Allocate { size } => return Ok(Performed::Reach(Reach::Heap(Block::Take(size)))),
        Want::Resize { at, size } => return Ok(Performed::Reach(Reach::Heap(Block::Resize { at, size }))),
        Want::Free { at } => return Ok(Performed::Reach(Reach::Heap(Block::Free(at)))),
        Want::Error(error) => return Ok(Performed::Reach(Reach::Error(error))),
        Want::Search => return Ok(Performed::Reach(Reach::Search(job.name.clone()))),
        Want::Disk(disk) => {
            let (function, args) = kernel_call(&job.name, disk);
            return Ok(Performed::Reach(Reach::Kernel { function, args }));
        }
        Want::Message { procedure, message, first, second } => {
            // 位置と数は LONG なので符号を広げ、番地と旗は広げない。
            let word = state.word;
            let (first, second) = match first {
                First::Passed { first, second } => (Argument::LongPtr(first), Argument::LongPtr(second)),
                First::Value(value) => (lparam(value, message == SEEK, word), lparam(second, true, word)),
                First::Zero => (Argument::Block(vec![0]), lparam(second, true, word)),
                // UTF-16 の名前は、ANSI にした入れ物を渡す (guest/mmiowide.golden)。
                First::Name => {
                    let name = match job.asked.filter(|asked| asked.encoding == Encoding::Ansi) {
                        Some(narrow) => Argument::Value(narrow.name),
                        None => Argument::Block(placed(&job.name, NAME_ROOM)),
                    };
                    (name, lparam(second, true, word))
                }
            };
            let invoke = Invoke { target: procedure, args: vec![Argument::Block(file.bytes(job.handle, word)), Argument::Value(message), first, second] };
            return Ok(Performed::Reach(Reach::Procedure(invoke)));
        }
    };
    Ok(Performed::Done(answer))
}

/// kernel32 に頼むこと `disk` の、関数と引数。`file` は開いているファイルの名前。
///
/// # 契約
/// - 後: その関数の引数。読み書きした数と完全な名前を受ける入れ物は最後の中身 @test(sake::guests mmiofile::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows)
fn kernel_call(file: &[u8], disk: Disk) -> (Kernel, Vec<Argument>) {
    const CREATE_ALWAYS: u32 = 2;
    const OPEN_EXISTING: u32 = 3;
    const ATTRIBUTE_NORMAL: u32 = 0x80;
    let name = || Argument::Block(placed(file, 0));
    let none = Argument::Value(0);
    let count_out = Argument::Block(vec![0; 4]);
    match disk {
        Disk::Open(opening) => {
            let disposition = if opening.create { CREATE_ALWAYS } else { OPEN_EXISTING };
            let args = vec![name(), Argument::Value(opening.access), Argument::Value(opening.share), none.clone(), Argument::Value(disposition), Argument::Value(ATTRIBUTE_NORMAL), none];
            (Kernel::CreateFile, args)
        }
        Disk::Attributes => (Kernel::GetFileAttributes, vec![name()]),
        Disk::Delete => (Kernel::DeleteFile, vec![name()]),
        Disk::FullName => (Kernel::GetFullPathName, vec![name(), Argument::Value(NAME_ROOM), Argument::Block(placed(&[], NAME_ROOM)), none]),
        Disk::Read { handle, to, count } => (Kernel::ReadFile, vec![Argument::Value(handle), Argument::Value(to), Argument::Value(count), count_out, none]),
        Disk::Write { handle, from, count } => {
            let from = match from {
                Source::Guest(at) => Argument::Value(at),
                Source::Zero => Argument::Block(vec![0; host_len(count)]),
            };
            (Kernel::WriteFile, vec![Argument::Value(handle), from, Argument::Value(count), count_out, none])
        }
        Disk::Seek { handle, offset, origin } => (Kernel::SetFilePointer, vec![Argument::Value(handle), Argument::Value(offset), none, Argument::Value(origin)]),
        Disk::Close { handle } => (Kernel::CloseHandle, vec![Argument::Value(handle)]),
    }
}
