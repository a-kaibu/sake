//! 根の署名 (root signature) の規則: 記述の型、検査 ([`verify`])、塊の中の RTS0 の読み書き ([`rts0`])。
//!
//! どれもゲストのメモリに触れない純な関数で、規則と知らせの文は Windows 実機の出力 (guest/d3d12root.golden と
//! guest/d3d12back.golden) で確かめる。版 1.0 と 1.1 の記述は 1.2 の形 ([`Root`]) に直してから扱う (Windows も同じ順で、
//! 直せない種類のパラメーターは知らせの文が無い)。

use sake_save::Save;

pub mod desc;
#[cfg(kani)]
mod proofs;
pub mod rts0;
mod text;
pub mod verify;

/// D3D_ROOT_SIGNATURE_VERSION。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Version {
    /// 1.0: 記述子と範囲の旗が無い。
    #[save(1)]
    V10,
    /// 1.1: 記述子と範囲の旗がある。
    #[save(2)]
    V11,
    /// 1.2: サンプラーの旗もある。
    #[save(3)]
    V12,
}

impl Version {
    /// 全ての版。
    pub const ALL: [Version; 3] = [Version::V10, Version::V11, Version::V12];

    /// 番号 `number` の版。
    ///
    /// # 契約
    /// - 拒む: 1〜3 でなければ `None`
    /// - 後: [`Version::number`] の逆 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_versions_round_trip)
    ///
    /// 篩型で絞らない: ゲストの渡す番号はどの値でも
    #[must_use]
    pub const fn of(number: u32) -> Option<Version> {
        match number {
            1 => Some(Version::V10),
            2 => Some(Version::V11),
            3 => Some(Version::V12),
            _ => None,
        }
    }

    /// 構造体と RTS0 に書く番号。
    ///
    /// # 契約
    /// - 後: 1.0 は 1、1.1 は 2、1.2 は 3 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_versions_round_trip)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Version::V10 => 1,
            Version::V11 => 2,
            Version::V12 => 3,
        }
    }

    /// 記述子と範囲が旗を持つ版か。
    ///
    /// # 契約
    /// - 後: 1.1 と 1.2 なら真 @test(sake::guests d3d12root::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    #[must_use]
    pub const fn flagged(self) -> bool {
        matches!(self, Version::V11 | Version::V12)
    }

    /// サンプラーが旗を持つ版か。
    ///
    /// # 契約
    /// - 後: 1.2 なら真 @test(sake::guests d3d12root::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    #[must_use]
    pub const fn sampler_flagged(self) -> bool {
        matches!(self, Version::V12)
    }
}

/// 登録の族 (シェーダーの b・t・u・s)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// t の登録。
    Srv,
    /// u の登録。
    Uav,
    /// b の登録。
    Cbv,
    /// s の登録。
    Sampler,
}

/// 根の記述子の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Descriptor {
    /// D3D12_ROOT_PARAMETER_TYPE_CBV。
    Cbv,
    /// D3D12_ROOT_PARAMETER_TYPE_SRV。
    Srv,
    /// D3D12_ROOT_PARAMETER_TYPE_UAV。
    Uav,
}

impl Descriptor {
    /// D3D12_ROOT_PARAMETER_TYPE が `number` の記述子。
    ///
    /// # 契約
    /// - 拒む: 2〜4 でなければ `None`
    /// - 後: [`Descriptor::number`] の逆 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_descriptors_round_trip)
    ///
    /// 篩型で絞らない: ゲストの渡す番号はどの値でも
    #[must_use]
    pub const fn of(number: u32) -> Option<Descriptor> {
        match number {
            2 => Some(Descriptor::Cbv),
            3 => Some(Descriptor::Srv),
            4 => Some(Descriptor::Uav),
            _ => None,
        }
    }

    /// D3D12_ROOT_PARAMETER_TYPE の値。
    ///
    /// # 契約
    /// - 後: CBV は 2、SRV は 3、UAV は 4 @test(sake::guests d3d12root::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Descriptor::Cbv => 2,
            Descriptor::Srv => 3,
            Descriptor::Uav => 4,
        }
    }

    /// 結びつく登録の族。
    ///
    /// # 契約
    /// - 後: 同じ名前の族 @test(sake::guests d3d12root::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    const fn class(self) -> Class {
        match self {
            Descriptor::Cbv => Class::Cbv,
            Descriptor::Srv => Class::Srv,
            Descriptor::Uav => Class::Uav,
        }
    }
}

/// 数の無い範囲の記述子の数 (最後の登録まで続く)。
pub const UNBOUNDED: u32 = u32::MAX;
/// D3D12_DESCRIPTOR_RANGE_OFFSET_APPEND。
const APPEND: u32 = u32::MAX;
/// D3D12_DESCRIPTOR_RANGE_TYPE_SAMPLER。
const RANGE_SAMPLER: u32 = 3;
/// D3D12_DESCRIPTOR_RANGE_FLAG_DESCRIPTORS_VOLATILE。
const DESCRIPTORS_VOLATILE: u32 = 1;
/// DATA_VOLATILE (記述子と範囲の旗で同じ値)。
const DATA_VOLATILE: u32 = 2;

/// 表の中の記述子の範囲 (D3D12_DESCRIPTOR_RANGE1)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    /// RangeType (検査の前なのでどの値でも)。
    pub kind: u32,
    /// NumDescriptors。
    pub count: u32,
    /// BaseShaderRegister。
    pub base: u32,
    /// RegisterSpace。
    pub space: u32,
    /// Flags。
    pub flags: u32,
    /// OffsetInDescriptorsFromTableStart。
    pub offset: u32,
}

impl Range {
    /// 版 1.0 の範囲 (旗が無い) を 1.1 の意味に直すときの旗。
    ///
    /// # 契約
    /// - 後: サンプラーの範囲は DESCRIPTORS_VOLATILE、他は DATA_VOLATILE も @test(sake::guests d3d12back::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡す種類はどの値でも
    #[must_use]
    pub const fn unflagged(kind: u32) -> u32 {
        if kind == RANGE_SAMPLER { DESCRIPTORS_VOLATILE } else { DESCRIPTORS_VOLATILE | DATA_VOLATILE }
    }
}

/// パラメーターの中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// 記述子の表。
    Table(Vec<Range>),
    /// 32 ビットの定数。
    Constants {
        /// ShaderRegister。
        reg: u32,
        /// RegisterSpace。
        space: u32,
        /// Num32BitValues。
        count: u32,
    },
    /// 根の記述子。
    Descriptor {
        /// 種類。
        kind: Descriptor,
        /// ShaderRegister。
        reg: u32,
        /// RegisterSpace。
        space: u32,
        /// Flags。
        flags: u32,
    },
}

/// ゲストの渡したパラメーターの中身: 中身か、知らない ParameterType (検査が見える段の後で知らせる)。
pub type Asked = Result<Body, u32>;

/// 版 1.0 の根の記述子を 1.1 の意味に直すときの旗。
pub const DESCRIPTOR_UNFLAGGED: u32 = DATA_VOLATILE;

/// 根のパラメーター (D3D12_ROOT_PARAMETER1)。`B` は検査の前なら [`Asked`]、後なら [`Body`]。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parameter<B> {
    /// ShaderVisibility (検査の前なのでどの値でも)。
    pub visibility: u32,
    /// 中身。
    pub body: B,
}

/// 静的なサンプラー (D3D12_STATIC_SAMPLER_DESC1)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sampler {
    /// Filter。
    pub filter: u32,
    /// AddressU・AddressV・AddressW。
    pub address: [u32; 3],
    /// MipLODBias (単精度のビット)。
    pub bias: u32,
    /// MaxAnisotropy。
    pub anisotropy: u32,
    /// ComparisonFunc。
    pub comparison: u32,
    /// BorderColor。
    pub border: u32,
    /// MinLOD (単精度のビット)。
    pub min_lod: u32,
    /// MaxLOD (単精度のビット)。
    pub max_lod: u32,
    /// ShaderRegister。
    pub reg: u32,
    /// RegisterSpace。
    pub space: u32,
    /// ShaderVisibility。
    pub visibility: u32,
    /// Flags (1.0 と 1.1 では 0)。
    pub flags: u32,
}

impl Sampler {
    /// 旗の前の 13 語 (構造体と RTS0 で同じ並び) と旗から。
    ///
    /// # 契約
    /// - 後: [`Sampler::words`] の逆 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_sampler_words_round_trip)
    ///
    /// 篩型で絞らない: 欄はどの値でも (検査の前)
    #[must_use]
    pub const fn of(words: [u32; 13], flags: u32) -> Sampler {
        let [filter, u, v, w, bias, anisotropy, comparison, border, min_lod, max_lod, reg, space, visibility] = words;
        Sampler { filter, address: [u, v, w], bias, anisotropy, comparison, border, min_lod, max_lod, reg, space, visibility, flags }
    }

    /// 旗の前の 13 語。
    ///
    /// # 契約
    /// - 後: d3d12.h の宣言の順の欄 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_sampler_words_round_trip)
    ///
    /// 篩型で絞らない: 欄を写すだけ
    #[must_use]
    pub const fn words(&self) -> [u32; 13] {
        let [u, v, w] = self.address;
        [self.filter, u, v, w, self.bias, self.anisotropy, self.comparison, self.border, self.min_lod, self.max_lod, self.reg, self.space, self.visibility]
    }
}

/// 根の署名の記述 (D3D12_ROOT_SIGNATURE_DESC2)。`B` は [`Parameter`] と同じ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root<B> {
    /// パラメーター。
    pub parameters: Vec<Parameter<B>>,
    /// 静的なサンプラー。
    pub samplers: Vec<Sampler>,
    /// D3D12_ROOT_SIGNATURE_FLAGS。
    pub flags: u32,
}

/// ゲストのヒープの一つのブロックに、版の順で並べた記述の置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// それぞれの記述の、ブロックの初めからの位置。
    pub offsets: [u32; 3],
    /// ブロックの大きさ。
    pub len: u32,
}

impl Layout {
    /// 大きさ `sizes` の三つの記述を、間を空けずに並べる。
    ///
    /// # 契約
    /// - 拒む: 合わせた大きさが 32 ビットに収まらなければ None
    /// - 後: 位置は前の記述の終わりで、大きさは和 @test(three_descriptions_are_laid_end_to_end)
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[must_use]
    pub fn of(sizes: [usize; 3]) -> Option<Layout> {
        let mut offsets = [0u32; 3];
        let mut len = 0u32;
        for (offset, size) in offsets.iter_mut().zip(sizes) {
            *offset = len;
            len = len.checked_add(u32::try_from(size).ok()?)?;
        }
        Some(Layout { offsets, len })
    }

    /// ブロックを `block` に取ったときの、三つの記述の番地。
    ///
    /// # 契約
    /// - 拒む: 番地が 32 ビットを超えるなら None
    /// - 後: `block` と位置の和 @test(three_descriptions_are_laid_end_to_end)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[must_use]
    pub fn placed(self, block: u32) -> Option<[u32; 3]> {
        let mut at = [0u32; 3];
        for (place, offset) in at.iter_mut().zip(self.offsets) {
            *place = block.checked_add(offset)?;
        }
        Some(at)
    }
}

/// 要素 `each` バイトが `count` 個の並び。
#[derive(Clone, Copy)]
pub struct Elements {
    /// 要素の数。
    pub count: u32,
    /// 一つの大きさ。
    pub each: u32,
}

impl Elements {
    /// 並び全体のバイト数。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ None
    /// - 後: 数と大きさの積 @test(an_array_is_as_long_as_its_elements)
    ///
    /// 篩型で絞らない: 数と大きさはどの値でも
    #[must_use]
    pub const fn bytes(self) -> Option<u32> {
        self.count.checked_mul(self.each)
    }
}

#[cfg(test)]
#[path = "root/tests.rs"]
mod tests;
