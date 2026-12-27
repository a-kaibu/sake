//! バッファ オブジェクト (GL 1.5)。中身は持つ側のメモリに置き、写すあいだだけゲストのメモリに写しを作る (写しの番地を覚える)。
//! 測ったことは guest/gl2buffer.golden。

use core::ops::Range;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::error::GlError;

mod bindings;
mod names;

pub use bindings::{Bindings, Target};
pub use names::Buffers;

/// 語が 2.x で足された値の名前 (バッファの束ねと混ぜ方) か。GDI Generic の glGet は知らない。
///
/// # 契約
/// - 後: 束ねの 0x8894 から 0x889b と、混ぜ方の 0x8005・0x8009・0x80c8 から 0x80cb・0x883d、単位の 0x84e0 から 0x84e2、使うプログラムの 0x8b8d、フレームバッファーの 0x84e8・0x8ca6・0x8ca7・0x8caa・0x8cdf だけ真 @test(sake-gl buffer::tests::words_name_targets_and_usages)
#[must_use]
pub const fn is_modern_name(name: u32) -> bool {
    matches!(name, 0x8894..=0x889b | 0x8005 | 0x8009 | 0x80c8..=0x80cb | 0x883d | 0x8b8d | 0x84e0..=0x84e2 | 0x84e8 | 0x8ca6 | 0x8ca7 | 0x8caa | 0x8cdf)
}

/// 一つのバッファの中身の上限。超える大きさは GL_OUT_OF_MEMORY。
pub const MOST_BYTES: u32 = 1 << 28;

/// 写し方 (glMapBuffer)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Access {
    /// GL_READ_ONLY。
    #[save(1)]
    ReadOnly,
    /// GL_WRITE_ONLY。
    #[save(2)]
    WriteOnly,
    /// GL_READ_WRITE (始めの値)。
    #[default]
    #[save(3)]
    ReadWrite,
}

impl Access {
    /// 語 `word` の写し方。
    ///
    /// # 契約
    /// - 拒む: 他の語は [`GlError::InvalidEnum`]
    /// - 後: 語の写し方 @test(sake-gl buffer::tests::words_name_targets_and_usages)
    pub const fn new(word: u32) -> Result<Access, GlError> {
        match word {
            0x88b8 => Ok(Access::ReadOnly),
            0x88b9 => Ok(Access::WriteOnly),
            0x88ba => Ok(Access::ReadWrite),
            _ => Err(GlError::InvalidEnum),
        }
    }

    /// 語。
    ///
    /// # 契約
    /// - 後: [`Access::new`] の逆 @test(sake-gl buffer::tests::words_name_targets_and_usages)
    #[must_use]
    pub const fn word(self) -> u32 {
        match self {
            Access::ReadOnly => 0x88b8,
            Access::WriteOnly => 0x88b9,
            Access::ReadWrite => 0x88ba,
        }
    }
}

/// GL_STATIC_DRAW (始めの使い方)。
const STATIC_DRAW: u32 = 0x88e4;

/// glBufferData の大きさと使い方の語。
#[derive(Clone, Copy, Debug)]
pub struct Filling {
    /// バイトの数。
    pub size: i32,
    /// 使い方の語。
    pub usage: u32,
}

impl Filling {
    /// 大きさと使い方を確かめ、バイトの数を返す。
    ///
    /// # 契約
    /// - 拒む: 知らない使い方は [`GlError::InvalidEnum`]、その後で負の大きさは [`GlError::InvalidValue`]、[`MOST_BYTES`] を超えれば [`GlError::OutOfMemory`]
    /// - 後: バイトの数 @test(sake-gl buffer::tests::fillings_are_checked)
    pub fn bytes(self) -> Result<u32, GlError> {
        if !matches!(self.usage, 0x88e0..=0x88e2 | 0x88e4..=0x88e6 | 0x88e8..=0x88ea) {
            return Err(GlError::InvalidEnum);
        }
        let size = u32::try_from(self.size).map_err(|_| GlError::InvalidValue)?;
        if size > MOST_BYTES { Err(GlError::OutOfMemory) } else { Ok(size) }
    }
}

/// 中身の一部 (glBufferSubData・glGetBufferSubData)。
#[derive(Clone, Copy, Debug)]
pub struct Part {
    /// 始めの位置。
    pub offset: i32,
    /// バイトの数。
    pub size: i32,
}

/// 読む所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    /// バッファの名前。0 はゲストのメモリ。
    pub buffer: u32,
    /// 番地か、バッファの中の位置。
    pub at: u32,
}

/// バッファの中の並び。
#[derive(Clone, Copy, Debug)]
pub struct Listing {
    /// 項目の数。
    pub count: u32,
    /// 一つの項目のバイトの数。
    pub size: u32,
}

/// 一つのバッファ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Buffer {
    /// 中身。
    #[save(1)]
    data: Vec<u8>,
    /// 使い方の語。
    #[save(2)]
    usage: u32,
    /// 写し方。
    #[save(3)]
    access: Access,
    /// 写しているゲストの番地。写していなければ `None`。
    #[save(4)]
    mapped: Option<u32>,
}

impl Default for Buffer {
    fn default() -> Buffer {
        Buffer { data: Vec::new(), usage: STATIC_DRAW, access: Access::ReadWrite, mapped: None }
    }
}

impl Buffer {
    /// 中身を `data` に取り替える (glBufferData)。写していれば写しを解き、その番地を返す。
    ///
    /// # 契約
    /// - 後: 中身は `data`、使い方は `usage`、写し方は始めに戻る @test(sake-gl buffer::tests::filling_drops_the_mapping)
    pub fn fill(&mut self, data: Vec<u8>, usage: u32) -> Option<u32> {
        let mapped = self.mapped;
        *self = Buffer { data, usage, ..Buffer::default() };
        mapped
    }

    /// 中身の一部の範囲。
    ///
    /// # 契約
    /// - 拒む: 中身からはみ出せば [`GlError::InvalidValue`]、その後で写していれば [`GlError::InvalidOperation`]
    /// - 後: 中身の中の範囲 @test(sake-gl buffer::tests::parts_stay_inside)
    pub fn span(&self, Part { offset, size }: Part) -> Result<Range<usize>, GlError> {
        let offset = usize::try_from(offset).map_err(|_| GlError::InvalidValue)?;
        let size = usize::try_from(size).map_err(|_| GlError::InvalidValue)?;
        let end = offset.checked_add(size).filter(|&end| end <= self.data.len()).ok_or(GlError::InvalidValue)?;
        if self.mapped.is_some() { Err(GlError::InvalidOperation) } else { Ok(offset..end) }
    }

    /// 中身。
    ///
    /// # 契約
    /// - 後: 今の中身 @test(sake-gl buffer::tests::parts_stay_inside)
    #[must_use]
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// 範囲 `at` に `bytes` を書く。
    ///
    /// # 契約
    /// - 後: 中身の中の範囲だけに書く。長さが違うか、はみ出せば何も変えない @test(sake-gl buffer::tests::parts_stay_inside)
    pub fn write(&mut self, at: Range<usize>, bytes: &[u8]) {
        if let Some(part) = self.data.get_mut(at)
            && part.len() == bytes.len()
        {
            part.copy_from_slice(bytes);
        }
    }

    /// 写せるか (glMapBuffer)。
    ///
    /// # 契約
    /// - 拒む: 知らない写し方は [`GlError::InvalidEnum`]、その後で写していれば [`GlError::InvalidOperation`]
    /// - 後: 写し方 @test(sake-gl buffer::tests::a_buffer_is_mapped_once)
    pub fn mappable(&self, access: u32) -> Result<Access, GlError> {
        let access = Access::new(access)?;
        if self.mapped.is_some() { Err(GlError::InvalidOperation) } else { Ok(access) }
    }

    /// 番地 `at` に写した。
    ///
    /// # 契約
    /// - 後: 写している @test(sake-gl buffer::tests::a_buffer_is_mapped_once)
    pub const fn map(&mut self, access: Access, at: u32) {
        self.access = access;
        self.mapped = Some(at);
    }

    /// 写している番地 (glUnmapBuffer の前)。
    ///
    /// # 契約
    /// - 拒む: 写していなければ [`GlError::InvalidOperation`]
    /// - 後: 写しの番地 @test(sake-gl buffer::tests::a_buffer_is_mapped_once)
    pub fn mapping(&self) -> Result<u32, GlError> {
        self.mapped.ok_or(GlError::InvalidOperation)
    }

    /// 写しを解き、写しの中身 `bytes` を取り込む。
    ///
    /// # 契約
    /// - 後: 写していない。中身は、長さが同じなら `bytes` @test(sake-gl buffer::tests::a_buffer_is_mapped_once)
    pub fn unmap(&mut self, bytes: &[u8]) {
        self.mapped = None;
        self.access = Access::ReadWrite;
        self.write(0..self.data.len(), bytes);
    }

    /// glGetBufferParameteriv の値。
    ///
    /// # 契約
    /// - 拒む: 知らない名前は [`GlError::InvalidEnum`]
    /// - 後: 大きさ・使い方・写し方・写しているか @test(sake-gl buffer::tests::parameters_follow_the_buffer)
    pub fn parameter(&self, name: u32) -> Result<i32, GlError> {
        Ok(match name {
            0x8764 => i32::try_from(self.data.len()).map_err(|_| GlError::InvalidValue)?,
            0x8765 => self.usage.cast_signed(),
            0x88bb => self.access.word().cast_signed(),
            0x88bc => i32::from(self.mapped.is_some()),
            _ => return Err(GlError::InvalidEnum),
        })
    }

    /// glGetBufferPointerv の値。
    ///
    /// # 契約
    /// - 拒む: GL_BUFFER_MAP_POINTER でなければ [`GlError::InvalidEnum`]
    /// - 後: 写しの番地。写していなければ 0 @test(sake-gl buffer::tests::parameters_follow_the_buffer)
    pub fn pointer(&self, name: u32) -> Result<u32, GlError> {
        if name == 0x88bd { Ok(self.mapped.absent(Absent::NotFound, 0)) } else { Err(GlError::InvalidEnum) }
    }
}

#[cfg(test)]
mod tests;
