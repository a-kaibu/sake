//! 命令の番号と、値の計算の命令。

use super::round::Round;
use super::vector::muldiv;
use super::{Axis, PIXEL};
use sake_raster::division::floor_div;
mod arithmetic;
pub use arithmetic::{Binary, Unary, Stacked};
mod decode;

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

