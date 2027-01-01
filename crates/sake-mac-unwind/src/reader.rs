//! バイトの列を順に読む。DWARF の可変長の数と、番地の符号 (`DW_EH_PE_*`) を含む。

use crate::Malformed;

/// 番地の符号の、値の形と足し方。
const FORM: u8 = 0x0F;
const APPLICATION: u8 = 0x70;
const RELATIVE: u8 = 0x10;
const THROUGH: u8 = 0x80;

/// 節の中の読む位置。
#[derive(Clone, Copy, Debug)]
pub struct Reader<'a> {
    data: &'a [u8],
    at: usize,
    /// 節の置かれた番地 (pc 相対の番地のため)。
    address: u64,
}

impl<'a> Reader<'a> {
    /// `address` に置かれた `data` の、`at` から。
    #[must_use]
    pub const fn new(data: &'a [u8], address: u64, at: usize) -> Reader<'a> {
        Reader { data, at, address }
    }

    /// 次に読む位置。
    #[must_use]
    pub const fn position(&self) -> usize {
        self.at
    }

    /// 次の `N` バイト。
    ///
    /// # 契約
    /// - 拒む: 足りなければ `Malformed`
    /// - 後: 読んだ分だけ進む @test(numbers_are_read_as_written)
    pub fn bytes<const N: usize>(&mut self) -> Result<[u8; N], Malformed> {
        let bytes = self.data.get(self.at..).and_then(<[u8]>::first_chunk).copied().ok_or(Malformed)?;
        self.at = self.at.saturating_add(N);
        Ok(bytes)
    }

    /// 1 バイト。
    ///
    /// # 契約
    /// - 拒む: 終わりなら `Malformed`
    pub fn byte(&mut self) -> Result<u8, Malformed> {
        self.bytes().map(|[byte]| byte)
    }

    fn leb(&mut self) -> Result<(u64, u32, u8), Malformed> {
        let (mut value, mut shift) = (0u64, 0u32);
        loop {
            let byte = self.byte()?;
            if shift >= 64 {
                return Err(Malformed);
            }
            value |= u64::from(byte & 0x7F).wrapping_shl(shift);
            shift = shift.saturating_add(7);
            if byte & 0x80 == 0 {
                return Ok((value, shift, byte));
            }
        }
    }

    /// ULEB128。
    ///
    /// # 契約
    /// - 拒む: 終わらないか、64 ビットを超えれば `Malformed`
    /// - 後: その値 @test(numbers_are_read_as_written)
    pub fn unsigned(&mut self) -> Result<u64, Malformed> {
        self.leb().map(|(value, ..)| value)
    }

    /// SLEB128。
    ///
    /// # 契約
    /// - 拒む: [`Reader::unsigned`] と同じ
    /// - 後: その値 @test(numbers_are_read_as_written)
    pub fn signed(&mut self) -> Result<i64, Malformed> {
        let (value, shift, last) = self.leb()?;
        let extended = if shift < 64 && last & 0x40 != 0 { value | u64::MAX.wrapping_shl(shift) } else { value };
        Ok(extended.cast_signed())
    }

    /// 符号 `encoding` の形の値。足し方は見ない。
    ///
    /// # 契約
    /// - 拒む: 知らない形は `Malformed`
    /// - 後: 符号の幅で読み、符号つきの形は広げた値 @test(pointers_are_read_in_every_form)
    pub fn value(&mut self, encoding: u8) -> Result<u64, Malformed> {
        Ok(match encoding & FORM {
            0x00 | 0x04 | 0x0C => u64::from_le_bytes(self.bytes()?),
            0x01 => self.unsigned()?,
            0x02 => u16::from_le_bytes(self.bytes()?).into(),
            0x03 => u32::from_le_bytes(self.bytes()?).into(),
            0x09 => self.signed()?.cast_unsigned(),
            0x0A => i64::from(i16::from_le_bytes(self.bytes()?)).cast_unsigned(),
            0x0B => i64::from(i32::from_le_bytes(self.bytes()?)).cast_unsigned(),
            _ => return Err(Malformed),
        })
    }

    /// 符号 `encoding` の番地。
    ///
    /// # 契約
    /// - 拒む: 知らない形と足し方は `Malformed`
    /// - 後: 絶対か pc 相対の番地と、その番地の語を経るかの印 @test(pointers_are_read_in_every_form)
    pub fn pointer(&mut self, encoding: u8) -> Result<crate::Personality, Malformed> {
        let here = self.address.wrapping_add(u64::try_from(self.at).map_err(|_| Malformed)?);
        let value = self.value(encoding)?;
        let address = match encoding & APPLICATION {
            0 => value,
            RELATIVE => here.wrapping_add(value),
            _ => return Err(Malformed),
        };
        Ok(if encoding & THROUGH == 0 { crate::Personality::At(address) } else { crate::Personality::Through(address) })
    }

    /// 0 で終わる文字列。
    ///
    /// # 契約
    /// - 拒む: 終わりが無ければ `Malformed`
    pub fn text(&mut self) -> Result<&'a [u8], Malformed> {
        let rest = self.data.get(self.at..).ok_or(Malformed)?;
        let length = rest.iter().position(|byte| *byte == 0).ok_or(Malformed)?;
        self.at = self.at.saturating_add(length).saturating_add(1);
        rest.get(..length).ok_or(Malformed)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::Personality;

    proptest! {
        #[test]
        fn numbers_are_read_as_written(unsigned: u64, signed: i64) {
            let mut data = Vec::new();
            gimli::write::Writer::write_uleb128(&mut data_writer(&mut data), unsigned).unwrap();
            let mut more = Vec::new();
            gimli::write::Writer::write_sleb128(&mut data_writer(&mut more), signed).unwrap();
            data.extend(more);
            let mut reader = Reader::new(&data, 0, 0);
            prop_assert_eq!(reader.unsigned(), Ok(unsigned));
            prop_assert_eq!(reader.signed(), Ok(signed));
            prop_assert_eq!(reader.position(), data.len());
            prop_assert_eq!(reader.byte(), Err(Malformed));
        }

        #[test]
        fn pointers_are_read_in_every_form(value: i32, address in 0u64..1 << 40, through: bool) {
            let data = value.to_le_bytes();
            let mark = if through { THROUGH } else { 0 };
            let read = |encoding| Reader::new(&data, address, 0).pointer(encoding | mark);
            let expected = |at: u64| if through { Personality::Through(at) } else { Personality::At(at) };
            let wide = i64::from(value).cast_unsigned();
            prop_assert_eq!(read(0x1B), Ok(expected(address.wrapping_add(wide))));
            prop_assert_eq!(read(0x03), Ok(expected(u64::from(value.cast_unsigned()))));
            prop_assert_eq!(read(0x2B), Err(Malformed));
        }
    }

    proptest! {
        #[test]
        fn a_name_ends_at_its_zero(name in "[a-zA-Z]{0,12}", after: u8) {
            let mut data = name.as_bytes().to_vec();
            data.extend_from_slice(&[0, after]);
            let mut reader = Reader::new(&data, 0, 0);
            prop_assert_eq!(reader.text(), Ok(name.as_bytes()));
            prop_assert_eq!(reader.byte(), Ok(after));
            prop_assert_eq!(Reader::new(name.as_bytes(), 0, 0).text(), Err(Malformed));
        }
    }

    /// gimli の書き手を `data` の上に作る。
    fn data_writer(data: &mut Vec<u8>) -> VecWriter<'_> {
        VecWriter(data)
    }

    struct VecWriter<'a>(&'a mut Vec<u8>);

    impl gimli::write::Writer for VecWriter<'_> {
        type Endian = gimli::LittleEndian;

        fn endian(&self) -> Self::Endian {
            gimli::LittleEndian
        }

        fn len(&self) -> usize {
            self.0.len()
        }

        fn write(&mut self, bytes: &[u8]) -> gimli::write::Result<()> {
            self.0.extend_from_slice(bytes);
            Ok(())
        }

        fn write_at(&mut self, _offset: usize, _bytes: &[u8]) -> gimli::write::Result<()> {
            Err(gimli::write::Error::OffsetOutOfBounds)
        }
    }
}
