//! `__eh_frame` (DWARF の CFI) の CIE と FDE を読む。

use crate::reader::Reader;
use crate::{Malformed, Personality};

/// `__eh_frame` とその番地。
#[derive(Clone, Copy, Debug)]
pub struct Section<'a> {
    /// 中身。
    pub data: &'a [u8],
    /// 置かれた番地。
    pub address: u64,
}

/// 探し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sought {
    /// 節の始めからの位置 (compact unwind の符号が指す)。
    Offset(u32),
    /// 番地を含むもの。
    Address(u64),
}

/// CIE の拡張の述べること。
#[derive(Clone, Copy, Debug, Default)]
struct Stated {
    personality: Option<Personality>,
    /// FDE の LSDA の符号。
    lsda: Option<u8>,
    /// FDE の番地の符号。
    pointers: u8,
    /// FDE に拡張の長さがある (`z`)。
    sized: bool,
}

impl Stated {
    /// 拡張の一文字の値を読む。
    fn read(&mut self, letter: u8, reader: &mut Reader<'_>) -> Result<(), Malformed> {
        match letter {
            b'P' => {
                let encoding = reader.byte()?;
                self.personality = Some(reader.pointer(encoding)?);
            }
            b'L' => self.lsda = Some(reader.byte()?),
            b'R' => self.pointers = reader.byte()?,
            // (シグナルの枠の印は値を持たない)
            b'S' => {}
            _ => return Err(Malformed),
        }
        Ok(())
    }
}

/// CIE の述べること。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Common<'a> {
    pub(crate) code_factor: u64,
    pub(crate) data_factor: i64,
    pub(crate) return_register: u64,
    stated: Stated,
    pub(crate) instructions: Reader<'a>,
    /// 命令の終わりの位置。
    pub(crate) end: usize,
}

/// 一つの FDE。
#[derive(Clone, Copy, Debug)]
pub struct Described<'a> {
    pub(crate) common: Common<'a>,
    start: u64,
    length: u64,
    lsda: Option<Personality>,
    pub(crate) instructions: Reader<'a>,
    pub(crate) end: usize,
}

/// 項の長さと、その中身の始まり。
struct Record {
    body: usize,
    end: usize,
    /// CIE なら 0、FDE なら CIE までの距離。
    id: u32,
}

impl<'a> Section<'a> {
    const fn reader(self, at: usize) -> Reader<'a> {
        Reader::new(self.data, self.address, at)
    }

    /// `at` の項。長さ 0 の終わりなら `None`。
    fn record(self, at: usize) -> Result<Option<Record>, Malformed> {
        if at >= self.data.len() {
            return Ok(None);
        }
        let mut reader = self.reader(at);
        let short = u32::from_le_bytes(reader.bytes()?);
        let length = match short {
            0 => return Ok(None),
            u32::MAX => u64::from_le_bytes(reader.bytes()?),
            length => length.into(),
        };
        let body = reader.position();
        let end = usize::try_from(length).ok().and_then(|length| body.checked_add(length)).filter(|end| *end <= self.data.len()).ok_or(Malformed)?;
        let id = u32::from_le_bytes(reader.bytes()?);
        Ok(Some(Record { body, end, id }))
    }

    fn common(self, at: usize) -> Result<Common<'a>, Malformed> {
        let record = self.record(at)?.filter(|record| record.id == 0).ok_or(Malformed)?;
        let mut reader = self.reader(record.body.saturating_add(4));
        let version = reader.byte()?;
        if !matches!(version, 1 | 3) {
            return Err(Malformed);
        }
        let augmentation = reader.text()?;
        let code_factor = reader.unsigned()?;
        let data_factor = reader.signed()?;
        let return_register = if version == 1 { reader.byte()?.into() } else { reader.unsigned()? };
        let mut stated = Stated::default();
        let mut instructions = reader;
        if let Some((first, letters)) = augmentation.split_first() {
            if *first != b'z' {
                return Err(Malformed);
            }
            stated.sized = true;
            let length = usize::try_from(reader.unsigned()?).map_err(|_| Malformed)?;
            let after = reader.position().checked_add(length).ok_or(Malformed)?;
            for letter in letters {
                stated.read(*letter, &mut reader)?;
            }
            instructions = self.reader(after);
        }
        Ok(Common { code_factor, data_factor, return_register, stated, instructions, end: record.end })
    }

    /// `record` の FDE。
    fn entry(self, record: &Record) -> Result<Described<'a>, Malformed> {
        // (CIE の位置は、この欄からの引き算)
        let back = usize::try_from(record.id).map_err(|_| Malformed)?;
        let common = self.common(record.body.checked_sub(back).ok_or(Malformed)?)?;
        let mut reader = self.reader(record.body.saturating_add(4));
        let start = match reader.pointer(common.stated.pointers)? {
            Personality::At(start) => start,
            Personality::Through(_) => return Err(Malformed),
        };
        let length = reader.value(common.stated.pointers)?;
        let mut lsda = None;
        if common.stated.sized {
            let size = usize::try_from(reader.unsigned()?).map_err(|_| Malformed)?;
            let after = reader.position().checked_add(size).ok_or(Malformed)?;
            if let Some(encoding) = common.stated.lsda {
                // (値が 0 の欄は、LSDA が無い)
                let mut probe = reader;
                if probe.value(encoding)? != 0 {
                    lsda = Some(reader.pointer(encoding)?);
                }
            }
            reader = self.reader(after);
        }
        Ok(Described { common, start, length, lsda, instructions: reader, end: record.end })
    }

    /// `sought` の FDE。番地に無ければ `None`。
    ///
    /// # 契約
    /// - 拒む: 壊れた節と、位置に FDE が無ければ `Malformed`
    /// - 後: その FDE @test(a_described_function_is_unwound)
    pub fn find(self, sought: Sought) -> Result<Option<Described<'a>>, Malformed> {
        match sought {
            Sought::Offset(offset) => {
                let at = usize::try_from(offset).map_err(|_| Malformed)?;
                let record = self.record(at)?.filter(|record| record.id != 0).ok_or(Malformed)?;
                self.entry(&record).map(Some)
            }
            Sought::Address(address) => {
                let mut at = 0;
                while let Some(record) = self.record(at)? {
                    if record.id != 0 {
                        let found = self.entry(&record)?;
                        if address.wrapping_sub(found.start) < found.length {
                            return Ok(Some(found));
                        }
                    }
                    at = record.end;
                }
                Ok(None)
            }
        }
    }
}

impl Described<'_> {
    /// 関数の始まり。
    #[must_use]
    pub const fn start(&self) -> u64 {
        self.start
    }

    /// personality。
    #[must_use]
    pub const fn personality(&self) -> Option<Personality> {
        self.common.stated.personality
    }

    /// LSDA。
    #[must_use]
    pub const fn lsda(&self) -> Option<Personality> {
        self.lsda
    }
}
