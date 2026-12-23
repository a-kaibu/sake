//! 根の署名 (root signature) の規則: 記述の型、検査 ([`verify`])、塊の中の RTS0 の読み書き ([`rts0`])。
//!
//! どれもゲストのメモリに触れない純な関数で、規則と知らせの文は Windows 実機の出力 (guest/d3d12root.golden と
//! guest/d3d12back.golden) で確かめる。版 1.0 と 1.1 の記述は 1.2 の形 ([`Root`]) に直してから扱う (Windows も同じ順で、
//! 直せない種類のパラメーターは知らせの文が無い)。

pub(super) mod desc;
#[cfg(kani)]
mod proofs;
pub(super) mod rts0;
mod text;
pub(super) mod verify;

/// D3D_ROOT_SIGNATURE_VERSION。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Version {
    /// 1.0: 記述子と範囲の旗が無い。
    V10,
    /// 1.1: 記述子と範囲の旗がある。
    V11,
    /// 1.2: サンプラーの旗もある。
    V12,
}

impl Version {
    /// 全ての版。
    pub(super) const ALL: [Version; 3] = [Version::V10, Version::V11, Version::V12];

    /// 番号 `number` の版。
    ///
    /// # 契約
    /// - 拒む: 1〜3 でなければ `None`
    /// - 後: [`Version::number`] の逆 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_versions_round_trip)
    ///
    /// 篩型で絞らない: ゲストの渡す番号はどの値でも
    #[flux_rs::spec(fn(u32) -> Option<Version>)]
    pub(super) const fn of(number: u32) -> Option<Version> {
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
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn number(self) -> u32 {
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
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn flagged(self) -> bool {
        matches!(self, Version::V11 | Version::V12)
    }

    /// サンプラーが旗を持つ版か。
    ///
    /// # 契約
    /// - 後: 1.2 なら真 @test(sake::guests d3d12root::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn sampler_flagged(self) -> bool {
        matches!(self, Version::V12)
    }
}

/// 登録の族 (シェーダーの b・t・u・s)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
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
pub(super) enum Descriptor {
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
    #[flux_rs::spec(fn(u32) -> Option<Descriptor>)]
    pub(super) const fn of(number: u32) -> Option<Descriptor> {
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
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn number(self) -> u32 {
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
    #[flux_rs::spec(fn(Self) -> Class)]
    const fn class(self) -> Class {
        match self {
            Descriptor::Cbv => Class::Cbv,
            Descriptor::Srv => Class::Srv,
            Descriptor::Uav => Class::Uav,
        }
    }
}

/// 数の無い範囲の記述子の数 (最後の登録まで続く)。
pub(super) const UNBOUNDED: u32 = u32::MAX;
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
pub(super) struct Range {
    /// RangeType (検査の前なのでどの値でも)。
    pub(super) kind: u32,
    /// NumDescriptors。
    pub(super) count: u32,
    /// BaseShaderRegister。
    pub(super) base: u32,
    /// RegisterSpace。
    pub(super) space: u32,
    /// Flags。
    pub(super) flags: u32,
    /// OffsetInDescriptorsFromTableStart。
    pub(super) offset: u32,
}

impl Range {
    /// 版 1.0 の範囲 (旗が無い) を 1.1 の意味に直すときの旗。
    ///
    /// # 契約
    /// - 後: サンプラーの範囲は DESCRIPTORS_VOLATILE、他は DATA_VOLATILE も @test(sake::guests d3d12back::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡す種類はどの値でも
    #[flux_rs::spec(fn(u32) -> u32)]
    pub(super) const fn unflagged(kind: u32) -> u32 {
        if kind == RANGE_SAMPLER { DESCRIPTORS_VOLATILE } else { DESCRIPTORS_VOLATILE | DATA_VOLATILE }
    }
}

/// パラメーターの中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Body {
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
pub(super) type Asked = Result<Body, u32>;

/// 版 1.0 の根の記述子を 1.1 の意味に直すときの旗。
pub(super) const DESCRIPTOR_UNFLAGGED: u32 = DATA_VOLATILE;

/// 根のパラメーター (D3D12_ROOT_PARAMETER1)。`B` は検査の前なら [`Asked`]、後なら [`Body`]。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Parameter<B> {
    /// ShaderVisibility (検査の前なのでどの値でも)。
    pub(super) visibility: u32,
    /// 中身。
    pub(super) body: B,
}

/// 静的なサンプラー (D3D12_STATIC_SAMPLER_DESC1)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Sampler {
    /// Filter。
    pub(super) filter: u32,
    /// AddressU・AddressV・AddressW。
    pub(super) address: [u32; 3],
    /// MipLODBias (単精度のビット)。
    pub(super) bias: u32,
    /// MaxAnisotropy。
    pub(super) anisotropy: u32,
    /// ComparisonFunc。
    pub(super) comparison: u32,
    /// BorderColor。
    pub(super) border: u32,
    /// MinLOD (単精度のビット)。
    pub(super) min_lod: u32,
    /// MaxLOD (単精度のビット)。
    pub(super) max_lod: u32,
    /// ShaderRegister。
    pub(super) reg: u32,
    /// RegisterSpace。
    pub(super) space: u32,
    /// ShaderVisibility。
    pub(super) visibility: u32,
    /// Flags (1.0 と 1.1 では 0)。
    pub(super) flags: u32,
}

impl Sampler {
    /// 旗の前の 13 語 (構造体と RTS0 で同じ並び) と旗から。
    ///
    /// # 契約
    /// - 後: [`Sampler::words`] の逆 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_sampler_words_round_trip)
    ///
    /// 篩型で絞らない: 欄はどの値でも (検査の前)
    #[flux_rs::spec(fn([u32; 13], u32) -> Sampler)]
    pub(super) const fn of(words: [u32; 13], flags: u32) -> Sampler {
        let [filter, u, v, w, bias, anisotropy, comparison, border, min_lod, max_lod, reg, space, visibility] = words;
        Sampler { filter, address: [u, v, w], bias, anisotropy, comparison, border, min_lod, max_lod, reg, space, visibility, flags }
    }

    /// 旗の前の 13 語。
    ///
    /// # 契約
    /// - 後: d3d12.h の宣言の順の欄 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_sampler_words_round_trip)
    ///
    /// 篩型で絞らない: 欄を写すだけ
    #[flux_rs::spec(fn(&Self) -> [u32; 13])]
    pub(super) const fn words(&self) -> [u32; 13] {
        let [u, v, w] = self.address;
        [self.filter, u, v, w, self.bias, self.anisotropy, self.comparison, self.border, self.min_lod, self.max_lod, self.reg, self.space, self.visibility]
    }
}

/// 根の署名の記述 (D3D12_ROOT_SIGNATURE_DESC2)。`B` は [`Parameter`] と同じ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Root<B> {
    /// パラメーター。
    pub(super) parameters: Vec<Parameter<B>>,
    /// 静的なサンプラー。
    pub(super) samplers: Vec<Sampler>,
    /// D3D12_ROOT_SIGNATURE_FLAGS。
    pub(super) flags: u32,
}
