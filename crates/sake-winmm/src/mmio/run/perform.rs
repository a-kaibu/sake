//! 要る操作を一つ行う。

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use super::super::super::Winmm;
use super::super::super::api::{read_words, write_word};
use super::super::super::needs::{self, Entry};
use sake_winmm_core::mmio::File;
use sake_winmm_core::mmio::want::{Answer, Disk, First, Source, Want};
use super::*;

/// 頼んだことを行った結果。
pub(super) enum Performed {
    /// 済んだ。
    Done(Answer),
    /// ゲストの関数の戻りを待つ。
    Calls {
        /// 呼ぶ関数。
        target: u32,
        /// 引数。
        args: Vec<Arg>,
    },
}

/// 0 で終わるバイト `bytes` の、0 の前まで。
///
/// # 契約
/// - 後: 初めの 0 の前のバイト。0 が無ければ全て @test(sake::guests mmiowide::the_default_host_matches_windows)
pub(super) fn text(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().copied().take_while(|byte| *byte != 0).collect()
}

/// 名前 `name` の、終わりの 0 を含む中身。`room` の大きさまで 0 で埋める。
///
/// # 契約
/// - 後: 名前と一つ以上の 0。長さは `room` 以上 @test(sake::guests mmiowide::the_default_host_matches_windows)
pub(super) fn placed(name: &[u8], room: u32) -> Vec<u8> {
    let mut bytes = name.to_vec();
    bytes.push(0);
    if bytes.len() < sake::guest::host_len(room) {
        bytes.resize(sake::guest::host_len(room), 0);
    }
    bytes
}

/// 頼んだこと `want` を、今の状態 `file` で行うか、ゲストの関数の呼び出しにする。
///
/// # 契約
/// - 拒む: 読めないか書けないゲストの番地、放せない入れ物は `Unsupported`。kome の失敗は `End`
/// - 後: 行った答え。呼び手の手続きは MMIOINFO の写しと知らせと二つの引数で、kernel32 はその関数の引数で呼ぶ @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmiofile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &mut Job, &File, Want) -> Result<Performed, End>)]
pub(super) fn perform(ctx: &mut Ctx<'_, '_, Winmm>, job: &mut Job, file: &File, want: Want) -> Result<Performed, End> {
    let api = job.api();
    let answer = match want {
        Want::Copy { to, from, count } => {
            let len = sake::guest::host_len(count);
            let bytes = match from {
                Source::Guest(at) => abi::read_vec(ctx.process(), ctx.env(), Va::new(at), len).or_unsupported(api, WinmmCase::UnreadableMmioData)?,
                Source::Zero => vec![0; len],
            };
            abi::write_bytes(ctx.process(), ctx.env(), Va::new(to), &bytes).or_unsupported(api, WinmmCase::UnwritableBuffer)?;
            Answer::one(0)
        }
        Want::Load { at } => Answer { words: read_words::<5>(ctx.process(), ctx.env(), at)?.ok_or(unsupported(api, WinmmCase::UnreadableChunkInfo))?, file: None },
        Want::Store { at, value } => {
            if !write_word(ctx.process(), ctx.env(), at, value)? {
                return Err(unsupported(api, WinmmCase::UnwritableChunkInfo));
            }
            Answer::one(0)
        }
        Want::Tell { at } => {
            let words = sake::guest::le_bytes(&file.words(job.handle));
            abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &words).or_unsupported(api, WinmmCase::UnwritableMmioInfo)?;
            Answer::one(0)
        }
        Want::Allocate { size } => match ctx.heap_alloc(size)? {
            Some(block) => Answer::one(block),
            None => Answer::one(0),
        },
        Want::Resize { at, size } => match ctx.heap_resize(sake::win::geom::Span { start: at, len: size })? {
            Some(block) => Answer::one(block),
            None => Answer::one(0),
        },
        Want::Free { at } => {
            if !ctx.heap_free(at) {
                return Err(unsupported(api, sake_winmm_core::mmio::MmioCase::MmioBufferUnavailable));
            }
            Answer::one(0)
        }
        Want::Error(error) => {
            ctx.set_last_error(error)?;
            Answer::one(0)
        }
        Want::Search => match needs::find_file(ctx, api, &job.name)? {
            Ok(found) => {
                job.name = found;
                Answer::one(1)
            }
            Err(error) => {
                ctx.set_last_error(error)?;
                Answer::one(0)
            }
        },
        Want::Disk(disk) => {
            let (name, args) = kernel_call(&job.name, disk);
            return Ok(Performed::Calls { target: needs::entry(ctx, Entry::Kernel(name))?, args });
        }
        Want::Message { procedure, message, first, second } => {
            let first = match first {
                First::Value(value) => Arg::Value(value),
                First::Zero => Arg::Block(vec![0]),
                // UTF-16 の名前は、ANSI にした入れ物を渡す (guest/mmiowide.golden)。
                First::Name => match job.asked.filter(|asked| !asked.wide) {
                    Some(narrow) => Arg::Value(narrow.name),
                    None => Arg::Block(placed(&job.name, NAME_ROOM)),
                },
            };
            let info = Arg::Block(sake::guest::le_bytes(&file.words(job.handle)));
            return Ok(Performed::Calls { target: procedure, args: vec![info, Arg::Value(message), first, Arg::Value(second)] });
        }
    };
    Ok(Performed::Done(answer))
}

/// kernel32 に頼むこと `disk` の、関数の名前と引数。`file` は開いているファイルの名前。
///
/// # 契約
/// - 後: その関数の引数。読み書きした数と完全な名前を受ける入れ物は最後の中身 @test(sake::guests mmiofile::the_default_host_matches_windows) @test(sake::guests mmioname::the_default_host_matches_windows)
pub(super) fn kernel_call(file: &[u8], disk: Disk) -> (&'static str, Vec<Arg>) {
    const CREATE_ALWAYS: u32 = 2;
    const OPEN_EXISTING: u32 = 3;
    const ATTRIBUTE_NORMAL: u32 = 0x80;
    let name = || Arg::Block(placed(file, 0));
    let none = Arg::Value(0);
    let count_out = Arg::Block(vec![0; 4]);
    match disk {
        Disk::Open(opening) => {
            let disposition = if opening.create { CREATE_ALWAYS } else { OPEN_EXISTING };
            let args = vec![name(), Arg::Value(opening.access), Arg::Value(opening.share), none.clone(), Arg::Value(disposition), Arg::Value(ATTRIBUTE_NORMAL), none];
            ("CreateFileA", args)
        }
        Disk::Attributes => ("GetFileAttributesA", vec![name()]),
        Disk::Delete => ("DeleteFileA", vec![name()]),
        Disk::FullName => ("GetFullPathNameA", vec![name(), Arg::Value(NAME_ROOM), Arg::Block(placed(&[], NAME_ROOM)), none]),
        Disk::Read { handle, to, count } => ("ReadFile", vec![Arg::Value(handle), Arg::Value(to), Arg::Value(count), count_out, none]),
        Disk::Write { handle, from, count } => {
            let from = match from {
                Source::Guest(at) => Arg::Value(at),
                Source::Zero => Arg::Block(vec![0; sake::guest::host_len(count)]),
            };
            ("WriteFile", vec![Arg::Value(handle), from, Arg::Value(count), count_out, none])
        }
        Disk::Seek { handle, offset, origin } => ("SetFilePointer", vec![Arg::Value(handle), Arg::Value(offset), none, Arg::Value(origin)]),
        Disk::Close { handle } => ("CloseHandle", vec![Arg::Value(handle)]),
    }
}
