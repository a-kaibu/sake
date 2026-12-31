//! 5 つの関数の、引数の読み方と像への答え。

use sake_num::host_len;
use sake_save::Save;
use sake_winapi::args::{Flags, Handle, Index as Nth};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{Index, Place, Question, Said, Then};
use crate::cases::ImagehlpCase;
use crate::cert::{COPIED, Enumerated, Image, Removed, Unmeasured, Wanted};
use crate::opened::{INVALID, refused};

/// 足せる項目の長さの上限。
const LARGEST_CERTIFICATE: u32 = 0x100_0000;

/// 成功の答え。
const DONE: Said = Said::Now(Answer::fail(WinError::SUCCESS, 1));

/// 測っていない使い方で止まる。
fn unmeasured(case: Unmeasured) -> Halt {
    refused(match case {
        Unmeasured::AddBeyondFile => ImagehlpCase::TableBeyondFile,
        Unmeasured::Checksum => ImagehlpCase::OddHeaderAndLength,
        Unmeasured::Size => ImagehlpCase::HugeCertificateFile,
        Unmeasured::Type => ImagehlpCase::CertificateType,
    })
}

/// `ImageGetCertificateHeader(ファイル, 番号, 見出しの出力先)`。項目の先頭 12 バイトを写す。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Header {
    index: u32,
    out: Va,
}

impl Question for Header {
    type Args = (Handle, Nth, Va);

    fn asked(_: Guest<'_>, (file, index, out): Self::Args) -> Result<Option<(Handle, Self)>, Halt> {
        Ok((out.get() != 0).then_some((file, Header { index: index.0, out })))
    }

    fn rewrites(&self) -> bool {
        false
    }

    fn answer(self, mut guest: Guest<'_>, image: &Image<'_>) -> Result<Said, Halt> {
        let Some(entry) = image.entry(self.index) else { return Ok(Said::Now(INVALID)) };
        guest.write(self.out, image.bytes(entry, COPIED)?)?;
        Ok(DONE)
    }
}

/// `ImageGetCertificateData(ファイル, 番号, 出力先, 長さ)`。出力先が NULL か短ければ ERROR_INSUFFICIENT_BUFFER で長さを書く。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Data {
    index: u32,
    out: Va,
    length: Va,
}

impl Question for Data {
    type Args = (Handle, Nth, Va, Va);

    fn asked(_: Guest<'_>, (file, index, out, length): Self::Args) -> Result<Option<(Handle, Self)>, Halt> {
        Ok((length.get() != 0).then_some((file, Data { index: index.0, out, length })))
    }

    fn rewrites(&self) -> bool {
        false
    }

    fn answer(self, mut guest: Guest<'_>, image: &Image<'_>) -> Result<Said, Halt> {
        let room = u32::from_le_bytes(guest.read::<4>(self.length)?);
        let Some(entry) = image.entry(self.index) else { return Ok(Said::Now(INVALID)) };
        if self.out.get() == 0 || room < entry.length {
            guest.write(self.length, &entry.length.to_le_bytes())?;
            return Ok(Said::Now(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0)));
        }
        guest.write(self.out, image.bytes(entry, host_len(entry.length))?)?;
        Ok(DONE)
    }
}

/// `ImageEnumerateCertificates(ファイル, 型, 数の出力先, 番号の出力先, 番号の数)`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Enumerate {
    wanted: Wanted,
    count: Va,
    indices: Va,
    room: u32,
}

impl Question for Enumerate {
    type Args = (Handle, Flags, Va, Va, Nth);

    fn asked(_: Guest<'_>, (file, kind, count, indices, room): Self::Args) -> Result<Option<(Handle, Self)>, Halt> {
        if count.get() == 0 {
            return Ok(None);
        }
        let wanted = Wanted::of(kind.0).map_err(unmeasured)?;
        Ok((wanted != Wanted::Refused).then_some((file, Enumerate { wanted, count, indices, room: room.0 })))
    }

    fn rewrites(&self) -> bool {
        false
    }

    fn answer(self, mut guest: Guest<'_>, image: &Image<'_>) -> Result<Said, Halt> {
        let (listed, number, said) = match image.enumerate(self.wanted) {
            Enumerated::Counted(listed) => {
                let number = u32::try_from(listed.len()).map_err(|_| refused(ImagehlpCase::HugeCertificateFile))?;
                (listed, number, DONE)
            }
            Enumerated::Broken(listed) => (listed, 0, Said::Now(INVALID)),
            Enumerated::Trailing => return Ok(Said::Now(Answer::fail(WinError::BAD_EXE_FORMAT, 0))),
            Enumerated::Refused => return Ok(Said::Now(INVALID)),
        };
        if self.indices.get() != 0 {
            let mut out = Vec::new();
            for index in listed.iter().take(host_len(self.room)) {
                out.extend_from_slice(&index.to_le_bytes());
            }
            guest.write(self.indices, &out)?;
        }
        guest.write(self.count, &number.to_le_bytes())?;
        Ok(said)
    }
}

/// `ImageAddCertificate(ファイル, 項目, 番号の出力先)`。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Add {
    certificate: Vec<u8>,
    index: Va,
}

impl Question for Add {
    type Args = (Handle, Va, Va);

    fn asked(mut guest: Guest<'_>, (file, certificate, index): Self::Args) -> Result<Option<(Handle, Self)>, Halt> {
        if certificate.get() == 0 || index.get() == 0 {
            return Ok(None);
        }
        let length = u32::from_le_bytes(guest.read::<4>(certificate)?);
        if length > LARGEST_CERTIFICATE {
            return Err(refused(ImagehlpCase::HugeCertificateFile));
        }
        let certificate = guest.read_vec(certificate, host_len(length))?;
        Ok(Some((file, Add { certificate, index })))
    }

    fn rewrites(&self) -> bool {
        true
    }

    fn answer(self, _: Guest<'_>, image: &Image<'_>) -> Result<Said, Halt> {
        let added = image.add(&self.certificate).map_err(unmeasured)?;
        let place = if added.done { Place::End } else { Place::Kept };
        Ok(Said::Rewrite { file: added.file, then: Then { index: Some(Index { at: self.index, number: added.index }), place, failed: !added.done } })
    }
}

/// `ImageRemoveCertificate(ファイル, 番号)`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Remove {
    index: u32,
}

impl Question for Remove {
    type Args = (Handle, Nth);

    fn asked(_: Guest<'_>, (file, index): Self::Args) -> Result<Option<(Handle, Self)>, Halt> {
        Ok(Some((file, Remove { index: index.0 })))
    }

    fn rewrites(&self) -> bool {
        true
    }

    fn answer(self, _: Guest<'_>, image: &Image<'_>) -> Result<Said, Halt> {
        let (file, place, failed) = match image.remove(self.index).map_err(unmeasured)? {
            Removed::Done(file) => (file, Place::End, false),
            Removed::Kept(file) => (file, Place::Kept, false),
            Removed::Refused(Some(file)) => (file, Place::Kept, true),
            Removed::Refused(None) => return Ok(Said::Now(INVALID)),
        };
        Ok(Said::Rewrite { file, then: Then { index: None, place, failed } })
    }
}
