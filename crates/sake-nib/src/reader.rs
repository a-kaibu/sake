//! バイト列を前から読む。どの読み出しも、足りなければ [`Broken::Truncated`] で失敗する。

/// NIBArchive として読めない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    /// 先頭が `NIBArchive` でない。
    Magic,
    /// 大きい方の版の数が 1 でない。
    Version(u32),
    /// 途中でバイト列が終わる。
    Truncated,
    /// 可変長の数が 32 ビットに収まらない。
    Wide,
    /// 番号がその並びの外を指す。
    Outside,
    /// 値の種類の番号を知らない。
    Kind(u8),
}

pub(crate) struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    pub(crate) const fn new(bytes: &'a [u8]) -> Self {
        Self { rest: bytes }
    }

    /// `bytes` の `offset` 文字目から読む。
    pub(crate) fn at(bytes: &'a [u8], offset: u32) -> Result<Self, Broken> {
        let mut reader = Self::new(bytes);
        reader.take(offset)?;
        Ok(reader)
    }

    pub(crate) fn take(&mut self, length: u32) -> Result<&'a [u8], Broken> {
        let Ok(length) = usize::try_from(length) else {
            return Err(Broken::Truncated);
        };
        let Some((taken, rest)) = self.rest.split_at_checked(length) else {
            return Err(Broken::Truncated);
        };
        self.rest = rest;
        Ok(taken)
    }

    pub(crate) const fn array<const N: usize>(&mut self) -> Result<[u8; N], Broken> {
        let Some((taken, rest)) = self.rest.split_first_chunk::<N>() else {
            return Err(Broken::Truncated);
        };
        self.rest = rest;
        Ok(*taken)
    }

    pub(crate) fn byte(&mut self) -> Result<u8, Broken> {
        let [byte] = self.array()?;
        Ok(byte)
    }

    pub(crate) fn word(&mut self) -> Result<u32, Broken> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    /// 可変長の数。下位から 7 ビットずつで、最後のバイトは最上位ビットが立つ。
    pub(crate) fn number(&mut self) -> Result<u32, Broken> {
        let mut value = 0;
        for shift in [0, 7, 14, 21, 28] {
            let byte = self.byte()?;
            let part = u32::from(byte & 0x7F);
            if shift == 28 && part > 0xF {
                return Err(Broken::Wide);
            }
            value |= part << shift;
            if byte & 0x80 != 0 {
                return Ok(value);
            }
        }
        Err(Broken::Wide)
    }
}
