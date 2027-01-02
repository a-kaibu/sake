//! 読み込んだ像の見出しから、export のシンボル、関数の表、シンボルのファイルの手がかりを読む。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::cases::ImagehlpCase;

/// export の名前の長さの上限。
const NAME_LIMIT: usize = 4096;
/// export の数の上限 (序数は 16 ビット)。
const EXPORT_LIMIT: u32 = 0x1_0000;

/// データディレクトリの番号。
#[derive(Clone, Copy, Debug)]
pub enum Directory {
    /// export の表。
    Export,
    /// x64 の関数の表 (`.pdata`)。
    Exception,
    /// デバッグの情報。
    Debug,
}

impl Directory {
    const fn number(self) -> u32 {
        match self {
            Self::Export => 0,
            Self::Exception => 3,
            Self::Debug => 6,
        }
    }
}

/// 読み込んだ像。
#[derive(Clone, Copy, Debug)]
pub struct Loaded {
    base: Va,
    nt: Va,
    /// 像の大きさ。
    pub size: u32,
}

/// export の一つのシンボル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Export {
    /// 像の中の位置。
    pub rva: u32,
    /// 名前の表の中の順 (1 から)。
    pub index: u32,
    /// 名前の位置。
    pub name: u32,
}

impl Loaded {
    /// 基底 `base` の像。
    ///
    /// # Errors
    ///
    /// 見出しを読めない。
    pub fn at(guest: &mut Guest<'_>, base: u32) -> Result<Self, Halt> {
        let base = Va::new(base);
        let [offset] = guest.words(base.wrapping_add(0x3C))?;
        let nt = base.wrapping_add(offset);
        // オプションヘッダは NT の見出しの 24 バイト目から。SizeOfImage はどちらの幅も 56 バイト目。
        let [size] = guest.words(nt.wrapping_add(24 + 56))?;
        Ok(Self { base, nt, size })
    }

    /// COFF のシンボルの数。
    ///
    /// # Errors
    ///
    /// 見出しを読めない。
    pub fn coff_symbols(&self, guest: &mut Guest<'_>) -> Result<u32, Halt> {
        let [count] = guest.words(self.nt.wrapping_add(16))?;
        Ok(count)
    }

    /// 機械の種類、時刻の印、CheckSum。
    ///
    /// # Errors
    ///
    /// 見出しを読めない。
    pub fn stamp(&self, guest: &mut Guest<'_>) -> Result<(u32, u32, u32), Halt> {
        let [machine] = guest.words(self.nt.wrapping_add(4))?;
        let [time] = guest.words(self.nt.wrapping_add(8))?;
        let [checksum] = guest.words(self.nt.wrapping_add(24 + 64))?;
        Ok((machine & 0xFFFF, time, checksum))
    }

    /// 番地 `rva` の指す所。
    #[must_use]
    pub const fn place(&self, rva: u32) -> Va {
        self.base.wrapping_add(rva)
    }

    /// ディレクトリの位置と大きさ。無ければ大きさ 0。
    ///
    /// # Errors
    ///
    /// 見出しを読めない。
    pub fn directory(&self, guest: &mut Guest<'_>, which: Directory) -> Result<(u32, u32), Halt> {
        // 数とディレクトリの位置。PE32+ は 16 バイト後ろ。
        let (count_at, table_at) = if u16::from_le_bytes(guest.read(self.nt.wrapping_add(24))?) == 0x20B { (132, 136) } else { (116, 120) };
        let [count] = guest.words(self.nt.wrapping_add(count_at))?;
        let which = which.number();
        if which >= count {
            return Ok((0, 0));
        }
        let [rva, size] = guest.words(self.nt.wrapping_add(table_at).wrapping_add(which.wrapping_mul(8)))?;
        Ok((rva, size))
    }

    /// 名前の表の順の export。名前の無い export のある像は断る。
    ///
    /// # Errors
    ///
    /// 表を読めない、名前の無い export。
    pub fn exports(&self, guest: &mut Guest<'_>) -> Result<Vec<Export>, Halt> {
        let (rva, size) = self.directory(guest, Directory::Export)?;
        if size == 0 {
            return Ok(Vec::new());
        }
        let [functions, names, function_table, name_table, ordinal_table] = guest.words(self.place(rva).wrapping_add(20))?;
        if functions > EXPORT_LIMIT || names > EXPORT_LIMIT {
            return Err(Halt::Refused(ImagehlpCase::UnnamedExports.into()));
        }
        let mut named = vec![false; sake_num::host_len(functions)];
        let mut found = Vec::new();
        for at in 0..names {
            let ordinal = u16::from_le_bytes(guest.read(self.place(ordinal_table).wrapping_add(at.wrapping_mul(2)))?);
            if let Some(seen) = named.get_mut(usize::from(ordinal)) {
                *seen = true;
            }
            let [function] = guest.words(self.place(function_table).wrapping_add(u32::from(ordinal).wrapping_mul(4)))?;
            let [name] = guest.words(self.place(name_table).wrapping_add(at.wrapping_mul(4)))?;
            if function != 0 {
                found.push(Export { rva: function, index: at.wrapping_add(1), name });
            }
        }
        for (ordinal, seen) in (0_u32..).zip(named) {
            let [function] = guest.words(self.place(function_table).wrapping_add(ordinal.wrapping_mul(4)))?;
            if !seen && function != 0 {
                return Err(Halt::Refused(ImagehlpCase::UnnamedExports.into()));
            }
        }
        Ok(found)
    }

    /// 位置 `rva` の NUL で終わる名前。
    ///
    /// # Errors
    ///
    /// 読めない名前、長すぎる名前。
    pub fn name(&self, guest: &mut Guest<'_>, rva: u32) -> Result<Vec<u8>, Halt> {
        guest.c_string(self.place(rva), NAME_LIMIT)?.ok_or(Halt::Refused(ImagehlpCase::LongExportName.into()))
    }

    /// CodeView の記録にある PDB のパス。
    ///
    /// # Errors
    ///
    /// 記録を読めない、像に写されていない記録。
    pub fn pdb(&self, guest: &mut Guest<'_>) -> Result<Option<Vec<u8>>, Halt> {
        let (rva, size) = self.directory(guest, Directory::Debug)?;
        for at in (0..size / 28).take(64) {
            let entry = self.place(rva).wrapping_add(at.wrapping_mul(28));
            let [kind, _, data] = guest.words(entry.wrapping_add(12))?;
            if kind != 2 {
                continue;
            }
            if data == 0 {
                return Err(Halt::Refused(ImagehlpCase::UnmappedDebugData.into()));
            }
            if guest.read::<4>(self.place(data))? == *b"RSDS" {
                // 印と GUID と世代の後ろがパス。
                return Ok(Some(self.name(guest, data.wrapping_add(24))?));
            }
        }
        Ok(None)
    }
}
