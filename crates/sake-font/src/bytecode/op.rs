//! 命令の番号と、値の計算の命令。

use super::round::Round;
use super::vector::muldiv;
use super::{Axis, PIXEL};
use sake_raster::division::floor_div;

/// 実行する命令の集まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    /// 輪郭を描いて Windows の画素と確かめた命令だけ (msgothic.ttc の fpgm・prep・グリフの全ての命令)。他の命令を持つ字は断る。
    Drawn,
    /// 送り幅を決めるための全ての命令 (IDEF と DEBUG を除く)。
    Whole,
}

impl Set {
    /// 番号 `byte` の命令。
    ///
    /// # 契約
    /// - 拒む: この集まりに無い命令は `None`
    /// - 後: [`Op::of`] の命令 @test(the_drawn_set_refuses_other_instructions)
    #[must_use]
    pub const fn of(self, byte: u8) -> Option<Op> {
        let drawn = matches!(
            byte,
            0x00 | 0x01 | 0x10..=0x12 | 0x16 | 0x1B | 0x20 | 0x21 | 0x23 | 0x2A..=0x2D | 0x30 | 0x31 | 0x35 | 0x38 | 0x39 | 0x40 | 0x41 | 0x44..=0x46 | 0x48 | 0x4B | 0x51 | 0x53..=0x55 | 0x58 | 0x59 | 0x60 | 0x61 | 0x65..=0x67 | 0x85 | 0x8D | 0x8E | 0xB0..=0xC0
        );
        match self {
            Set::Drawn if !drawn => None,
            Set::Drawn | Set::Whole => Op::of(byte),
        }
    }
}

/// 点を動かす前に点を選ぶ向き: 射影か、元の輪郭の射影 (dual)、直交させるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// 射影と自由と元の射影の全部 (SVTCA)。
    Both,
    /// 射影と元の射影 (SPVTCA・SPVTL・SPVFS)。
    Projection,
    /// 自由 (SFVTCA・SFVTL・SFVFS)。
    Freedom,
}

/// 二つの区域の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// 区域 zp0。
    Zero,
    /// 区域 zp1。
    One,
    /// 区域 zp2。
    Two,
}

/// 呼び出し・分岐・積む命令 ([`super::Machine::run`] が行う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// ELSE。
    Else,
    /// JMPR。
    Jump,
    /// JROT・JROF。
    JumpIf { wanted: bool },
    /// LOOPCALL。
    Repeat,
    /// CALL。
    Call,
    /// FDEF。
    Define,
    /// ENDF。
    End,
    /// 続くバイト (`wide` なら 16 ビットの語) を積む。`count` が無ければ次のバイトが数。
    Push {
        /// 数。
        count: Option<u8>,
        /// 16 ビットの語か。
        wide: bool,
    },
    /// IF。
    If,
    /// EIF。
    EndIf,
}

/// 向きを決める命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direct {
    /// SVTCA・SPVTCA・SFVTCA: 向きを軸にする。
    Axes(Which, Axis),
    /// SPVTL・SFVTL: 二点を結ぶ向きにする (`turned` はその直角)。
    Line { which: Which, turned: bool },
    /// SDPVTL: 元の輪郭の二点を元の射影に、今の二点を射影にする。
    DualLine { turned: bool },
    /// SPVFS・SFVFS: 積んだ成分の向きにする。
    FromStack(Which),
    /// GPV・GFV: 向きの成分を積む (`freedom` なら自由)。
    ToStack { freedom: bool },
    /// SFVTPV。
    FreedomFromProjection,
}

/// 状態の値を決める命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// SRP0・SRP1・SRP2: 基準の点。
    Reference(usize),
    /// SZP0・SZP1・SZP2。
    Zone(Side),
    /// SZPS: 三つの区域の番号。
    Zones,
    /// SLOOP。
    Loop,
    /// RTG・RTHG・RTDG・RDTG・RUTG・ROFF。
    Rounding(Round),
    /// SROUND・S45ROUND。
    SuperRounding { slanted: bool },
    /// SMD。
    MinimumDistance,
    /// SCVTCI。
    CutIn,
    /// SSWCI。
    SingleWidthCutIn,
    /// SSW。
    SingleWidth,
    /// FLIPON・FLIPOFF。
    AutoFlip(bool),
    /// SDB。
    DeltaBase,
    /// SDS。
    DeltaShift,
}

/// 積んだ値だけを扱う命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stack {
    /// DUP。
    Copy,
    /// POP・SANGW・AA (値を一つ捨てる)。
    Drop,
    /// CLEAR。
    Clear,
    /// SWAP。
    Swap,
    /// DEPTH。
    Depth,
    /// CINDEX。
    CopyIndexed,
    /// MINDEX。
    MoveIndexed,
    /// ROLL。
    Roll,
    /// 二つの値の計算。
    Binary(Binary),
    /// 一つの値の計算。
    Unary(Unary),
    /// ODD・EVEN: 丸めた画素の数の偶奇。
    Parity { odd: bool },
    /// ROUND。
    RoundValue,
}

/// 記憶域・CVT・大きさ・描き方を扱う命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    /// WS。
    WriteStorage,
    /// RS。
    ReadStorage,
    /// WCVTP。
    WriteControl,
    /// WCVTF。
    WriteControlUnits,
    /// RCVT。
    ReadControl,
    /// MPPEM。
    PixelsPerEm,
    /// MPS。
    PointSize,
    /// DELTAC1・2・3。
    DeltaControl { step: i64 },
    /// SCANCTRL。
    ScanControl,
    /// SCANTYPE。
    ScanType,
    /// INSTCTRL。
    InstructionControl,
    /// GETINFO。
    Information,
}

/// 点を決まった所へ置く命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Put {
    /// ISECT。
    Intersect,
    /// ALIGNPTS。
    AlignPoints,
    /// MDAP。
    MoveDirectAbsolute { rounded: bool },
    /// MSIRP。
    MoveStack { set: bool },
    /// ALIGNRP。
    AlignReference,
    /// MIAP。
    MoveIndirectAbsolute { rounded: bool },
    /// SCFS。
    SetCoordinate,
    /// MDRP。
    MoveDirect(u8),
    /// MIRP。
    MoveIndirect(u8),
}

/// 基準の点の動きだけ点を動かす命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carry {
    /// SHP: 基準の点と同じだけ点を動かす (`first` は zp0 の rp1、他は zp1 の rp2)。
    Points { first: bool },
    /// SHC。
    Contour { first: bool },
    /// SHZ。
    Zone { first: bool },
    /// SHPIX。
    Pixels,
}

/// 点を測り、直し、補う命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adjust {
    /// UTP。
    Untouch,
    /// IUP: 触っていない点の補間。
    Untouched(Axis),
    /// IP。
    Interpolate,
    /// GC。
    Coordinate { original: bool },
    /// MD。
    Measure { original: bool },
    /// DELTAP1・2・3 (`step` は加える大きさ)。
    DeltaPoint { step: i64 },
    /// FLIPPT。
    FlipPoints,
    /// FLIPRGON・FLIPRGOFF。
    FlipRange { on: bool },
}

/// 命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// 呼び出し・分岐・積む命令 ([`super::Machine::run`] が行う)。
    Flow(Flow),
    /// 向きを決める命令。
    Direct(Direct),
    /// 状態の値を決める命令。
    Setting(Setting),
    /// 積んだ値だけを扱う命令。
    Stack(Stack),
    /// 記憶域・CVT・大きさ・描き方を扱う命令。
    Device(Device),
    /// 点を決まった所へ置く命令。
    Put(Put),
    /// 基準の点の動きだけ点を動かす命令。
    Carry(Carry),
    /// 点を測り、直し、補う命令。
    Adjust(Adjust),
}

impl Op {
    /// 命令の番号から (OpenType の仕様の番号)。
    ///
    /// # 契約
    /// - 拒む: 無い番号と IDEF と DEBUG は `None`
    /// - 後: OpenType の仕様の番号の命令 @kani(gdi_bytecode_ops)
    pub const fn of(byte: u8) -> Option<Op> {
        Some(match byte {
            0x00 => Op::Direct(Direct::Axes(Which::Both, Axis::Y)),
            0x01 => Op::Direct(Direct::Axes(Which::Both, Axis::X)),
            0x02 => Op::Direct(Direct::Axes(Which::Projection, Axis::Y)),
            0x03 => Op::Direct(Direct::Axes(Which::Projection, Axis::X)),
            0x04 => Op::Direct(Direct::Axes(Which::Freedom, Axis::Y)),
            0x05 => Op::Direct(Direct::Axes(Which::Freedom, Axis::X)),
            0x06 => Op::Direct(Direct::Line { which: Which::Projection, turned: false }),
            0x07 => Op::Direct(Direct::Line { which: Which::Projection, turned: true }),
            0x08 => Op::Direct(Direct::Line { which: Which::Freedom, turned: false }),
            0x09 => Op::Direct(Direct::Line { which: Which::Freedom, turned: true }),
            0x0A => Op::Direct(Direct::FromStack(Which::Projection)),
            0x0B => Op::Direct(Direct::FromStack(Which::Freedom)),
            0x0C => Op::Direct(Direct::ToStack { freedom: false }),
            0x0D => Op::Direct(Direct::ToStack { freedom: true }),
            0x0E => Op::Direct(Direct::FreedomFromProjection),
            0x0F => Op::Put(Put::Intersect),
            0x10 => Op::Setting(Setting::Reference(0)),
            0x11 => Op::Setting(Setting::Reference(1)),
            0x12 => Op::Setting(Setting::Reference(2)),
            0x13 => Op::Setting(Setting::Zone(Side::Zero)),
            0x14 => Op::Setting(Setting::Zone(Side::One)),
            0x15 => Op::Setting(Setting::Zone(Side::Two)),
            0x16 => Op::Setting(Setting::Zones),
            0x17 => Op::Setting(Setting::Loop),
            0x18 => Op::Setting(Setting::Rounding(Round::Grid)),
            0x19 => Op::Setting(Setting::Rounding(Round::Half)),
            0x1A => Op::Setting(Setting::MinimumDistance),
            0x1B => Op::Flow(Flow::Else),
            0x1C => Op::Flow(Flow::Jump),
            0x1D => Op::Setting(Setting::CutIn),
            0x1E => Op::Setting(Setting::SingleWidthCutIn),
            0x1F => Op::Setting(Setting::SingleWidth),
            0x20 => Op::Stack(Stack::Copy),
            0x21 | 0x7E | 0x7F => Op::Stack(Stack::Drop),
            0x22 => Op::Stack(Stack::Clear),
            0x23 => Op::Stack(Stack::Swap),
            0x24 => Op::Stack(Stack::Depth),
            0x25 => Op::Stack(Stack::CopyIndexed),
            0x26 => Op::Stack(Stack::MoveIndexed),
            0x27 => Op::Put(Put::AlignPoints),
            0x29 => Op::Adjust(Adjust::Untouch),
            0x2A => Op::Flow(Flow::Repeat),
            0x2B => Op::Flow(Flow::Call),
            0x2C => Op::Flow(Flow::Define),
            0x2D => Op::Flow(Flow::End),
            0x2E => Op::Put(Put::MoveDirectAbsolute { rounded: false }),
            0x2F => Op::Put(Put::MoveDirectAbsolute { rounded: true }),
            0x30 => Op::Adjust(Adjust::Untouched(Axis::Y)),
            0x31 => Op::Adjust(Adjust::Untouched(Axis::X)),
            0x32 => Op::Carry(Carry::Points { first: false }),
            0x33 => Op::Carry(Carry::Points { first: true }),
            0x34 => Op::Carry(Carry::Contour { first: false }),
            0x35 => Op::Carry(Carry::Contour { first: true }),
            0x36 => Op::Carry(Carry::Zone { first: false }),
            0x37 => Op::Carry(Carry::Zone { first: true }),
            0x38 => Op::Carry(Carry::Pixels),
            0x39 => Op::Adjust(Adjust::Interpolate),
            0x3A => Op::Put(Put::MoveStack { set: false }),
            0x3B => Op::Put(Put::MoveStack { set: true }),
            0x3C => Op::Put(Put::AlignReference),
            0x3D => Op::Setting(Setting::Rounding(Round::Double)),
            0x3E => Op::Put(Put::MoveIndirectAbsolute { rounded: false }),
            0x3F => Op::Put(Put::MoveIndirectAbsolute { rounded: true }),
            0x40 => Op::Flow(Flow::Push { count: None, wide: false }),
            0x41 => Op::Flow(Flow::Push { count: None, wide: true }),
            0x42 => Op::Device(Device::WriteStorage),
            0x43 => Op::Device(Device::ReadStorage),
            0x44 => Op::Device(Device::WriteControl),
            0x45 => Op::Device(Device::ReadControl),
            0x46 => Op::Adjust(Adjust::Coordinate { original: false }),
            0x47 => Op::Adjust(Adjust::Coordinate { original: true }),
            0x48 => Op::Put(Put::SetCoordinate),
            0x49 => Op::Adjust(Adjust::Measure { original: false }),
            0x4A => Op::Adjust(Adjust::Measure { original: true }),
            0x4B => Op::Device(Device::PixelsPerEm),
            0x4C => Op::Device(Device::PointSize),
            0x4D => Op::Setting(Setting::AutoFlip(true)),
            0x4E => Op::Setting(Setting::AutoFlip(false)),
            0x50 => Op::Stack(Stack::Binary(Binary::Less)),
            0x51 => Op::Stack(Stack::Binary(Binary::AtMost)),
            0x52 => Op::Stack(Stack::Binary(Binary::Greater)),
            0x53 => Op::Stack(Stack::Binary(Binary::AtLeast)),
            0x54 => Op::Stack(Stack::Binary(Binary::Equal)),
            0x55 => Op::Stack(Stack::Binary(Binary::Unequal)),
            0x56 => Op::Stack(Stack::Parity { odd: true }),
            0x57 => Op::Stack(Stack::Parity { odd: false }),
            0x58 => Op::Flow(Flow::If),
            0x59 => Op::Flow(Flow::EndIf),
            0x5A => Op::Stack(Stack::Binary(Binary::And)),
            0x5B => Op::Stack(Stack::Binary(Binary::Or)),
            0x5C => Op::Stack(Stack::Unary(Unary::Not)),
            0x5D => Op::Adjust(Adjust::DeltaPoint { step: 0 }),
            0x5E => Op::Setting(Setting::DeltaBase),
            0x5F => Op::Setting(Setting::DeltaShift),
            0x60 => Op::Stack(Stack::Binary(Binary::Add)),
            0x61 => Op::Stack(Stack::Binary(Binary::Subtract)),
            0x62 => Op::Stack(Stack::Binary(Binary::Divide)),
            0x63 => Op::Stack(Stack::Binary(Binary::Multiply)),
            0x64 => Op::Stack(Stack::Unary(Unary::Absolute)),
            0x65 => Op::Stack(Stack::Unary(Unary::Negate)),
            0x66 => Op::Stack(Stack::Unary(Unary::Floor)),
            0x67 => Op::Stack(Stack::Unary(Unary::Ceiling)),
            0x68..=0x6B => Op::Stack(Stack::RoundValue),
            // NROUND は丸め方を通さずに返す (白黒の描画に engine compensation は無い)。
            0x6C..=0x6F => Op::Stack(Stack::Unary(Unary::Keep)),
            0x70 => Op::Device(Device::WriteControlUnits),
            0x71 => Op::Adjust(Adjust::DeltaPoint { step: 16 }),
            0x72 => Op::Adjust(Adjust::DeltaPoint { step: 32 }),
            0x73 => Op::Device(Device::DeltaControl { step: 0 }),
            0x74 => Op::Device(Device::DeltaControl { step: 16 }),
            0x75 => Op::Device(Device::DeltaControl { step: 32 }),
            0x76 => Op::Setting(Setting::SuperRounding { slanted: false }),
            0x77 => Op::Setting(Setting::SuperRounding { slanted: true }),
            0x78 => Op::Flow(Flow::JumpIf { wanted: true }),
            0x79 => Op::Flow(Flow::JumpIf { wanted: false }),
            0x7A => Op::Setting(Setting::Rounding(Round::Off)),
            0x7C => Op::Setting(Setting::Rounding(Round::Up)),
            0x7D => Op::Setting(Setting::Rounding(Round::Down)),
            0x80 => Op::Adjust(Adjust::FlipPoints),
            0x81 => Op::Adjust(Adjust::FlipRange { on: true }),
            0x82 => Op::Adjust(Adjust::FlipRange { on: false }),
            0x85 => Op::Device(Device::ScanControl),
            0x86 => Op::Direct(Direct::DualLine { turned: false }),
            0x87 => Op::Direct(Direct::DualLine { turned: true }),
            0x88 => Op::Device(Device::Information),
            0x8A => Op::Stack(Stack::Roll),
            0x8B => Op::Stack(Stack::Binary(Binary::Maximum)),
            0x8C => Op::Stack(Stack::Binary(Binary::Minimum)),
            0x8D => Op::Device(Device::ScanType),
            0x8E => Op::Device(Device::InstructionControl),
            0xB0..=0xB7 => Op::Flow(Flow::Push { count: Some(byte.wrapping_sub(0xAF)), wide: false }),
            0xB8..=0xBF => Op::Flow(Flow::Push { count: Some(byte.wrapping_sub(0xB7)), wide: true }),
            0xC0..=0xDF => Op::Put(Put::MoveDirect(byte & 0x1F)),
            0xE0..=0xFF => Op::Put(Put::MoveIndirect(byte & 0x1F)),
            _ => return None,
        })
    }
}

/// 二つの値の計算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binary {
    /// LT。
    Less,
    /// LTEQ。
    AtMost,
    /// GT。
    Greater,
    /// GTEQ。
    AtLeast,
    /// EQ。
    Equal,
    /// NEQ。
    Unequal,
    /// AND。
    And,
    /// OR。
    Or,
    /// ADD。
    Add,
    /// SUB。
    Subtract,
    /// DIV。
    Divide,
    /// MUL。
    Multiply,
    /// MAX。
    Maximum,
    /// MIN。
    Minimum,
}

/// 一つの値の計算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unary {
    /// NEG。
    Negate,
    /// FLOOR。
    Floor,
    /// CEILING。
    Ceiling,
    /// ABS。
    Absolute,
    /// NOT。
    Not,
    /// NROUND (値のまま)。
    Keep,
}

/// 積んだ二つの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stacked {
    /// 先に積んだ値。
    pub below: i64,
    /// 後に積んだ値。
    pub top: i64,
}

impl Binary {
    /// 先に積んだ値 a と後に積んだ値 b の計算。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 比べる命令は 1 か 0、他は和と差 (a - b) @kani(gdi_bytecode_values)
    pub fn of(self, stacked: Stacked) -> Option<i64> {
        let Stacked { below: a, top: b } = stacked;
        let truth = match self {
            Binary::Less => a < b,
            Binary::Greater => a > b,
            Binary::And => a != 0 && b != 0,
            Binary::Or => a != 0 || b != 0,
            Binary::AtMost => a <= b,
            Binary::AtLeast => a >= b,
            Binary::Equal => a == b,
            Binary::Unequal => a != b,
            Binary::Add => return a.checked_add(b),
            Binary::Subtract => return a.checked_sub(b),
            // 26.6 の割り算は 0 の方へ、掛け算は半分を 0 から遠い方へ丸める (FreeType)。
            Binary::Divide => return match a.checked_mul(PIXEL) {
                Some(wide) => wide.checked_div(b),
                None => None,
            },
            Binary::Multiply => return muldiv(a, b, PIXEL),
            Binary::Maximum => return Some(if a > b { a } else { b }),
            Binary::Minimum => return Some(if a < b { a } else { b }),
        };
        Some(i64::from(truth))
    }
}

impl Unary {
    /// 値 `a` の計算。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 符号の反対、`a` 以下の最大の画素の整数、`a` 以上の最小の画素の整数 @kani(gdi_bytecode_values)
    pub fn of(self, a: i64) -> Option<i64> {
        match self {
            Unary::Keep => Some(a),
            Unary::Not => Some(i64::from(a == 0)),
            Unary::Absolute => a.checked_abs(),
            Unary::Negate => a.checked_neg(),
            Unary::Floor => floor_div(a, PIXEL).checked_mul(PIXEL),
            Unary::Ceiling => floor_div(a.checked_add(PIXEL.saturating_sub(1))?, PIXEL).checked_mul(PIXEL),
        }
    }
}
