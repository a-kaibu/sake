//! TrueType のグリフの命令の実行: em の単位の輪郭を、横と縦の画素の大きさに合わせた 1/64 画素の輪郭にする。
//!
//! 命令は OpenType の仕様 (Microsoft Learn の TrueType の命令の一覧) に従う。輪郭を描くのは Windows の画素と確かめた命令
//! ([`Set::Drawn`]、msgothic.ttc の使うもの) だけの字で、送り幅は全ての命令 ([`Set::Whole`]) を実行して決める。
//! 横と縦の大きさが違うとき (CreateFont の幅の指定)、CVT は大きい方の大きさで持ち、小さい方の軸では大きさの比を掛けて読む。
//! その積の半端は 0 から遠い方へ丸める (guest/glyphwidths.golden の、横がちょうど縦の半分の大きさ)。
//! 大きさを掛けた座標の半端は上へ丸める (guest/glyphbold.golden の、命令で動かない `<`・`>`・`。` の画素)。

mod getinfo;
mod op;
mod round;
mod scantype;
mod step;
mod subpixel;
mod vector;

pub use subpixel::{Compatible, Raster};
pub use self::op::Set;
use self::op::{Flow, Op};
use self::round::Round;
use self::vector::{UNIT, Vector, muldiv};
use super::cleartype::Point;
use super::ttf::{OutlinePoint, Part};
use sake_raster::division::floor_div;
use sake_ordered::BTreeMap;
mod code;
use code::{Code, between};
mod prepare;
mod glyph;
mod units;
pub use units::{Ppem, Axis};
use units::{Pair, scaled};

/// 1 画素の座標の数 (26.6 の固定小数点)。
pub const PIXEL: i64 = 64;
/// 大きさの比の 1 (16.16 の固定小数点)。
const ONE: i64 = 1 << 16;
/// 呼び出しの深さの上限。
const DEEPEST: usize = 16;
/// 一つの字で実行する命令の数の上限 (繰り返しの呼び出しが終わらない並びを断る)。
const LONGEST: u32 = 1 << 20;

/// 字の点。
#[derive(Clone, Copy, Debug, Default)]
struct Knot {
    /// em の単位の座標。
    units: Pair<i64>,
    /// 大きさを掛けた元の座標。
    first: Pair<i64>,
    /// 命令で動かした今の座標。
    now: Pair<i64>,
    /// 命令が動かした軸。
    touched: Pair<bool>,
    /// 曲線の上の点か。
    on: bool,
}

/// フォントの命令の表。
#[derive(Clone, Copy, Debug)]
pub struct Program<'a> {
    /// fpgm: 関数の定義。
    pub functions: &'a [u8],
    /// prep: 大きさごとの準備。
    pub prepare: &'a [u8],
    /// cvt の FWORD の並び。
    pub controls: &'a [u8],
    /// 影の区域の点の数 (maxp の maxTwilightPoints)。
    pub twilight: u16,
    /// 記憶域の数 (maxp の maxStorage)。
    pub storage: u16,
    /// 実行する命令の集まり。
    pub set: Set,
}

/// 区域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zone {
    /// 影の区域 (0)。
    Twilight,
    /// 字の区域 (1)。
    Glyph,
}

/// 描き方の状態 (OpenType の仕様の graphics state)。
#[derive(Clone, Copy, Debug)]
struct State {
    /// 射影の向き。
    projection: Vector,
    /// 自由の向き。
    freedom: Vector,
    /// 元の輪郭を射影する向き。
    dual: Vector,
    /// 基準の点 rp0・rp1・rp2。
    references: [usize; 3],
    /// 区域 zp0・zp1・zp2。
    zones: [Zone; 3],
    /// SLOOP の回数。
    repeats: i64,
    /// 丸め方。
    round: Round,
    /// 最小の距離。
    minimum: i64,
    /// CVT に寄せる幅の上限。
    cut_in: i64,
    /// 一本の幅に寄せる幅の上限。
    single_cut_in: i64,
    /// 一本の幅。
    single: i64,
    /// CVT の符号を元の距離に合わせるか。
    auto_flip: bool,
    /// DELTA の大きさの基準。
    delta_base: i64,
    /// DELTA の幅の指数。
    delta_shift: i64,
}

impl State {
    /// 始まりの状態 (OpenType の仕様の既定の値)。
    const START: State = State {
        projection: Vector::X,
        freedom: Vector::X,
        dual: Vector::X,
        references: [0; 3],
        zones: [Zone::Glyph; 3],
        repeats: 1,
        round: Round::Grid,
        minimum: 64,
        cut_in: 68,
        single_cut_in: 0,
        single: 0,
        auto_flip: true,
        delta_base: 9,
        delta_shift: 3,
    };

    /// 向き・基準の点・区域・回数を始まりの値に戻した状態 (prep の設定のうち、字の命令に渡らないもの)。
    const fn restarted(self) -> State {
        State { projection: Vector::X, freedom: Vector::X, dual: Vector::X, references: [0; 3], zones: [Zone::Glyph; 3], repeats: 1, ..self }
    }
}

/// 一つの大きさの命令の実行の状態。
pub struct Machine<'a> {
    /// em の画素の数。
    ppem: Pair<i64>,
    /// 大きい方の em の画素の数に対する比 (16.16)。
    ratio: Pair<i64>,
    /// em の単位。
    upm: i64,
    /// 実行する命令の集まり。
    set: Set,
    /// 関数。
    functions: BTreeMap<i64, &'a [u8]>,
    /// CVT (大きい方の大きさの 1/64 画素)。
    controls: Vec<i64>,
    /// 記憶域。
    storage: Vec<i64>,
    /// 影の区域の点。
    twilight: Vec<Knot>,
    /// 積んだ値。
    stack: Vec<i64>,
    /// 今の描き方の状態。
    state: State,
    /// prep の終わりの状態 (字の命令の始まり)。
    prepared: State,
    /// 細い所を補う大きさの条件 (SCANCTRL)。
    scan_control: i64,
    /// 補い方 (SCANTYPE)。
    scan_type: i64,
    /// INSTCTRL の旗 (1: 字の命令を実行しない、2: prep の状態を使わない)。
    control: i64,
    /// 点 (輪郭の点、続いて送り幅の始まりと終わりと、縦の二つの点) と、輪郭ごとの終わりの次の点の番号。
    knots: Vec<Knot>,
    ends: Vec<usize>,
    /// 残りの命令の数。
    left: u32,
    /// 複合のグリフの全体の命令の実行中か (元の座標は大きさを掛けた後の値)。
    composite: bool,
    /// 向ける描き方。
    raster: Raster,
    /// ClearType の字の命令の実行中だけの状態。
    glyph: Option<subpixel::Glyph>,
}

/// 字の区域の、輪郭の点の後の点の数 (OpenType の仕様の phantom points)。
const PHANTOMS: usize = 4;

impl<'a> Machine<'a> {
    /// 関数の本体を実行する。ClearType の字では、大きさごとに点をずらす関数の深さを数える。
    fn call(&mut self, body: &'a [u8], depth: usize) -> Option<()> {
        let deltas = u32::from(self.glyph.is_some() && subpixel::shifts_by_size(body));
        if let Some(glyph) = self.glyph.as_mut() {
            glyph.deltas = glyph.deltas.checked_add(deltas)?;
        }
        self.run(body, depth)?;
        if let Some(glyph) = self.glyph.as_mut() {
            glyph.deltas = glyph.deltas.checked_sub(deltas)?;
        }
        Some(())
    }

    /// 命令の列を終わりまで実行する。
    ///
    /// # 契約
    /// - 拒む: 集まりに無い命令か、値の足りない命令か、無い番号か、溢れか、[`DEEPEST`]・[`LONGEST`] を超える実行なら `None`
    /// - 後: 列の全ての命令の働き @test(the_hinted_outline_is_that_of_freetype)
    #[flux_rs::spec(fn(&mut Self, &[u8], usize) -> Option<()>)]
    fn run(&mut self, code: &'a [u8], depth: usize) -> Option<()> {
        if depth > DEEPEST {
            return None;
        }
        let mut code = Code::new(code, self.set);
        while let Some(byte) = code.byte() {
            self.left = self.left.checked_sub(1)?;
            match self.set.of(byte)? {
                Op::Flow(Flow::Repeat) => {
                    let (function, times) = (self.pop()?, self.pop()?);
                    let body = *self.functions.get(&function)?;
                    for _ in 0..times {
                        self.left = self.left.checked_sub(1)?;
                        self.call(body, depth.checked_add(1)?)?;
                    }
                }
                Op::Flow(Flow::Call) => {
                    let function = self.pop()?;
                    let body = *self.functions.get(&function)?;
                    self.call(body, depth.checked_add(1)?)?;
                }
                Op::Flow(Flow::Define) => {
                    let function = self.pop()?;
                    self.functions.insert(function, code.body()?);
                }
                Op::Flow(Flow::Push { count, wide }) => self.stack.extend(code.pushed(count, wide)?),
                Op::Flow(Flow::If) => {
                    if self.pop()? == 0 {
                        code.skip(true)?;
                    }
                }
                Op::Flow(Flow::Else) => code.skip(false)?,
                Op::Flow(Flow::Jump) => code.jump(self.pop()?)?,
                Op::Flow(Flow::JumpIf { wanted }) => {
                    let (condition, offset) = (self.pop()?, self.pop()?);
                    if (condition != 0) == wanted {
                        code.jump(offset)?;
                    }
                }
                Op::Flow(Flow::EndIf) => {}
                Op::Flow(Flow::End) => return None,
                other @ (Op::Direct(_) | Op::Setting(_) | Op::Stack(_) | Op::Device(_) | Op::Put(_) | Op::Carry(_) | Op::Adjust(_)) => self.step(other)?,
            }
        }
        Some(())
    }
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
