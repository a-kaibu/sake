//! WinVerifyTrust へ渡す構造体 (WINTRUST_DATA と WINTRUST_FILE_INFO) の欄の読み方。番地の幅で位置が違う。

use sake_kernel32_core::word::Word;

pub mod verify;
#[cfg(test)]
mod tests;

/// WINTRUST_DATA (pSignatureSettings の無い形)。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Data {
    /// cbStruct。
    pub size: u32,
    /// pPolicyCallbackData。
    pub policy: u64,
    /// pSIPClientData。
    pub sip: u64,
    /// dwUIChoice。
    pub ui: u32,
    /// fdwRevocationChecks。
    pub revocation: u32,
    /// dwUnionChoice。
    pub choice: u32,
    /// pFile。
    pub file: u64,
    /// dwStateAction。
    pub action: u32,
    /// hWVTStateData。
    pub state: u64,
    /// pwszURLReference。
    pub url: u64,
    /// dwProvFlags。
    pub flags: u32,
    /// dwUIContext。
    pub context: u32,
}

/// WINTRUST_FILE_INFO。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileInfo {
    /// cbStruct。
    pub size: u32,
    /// pcwszFilePath。
    pub path: u64,
    /// hFile。
    pub handle: u64,
    /// pgKnownSubject。
    pub subject: u64,
}

/// WINTRUST_DATA の大きさ。
#[must_use]
pub const fn data_size(word: Word) -> u32 {
    match word {
        Word::Narrow => 48,
        Word::Wide => 80,
    }
}

/// 番地 `data` の WINTRUST_DATA の hWVTStateData の番地。番地の尽きる所は `None`。
#[must_use]
pub const fn state_at(word: Word, data: u32) -> Option<u32> {
    data.checked_add(match word {
        Word::Narrow => 32,
        Word::Wide => 56,
    })
}

/// WINTRUST_FILE_INFO の大きさ。
#[must_use]
pub const fn file_size(word: Word) -> u32 {
    match word {
        Word::Narrow => 16,
        Word::Wide => 32,
    }
}

/// 欄を順に読む。欄はその大きさの境にある。
struct Fields<'a> {
    bytes: &'a [u8],
    word: Word,
    at: usize,
}

impl Fields<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let start = self.at.checked_next_multiple_of(N)?;
        let end = start.checked_add(N)?;
        let found = self.bytes.get(start..end)?.try_into().ok()?;
        self.at = end;
        Some(found)
    }

    fn dword(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }

    fn pointer(&mut self) -> Option<u64> {
        match self.word {
            Word::Narrow => self.dword().map(u64::from),
            Word::Wide => self.take().map(u64::from_le_bytes),
        }
    }
}

/// `bytes` の WINTRUST_DATA。足りなければ `None`。
#[must_use]
pub fn data(word: Word, bytes: &[u8]) -> Option<Data> {
    let mut fields = Fields { bytes, word, at: 0 };
    Some(Data {
        size: fields.dword()?,
        policy: fields.pointer()?,
        sip: fields.pointer()?,
        ui: fields.dword()?,
        revocation: fields.dword()?,
        choice: fields.dword()?,
        file: fields.pointer()?,
        action: fields.dword()?,
        state: fields.pointer()?,
        url: fields.pointer()?,
        flags: fields.dword()?,
        context: fields.dword()?,
    })
}

/// `bytes` の WINTRUST_FILE_INFO。足りなければ `None`。
#[must_use]
pub fn file_info(word: Word, bytes: &[u8]) -> Option<FileInfo> {
    let mut fields = Fields { bytes, word, at: 0 };
    let size = fields.dword()?;
    Some(FileInfo { size, path: fields.pointer()?, handle: fields.pointer()?, subject: fields.pointer()? })
}
