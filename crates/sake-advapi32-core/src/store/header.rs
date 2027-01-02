//! CREDENTIAL と CREDENTIAL_ATTRIBUTE の欄。番地の欄は、呼んだ側の番地の幅 (4 か 8 バイト) で置かれる。

use sake_winapi::word::Word;

/// `bytes` の `at` バイト目の DWORD。
fn dword(bytes: &[u8], at: usize) -> Option<u32> {
    bytes.get(at..)?.first_chunk::<4>().map(|four| u32::from_le_bytes(*four))
}

/// `bytes` の `at` バイト目の番地。4 GiB より先は `None`。
fn pointer(bytes: &[u8], at: usize, word: Word) -> Option<u32> {
    if word.is_wide() {
        u32::try_from(u64::from_le_bytes(bytes.get(at..)?.first_chunk().copied()?)).ok()
    } else {
        dword(bytes, at)
    }
}

/// CREDENTIAL の欄 (LastWritten の他)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Header {
    /// Flags。
    pub flags: u32,
    /// Type。
    pub kind: u32,
    /// TargetName の番地。
    pub target: u32,
    /// Comment の番地。
    pub comment: u32,
    /// CredentialBlobSize。
    pub size: u32,
    /// CredentialBlob の番地。
    pub blob: u32,
    /// Persist。
    pub persist: u32,
    /// AttributeCount。
    pub count: u32,
    /// Attributes の番地。
    pub list: u32,
    /// TargetAlias の番地。
    pub alias: u32,
    /// UserName の番地。
    pub user: u32,
}

impl Header {
    /// 32 ビットの 52 バイトか、x64 の 80 バイトから読む。
    ///
    /// # 契約
    /// - 拒む: 足りないバイトと、4 GiB より先の番地は `None`
    /// - 後: 並べたブロックの欄がそのまま戻る @test(every_pointer_leads_to_its_content) @test(sake::guests x64credstore::the_default_host_matches_windows)
    #[must_use]
    pub fn read(bytes: &[u8], word: Word) -> Option<Self> {
        let [target, comment, size, blob, persist, count, list, alias, user] =
            if word.is_wide() { [8, 16, 32, 40, 48, 52, 56, 64, 72] } else { [8, 12, 24, 28, 32, 36, 40, 44, 48] };
        Some(Self {
            flags: dword(bytes, 0)?,
            kind: dword(bytes, 4)?,
            target: pointer(bytes, target, word)?,
            comment: pointer(bytes, comment, word)?,
            size: dword(bytes, size)?,
            blob: pointer(bytes, blob, word)?,
            persist: dword(bytes, persist)?,
            count: dword(bytes, count)?,
            list: pointer(bytes, list, word)?,
            alias: pointer(bytes, alias, word)?,
            user: pointer(bytes, user, word)?,
        })
    }
}

/// CREDENTIAL_ATTRIBUTE の欄。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// Keyword の番地。
    pub keyword: u32,
    /// Flags。
    pub flags: u32,
    /// ValueSize。
    pub size: u32,
    /// Value の番地。
    pub value: u32,
}

impl Row {
    /// 32 ビットの 16 バイトか、x64 の 24 バイトから読む。
    ///
    /// # 契約
    /// - 拒む: 足りないバイトと、4 GiB より先の番地は `None`
    /// - 後: 並べたブロックの欄がそのまま戻る @test(every_pointer_leads_to_its_content) @test(sake::guests x64credstore::the_default_host_matches_windows)
    #[must_use]
    pub fn read(bytes: &[u8], word: Word) -> Option<Self> {
        let [flags, size, value] = if word.is_wide() { [8, 12, 16] } else { [4, 8, 12] };
        Some(Self { keyword: pointer(bytes, 0, word)?, flags: dword(bytes, flags)?, size: dword(bytes, size)?, value: pointer(bytes, value, word)? })
    }
}
