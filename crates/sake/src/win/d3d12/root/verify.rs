//! 根の署名の検査。根の旗、パラメーターを番号の順、静的なサンプラーを番号の順に見て、初めの誤り一つ ([`Fault`]) を知らせる。
//!
//! 知らせの文は [`Fault::text`]。直列化できるのは検査を通った記述 ([`Verified`]) だけで、他の所では作れない。

use super::{APPEND, Asked, Body, Class, DATA_VOLATILE, DESCRIPTORS_VOLATILE, Parameter, RANGE_SAMPLER, Range, Root, Sampler, UNBOUNDED};

/// 直列化の入口が拒む根の旗 (31 番のビットは見ない)。
const ROOT_FLAGS_REFUSED: u32 = 0x7FFF_F000;
/// D3D12_ROOT_SIGNATURE_FLAG_LOCAL_ROOT_SIGNATURE。
const LOCAL: u32 = 0x80;
/// DATA_STATIC_WHILE_SET_AT_EXECUTE。
const DATA_STATIC_WHILE_SET: u32 = 4;
/// DATA_STATIC。
const DATA_STATIC: u32 = 8;
/// DATA_* の旗。
const DATA: u32 = DATA_VOLATILE | DATA_STATIC_WHILE_SET | DATA_STATIC;
/// DESCRIPTORS_STATIC_KEEPING_BUFFER_BOUNDS_CHECKS。
const BOUNDS_CHECKS: u32 = 0x1_0000;
/// D3D12_SAMPLER_FLAG_UINT_BORDER_COLOR。
const UINT_BORDER: u32 = 1;
/// D3D12_SAMPLER_FLAG_NON_NORMALIZED_COORDINATES。
const UNNORMALIZED: u32 = 2;
/// フィルターの還元の種類のビット (0x80 比べる、0x100 最小、0x180 最大)。
const FILTER_REDUCTION: u32 = 0x180;
/// 比べるフィルター。
const FILTER_COMPARISON: u32 = 0x80;
/// D3D12_FILTER_ANISOTROPIC。
const FILTER_ANISOTROPIC: u32 = 0x55;
/// 縮小・拡大・ミップの線形のビット。
const FILTER_LINEAR: u32 = 0x15;
/// 縮小と拡大の線形のビット。
const FILTER_MIN_MAG: u32 = 0x14;
/// MipLODBias の下の端。
const BIAS_LEAST: f32 = -16.0;
/// MipLODBias の上の端。
const BIAS_MOST: f32 = 15.99;
/// MaxAnisotropy の上の端。
const ANISOTROPY_MOST: u32 = 16;

/// 見える段 (D3D12_SHADER_VISIBILITY)。並びは番号の順で、重なりの相手を探す順でもある。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::win::d3d12) enum Stage {
    /// 全ての段。
    All,
    /// 頂点。
    Vertex,
    /// ハル。
    Hull,
    /// ドメイン。
    Domain,
    /// ジオメトリ。
    Geometry,
    /// ピクセル。
    Pixel,
    /// 増幅。
    Amplification,
    /// メッシュ。
    Mesh,
}

impl Stage {
    /// 番号 `number` の段。
    ///
    /// # 契約
    /// - 拒む: 0〜7 でなければ `None`
    /// - 後: d3d12.h の番号の段 @test(sake::guests d3d12root::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ゲストの渡す番号はどの値でも
    #[flux_rs::spec(fn(u32) -> Option<Stage>)]
    pub(super) const fn of(number: u32) -> Option<Stage> {
        Some(match number {
            0 => Stage::All,
            1 => Stage::Vertex,
            2 => Stage::Hull,
            3 => Stage::Domain,
            4 => Stage::Geometry,
            5 => Stage::Pixel,
            6 => Stage::Amplification,
            7 => Stage::Mesh,
            _ => return None,
        })
    }

    /// 知らせの文の中の名前。
    ///
    /// # 契約
    /// - 後: D3D12_SHADER_VISIBILITY_ の後の名前 @test(sake::guests d3d12root::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    #[flux_rs::spec(fn(Self) -> &str)]
    pub(super) const fn name(self) -> &'static str {
        match self {
            Stage::All => "ALL",
            Stage::Vertex => "VERTEX",
            Stage::Hull => "HULL",
            Stage::Domain => "DOMAIN",
            Stage::Geometry => "GEOMETRY",
            Stage::Pixel => "PIXEL",
            Stage::Amplification => "AMPLIFICATION",
            Stage::Mesh => "MESH",
        }
    }
}

/// 最後の位置の次 (2 の 32 乗)。
const END: u64 = 1 << 32;

/// 誤りのある所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::d3d12) enum Place {
    /// パラメーター。
    Parameter(u32),
    /// 表の中の範囲。
    Slot {
        /// パラメーターの番号。
        parameter: u32,
        /// 表の中の番号。
        slot: u32,
    },
    /// 静的なサンプラー。
    Sampler(u32),
}

/// 登録の範囲: 族と空間の中の、両端を含む区間。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::d3d12) struct Binding {
    /// 族。
    pub(super) class: Class,
    /// 空間。
    pub(super) space: u32,
    /// 見える段。
    pub(super) stage: Stage,
    /// 初めの登録。
    pub(super) first: u32,
    /// 終わりの登録。
    pub(super) last: u32,
    /// 置いた所。
    pub(super) place: Place,
}

/// サンプラーの軸。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::d3d12) enum Axis {
    /// AddressU。
    U,
    /// AddressV。
    V,
    /// AddressW。
    W,
}

/// 検査が知らせる誤り。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::d3d12) enum Fault {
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
pub(in crate::win::d3d12) enum Warning {
    /// 語の数が 0 の定数。
    NoConstants,
}

impl Warning {
    /// 知らせの文 (終わりの 0 の前まで)。
    ///
    /// # 契約
    /// - 後: Windows の文 @test(sake::guests d3d12root::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を写すだけ
    #[flux_rs::spec(fn(Self) -> &str)]
    pub(in crate::win::d3d12) const fn text(self) -> &'static str {
        match self {
            Warning::NoConstants => "Root constants Num32BitValues should be > 0.\n",
        }
    }
}

/// 検査を通った記述。[`verify`] だけが作る。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win::d3d12) struct Verified {
    root: Root<Body>,
    warning: Option<Warning>,
}

impl Verified {
    /// 記述。
    ///
    /// # 契約
    /// - 後: 検査を通った記述
    ///
    /// 篩型で絞らない: 欄を貸すだけ
    #[flux_rs::spec(fn(&Self) -> &Root<Body>)]
    pub(in crate::win::d3d12) const fn root(&self) -> &Root<Body> {
        &self.root
    }

    /// 知らせること。
    ///
    /// # 契約
    /// - 拒む: 知らせることが無ければ `None`
    /// - 後: 検査が残した知らせ @test(sake::guests d3d12root::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 欄を写すだけ
    #[flux_rs::spec(fn(&Self) -> Option<Warning>)]
    pub(in crate::win::d3d12) const fn warning(&self) -> Option<Warning> {
        self.warning
    }
}

/// 記述 `root` を直列化の入口の規則で検査する。
///
/// # 契約
/// - 拒む: 根の旗、パラメーター、サンプラーの順の初めの誤り
/// - 後: 検査を通った記述と、語の数が 0 の定数の知らせ @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: 記述はどの値でも (拒むのが仕事)
#[flux_rs::spec(fn(Root<Asked>) -> Result<Verified, Fault>)]
pub(in crate::win::d3d12) fn verify(root: Root<Asked>) -> Result<Verified, Fault> {
    let local = root_flags(root.flags)?;
    let mut bound = Vec::new();
    let mut warning = None;
    let mut parameters = Vec::new();
    for (number, parameter) in (0u32..).zip(root.parameters) {
        let stage = visible(parameter.visibility, local, Place::Parameter(number))?;
        let body = parameter.body.map_err(|kind| Fault::ParameterType(kind, number))?;
        if let Some(said) = parameter_binds(&body, stage, number, &mut bound)? {
            warning = Some(said);
        }
        parameters.push(Parameter { visibility: parameter.visibility, body });
    }
    for (number, sampler) in (0u32..).zip(&root.samplers) {
        let place = Place::Sampler(number);
        let stage = visible(sampler.visibility, local, place)?;
        sampler_fields(sampler)?;
        bind(&mut bound, Binding { class: Class::Sampler, space: sampler.space, stage, first: sampler.reg, last: sampler.reg, place })?;
    }
    Ok(Verified { root: Root { parameters, samplers: root.samplers, flags: root.flags }, warning })
}

/// 根の旗の検査。
///
/// # 契約
/// - 拒む: 知らない旗。局所の署名の旗と他の旗
/// - 後: 局所の署名か @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_root_flags_follow_the_masks)
///
/// 篩型で絞らない: 旗はどの値でも
#[flux_rs::spec(fn(u32) -> Result<bool, Fault>)]
pub(super) const fn root_flags(flags: u32) -> Result<bool, Fault> {
    if flags & ROOT_FLAGS_REFUSED != 0 {
        return Err(Fault::RootFlags(flags));
    }
    if flags & LOCAL != 0 && flags != LOCAL {
        return Err(Fault::LocalCombined(flags));
    }
    Ok(flags == LOCAL)
}

/// 見える段の検査。
///
/// # 契約
/// - 拒む: 7 (MESH) より大きい段。局所の署名の ALL でない段
/// - 後: 番号の段 @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: 段はどの値でも
#[flux_rs::spec(fn(u32, bool, Place) -> Result<Stage, Fault>)]
const fn visible(visibility: u32, local: bool, place: Place) -> Result<Stage, Fault> {
    match Stage::of(visibility) {
        None => Err(Fault::Visibility(visibility, place)),
        Some(Stage::All) => Ok(Stage::All),
        Some(_) if local => Err(Fault::LocalVisibility(visibility, place)),
        Some(stage) => Ok(stage),
    }
}

/// 段 `stage` に見えるパラメーター `body` (番号 `number`) の検査と登録。
///
/// # 契約
/// - 拒む: 旗の誤り、表の誤り、登録の重なり
/// - 後: 結びつける登録を `bound` に足した。語の数が 0 の定数は知らせ @test(sake::guests d3d12root::the_default_host_matches_windows)
/// - 変える: bound
/// - 失敗: 変えうる bound — 表の途中の範囲まで足している
///
/// 篩型で絞らない: 欄はどの値でも (拒むのが仕事)
#[flux_rs::spec(fn(&Body, Stage, u32, &mut Vec<Binding>) -> Result<Option<Warning>, Fault>)]
fn parameter_binds(body: &Body, stage: Stage, number: u32, bound: &mut Vec<Binding>) -> Result<Option<Warning>, Fault> {
    match body {
        Body::Constants { reg, space, count } => {
            bind(bound, Binding { class: Class::Cbv, space: *space, stage, first: *reg, last: *reg, place: Place::Parameter(number) })?;
            Ok(if *count == 0 { Some(Warning::NoConstants) } else { None })
        }
        Body::Descriptor { kind, reg, space, flags } => {
            descriptor_flags(*flags)?;
            bind(bound, Binding { class: kind.class(), space: *space, stage, first: *reg, last: *reg, place: Place::Parameter(number) })?;
            Ok(None)
        }
        Body::Table(ranges) => {
            table(ranges, number)?;
            for (slot, range) in (0u32..).zip(ranges) {
                range_flags(range.kind, range.flags)?;
                let place = Place::Slot { parameter: number, slot };
                let class = range_class(range.kind).ok_or(Fault::RangeType(range.kind, place))?;
                let last = if range.count == UNBOUNDED { u32::MAX } else { range.base.saturating_add(range.count.saturating_sub(1)) };
                bind(bound, Binding { class, space: range.space, stage, first: range.base, last, place })?;
            }
            Ok(None)
        }
    }
}

/// 根の記述子の旗の検査。
///
/// # 契約
/// - 拒む: DATA_* の他の旗。二つ以上の DATA_*
/// - 後: 旗は 0 か DATA_* の一つ @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_descriptor_flags_take_one_data_flag)
///
/// 篩型で絞らない: 旗はどの値でも
#[flux_rs::spec(fn(u32) -> Result<(), Fault>)]
pub(super) const fn descriptor_flags(flags: u32) -> Result<(), Fault> {
    if flags & !DATA != 0 {
        return Err(Fault::DescriptorFlags(flags));
    }
    if (flags & DATA).count_ones() > 1 {
        return Err(Fault::DescriptorData(flags));
    }
    Ok(())
}

/// 範囲の旗の検査。
///
/// # 契約
/// - 拒む: 知らない旗、DESCRIPTORS_* の二つ。サンプラーの範囲は DATA_* と境の検査の旗。他の範囲は二つ以上の DATA_* と、DESCRIPTORS_VOLATILE に DATA_STATIC を足した旗
/// - 後: サンプラーの範囲の旗は 0 か DESCRIPTORS_VOLATILE @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_range_flags_follow_the_kind)
///
/// 篩型で絞らない: 旗と種類はどの値でも
#[flux_rs::spec(fn(u32, u32) -> Result<(), Fault>)]
pub(super) const fn range_flags(kind: u32, flags: u32) -> Result<(), Fault> {
    if flags & !(DESCRIPTORS_VOLATILE | DATA | BOUNDS_CHECKS) != 0 {
        return Err(Fault::RangeFlags(flags));
    }
    if flags & DESCRIPTORS_VOLATILE != 0 && flags & BOUNDS_CHECKS != 0 {
        return Err(Fault::RangeDescriptors(flags));
    }
    if kind == RANGE_SAMPLER {
        if flags & DATA != 0 {
            return Err(Fault::SamplerRangeData(flags));
        }
        if flags & BOUNDS_CHECKS != 0 {
            return Err(Fault::SamplerRangeBounds(flags));
        }
        return Ok(());
    }
    if (flags & DATA).count_ones() > 1 {
        return Err(Fault::RangeData(flags));
    }
    if flags & DESCRIPTORS_VOLATILE != 0 && flags & DATA_STATIC != 0 {
        return Err(Fault::RangeVolatileStatic(flags));
    }
    Ok(())
}

/// 範囲の種類の族。
///
/// # 契約
/// - 拒む: SRV・UAV・CBV・SAMPLER (0〜3) でなければ `None`
/// - 後: 種類の族 @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも
#[flux_rs::spec(fn(u32) -> Option<Class>)]
const fn range_class(kind: u32) -> Option<Class> {
    match kind {
        0 => Some(Class::Srv),
        1 => Some(Class::Uav),
        2 => Some(Class::Cbv),
        RANGE_SAMPLER => Some(Class::Sampler),
        _ => None,
    }
}

/// 表の中で、次の範囲を続ける位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Next {
    /// この位置から (終わりの登録の次まで動くので 33 ビット)。
    At(u64),
    /// 数の無い範囲の後 (続けられない)。
    Nowhere,
}

/// 表 (パラメーターの番号 `parameter`) の検査。
///
/// # 契約
/// - 拒む: 範囲の順に、知らない種類、サンプラーと他の混ざり、0 個、数の無い範囲の後に続ける範囲、登録と位置の溢れ
/// - 後: どの範囲の登録も 32 ビットに収まる @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (拒むのが仕事)
#[flux_rs::spec(fn(&[Range], u32) -> Result<(), Fault>)]
fn table(ranges: &[Range], parameter: u32) -> Result<(), Fault> {
    let (mut samplers, mut others) = (false, false);
    let mut next = Next::At(0);
    for (slot, range) in (0u32..).zip(ranges) {
        let place = Place::Slot { parameter, slot };
        match range_class(range.kind) {
            Some(Class::Sampler) => samplers = true,
            Some(Class::Srv | Class::Uav | Class::Cbv) => others = true,
            None => return Err(Fault::RangeType(range.kind, place)),
        }
        if samplers && others {
            return Err(Fault::Mixed(parameter));
        }
        next = placed(range, next, place)?;
    }
    Ok(())
}

/// 位置 `next` の後に範囲 `range` を置いた次の位置。
///
/// # 契約
/// - 拒む: 0 個、数の無い範囲の後に続ける範囲、数のある範囲の登録か位置の溢れ
/// - 後: 数のある範囲は自分の位置に数を足した次。数の無い範囲の後は続けられない @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_ranges_stay_in_the_registers)
///
/// 篩型で絞らない: 欄はどの値でも (拒むのが仕事)
#[flux_rs::spec(fn(&Range, Next, Place) -> Result<Next, Fault>)]
pub(super) fn placed(range: &Range, next: Next, place: Place) -> Result<Next, Fault> {
    if range.count == 0 {
        return Err(Fault::NoDescriptors(place));
    }
    let start = match next {
        _ if range.offset != APPEND => u64::from(range.offset),
        Next::At(at) => at,
        Next::Nowhere => return Err(Fault::AppendUnbounded(place)),
    };
    if range.count == UNBOUNDED {
        return Ok(Next::Nowhere);
    }
    if range.base.checked_add(range.count.saturating_sub(1)).is_none() {
        return Err(Fault::RegisterOverflow(range.base, range.count, place));
    }
    let end = start.saturating_add(u64::from(range.count));
    if end > END {
        return Err(Fault::OffsetOverflow(place));
    }
    Ok(Next::At(end))
}

/// 静的なサンプラーの欄の検査 (見える段の後)。
///
/// # 契約
/// - 拒む: フィルター、番地の付け方 (U・V・W)、MipLODBias、MaxAnisotropy、比べ方、MinLOD、MaxLOD、旗の順の初めの誤り
/// - 後: 旗が 0 なら枠の色はどの値でもよい @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (拒むのが仕事)
#[flux_rs::spec(fn(&Sampler) -> Result<(), Fault>)]
fn sampler_fields(sampler: &Sampler) -> Result<(), Fault> {
    if !filter_known(sampler.filter) {
        return Err(Fault::Filter);
    }
    let [u, v, w] = sampler.address;
    for (mode, axis) in [(u, Axis::U), (v, Axis::V), (w, Axis::W)] {
        if !(1..=5).contains(&mode) {
            return Err(Fault::Address(axis));
        }
    }
    if !(BIAS_LEAST..=BIAS_MOST).contains(&f32::from_bits(sampler.bias)) {
        return Err(Fault::Bias(sampler.bias));
    }
    if sampler.anisotropy > ANISOTROPY_MOST {
        return Err(Fault::Anisotropy(sampler.anisotropy));
    }
    if sampler.filter & FILTER_REDUCTION == FILTER_COMPARISON && !(1..=8).contains(&sampler.comparison) {
        return Err(Fault::Comparison);
    }
    if f32::from_bits(sampler.min_lod).is_nan() {
        return Err(Fault::MinLod(sampler.min_lod));
    }
    if f32::from_bits(sampler.max_lod).is_nan() {
        return Err(Fault::MaxLod(sampler.max_lod));
    }
    sampler_flags(sampler)
}

/// サンプラーの旗の検査。
///
/// # 契約
/// - 拒む: 旗があれば、知らない旗、知らない枠の色、整数の枠の色の旗と小数の色。正規化しない座標なら、フィルター、LOD、番地の付け方の順の初めの誤り
/// - 後: 旗が 0 なら何も見ない @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (拒むのが仕事)
#[flux_rs::spec(fn(&Sampler) -> Result<(), Fault>)]
fn sampler_flags(sampler: &Sampler) -> Result<(), Fault> {
    let flags = sampler.flags;
    if flags == 0 {
        return Ok(());
    }
    if flags & !(UINT_BORDER | UNNORMALIZED) != 0 {
        return Err(Fault::SamplerFlags);
    }
    if sampler.border > 4 {
        return Err(Fault::Border);
    }
    if flags & UINT_BORDER != 0 && !matches!(sampler.border, 0 | 3 | 4) {
        return Err(Fault::BorderFloat);
    }
    if flags & UNNORMALIZED == 0 {
        return Ok(());
    }
    if !filter_unnormalized(sampler.filter) {
        return Err(Fault::UnnormalizedFilter);
    }
    for lod in [sampler.min_lod, sampler.max_lod, sampler.bias] {
        if f32::from_bits(lod) != 0.0 {
            return Err(Fault::UnnormalizedLod);
        }
    }
    let [u, v, _] = sampler.address;
    for (mode, axis) in [(u, Axis::U), (v, Axis::V)] {
        if !matches!(mode, 3 | 4) {
            return Err(Fault::UnnormalizedAddress(axis));
        }
    }
    Ok(())
}

/// 知っているフィルターか。
///
/// # 契約
/// - 後: 縮小・拡大・ミップの点と線形の八つか ANISOTROPIC に、還元の種類を足した 36 の値なら真 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_filters_are_the_thirty_six)
///
/// 篩型で絞らない: フィルターはどの値でも
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn filter_known(filter: u32) -> bool {
    let base = filter & !FILTER_REDUCTION;
    base & !FILTER_LINEAR == 0 || base == FILTER_ANISOTROPIC
}

/// 正規化しない座標に使えるフィルターか (縮小と拡大が同じで、ミップは点で、比べない)。
///
/// # 契約
/// - 後: 0・0x14 と、それに最小・最大の還元を足した六つなら真 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_filters_are_the_thirty_six)
///
/// 篩型で絞らない: フィルターはどの値でも
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn filter_unnormalized(filter: u32) -> bool {
    matches!(filter & !FILTER_REDUCTION, 0 | FILTER_MIN_MAG) && filter & FILTER_REDUCTION != FILTER_COMPARISON
}

/// 重なりの相手を見る順 (小さい方が先)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Turn {
    /// 自分と同じ段。
    Own,
    /// 他の段 (番号の順)。
    Other(Stage),
}

/// 登録 `new` を足す。
///
/// # 契約
/// - 拒む: 前の登録とぶつかれば [`Fault::Overlap`]。ぶつかる相手がいくつもあれば、段の順 ([`meets`]) で初め、同じ段では小さい登録の方
/// - 後: `bound` のどの二つもぶつからないまま `new` を足した @test(sake::guests d3d12root::the_default_host_matches_windows)
/// - 変える: bound
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 登録はどの値でも (拒むのが仕事)
#[flux_rs::spec(fn(&mut Vec<Binding>, Binding) -> Result<(), Fault>)]
fn bind(bound: &mut Vec<Binding>, new: Binding) -> Result<(), Fault> {
    let mut hit: Option<(Turn, Binding)> = None;
    for old in bound.iter() {
        let Some(turn) = meets(&new, old) else { continue };
        let earlier = match hit {
            Some((best, found)) => (turn, old.first) < (best, found.first),
            None => true,
        };
        if earlier {
            hit = Some((turn, *old));
        }
    }
    if let Some((_, old)) = hit {
        return Err(Fault::Overlap(new, old));
    }
    bound.push(new);
    Ok(())
}

/// 二つの登録がぶつかるとき、相手の段を見る順。
///
/// # 契約
/// - 拒む: 族か空間が違う、区間が離れている、どちらも ALL でない違う段なら `None`
/// - 後: 新しい方が ALL なら ALL から段の番号の順。他は自分の段、ALL の順 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_overlap_is_symmetric)
///
/// 篩型で絞らない: 登録はどの値でも
#[flux_rs::spec(fn(&Binding, &Binding) -> Option<Turn>)]
pub(super) fn meets(new: &Binding, old: &Binding) -> Option<Turn> {
    if new.class != old.class || new.space != old.space || new.first > old.last || old.first > new.last {
        return None;
    }
    if old.stage == new.stage {
        return Some(Turn::Own);
    }
    if new.stage == Stage::All || old.stage == Stage::All { Some(Turn::Other(old.stage)) } else { None }
}
