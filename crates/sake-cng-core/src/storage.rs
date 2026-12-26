//! 鍵の保管の提供者 (ncrypt の Microsoft Software Key Storage Provider): 開く答え、対応するアルゴリズムの表、
//! 開いた提供者の表。全て Windows 実機 (guest/ncrypt.golden) で測った。

use sake_ordered::BTreeSet;
use sake_save::Save;

/// ERROR_SUCCESS。
pub const SUCCESS: u32 = 0;
/// STATUS_NOT_FOUND (知らない提供者の名前を開く)。
pub const NOT_FOUND: u32 = 0xC000_0225;
/// NTE_BAD_FLAGS。
pub const BAD_FLAGS: u32 = 0x8009_0009;
/// NTE_INVALID_HANDLE。
pub const INVALID_HANDLE: u32 = 0x8009_0026;
/// NTE_INVALID_PARAMETER。
pub const INVALID_PARAMETER: u32 = 0x8009_0027;
/// NTE_NOT_SUPPORTED。
pub const NOT_SUPPORTED: u32 = 0x8009_0029;
/// HRESULT_FROM_WIN32(RPC_X_NULL_REF_POINTER): NULL のアルゴリズムの名前。
pub const NULL_REF: u32 = 0x8007_06F4;

/// NCRYPT_SILENT_FLAG。測った中でどの関数も受ける旗。
const SILENT: u32 = 0x40;

/// ソフトウェアの提供者の名前。大文字と小文字は区別しない。
const SOFTWARE: &str = "Microsoft Software Key Storage Provider";

/// 渡す提供者のハンドルの始まりと間隔。他の種類のハンドルと重ならない値。
const FIRST: u32 = 0x4E43_0000;
/// 間隔。
const STEP: u32 = 0x10;

/// 旗が測った中で受けるものだけなら真。
///
/// # 契約
/// - 後: 0 と NCRYPT_SILENT_FLAG だけ真 @test(only_the_silent_flag_is_accepted)
#[must_use]
pub const fn flags_accepted(flags: u32) -> bool {
    flags & !SILENT == 0
}

/// `NCryptOpenStorageProvider` の答え。`name` が `None` は NULL。
///
/// # 契約
/// - 後: NULL か空かソフトウェアの提供者の名前で、旗が受けるものなら SUCCESS、知らない名前は NOT_FOUND (旗より先)、他の旗は BAD_FLAGS
///   @test(open_answers_by_name_then_flags) @test(sake::guests ncrypt::the_default_host_matches_windows)
#[must_use]
pub fn open_status(name: Option<&[u16]>, flags: u32) -> u32 {
    let known = name.is_none_or(|name| name.is_empty() || same_letters(name, SOFTWARE));
    match (known, flags_accepted(flags)) {
        (false, _) => NOT_FOUND,
        (true, false) => BAD_FLAGS,
        (true, true) => SUCCESS,
    }
}

/// UTF-16 の `units` が、ASCII の大文字と小文字を区別せず `text` と同じか。
fn same_letters(units: &[u16], text: &str) -> bool {
    units.len() == text.len() && units.iter().zip(text.bytes()).all(|(unit, byte)| u8::try_from(*unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(&byte)))
}

/// NCryptAlgorithmName の一行。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageAlgorithm {
    /// 名前。大文字と小文字を区別する。
    pub name: &'static str,
    /// dwClass。
    pub class: u32,
    /// dwAlgOperations。
    pub operations: u32,
}

/// 秘密の共有の鍵の dwClass。
const SECRET_AGREEMENT_CLASS: u32 = 4;
/// NCRYPT_SECRET_AGREEMENT_OPERATION。
const SECRET_AGREEMENT: u32 = 8;

impl StorageAlgorithm {
    /// 列挙で、この行を選ぶ操作。秘密の共有の鍵は、署名の操作も持つと答えても、秘密の共有でだけ選ばれる。
    const fn selected_by(self) -> u32 {
        if self.class == SECRET_AGREEMENT_CLASS { SECRET_AGREEMENT } else { self.operations }
    }
}

const fn row(name: &'static str, class: u32, operations: u32) -> StorageAlgorithm {
    StorageAlgorithm { name, class, operations }
}

/// 提供者の持つアルゴリズム (列挙の順)。
pub static ALGORITHMS: [StorageAlgorithm; 25] = [
    row("RSA", 3, 0x14),
    row("DH", 4, 8),
    row("DSA", 5, 0x10),
    row("ECDH", 4, 0x18),
    row("ECDH_P256", 4, 0x18),
    row("ECDH_P384", 4, 0x18),
    row("ECDH_P521", 4, 0x18),
    row("ECDSA", 5, 0x10),
    row("ECDSA_P256", 5, 0x10),
    row("ECDSA_P384", 5, 0x10),
    row("ECDSA_P521", 5, 0x10),
    row("AES", 1, 1),
    row("RC2", 1, 1),
    row("3DES", 1, 1),
    row("DES", 1, 1),
    row("DESX", 1, 1),
    row("3DES_112", 1, 1),
    row("SP800_108_CTR_HMAC", 7, 0x40),
    row("SP800_56A_CONCAT", 7, 0x40),
    row("PBKDF2", 7, 0x40),
    row("CAPI_KDF", 7, 0x40),
    row("ML-DSA", 5, 0x10),
    row("Composite-ML-DSA", 5, 0x10),
    row("ML-KEM", 8, 0x80),
    row("Composite-ML-KEM", 8, 0x80),
];

/// `NCryptIsAlgSupported` の答え。
///
/// # 契約
/// - 後: 受けない旗は BAD_FLAGS、表の名前 (大文字と小文字を区別する) は SUCCESS、他は NOT_SUPPORTED
///   @test(a_name_is_supported_exactly_when_listed) @test(sake::guests ncrypt::the_default_host_matches_windows)
#[must_use]
pub fn supported_status(name: &[u16], flags: u32) -> u32 {
    if !flags_accepted(flags) {
        return BAD_FLAGS;
    }
    if ALGORITHMS.iter().any(|algorithm| name.iter().copied().eq(algorithm.name.encode_utf16())) { SUCCESS } else { NOT_SUPPORTED }
}

/// `NCryptEnumAlgorithms` の引数。
#[derive(Debug, Clone, Copy)]
pub struct Enumeration {
    /// dwAlgOperations。0 は全て。
    pub operations: u32,
    /// dwFlags。
    pub flags: u32,
}

/// `NCryptEnumAlgorithms` の並べるアルゴリズム。`operations` が 0 は全て。
///
/// # 契約
/// - 拒む: 受けない旗は BAD_FLAGS、どの行の操作にも当たらない `operations` は NOT_SUPPORTED
/// - 後: 選ぶ操作の一つでも当たる行を表の順に @test(listing_keeps_the_rows_sharing_an_operation)
pub fn listed(Enumeration { operations, flags }: Enumeration) -> Result<Vec<&'static StorageAlgorithm>, u32> {
    if !flags_accepted(flags) {
        return Err(BAD_FLAGS);
    }
    let found: Vec<_> = ALGORITHMS.iter().filter(|algorithm| operations == 0 || algorithm.selected_by() & operations != 0).collect();
    if found.is_empty() { Err(NOT_SUPPORTED) } else { Ok(found) }
}

/// NCryptAlgorithmName の一つのバイト数 (32 ビット)。
const ENTRY: usize = 16;

/// 番地 `base` に置く、`rows` の NCryptAlgorithmName の並びと、その後ろの名前。
///
/// # 契約
/// - 拒む: 番地が 32 ビットを越えるなら `None`
/// - 後: 各行は名前の番地・dwClass・dwAlgOperations・dwFlags (0) で、名前は終わりの 0 の付いた UTF-16
///   @test(a_listing_reads_back_from_its_base)
#[must_use]
pub fn listing(rows: &[&StorageAlgorithm], base: u32) -> Option<Vec<u8>> {
    let mut entries = Vec::with_capacity(rows.len().saturating_mul(ENTRY));
    let mut names = Vec::new();
    let mut at = u32::try_from(rows.len().saturating_mul(ENTRY)).ok().and_then(|head| base.checked_add(head))?;
    for row in rows {
        entries.extend(at.to_le_bytes());
        entries.extend(row.class.to_le_bytes());
        entries.extend(row.operations.to_le_bytes());
        entries.extend(0_u32.to_le_bytes());
        let name: Vec<u8> = row.name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        at = at.checked_add(u32::try_from(name.len()).ok()?)?;
        names.extend(name);
    }
    entries.extend(names);
    Some(entries)
}

/// `NCryptEnumStorageProviders` が並べる提供者の名前。コメントは無い (NULL)。
pub const PROVIDERS: [&str; 5] = [
    SOFTWARE,
    "Microsoft Azure Integrated HSM Key Storage Provider",
    "Microsoft Passport Key Storage Provider",
    "Microsoft Platform Crypto Provider",
    "Microsoft Smart Card Key Storage Provider",
];

/// NCryptProviderName の一つのバイト数 (32 ビット)。
const PROVIDER_ENTRY: usize = 8;

/// 番地 `base` に置く、[`PROVIDERS`] の NCryptProviderName の並びと、その後ろの名前。
///
/// # 契約
/// - 拒む: 番地が 32 ビットを越えるなら `None`
/// - 後: 各行は名前の番地と NULL のコメントで、名前は終わりの 0 の付いた UTF-16 @test(a_provider_listing_reads_back_from_its_base)
#[must_use]
pub fn provider_listing(base: u32) -> Option<Vec<u8>> {
    let head = PROVIDERS.len().saturating_mul(PROVIDER_ENTRY);
    let mut entries = Vec::with_capacity(head);
    let mut names = Vec::new();
    let mut at = u32::try_from(head).ok().and_then(|head| base.checked_add(head))?;
    for name in PROVIDERS {
        entries.extend(at.to_le_bytes());
        entries.extend(0_u32.to_le_bytes());
        let units: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        at = at.checked_add(u32::try_from(units.len()).ok()?)?;
        names.extend(units);
    }
    entries.extend(names);
    Some(entries)
}

/// 開いた提供者の表。
#[derive(Debug, Default, Clone, PartialEq, Eq, Save)]
pub struct StorageProviders {
    /// 渡したハンドルの数。
    #[save(1)]
    opened: u32,
    /// 開いているハンドル。
    #[save(2)]
    live: BTreeSet<u32>,
}

impl StorageProviders {
    /// 新しいハンドルを開く。
    ///
    /// # 契約
    /// - 後: 前に渡していない、NULL でないハンドル。渡し尽くしたら `None` @test(providers_match_a_set_model)
    /// - 変える: self
    pub fn open(&mut self) -> Option<u32> {
        let handle = self.opened.checked_mul(STEP)?.checked_add(FIRST)?;
        self.opened = self.opened.checked_add(1)?;
        self.live.insert(handle);
        Some(handle)
    }

    /// `handle` が開いている提供者か。
    ///
    /// # 契約
    /// - 後: 渡して閉じていないハンドルだけ真 @test(providers_match_a_set_model)
    #[must_use]
    pub fn holds(&self, handle: u32) -> bool {
        self.live.contains(&handle)
    }

    /// `NCryptFreeObject` の答え。
    ///
    /// # 契約
    /// - 拒む: NULL でも開いてもいないハンドル (閉じたものを含む) は `None` (Windows では落ちることがある)
    /// - 後: NULL は INVALID_HANDLE、開いていれば閉じて SUCCESS @test(providers_match_a_set_model)
    /// - 変える: self
    pub fn free(&mut self, handle: u32) -> Option<u32> {
        if handle == 0 {
            return Some(INVALID_HANDLE);
        }
        self.live.remove(&handle).then_some(SUCCESS)
    }
}

#[cfg(test)]
mod tests;
