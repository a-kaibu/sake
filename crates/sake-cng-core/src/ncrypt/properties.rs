//! ncrypt の鍵と提供者のプロパティ (`NCryptGetProperty`・`NCryptSetProperty`)。
//!
//! 全て Windows 実機 (guest/ncryptprop.golden) で測った。測っていない使い方は `None` で答え、呼び出し側が拒む。
//! - 長さは、断った値も覚える (作る鍵は最後に受けた長さのまま)。"Block Length" は覚えた長さから、"SignatureLength" は鍵の長さから出る。
//! - "Export Policy" の 4 と 8 は、それぞれ 1 と 2 も立てる。2 が立てば秘密の部分を書き出せる。
//! - "Key Usage" に署名 (2) が無い鍵の署名は NTE_PERM。確かめと書き出しは使い道に依らない。
//! - "Name" を初めて聞いた鍵の呼び出しは、最後のエラーを 0 にする。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;


mod call;
mod read;
#[cfg(test)]
mod tests;
mod write;

pub use call::{Change, LastError, Query, Reading, null_object};
pub use read::provider_property;
pub use write::set_provider_property;

/// NCRYPT_PERSIST_FLAG と NCRYPT_PERSIST_ONLY_FLAG。
const PERSIST: u32 = 0x8000_0000;
const PERSIST_ONLY: u32 = 0x4000_0000;
/// HRESULT_FROM_WIN32(1783): 大きさのある NULL の値。
const NULL_WITH_SIZE: u32 = 0x8007_06F7;
/// NTE_BAD_DATA。
const BAD_DATA: u32 = 0x8009_0005;

/// NCRYPT_ALLOW_KEY_AGREEMENT_FLAG。
const AGREEING: u32 = 4;
/// NCRYPT_ALLOW_DECRYPT_FLAG。
const DECRYPTING: u32 = 1;
/// 鍵の使い道の全て (NCRYPT_ALLOW_ALL_USAGES)。
const ALL_USAGES: u32 = 0x00FF_FFFF;
/// NCRYPT_ALLOW_SIGNING_FLAG。
const SIGNING: u32 = 2;
/// 鍵の証明の使い道と、それと一緒に立てられる使い道。
const ATTESTATION: u32 = 0x10;
const ATTESTATION_PARTNERS: u32 = 0x20 | 0x80 | 0x4_0000;
/// 書き出しの決まりの受ける旗。
const POLICIES: u32 = 0x1F;
/// NCRYPT_ALLOW_PLAINTEXT_EXPORT_FLAG。
const PLAINTEXT_EXPORT: u32 = 2;
/// RSA の鍵の長さの範囲と刻み。
const RSA_LENGTHS: core::ops::RangeInclusive<u32> = 512..=16_384;
const RSA_STEP: u32 = 64;
/// "Lengths" の RSA の並び: 最小・最大・刻み・既定。
const RSA_SUPPORTED: [u32; 4] = [512, 16_384, 8, 1024];
/// ソフトウェアの提供者の版と実装の種類と名前の長さの上限。
const PROVIDER_VERSION: u32 = 0x0001_0000;
const PROVIDER_IMPLEMENTATION: u32 = 0x22;
const MAX_NAME: u32 = 0x104;
/// "UI Policy" と "Modified" が無いときに返す大きさ。
const UI_POLICY_SIZE: usize = 20;
const MODIFIED_SIZE: usize = 8;

/// 鍵ごとに覚えるプロパティ。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub struct Settings {
    /// 開いた提供者 (古い保存の鍵には無い)。
    #[save(1)]
    pub(super) provider: Option<u32>,
    /// "Length" に書いた値。
    #[save(2)]
    length: Option<u32>,
    /// "Key Usage"。
    #[save(3)]
    usage: u32,
    /// "Export Policy"。
    #[save(4)]
    policy: u32,
    /// "HWND Handle" に書いたバイト。
    #[save(5)]
    window: Option<Vec<u8>>,
    /// "Use Context" に書いたバイト。
    #[save(6)]
    context: Option<Vec<u8>>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { provider: None, length: None, usage: ALL_USAGES, policy: 0, window: None, context: None }
    }
}

impl Settings {
    /// 名前の付いた鍵の置き場に残るもの (長さ・使い道・書き出しの許し)。
    pub(super) fn persisted(&self) -> Self {
        Self { length: self.length, usage: self.usage, policy: self.policy, ..Self::default() }
    }

    /// 署名に使える鍵か。
    pub(super) const fn may_sign(&self) -> bool {
        self.usage & SIGNING != 0
    }

    /// 鍵の合意に使えるか。
    pub(super) const fn may_agree(&self) -> bool {
        self.usage & AGREEING != 0
    }

    /// 復号に使えるか。
    pub(super) const fn may_decrypt(&self) -> bool {
        self.usage & DECRYPTING != 0
    }

    /// 秘密の部分を書き出せるか。
    pub(super) const fn exports_private(&self) -> bool {
        self.policy & PLAINTEXT_EXPORT != 0
    }
}

/// プロパティの名前。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Property {
    /// "Length"。
    Length,
    /// "Lengths"。
    Lengths,
    /// "Algorithm Name"。
    AlgorithmName,
    /// "Algorithm Group"。
    AlgorithmGroup,
    /// "Key Usage"。
    Usage,
    /// "Export Policy"。
    Policy,
    /// "Name"。
    Name,
    /// "Block Length"。
    Block,
    /// "SignatureLength"。
    Signature,
    /// "Provider Handle"。
    Provider,
    /// "Impl Type"。
    Implementation,
    /// "Version"。
    Version,
    /// "Key Type"。
    KeyType,
    /// "HWND Handle"。
    Window,
    /// "UI Policy"。
    UiPolicy,
    /// "ECCCurveName"。
    CurveName,
    /// "Modified"。
    Modified,
    /// "Security Descr"。
    Security,
    /// "Max Name Length"。
    MaxName,
    /// "Use Context"。
    Context,
    /// 他の名前 ("Unique Name"・"Padding Schemes" を含む。大文字と小文字を区別する)。
    Other,
}

/// プロパティの名前の表。
const NAMES: [(&str, Property); 20] = [
    ("ECCCurveName", Property::CurveName),
    ("Length", Property::Length),
    ("Lengths", Property::Lengths),
    ("Algorithm Name", Property::AlgorithmName),
    ("Algorithm Group", Property::AlgorithmGroup),
    ("Key Usage", Property::Usage),
    ("Export Policy", Property::Policy),
    ("Name", Property::Name),
    ("Block Length", Property::Block),
    ("SignatureLength", Property::Signature),
    ("Provider Handle", Property::Provider),
    ("Impl Type", Property::Implementation),
    ("Version", Property::Version),
    ("Key Type", Property::KeyType),
    ("HWND Handle", Property::Window),
    ("UI Policy", Property::UiPolicy),
    ("Modified", Property::Modified),
    ("Security Descr", Property::Security),
    ("Max Name Length", Property::MaxName),
    ("Use Context", Property::Context),
];

impl Property {
    /// 名前 `name` のプロパティ。
    ///
    /// # 契約
    /// - 後: 表の名前 (大文字と小文字を区別する) はそのプロパティ、他は [`Property::Other`] @test(names_are_case_sensitive)
    #[must_use]
    pub fn named(name: &[u16]) -> Property {
        NAMES.iter().find(|(text, _)| name.iter().copied().eq(text.encode_utf16())).map(|&(_, property)| property).absent(Absent::NotFound, Property::Other)
    }
}
