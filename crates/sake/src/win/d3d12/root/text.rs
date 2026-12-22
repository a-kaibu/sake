//! 検査の誤り ([`Fault`]) を知らせる Windows の文。
//!
//! 根の旗から表までと登録の重なりの文は改行で終わり、サンプラーの欄の文には改行が無い。

use super::Class;
use super::verify::{Axis, Binding, Fault, Place, Stage};

impl Fault {
    /// 知らせの文 (終わりの 0 の前まで)。
    ///
    /// # 契約
    /// - 後: Windows の直列化の入口が塊に入れる文 @test(sake::guests d3d12root::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 誤りはどの値でも (文に写すだけ)
    #[flux_rs::spec(fn(&Self) -> String)]
    pub(in crate::win::d3d12) fn text(&self) -> String {
        match *self {
            Fault::RootFlags(flags) => format!("Unsupported bit-flag set (root signature flags {flags:x}).\n"),
            Fault::LocalCombined(flags) => {
                format!("D3D12_ROOT_SIGNATURE_FLAG_LOCAL_ROOT_SIGNATURE combined with other flag(s) that don't make sense (root signature flags {flags:x}).\n")
            }
            Fault::Visibility(value, place) => format!("Unsupported ShaderVisibility value {value} ({}).\n", owner(place)),
            Fault::LocalVisibility(known, place) => {
                format!("Local root signatures only support shader visibility flag D3D12_SHADER_VISIBILITY_ALL.  ShaderVisibility value: {known} ({}).\n", owner(place))
            }
            Fault::ParameterType(value, parameter) => format!("Unsupported ParameterType value {value} (root parameter {parameter})\n"),
            Fault::DescriptorFlags(flags) => format!("Unsupported bit-flag set (root descriptor flags {flags:x}).\n"),
            Fault::DescriptorData(flags) => format!("Root descriptor flags cannot specify more than one DATA_* flag at a time (root descriptor flags {flags:x}).\n"),
            Fault::RangeType(value, place) => format!("Unsupported RangeType value {value} ({}).\n", slot(place)),
            Fault::Mixed(parameter) => format!("Samplers cannot be mixed with other resource types in a descriptor table (root parameter [{parameter}]).\n"),
            Fault::NoDescriptors(place) => format!("NumDescriptors cannot be 0 ({}).\n", slot(place)),
            Fault::AppendUnbounded(place) => format!("Cannot append range with implicit lower bound after an unbounded range ({}).\n", slot(place)),
            Fault::RegisterOverflow(base, count, place) => {
                format!("Overflow for shader register range: BaseShaderRegister={base}, NumDescriptor={count}; ({}).\n", slot(place))
            }
            Fault::OffsetOverflow(place) => format!("Overflow for descriptor range ({})\n", slot(place)),
            Fault::RangeFlags(flags) => format!("Unsupported bit-flag set (descriptor range flags {flags:x}).\n"),
            Fault::RangeDescriptors(flags) => format!("Descriptor range flags cannot specify more than one DESCRIPTOR_* flag at a time (descriptor range flags {flags:x}).\n"),
            Fault::RangeData(flags) => format!("Descriptor range flags cannot specify more than one DATA_* flag at a time (descriptor range flags {flags:x}).\n"),
            Fault::RangeVolatileStatic(flags) => format!(
                "Descriptor range flags cannot specify DESCRIPTORS_VOLATILE with the DATA_STATIC flag at the same time (descriptor range flags {flags:x}). DATA_STATIC_WHILE_SET_AT_EXECUTE is fine to combine with DESCRIPTORS_VOLATILE, since DESCRIPTORS_VOLATILE still requires descriptors don't change during execution. \n"
            ),
            Fault::SamplerRangeData(flags) => {
                format!("Sampler descriptor ranges can't specify DATA_* flags since there is no data pointed to by samplers (descriptor range flags {flags:x}).\n")
            }
            Fault::SamplerRangeBounds(flags) => format!(
                "Sampler descriptor ranges can't specify DESCRIPTORS_STATIC_KEEPING_BUFFER_BOUNDS_CHECKS, since there are no bounds to check (descriptor range flags {flags:x}).\n"
            ),
            Fault::Filter => "Static sampler: Filter unrecognized.".to_owned(),
            Fault::Address(axis) => format!("Static sampler: {} unrecognized.", axis_name(axis)),
            Fault::Bias(bits) => format!("Static sampler: MipLODBias must be in the range [-16.000000 to 15.990000].  {} specified.", fixed(bits)),
            Fault::Anisotropy(value) => {
                // 比べるときは符号無しで、書くときは符号付き
                let value = value.cast_signed();
                format!("Static sampler: MaxAnisotropy must be in the range [0 to 16].  {value} specified.")
            }
            Fault::Comparison => "Static sampler: ComparisonFunc unrecognized.".to_owned(),
            Fault::MinLod(bits) => format!("Static sampler: MinLOD be in the range [-INF to +INF].  {} specified.", fixed(bits)),
            Fault::MaxLod(bits) => format!("MaxLOD be in the range [-INF to +INF].  {} specified.", fixed(bits)),
            Fault::SamplerFlags => "Sampler flags contain invalid value. See D3D12_SAMPLER_FLAGS.".to_owned(),
            Fault::Border => "Border color is invalid, see D3D12_STATIC_BORDER_COLOR for valid values".to_owned(),
            Fault::BorderFloat => "Floating point border color is invalid when D3D12_SAMPLER_FLAG_UINT_BORDER_COLOR is specified. *_UINT border colors can still be used without this flag in static samplers, but if specified, then a *_UINT color must be set.".to_owned(),
            Fault::UnnormalizedFilter => {
                "Filter is invalid with non-normalized coordinate sampling. MIN and MAG must be equal, MIP must be point, and Filter cannot be comparison or anisotropy.".to_owned()
            }
            Fault::UnnormalizedLod => "MinLOD, MaxLOD, and MipLODBias must be 0 when sampling with non-normalized coordinates.".to_owned(),
            Fault::UnnormalizedAddress(axis) => {
                format!("{} is invalid with non-normalized coordinate sampling. AddressU and AddressV must be either CLAMP or BORDER.", axis_name(axis))
            }
            Fault::Overlap(new, old) => overlap(&new, &old),
        }
    }
}

/// 登録の重なりの文。
///
/// # 契約
/// - 後: 前からある方の段は、新しい方が ALL なら ALL と書く。前からある方が表の中なら番号の前に空白が無い @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: 登録はどの値でも (文に写すだけ)
#[flux_rs::spec(fn(&Binding, &Binding) -> String)]
fn overlap(new: &Binding, old: &Binding) -> String {
    let class = match new.class {
        Class::Srv => "SRV",
        Class::Uav => "UAV",
        Class::Cbv => "CBV",
        Class::Sampler => "SAMPLER",
    };
    let seen = if new.stage == Stage::All { Stage::All } else { old.stage }.name();
    let old = match old.place {
        Place::Slot { parameter, slot } => format!("root parameter[{parameter}], visibility {seen}, descriptor table slot [{slot}]"),
        Place::Parameter(_) | Place::Sampler(_) => format!("{}, visibility {seen}", owner(old.place)),
    };
    let tail = match new.place {
        Place::Slot { slot, .. } => format!(", descriptor table slot [{slot}]"),
        Place::Parameter(_) | Place::Sampler(_) => String::new(),
    };
    format!("Shader register range of type {class} ({}, visibility {}{tail}) overlaps with another shader register range ({old}).\n", owner(new.place), new.stage.name())
}

/// 誤りのあるパラメーターかサンプラーの書き方。
///
/// # 契約
/// - 後: 表の中の範囲は表のパラメーター @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (文に写すだけ)
#[flux_rs::spec(fn(Place) -> String)]
fn owner(place: Place) -> String {
    match place {
        Place::Parameter(parameter) | Place::Slot { parameter, .. } => format!("root parameter [{parameter}]"),
        Place::Sampler(sampler) => format!("static sampler [{sampler}]"),
    }
}

/// 表の中の範囲の書き方。
///
/// # 契約
/// - 後: 表の中の番号とパラメーターの番号。表の外なら [`owner`] @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (文に写すだけ)
#[flux_rs::spec(fn(Place) -> String)]
fn slot(place: Place) -> String {
    match place {
        Place::Slot { slot, .. } => format!("descriptor table slot [{slot}], {}", owner(place)),
        Place::Parameter(_) | Place::Sampler(_) => owner(place),
    }
}

/// 番地の付け方の欄の名前。
///
/// # 契約
/// - 後: 軸の欄の名前 @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列挙子を写すだけ
#[flux_rs::spec(fn(Axis) -> &str)]
const fn axis_name(axis: Axis) -> &'static str {
    match axis {
        Axis::U => "AddressU",
        Axis::V => "AddressV",
        Axis::W => "AddressW",
    }
}

/// 単精度のビット `bits` の `%f` (msvcrt の書き方)。
///
/// # 契約
/// - 後: 小数点の後は 6 桁で、ちょうど真ん中は偶数の方。無限は `1.#INF00`、数でない値は `1.#QNAN0`、中身の無い負の数でない値は `-1.#IND00` @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: ビットはどの値でも
#[flux_rs::spec(fn(u32) -> String)]
fn fixed(bits: u32) -> String {
    /// 中身の無い負の数でない値 (実数の不定値)。
    const INDEFINITE: u32 = 0xFFC0_0000;
    let value = f32::from_bits(bits);
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if bits == INDEFINITE {
        "-1.#IND00".to_owned()
    } else if value.is_nan() {
        format!("{sign}1.#QNAN0")
    } else if value.is_infinite() {
        format!("{sign}1.#INF00")
    } else {
        format!("{value:.6}")
    }
}
