//! 宣言の命令を読む。
use super::super::super::element::Class;
use super::*;
use crate::shading::program::Form;

/// 一つの宣言。
#[derive(Clone, Copy, Debug)]
pub(super) enum Declared {
    /// 資源の口と、その次元。
    View(usize, (Form, Class)),
    /// 定数のバッファの口と、読む数。
    Buffer(usize, usize),
    /// 取り方の口。
    Picker(usize),
    /// シェーダーの全体の旗。
    Flags,
    /// 頂点のバッファから来る入力。
    Fed(usize),
    /// 前の段から来る入力と、読む要素の覆い。
    Passed(usize, usize),
    /// 補間しない (三角形の初めの頂点の語のままの) 入力と、読む要素の覆い。
    Held(usize, usize),
    /// システムの作る入力。
    Made(usize, System),
    /// 出力。
    Output(usize),
    /// 位置の出力。
    Position(usize),
    /// 深さの出力。
    Depth,
    /// 一時のレジスタの数。
    Temps(usize),
    /// 番号で引く並びの番号と長さ。
    Array(usize, usize),
    /// 計算の段の一つの組の糸の数。
    Group([u32; 3]),
    /// 型のある、符号の無い整数の、バッファの順番の無い見え方の口。
    Store(usize),
    /// 組の糸が分け持つ記憶。
    Shared(usize, Layout, u32),
    /// 計算の段の他のバッファの口。
    Bound(bool, usize, Layout),
}

impl Declared {
    /// 段 `stage` の頭の語 `token` の宣言。
    ///
    /// # 契約
    /// - 拒む: 宣言でないか、受けない宣言なら `None`
    /// - 後: 宣言の中身 @test(the_used_shaders_are_read)
    /// - 失敗: 変えうる words — 途中まで読む
    pub(super) fn read(stage: Stage, token: u32, words: &mut Tokens<'_>) -> Option<Self> {
        Some(match token & 0x7FF {
            // 資源は 1D (次元 2) か 2D (次元 3) か 1D の枚の並び (次元 7) か 3D (次元 5) か立方体 (次元 6) か 2D の枚の並び (次元 8) で、四つの要素の型は同じ。
            88 if matches!(bits(token, 11, 5), 2 | 3 | 5 | 6 | 7 | 8) && stage != Stage::Compute => {
                let slot = Operand::read(words)?.slot()?;
                let class = match words.next()? {
                    0x5555 => Class::Float,
                    0x4444 => Class::Uint,
                    0x3333 => Class::Sint,
                    _ => return None,
                };
                let form = match bits(token, 11, 5) {
                    2 => Form::Line,
                    7 => Form::Lines,
                    5 => Form::Volume,
                    6 => Form::Cube,
                    8 => Form::Planes,
                    _ => Form::Plane,
                };
                Self::View(slot, (form, class))
            }
            // 読むバッファは、型のあるもの (次元 1。計算の段は符号の無い整数) と、構造の並びと、生の並び。
            88 if bits(token, 11, 5) == 1 => {
                let slot = Operand::read(words)?.slot()?;
                let class = match words.next()? {
                    0x5555 if stage != Stage::Compute => Class::Float,
                    0x4444 => Class::Uint,
                    0x3333 if stage != Stage::Compute => Class::Sint,
                    _ => return None,
                };
                Self::Bound(false, slot, Layout::Typed(class))
            }
            // dcl_tgsm_raw はバイト数、dcl_tgsm_structured は構造のバイト数と数。
            159 if stage == Stage::Compute => {
                let slot = Operand::read(words)?.slot()?;
                Self::Shared(slot, Layout::Raw, words.next()?)
            }
            160 if stage == Stage::Compute => {
                let slot = Operand::read(words)?.slot()?;
                let (stride, count) = (words.next()?, words.next()?);
                Self::Shared(slot, Layout::Structured(stride), stride.checked_mul(count)?)
            }
            161 => Self::Bound(false, Operand::read(words)?.slot()?, Layout::Raw),
            157 if stage == Stage::Compute => Self::Bound(true, Operand::read(words)?.slot()?, Layout::Raw),
            158 | 162 if token & 0x7FF == 162 || stage == Stage::Compute => {
                let slot = Operand::read(words)?.slot()?;
                Self::Bound(token & 0x7FF == 158, slot, Layout::Structured(words.next()?))
            }
            89 => {
                let operand = Operand::read(words)?;
                let (Place::Constant(slot, count), true) = (operand.place()?, operand.moved.is_none()) else { return None };
                Self::Buffer(slot, count)
            }
            90 => Self::Picker(Operand::read(words)?.slot()?),
            106 => Self::Flags,
            95 if stage == Stage::Compute => {
                let (system, at) = thread(bits(Operand::read(words)?.token, 12, 8))?;
                Self::Made(at, system)
            }
            95 => {
                let Place::Input(at) = Operand::read(words)?.place()? else { return None };
                Self::Fed(at)
            }
            155 if stage == Stage::Compute => Self::Group([words.next()?, words.next()?, words.next()?]),
            // バッファ (次元 1) で、四つの要素とも符号の無い整数のものだけ。
            156 if stage == Stage::Compute && bits(token, 11, 5) == 1 => {
                let slot = Operand::read(words)?.slot()?;
                if words.next()? != 0x4444 {
                    return None;
                }
                Self::Store(slot)
            }
            // 画素の入力は、遠近を直した平面 (2) と、補間しない値 (1)。
            98 if matches!(bits(token, 11, 4), 1 | 2) => {
                let operand = Operand::read(words)?;
                let Place::Input(at) = operand.place()? else { return None };
                let mask = bits(operand.token, 4, 4);
                if bits(token, 11, 4) == 1 { Self::Held(at, mask) } else { Self::Passed(at, mask) }
            }
            96 | 97 | 99 | 100 => {
                let operand = Operand::read(words)?;
                let Place::Input(at) = operand.place()? else { return None };
                match (words.next()?, stage) {
                    (1, Stage::Pixel) => Self::Made(at, System::Position),
                    // 番号は一つの語で、レジスタの x にある並びだけ。
                    (6, Stage::Vertex) if bits(operand.token, 4, 4) == 1 => Self::Made(at, System::VertexId),
                    (8, Stage::Vertex) if bits(operand.token, 4, 4) == 1 => Self::Made(at, System::InstanceId),
                    _ => return None,
                }
            }
            101 => match Operand::read(words)?.place()? {
                Place::Output(at) => Self::Output(at),
                Place::Depth => Self::Depth,
                Place::Temp(_) | Place::Input(_) | Place::Constant(..) | Place::Array(..) | Place::Table(_) => return None,
            },
            103 => {
                let (Place::Output(at), 1) = (Operand::read(words)?.place()?, words.next()?) else { return None };
                Self::Position(at)
            }
            104 => Self::Temps(words.number()?),
            105 => {
                let (at, len, 4) = (words.number()?, words.number()?, words.next()?) else { return None };
                Self::Array(at, len)
            }
            _ => return None,
        })
    }
}
