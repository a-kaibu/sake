//! 開いたファイルを読み書き・移動し、塊を扱う mmio の関数の行。一つの関数は [`Row`] で呼び出しを決め、[`Running`] が進める。

use core::marker::PhantomData;

use sake_winapi::args::{DataLength, Flags, MessageNumber, MmioHandle, Offset, Param, SeekOrigin};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer as Done, Halt, Operation, Step, refuse_fault};

use super::run::{self, Before, Handling, Job, Next, Reach, Reached, refused};
use super::table::Hmmio;
use super::want::{Call, DONE, FAILED};
use super::{File, FLAGS_AT, INFO_WORDS, MmioCase};
use crate::riff::{Chunk, Find};

#[cfg(test)]
mod tests;

/// NULL の HMMIO の mmioDescend の答え (Windows 実機 guest/mmiomem.golden の null.descend)。
const DESCEND_INVALID_HANDLE: u32 = 0x102;
/// NULL の HMMIO の mmioCreateChunk と mmioAscend の答え (guest/mmiowrite.golden の zero.create・zero.ascend)。
const CHUNK_INVALID_HANDLE: u32 = 0x107;

/// 関数の呼び出し。
pub struct Request {
    /// HMMIO。
    pub handle: Hmmio,
    /// 開いていない番号の答え。
    pub absent: u32,
    /// 関数。
    pub call: Call,
}

/// 一つの関数の、引数から呼び出しを決める方法。
pub trait Row {
    /// 引数。
    type Args: sake_winapi::portable::PortableArgs;

    /// 引数を調べて、呼び出しを決める。
    ///
    /// # 契約
    /// - 拒む: 扱わない引数
    /// - 後: 呼び出し @test(prop_rows_ask_for_their_call) @test(sake::guests mmiostep::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 扱わない使い方か、読めない番地。
    fn request(state: &mut Handling<'_>, args: Self::Args) -> Result<Request, Halt>;
}

/// [`Row`] `R` の関数。
pub struct Running<R>(PhantomData<R>);

/// 呼び出し `request` を始める。
fn begin(state: &mut Handling<'_>, Request { handle, absent, call }: Request) -> Next {
    let first = state.mmio.first_use();
    let Some(opened) = state.mmio.opened(handle).map_err(refused)? else {
        let error = if first { Some(WinError::SUCCESS) } else { None };
        return Ok(Step::Done(Done { error, ..Done::new(absent) }));
    };
    let errors = if first { vec![WinError::SUCCESS] } else { Vec::new() };
    run::advance(state, Job::on(handle.0, call, opened, Before { errors, gate: None }))
}

impl<R: Row> Operation for Running<R> {
    type Args = R::Args;
    type State<'a> = Handling<'a>;
    type Ask = Reach;
    type Next = Job;

    fn start(mut state: Handling<'_>, args: R::Args) -> Next {
        let request = R::request(&mut state, args)?;
        begin(&mut state, request)
    }

    fn resume(mut state: Handling<'_>, job: Job, reached: Reached) -> Next {
        run::resume(&mut state, job, reached)
    }
}

/// MMCKINFO を読む。
fn chunk(guest: &mut Guest<'_>, at: Va) -> Result<Chunk, Halt> {
    Ok(Chunk::from(refuse_fault(guest.words::<5>(at), MmioCase::UnreadableChunkInfo)?))
}

/// MMIOINFO を読む。
fn info_at(guest: &mut Guest<'_>, at: Va) -> Result<File, Halt> {
    Ok(File::from_words(refuse_fault(guest.words::<INFO_WORDS>(at), MmioCase::UnreadableMmioInfo)?))
}

/// 旗 `flags` が `measured` の中だけなら値。
fn measured(flags: Flags, measured: u32) -> Result<u32, Halt> {
    if flags.0 & !measured == 0 { Ok(flags.0) } else { Err(refused(MmioCase::OtherMmioFlags)) }
}

/// mmioClose。
///
/// # 契約
/// - 拒む: 0・MMIO_FHOPEN 以外の旗
/// - 後: 書き出して閉じ、0。NULL と閉じた番号は 5 @test(prop_rows_ask_for_their_call) @test(sake::guests mmiofile::the_default_host_matches_windows)
pub struct Close;

impl Row for Close {
    type Args = (MmioHandle, Flags);

    fn request(_: &mut Handling<'_>, (handle, flags): Self::Args) -> Result<Request, Halt> {
        const MMIO_FHOPEN: u32 = 0x10;
        Ok(Request { handle: Hmmio(handle.0), absent: super::calls::INVALID_HANDLE, call: Call::Close { flags: measured(flags, MMIO_FHOPEN)? } })
    }
}

/// mmioRead。
///
/// # 契約
/// - 後: 読んだ数。NULL と閉じた番号は -1 @test(prop_rows_ask_for_their_call) @test(sake::guests mmiostep::the_default_host_matches_windows)
pub struct Read;

impl Row for Read {
    type Args = (MmioHandle, Va, DataLength);

    fn request(_: &mut Handling<'_>, (handle, to, count): Self::Args) -> Result<Request, Halt> {
        Ok(Request { handle: Hmmio(handle.0), absent: FAILED, call: Call::Read { to: to.get(), count: count.0 } })
    }
}

/// mmioWrite。
///
/// # 契約
/// - 後: 書いた数。NULL と閉じた番号は -1 @test(prop_rows_ask_for_their_call) @test(sake::guests mmiowrite::the_default_host_matches_windows)
pub struct Write;

impl Row for Write {
    type Args = (MmioHandle, Va, DataLength);

    fn request(_: &mut Handling<'_>, (handle, from, count): Self::Args) -> Result<Request, Halt> {
        Ok(Request { handle: Hmmio(handle.0), absent: FAILED, call: Call::Write { from: from.get(), count: count.0 } })
    }
}

/// mmioSeek。
///
/// # 契約
/// - 後: 新しい位置。NULL と閉じた番号は -1 @test(prop_rows_ask_for_their_call) @test(sake::guests mmiostep::the_default_host_matches_windows)
pub struct Seek;

impl Row for Seek {
    type Args = (MmioHandle, Offset, SeekOrigin);

    fn request(_: &mut Handling<'_>, (handle, offset, origin): Self::Args) -> Result<Request, Halt> {
        Ok(Request { handle: Hmmio(handle.0), absent: FAILED, call: Call::Seek { offset: offset.0, origin: origin.0 } })
    }
}

/// mmioSetBuffer。
///
/// # 契約
/// - 後: 入れ物を替えて 0 (旗は見ない)。NULL と閉じた番号は 5 @test(prop_rows_ask_for_their_call) @test(sake::guests mmiowrite::the_default_host_matches_windows)
pub struct SetBuffer;

impl Row for SetBuffer {
    type Args = (MmioHandle, Va, DataLength, Flags);

    fn request(_: &mut Handling<'_>, (handle, buffer, size, _): Self::Args) -> Result<Request, Halt> {
        Ok(Request { handle: Hmmio(handle.0), absent: super::calls::INVALID_HANDLE, call: Call::SetBuffer { buffer: buffer.get(), size: size.0 } })
    }
}

/// mmioFlush。
///
/// # 契約
/// - 拒む: 0・MMIO_EMPTYBUF 以外の旗
/// - 後: 書き出して 0 か 0x106。NULL と閉じた番号は 5 @test(prop_rows_ask_for_their_call) @test(sake::guests mmiofail::the_default_host_matches_windows)
pub struct Flush;

impl Row for Flush {
    type Args = (MmioHandle, Flags);

    fn request(_: &mut Handling<'_>, (handle, flags): Self::Args) -> Result<Request, Halt> {
        const MMIO_EMPTYBUF: u32 = 0x10;
        Ok(Request { handle: Hmmio(handle.0), absent: super::calls::INVALID_HANDLE, call: Call::Flush { flags: measured(flags, MMIO_EMPTYBUF)? } })
    }
}

/// mmioAdvance。
///
/// # 契約
/// - 拒む: 読み書きの指定 (下の 2 ビット) 以外の旗、読めない MMIOINFO
/// - 後: 入れ物を先へ進めて 0 か mmio のエラー。NULL と閉じた番号は 5 @test(prop_rows_ask_for_their_call) @test(sake::guests mmiostep::the_default_host_matches_windows)
pub struct Advance;

impl Row for Advance {
    type Args = (MmioHandle, Va, Flags);

    fn request(state: &mut Handling<'_>, (handle, info, flags): Self::Args) -> Result<Request, Halt> {
        /// 読み書きの指定の欄 (MMIO_READ・MMIO_WRITE・MMIO_READWRITE と 3)。
        const MMIO_RWMODE: u32 = 3;
        let flags = measured(flags, MMIO_RWMODE)?;
        let given = if info.get() == 0 { None } else { Some((info.get(), info_at(&mut state.guest, info)?)) };
        Ok(Request { handle: Hmmio(handle.0), absent: super::calls::INVALID_HANDLE, call: Call::Advance { given, flags } })
    }
}

/// mmioDescend。
///
/// # 契約
/// - 拒む: [`Find::of`] の拒む旗、親と同じ塊、読めないか書けない MMCKINFO
/// - 後: dwFlags を 0 にして降り、0 か mmio のエラー。NULL と閉じた番号は dwFlags だけを 0 にして 0x102 @test(prop_rows_ask_for_their_call) @test(sake::guests mmiomem::the_default_host_matches_windows)
pub struct Descend;

impl Row for Descend {
    type Args = (MmioHandle, Va, Va, Flags);

    fn request(state: &mut Handling<'_>, (handle, info, parent, flags): Self::Args) -> Result<Request, Halt> {
        if info == parent {
            return Err(refused(MmioCase::ChunkIsItsParent));
        }
        let find = Find::of(flags.0, chunk(&mut state.guest, info)?).ok_or_else(|| refused(MmioCase::OtherMmioFlags))?;
        let parent = if parent.get() == 0 { None } else { Some(chunk(&mut state.guest, parent)?) };
        refuse_fault(state.guest.write(Va::new(info.get().wrapping_add(FLAGS_AT)), &DONE.to_le_bytes()), MmioCase::UnwritableChunkInfo)?;
        Ok(Request { handle: Hmmio(handle.0), absent: DESCEND_INVALID_HANDLE, call: Call::Descend { at: info.get(), parent, find } })
    }
}

/// mmioAscend。
///
/// # 契約
/// - 拒む: 0 でない旗、読めない MMCKINFO
/// - 後: 塊の後へ動くか、作った塊の大きさを書いて 0。NULL と閉じた番号は 0x107 @test(prop_rows_ask_for_their_call) @test(sake::guests mmiowrite::the_default_host_matches_windows)
pub struct Ascend;

impl Row for Ascend {
    type Args = (MmioHandle, Va, Flags);

    fn request(state: &mut Handling<'_>, (handle, info, flags): Self::Args) -> Result<Request, Halt> {
        measured(flags, 0)?;
        let chunk = chunk(&mut state.guest, info)?;
        Ok(Request { handle: Hmmio(handle.0), absent: CHUNK_INVALID_HANDLE, call: Call::Ascend { at: info.get(), chunk } })
    }
}

/// mmioCreateChunk。
///
/// # 契約
/// - 後: 塊の頭を書いて 0 か mmio のエラー。NULL と閉じた番号は 0x107 @test(prop_rows_ask_for_their_call) @test(sake::guests mmiofail::the_default_host_matches_windows)
pub struct CreateChunk;

impl Row for CreateChunk {
    type Args = (MmioHandle, Va, Flags);

    fn request(_: &mut Handling<'_>, (handle, info, flags): Self::Args) -> Result<Request, Halt> {
        Ok(Request { handle: Hmmio(handle.0), absent: CHUNK_INVALID_HANDLE, call: Call::CreateChunk { at: info.get(), flags: flags.0 } })
    }
}

/// mmioSendMessage。
///
/// # 契約
/// - 拒む: 開いていない番号 (NULL の答えは測っていない)
/// - 後: 手続きの答え @test(prop_rows_ask_for_their_call) @test(sake::guests mmioproc::the_default_host_matches_windows)
pub struct SendMessage;

impl Row for SendMessage {
    type Args = (MmioHandle, MessageNumber, Param, Param);

    fn request(state: &mut Handling<'_>, (handle, message, first, second): Self::Args) -> Result<Request, Halt> {
        let handle = Hmmio(handle.0);
        if state.mmio.opened(handle).map_err(refused)?.is_none() {
            return Err(refused(MmioCase::UnopenedMmio));
        }
        Ok(Request { handle, absent: 0, call: Call::Send { message: message.0, first: first.0, second: second.0 } })
    }
}
