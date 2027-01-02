//! 命令に落とす途中の形: 1つずつの成分と、入れ子の命令の並び。
mod operations;

/// 命令の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Op(pub(super) u16);

/// 命令の番号に名前を付ける。
macro_rules! ops {
    ($($name:ident = $number:literal,)*) => {
        impl Op {
            $(
                #[doc = concat!("命令 `", stringify!($name), "`。")]
                pub(super) const $name: Self = Self($number);
            )*
        }
    };
}

ops! {
    ADD = 0, AND = 1, BREAK = 2, BREAKC = 3, CASE = 6, CONTINUE = 7, DEFAULT = 10, DERIV_X = 11, DERIV_Y = 12, DISCARD = 13,
    DIV = 14, DP2 = 15, DP3 = 16, DP4 = 17, ELSE = 18, ENDIF = 21, ENDLOOP = 22, ENDSWITCH = 23, EQ = 24, EXP = 25, FRC = 26,
    FTOI = 27, FTOU = 28, GE = 29, IADD = 30, IF = 31, IEQ = 32, IGE = 33, ILT = 34, IMAD = 35, IMAX = 36, IMIN = 37, IMUL = 38, INE = 39,
    INEG = 40, ISHL = 41, ISHR = 42, ITOF = 43, LD = 45, LDMS = 46, LOG = 47, LOOP = 48, LT = 49, MAD = 50, MIN = 51, MAX = 52,
    MOV = 54, MOVC = 55, MUL = 56, NE = 57, NOT = 59, OR = 60, RESINFO = 61, RET = 62, ROUND_NE = 64, ROUND_NI = 65,
    ROUND_PI = 66, ROUND_Z = 67, RSQ = 68, SAMPLE = 69, SAMPLE_C = 70, SAMPLE_C_LZ = 71, SAMPLE_L = 72, SAMPLE_D = 73, SAMPLE_B = 74,
    SQRT = 75, SWITCH = 76, SINCOS = 77, UDIV = 78, ULT = 79, UGE = 80, UMUL = 81, UMAX = 83, UMIN = 84, USHR = 85, UTOF = 86, XOR = 87,
    LOD = 108, GATHER = 109, SAMPLE_POS = 110, SAMPLE_INFO = 111, BUFINFO = 121, DERIV_X_COARSE = 122, DERIV_X_FINE = 123,
    DERIV_Y_COARSE = 124, DERIV_Y_FINE = 125, GATHER_C = 126, GATHER_PO = 127, GATHER_PO_C = 128, RCP = 129, F32TOF16 = 130,
    F16TOF32 = 131, COUNTBITS = 134, FIRSTBIT_HI = 135, FIRSTBIT_LO = 136, FIRSTBIT_SHI = 137, UBFE = 138, IBFE = 139, BFI = 140, BFREV = 141, EVAL_SNAPPED = 203, EVAL_SAMPLE_INDEX = 204,
    EVAL_CENTROID = 205, MSAD = 213,
}

/// 成分の元。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Base {
    /// 書かれた値。
    Word(u32),
    /// 値の番号と、その成分。
    Lane(usize, u8),
    /// 入力のレジスタと成分。
    Input(u32, u8),
    /// レジスタを持たない入力。引数の種類の番号。
    Special(u32),
    /// `cbuffer` の番号、レジスタ、成分、足す番号。
    Constant(usize, u32, u8, Option<(usize, u8)>),
    /// 書かれた表のレジスタ、成分、足す番号。
    Table(u32, u8, Option<(usize, u8)>),
    /// 物の変数の番号と、並びの中の番号。
    Thing(usize, u32),
    /// 決まっていない。出所の番号。
    Unset(usize),
    /// あるはずの成分が無かった。書き出す所まで残れば、翻訳を拒む ([`Refusal::LostValue`](crate::Refusal::LostValue))。
    Lost,
}

/// 1つの成分。
#[derive(Clone, Copy, Debug)]
pub(super) struct Cell {
    /// 元。
    pub(super) base: Base,
    /// 符号を変える。
    pub(super) negative: bool,
    /// 絶対値を取る。符号を変える前に取る。
    pub(super) absolute: bool,
    /// 実行時の値を使う小数の計算を畳んでできた定数。Windows は後の段で畳むので、読み直しではまだ定数でない (`guest/d3dcasfloat.c`)。
    pub(super) late: bool,
}
mod identity;

/// 書き先。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    /// 値の番号。
    Value(usize),
    /// 出力のレジスタ。
    Output(u32),
    /// レジスタを持たない出力。引数の種類の番号。
    Special(u32),
    /// 添え字で読み書きする並びの番号、レジスタ、足す番号。
    Array(usize, u32, Option<(usize, u8)>),
}

/// 書き先と、命令の成分ごとの書き先の成分。同じ成分をいくつもの所に書ける。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Out {
    /// 書き先。
    pub(super) target: Target,
    /// (書き先の成分, 命令の成分)。
    pub(super) lanes: Vec<(u8, u8)>,
}

/// 物を読む命令の追加の形。
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(super) struct Fetch {
    /// 書かれたずらし。
    pub(super) offset: [i8; 3],
    /// 読む物の変数の番号と、並びの中の番号。
    pub(super) resource: Option<(usize, u32)>,
    /// 標本の取り方の変数の番号と、並びの中の番号。
    pub(super) sampler: Option<(usize, u32)>,
    /// 集める成分。
    pub(super) channel: u8,
    /// 大きさを整数で返す。
    pub(super) whole: bool,
}

/// 添え字で読み書きする並びの番号、レジスタ、足す番号。
pub(super) type ArrayAt = (usize, u32, Option<(usize, u8)>);

/// 命令。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Inst {
    /// 書かれたとおりに計算する。
    pub(super) precise: bool,
    /// 番号。
    pub(super) op: Op,
    /// 0 から 1 に収める。
    pub(super) saturate: bool,
    /// 書き先。2つ目は `sincos` の cos など。
    pub(super) outs: [Option<Out>; 2],
    /// 読む成分。
    pub(super) sources: Vec<Vec<Cell>>,
    /// 物を読むならその形。
    pub(super) fetch: Option<Fetch>,
    /// 添え字で読み書きする並びから読むなら、並びの番号、レジスタ、足す番号。
    pub(super) array: Option<ArrayAt>,
}

impl Inst {
    /// 書き先が1つ目だけなら、その書き先。
    ///
    /// # 契約
    /// - 拒む: 2つ目があるか、1つ目が無ければ `None`
    /// - 後: 1つ目の書き先 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self) -> Option<&Out>)]
    pub(super) const fn only(&self) -> Option<&Out> {
        let [first, second] = &self.outs;
        if second.is_some() { None } else { first.as_ref() }
    }

    /// [`Inst::only`] の、書き換えられる形。
    ///
    /// # 契約
    /// - 拒む: 2つ目があるか、1つ目が無ければ `None`
    /// - 後: 1つ目の書き先 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Option<&mut Out>)]
    pub(super) const fn only_mut(&mut self) -> Option<&mut Out> {
        let [first, second] = &mut self.outs;
        if second.is_some() { None } else { first.as_mut() }
    }
}

/// 値への写し: 書き先の値と成分、読む成分。
pub(super) type Copies = Vec<((usize, u8), Cell)>;

/// 入れ子の命令。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// 命令1つ。
    Do(Inst),
    /// 同時に写す。
    Copy(Copies),
    /// 後で写しを入れる穴の番号。
    Hole(usize),
    /// `if`。`nonzero` でなければ 0 の時に入る。
    If {
        /// 条件。
        test: Cell,
        /// 0 でない時に入る。
        nonzero: bool,
        /// 入った時。
        then: Vec<Step>,
        /// 入らなかった時。
        other: Vec<Step>,
    },
    /// 繰り返し。
    Loop(Vec<Step>),
    /// `switch`。名札の無いものは `default`。
    Switch(Cell, Vec<(Vec<Option<u32>>, Vec<Step>)>),
    /// `break`
    Break,
    /// 条件が 0 でなければ `break`。`false` なら 0 の時。
    BreakIf(Cell, bool),
    /// `continue`
    Continue,
    /// 条件が 0 でなければ画素を捨てる。`false` なら 0 の時。
    Discard(Cell, bool),
    /// `ret`
    Return,
}

impl Cell {
    /// 値として同じか。決まっていない成分は、出所が違っても同じ。
    ///
    /// # 契約
    /// - 後: 値として同じか。決まっていない成分は、出所が違っても同じ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, Self) -> bool)]
    pub(super) fn same(self, other: Self) -> bool {
        self == other || (self.vacant() && other.vacant())
    }

    /// 決まっていないか。
    ///
    /// # 契約
    /// - 後: 決まっていないなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn vacant(self) -> bool {
        matches!(self.base, Base::Unset(_))
    }

    /// 元 `base` そのまま。
    ///
    /// # 契約
    /// - 後: 元 `base` そのまま @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Base) -> Self)]
    pub(super) const fn new(base: Base) -> Self {
        Self { base, negative: false, absolute: false, late: false }
    }

    /// 書かれた値。
    ///
    /// # 契約
    /// - 後: 書かれた値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(u32) -> Self)]
    pub(super) const fn word(value: u32) -> Self {
        Self::new(Base::Word(value))
    }
}

#[cfg(test)]
mod tests {
    use super::{Base, Cell};

    #[test]
    fn a_missing_lane_is_lost() {
        let (two, one, lost) = ([Cell::word(3), Cell::word(4)], [Cell::word(5)], Cell::new(Base::Lost));
        assert_eq!((Cell::at(&two, 1), Cell::at(&two, 2)), (Cell::word(4), lost));
        assert_eq!((Cell::spread(&two, 1), Cell::spread(&one, 3), Cell::spread(&[], 0)), (Cell::word(4), Cell::word(5), lost));
        assert_eq!(Cell::part(&two, 1, 2), [Cell::word(4), lost]);
    }
}
