//! ファイルとディレクトリの属性 (FILE_ATTRIBUTE_* のうち、名前ごとに覚えるもの)。
//!
//! sake の記憶域は属性を持たないので、ゲストが変えた属性は実行の間だけ道筋ごとに覚える (開いているファイルの表)。
//! 覚えていない名前は、ファイルなら ARCHIVE、ディレクトリなら印の無いもの (どちらも作った直後の Windows と同じ)。
//! どの立つ所を残し、どれを捨てるかは CI の Windows (windows-2025) で測った (guest/fileattr.golden の bit.*・create.*・over.*)。

use sake_save::Save;

/// FILE_ATTRIBUTE_READONLY。
pub const READONLY: u32 = 0x1;
/// FILE_ATTRIBUTE_HIDDEN。
pub const HIDDEN: u32 = 0x2;
/// FILE_ATTRIBUTE_SYSTEM。
pub const SYSTEM: u32 = 0x4;
/// FILE_ATTRIBUTE_DIRECTORY。
pub const DIRECTORY: u32 = 0x10;
/// FILE_ATTRIBUTE_ARCHIVE。
pub const ARCHIVE: u32 = 0x20;
/// FILE_ATTRIBUTE_NORMAL (他の印の無いファイル)。
pub const NORMAL: u32 = 0x80;
/// FILE_ATTRIBUTE_TEMPORARY。
pub const TEMPORARY: u32 = 0x100;
/// FILE_ATTRIBUTE_OFFLINE。
const OFFLINE: u32 = 0x1000;
/// FILE_ATTRIBUTE_NOT_CONTENT_INDEXED。
const NOT_CONTENT_INDEXED: u32 = 0x2000;
/// FILE_ATTRIBUTE_NO_SCRUB_DATA。
const NO_SCRUB_DATA: u32 = 0x2_0000;
/// FILE_ATTRIBUTE_PINNED。
const PINNED: u32 = 0x8_0000;
/// FILE_ATTRIBUTE_UNPINNED。
const UNPINNED: u32 = 0x10_0000;

/// SetFileAttributesA が残す立つ所 (他は捨てる。guest/fileattr.golden の bit.*)。
pub const SETTABLE: u32 = READONLY | HIDDEN | SYSTEM | ARCHIVE | TEMPORARY | OFFLINE | NOT_CONTENT_INDEXED | NO_SCRUB_DATA | PINNED | UNPINNED;
/// CreateFile で作ったファイルに残る、渡した属性の立つ所 (NOT_CONTENT_INDEXED は残らない。create.*)。
const CREATABLE: u32 = READONLY | HIDDEN | SYSTEM | TEMPORARY | OFFLINE;

/// 名前が持つ属性の印 (DIRECTORY と NORMAL を除いた、`SETTABLE` の中の立つ所)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Attributes(u32);

impl Attributes {
    /// 作った直後のファイルの印 (ARCHIVE)。
    pub const FRESH_FILE: Self = Self(ARCHIVE);
    /// 作った直後のディレクトリの印 (無し)。
    pub const FRESH_DIRECTORY: Self = Self(0);

    /// SetFileAttributesA に渡した `bits` の残る印。
    ///
    /// # 契約
    /// - 後: `bits` の `SETTABLE` の立つ所だけ (NORMAL・DIRECTORY・COMPRESSED・知らない立つ所は捨てる) @test(sake::guests fileattr::the_default_host_matches_windows) @kani(attributes_keep_only_settable_bits)
    ///
    /// 篩型で絞らない: 立つ所はどの値でも (捨てるだけ)
    #[must_use]
    pub const fn set(bits: u32) -> Self {
        Self(bits & SETTABLE)
    }

    /// CreateFile で新しく作ったファイルの印 (渡した属性 `bits`)。
    ///
    /// # 契約
    /// - 後: `bits` の READONLY・HIDDEN・SYSTEM・TEMPORARY・OFFLINE と ARCHIVE @test(sake::guests fileattr::the_default_host_matches_windows) @kani(attributes_keep_only_settable_bits)
    ///
    /// 篩型で絞らない: 立つ所はどの値でも (捨てるだけ)
    #[must_use]
    pub const fn created(bits: u32) -> Self {
        Self((bits & CREATABLE) | ARCHIVE)
    }

    /// CREATE_ALWAYS で置き換えたファイルの印 (前の印に、渡した属性 `bits` の作るときに残るものと ARCHIVE を足す。over.*)。
    ///
    /// # 契約
    /// - 後: `self` と [`Attributes::created`] の和 @test(sake::guests fileattr::the_default_host_matches_windows) @kani(attributes_keep_only_settable_bits)
    ///
    /// 篩型で絞らない: 立つ所はどの値でも (足すだけ)
    #[must_use]
    pub const fn recreated(self, bits: u32) -> Self {
        Self(self.0 | Self::created(bits).0)
    }

    /// 移すか写した先のファイルの印 (ARCHIVE を足す。attr.readonly.move.to・target.copy_hidden_source.to)。
    ///
    /// # 契約
    /// - 後: `self` に ARCHIVE を足したもの @test(sake::guests fileattr::the_default_host_matches_windows) @kani(attributes_keep_only_settable_bits)
    #[must_use]
    pub const fn archived(self) -> Self {
        Self(self.0 | ARCHIVE)
    }

    /// 二つの印の和 (写した先は在った先の印を残す。guest/fileattr.golden の combo.copy_hidden_onto_marked・guest/movecopy.golden の copy.onto_temporary)。
    ///
    /// # 契約
    /// - 後: `self` と `other` の立つ所の和 @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests movecopy::the_default_host_matches_windows)
    #[must_use]
    pub const fn joined(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// 読み取り専用を外した印 (SHFileOperation が確かめ無しで上書きするか消すファイル。guest/shfileop.golden の
    /// copy over read only・delete read only)。
    ///
    /// # 契約
    /// - 後: `self` から READONLY を除いたもの @test(sake::guests shfileop::the_default_host_matches_windows)
    #[must_use]
    pub const fn writable(self) -> Self {
        Self(self.0 & !READONLY)
    }

    /// 印の立つ所 `bits` を持つか。
    ///
    /// # 契約
    /// - 後: `bits` のどれかを持つか @test(sake::guests fileattr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 立つ所はどの値でも (比べるだけ)
    #[must_use]
    pub const fn any(self, bits: u32) -> bool {
        self.0 & bits != 0
    }

    /// ファイルとしての GetFileAttributesA の答え。
    ///
    /// # 契約
    /// - 後: 印が無ければ NORMAL、あれば印 @test(sake::guests fileattr::the_default_host_matches_windows) @kani(attributes_show_normal_only_alone)
    ///
    /// 篩型で絞らない: 印はどの立つ所の組でも (そのまま答える)
    #[must_use]
    pub const fn file_bits(self) -> u32 {
        if self.0 == 0 { NORMAL } else { self.0 }
    }

    /// ディレクトリとしての GetFileAttributesA の答え。
    ///
    /// # 契約
    /// - 後: DIRECTORY と印 @test(sake::guests fileattr::the_default_host_matches_windows) @kani(attributes_show_normal_only_alone)
    ///
    /// 篩型で絞らない: 印はどの立つ所の組でも (そのまま答える)
    #[must_use]
    pub const fn directory_bits(self) -> u32 {
        DIRECTORY | self.0
    }
}

/// 道筋ごとに覚える属性 (ファイルかディレクトリか)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Marks {
    /// ファイルの印。
    #[save(1)]
    File(#[save(1)] Attributes),
    /// ディレクトリの印。
    #[save(2)]
    Directory(#[save(1)] Attributes),
}

impl Marks {
    /// 作った直後の印か (覚えていない名前と同じ答えになる)。
    ///
    /// # 契約
    /// - 後: ファイルの `FRESH_FILE` かディレクトリの `FRESH_DIRECTORY` なら真 @test(sake::guests fileattr::the_default_host_matches_windows) @kani(attributes_keep_only_settable_bits)
    #[must_use]
    pub const fn is_fresh(self) -> bool {
        match self {
            Self::File(marks) => marks.0 == Attributes::FRESH_FILE.0,
            Self::Directory(marks) => marks.0 == Attributes::FRESH_DIRECTORY.0,
        }
    }

    /// 覚えている印 `marks` がファイルの印ならそれ、他 (ディレクトリの印か覚えていない名前) は `absent`。
    ///
    /// # 契約
    /// - 後: `Some(File(a))` なら `a`、他は `absent` @test(sake::guests fileattr::the_default_host_matches_windows) @kani(attributes_keep_only_settable_bits)
    #[must_use]
    pub const fn file_or(marks: Option<Self>, absent: Attributes) -> Attributes {
        match marks {
            Some(Self::File(marks)) => marks,
            Some(Self::Directory(_)) | None => absent,
        }
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
