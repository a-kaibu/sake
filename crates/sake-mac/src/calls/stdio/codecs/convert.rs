//! `iconv_open`・`iconv`・`iconv_close`。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_mac_core::iconv;
use sake_guestmem::region::Region;
use sake_num::len64;

use super::{Service, Stop};
use crate::calls::Input;
use crate::end::Case;

/// 失敗の戻り値 (`(size_t)-1` と `(iconv_t)-1`)。
const FAILED: u64 = u64::MAX;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `iconv_open(to, from)`。
    pub(super) fn converter_opened(&mut self, to: u64, from: u64) -> Result<u64, Stop> {
        let names = (self.whole(to)?, self.whole(from)?);
        if (names.0.as_slice(), names.1.as_slice()) != iconv::OPENED {
            return Err(Stop::Unmeasured(Case::Charset));
        }
        let at = self.allocate(8)?;
        self.libc.codecs.converters.insert(at);
        Ok(at)
    }

    /// `iconv(cd, inbuf, inbytesleft, outbuf, outbytesleft)`。
    pub(super) fn converted_text(&mut self, arguments: [u64; 5]) -> Result<u64, Stop> {
        let [handle, input, input_left, output, output_left] = arguments;
        if !self.libc.codecs.converters.contains(&handle) {
            return Err(Stop::Unmeasured(Case::Charset));
        }
        // (分けて書いた文字を持ち越さないので、初めに戻すことは何もしない)
        if input == 0 && output == 0 {
            return Ok(0);
        }
        if input == 0 || input_left == 0 || output == 0 || output_left == 0 {
            return Err(Stop::Unmeasured(Case::Charset));
        }
        let (from, left, to, room) = (self.word(input)?, self.word(input_left)?, self.word(output)?, self.word(output_left)?);
        let text = self.take(from, usize::try_from(left).map_err(|_| Stop::Unmeasured(Case::Address))?)?;
        let done = iconv::convert(&text, room);
        let failure = match done.fault {
            Some(fault) => Some(fault.errno().ok_or(Stop::Unmeasured(Case::Charset))?),
            None => None,
        };
        self.store(to, &done.written)?;
        let (used, made) = (len64(done.used), len64(done.written.len()));
        for (at, value) in [(input, from.wrapping_add(used)), (input_left, left.wrapping_sub(used)), (output, to.wrapping_add(made)), (output_left, room.wrapping_sub(made))] {
            self.store(at, &value.to_le_bytes())?;
        }
        let Some(number) = failure else { return Ok(0) };
        self.set_errno(number)?;
        Ok(FAILED)
    }

    /// `iconv_close(cd)`。
    pub(super) fn converter_closed(&mut self, handle: u64) -> Result<u64, Stop> {
        if handle == 0 {
            self.set_errno(iconv::NO_CONVERTER)?;
            return Ok(FAILED);
        }
        if !self.libc.codecs.converters.remove(&handle) || !self.libc.heap.release(handle) {
            return Err(Stop::Unmeasured(Case::Charset));
        }
        Ok(0)
    }
}
