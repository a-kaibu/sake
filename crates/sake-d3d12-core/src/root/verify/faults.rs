//! 検査の失敗と警告。
use super::*;

/// 検査が知らせる誤り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// 知らない根の旗 (旗の全体)。
    RootFlags(u32),
    /// 局所の署名の旗と他の旗。
    LocalCombined(u32),
    /// 知らない見える段。
    Visibility(u32, Place),
    /// 局所の署名の、ALL でない見える段。
    LocalVisibility(u32, Place),
    /// 知らない種類のパラメーター (種類、番号)。
    ParameterType(u32, u32),
    /// 根の記述子の知らない旗。
    DescriptorFlags(u32),
    /// 根の記述子の DATA_* が二つ以上。
    DescriptorData(u32),
    /// 知らない種類の範囲。
    RangeType(u32, Place),
    /// サンプラーと他の種類が混ざった表 (パラメーターの番号)。
    Mixed(u32),
    /// 記述子が 0 個の範囲。
    NoDescriptors(Place),
    /// 数の無い範囲の後に続ける範囲。
    AppendUnbounded(Place),
    /// 登録の番号が溢れる範囲 (初めの登録、数)。
    RegisterOverflow(u32, u32, Place),
    /// 表の中の位置が溢れる範囲。
    OffsetOverflow(Place),
    /// 範囲の知らない旗。
    RangeFlags(u32),
    /// 範囲の DESCRIPTORS_* が二つ。
    RangeDescriptors(u32),
    /// 範囲の DATA_* が二つ以上。
    RangeData(u32),
    /// DESCRIPTORS_VOLATILE と DATA_STATIC。
    RangeVolatileStatic(u32),
    /// サンプラーの範囲の DATA_*。
    SamplerRangeData(u32),
    /// サンプラーの範囲の境の検査の旗。
    SamplerRangeBounds(u32),
    /// 知らないフィルター。
    Filter,
    /// 知らない番地の付け方。
    Address(Axis),
    /// 範囲の外の MipLODBias (ビット)。
    Bias(u32),
    /// 範囲の外の MaxAnisotropy。
    Anisotropy(u32),
    /// 知らない比べ方。
    Comparison,
    /// 数でない MinLOD (ビット)。
    MinLod(u32),
    /// 数でない MaxLOD (ビット)。
    MaxLod(u32),
    /// 知らないサンプラーの旗。
    SamplerFlags,
    /// 知らない枠の色。
    Border,
    /// 整数の枠の色の旗と、小数の枠の色。
    BorderFloat,
    /// 正規化しない座標に使えないフィルター。
    UnnormalizedFilter,
    /// 正規化しない座標の、0 でない LOD。
    UnnormalizedLod,
    /// 正規化しない座標に使えない番地の付け方。
    UnnormalizedAddress(Axis),
    /// 登録の重なり (新しい方、前からある方)。
    Overlap(Binding, Binding),
}

/// 検査を通っても知らせること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    /// 語の数が 0 の定数。
    NoConstants,
}

impl Warning {
    /// 知らせの文 (終わりの 0 の前まで)。
    ///
    /// # 契約
    /// - 後: Windows の文 @test(sake::guests d3d12root::the_default_host_matches_windows)
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Warning::NoConstants => "Root constants Num32BitValues should be > 0.\n",
        }
    }
}

impl Verified {
    /// 知らせること。
    ///
    /// # 契約
    /// - 拒む: 知らせることが無ければ `None`
    /// - 後: 検査が残した知らせ @test(sake::guests d3d12root::the_default_host_matches_windows)
    #[must_use]
    pub const fn warning(&self) -> Option<Warning> {
        self.warning
    }
}
