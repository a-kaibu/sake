//! `crc32` と `inflateInit_`・`inflate`・`inflateEnd`。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_mac_core::zlib::pass::{CHUNK, Flush, Pass, Progress};
use sake_mac_core::zlib::stream::{SIZE, Stream};
use sake_mac_core::zlib::{self, OK, STREAM_ERROR};
use sake_guestmem::region::Region;
use sake_num::{Absent, OrAbsent as _, host_len, len64, low_word};
use sake_zlib::Inflater;

use super::{Inflating, Service, Stop};
use crate::calls::Input;
use crate::end::Case;

/// `Z_FINISH`。
const FINISH: u64 = 4;
/// `Z_MEM_ERROR`。
const NO_MEMORY: i32 = -4;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `crc32(crc, buf, len)`。`buf` が NULL なら 0。
    pub(super) fn checksum(&mut self, crc: u64, at: u64, length: u64) -> Result<u64, Stop> {
        if at == 0 {
            return Ok(0);
        }
        let (mut sum, mut done, mut left) = (low_word(crc), 0_u64, low_word(length));
        while left > 0 {
            let piece = left.min(CHUNK);
            let data = self.take(at.wrapping_add(done), host_len(piece))?;
            sum = zlib_rs::crc32::crc32(sum, &data);
            done = done.saturating_add(u64::from(piece));
            left = left.saturating_sub(piece);
        }
        Ok(u64::from(sum))
    }

    /// `inflateInit_(strm, version, size)`。
    pub(super) fn inflate_started(&mut self, at: u64, version: u64, size: u64) -> Result<i32, Stop> {
        let version = if version == 0 { None } else { self.take(version, 1)?.first().copied() };
        if let Some(code) = zlib::init_refusal(version, low_word(size), at) {
            return Ok(code);
        }
        let (mut bytes, mut stream) = self.z_stream(at)?;
        if stream.zalloc != 0 || stream.zfree != 0 {
            return Err(Stop::Unmeasured(Case::Compression));
        }
        let Some(inflater) = Inflater::new() else { return Ok(NO_MEMORY) };
        self.libc.codecs.made = self.libc.codecs.made.saturating_add(1);
        let token = self.libc.codecs.made;
        self.libc.codecs.inflating.insert(at, Inflating { inflater, token });
        stream = Stream { msg: 0, total_in: 0, total_out: 0, adler: 1, state: token, ..stream };
        stream.store(&mut bytes);
        self.store(at, &bytes)?;
        Ok(OK)
    }

    /// `inflate(strm, flush)`。
    pub(super) fn inflated(&mut self, at: u64, flush: u64) -> Result<i32, Stop> {
        if at == 0 {
            return Ok(STREAM_ERROR);
        }
        let (mut bytes, stream) = self.z_stream(at)?;
        let Some(mut one) = self.claimed(at, stream.state) else { return Ok(STREAM_ERROR) };
        let flush = u64::from(low_word(flush));
        if flush > FINISH {
            self.libc.codecs.inflating.insert(at, one);
            return Err(Stop::Unmeasured(Case::Compression));
        }
        let (code, after) = if stream.lacks_a_buffer() { (STREAM_ERROR, Ok(stream)) } else { self.run_inflate(&mut one.inflater, stream, if flush == FINISH { Flush::Finish } else { Flush::Running }) };
        self.libc.codecs.inflating.insert(at, one);
        after?.store(&mut bytes);
        self.store(at, &bytes)?;
        Ok(code)
    }

    /// `inflateEnd(strm)`。
    pub(super) fn inflate_ended(&mut self, at: u64) -> Result<i32, Stop> {
        if at == 0 {
            return Ok(STREAM_ERROR);
        }
        let (mut bytes, stream) = self.z_stream(at)?;
        if self.claimed(at, stream.state).is_none() {
            return Ok(STREAM_ERROR);
        }
        Stream { state: 0, ..stream }.store(&mut bytes);
        self.store(at, &bytes)?;
        Ok(OK)
    }

    /// `at` の構造体のバイトと欄。
    fn z_stream(&mut self, at: u64) -> Result<([u8; SIZE], Stream), Stop> {
        let held = self.take(at, SIZE)?;
        let bytes: [u8; SIZE] = held.try_into().map_err(|_| Stop::Unmeasured(Case::Address))?;
        Ok((bytes, Stream::read(&bytes)))
    }

    /// `at` の流れを、`state` の欄が合うときに取り出す。
    fn claimed(&mut self, at: u64, state: u64) -> Option<Inflating> {
        let held = self.libc.codecs.inflating.get(&at).is_some_and(|one| one.token == state);
        held.then(|| self.libc.codecs.inflating.remove(&at)).flatten()
    }

    /// 区切りごとに解いて、戻り値と進んだ後の欄を返す。
    fn run_inflate(&mut self, inflater: &mut Inflater, stream: Stream, flush: Flush) -> (i32, Result<Stream, Stop>) {
        let mut pass = Pass::new(&stream, flush);
        let mut out = Vec::new();
        let mut last = stream;
        loop {
            let chunk = pass.chunk();
            let input = if chunk.take == 0 { Ok(Vec::new()) } else { self.take(stream.next_in.wrapping_add(pass.used), host_len(chunk.take)) };
            let input = match input {
                Ok(input) => input,
                Err(stop) => return (STREAM_ERROR, Err(stop)),
            };
            out.resize(host_len(chunk.room), 0);
            let step = inflater.step(&input, &mut out);
            if let Err(stop) = self.store(stream.next_out.wrapping_add(pass.made), out.get(..step.made).absent_default(Absent::PastEnd)) {
                return (STREAM_ERROR, Err(stop));
            }
            last = Stream { adler: u64::from(step.adler), data_type: step.data_type, ..last };
            if let Some(message) = step.message {
                last.msg = match self.constant(message.to_bytes_with_nul()) {
                    Ok(at) => at,
                    Err(stop) => return (STREAM_ERROR, Err(stop)),
                };
            }
            let progress = Progress { used: low_word(len64(step.used)), made: low_word(len64(step.made)), code: step.code };
            if let Err(code) = pass.after(chunk, progress) {
                return (code, Ok(last.advanced(&pass)));
            }
        }
    }
}
