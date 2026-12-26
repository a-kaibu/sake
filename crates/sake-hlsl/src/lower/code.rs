//! 命令に落とす途中の形: 1つずつの成分と、入れ子の命令の並び。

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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Cell {
    /// 元。
    pub(super) base: Base,
    /// 符号を変える。
    pub(super) negative: bool,
    /// 絶対値を取る。符号を変える前に取る。
    pub(super) absolute: bool,
}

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
    ///
    /// 篩型で絞らない: どの命令でも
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: どの命令でも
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
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self, Self) -> bool)]
    pub(super) fn same(self, other: Self) -> bool {
        self == other || (self.vacant() && other.vacant())
    }

    /// 決まっていないか。
    ///
    /// # 契約
    /// - 後: 決まっていないなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn vacant(self) -> bool {
        matches!(self.base, Base::Unset(_))
    }

    /// 元 `base` そのまま。
    ///
    /// # 契約
    /// - 後: 元 `base` そのまま @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Base) -> Self)]
    pub(super) const fn new(base: Base) -> Self {
        Self { base, negative: false, absolute: false }
    }

    /// 書かれた値。
    ///
    /// # 契約
    /// - 後: 書かれた値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(u32) -> Self)]
    pub(super) const fn word(value: u32) -> Self {
        Self::new(Base::Word(value))
    }

    /// 並び `cells` の成分 `lane`。無ければ [`Base::Lost`]。
    ///
    /// # 契約
    /// - 後: `lane` 番目の成分。並びの外なら `Lost` @test(sake-hlsl lower::code::tests::a_missing_lane_is_lost)
    ///
    /// 篩型で絞らない: 番号はどれでも (外なら失ったと答える)
    #[flux_rs::spec(fn(&[Self], usize) -> Self)]
    pub(super) fn at(cells: &[Self], lane: usize) -> Self {
        match cells.get(lane) {
            Some(cell) => *cell,
            None => Self::new(Base::Lost),
        }
    }

    /// 並び `cells` を全部の成分に配ったときの、成分 `lane`。1 つだけの並びは、どの成分でも同じ値。
    ///
    /// # 契約
    /// - 後: `lane` 番目の成分。並びの外なら最初の成分、空なら `Lost` @test(sake-hlsl lower::code::tests::a_missing_lane_is_lost)
    ///
    /// 篩型で絞らない: 番号はどれでも (外なら最初の成分)
    #[flux_rs::spec(fn(&[Self], usize) -> Self)]
    pub(super) fn spread(cells: &[Self], lane: usize) -> Self {
        Self::at(cells, if lane < cells.len() { lane } else { 0 })
    }

    /// 並び `cells` の、`from` から `width` 個の成分。
    ///
    /// # 契約
    /// - 後: `width` 個の成分。並びの外は `Lost` @test(sake-hlsl lower::code::tests::a_missing_lane_is_lost)
    ///
    /// 篩型で絞らない: 範囲はどれでも (外なら失ったと答える)
    #[flux_rs::spec(fn(&[Self], usize, usize) -> Vec<Self>)]
    pub(super) fn part(cells: &[Self], from: usize, width: usize) -> Vec<Self> {
        (from..from.saturating_add(width)).map(|lane| Self::at(cells, lane)).collect()
    }

    /// 書かれた小数。
    ///
    /// # 契約
    /// - 後: 書かれた小数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(f32) -> Self)]
    pub(super) const fn real(value: f32) -> Self {
        Self::word(value.to_bits())
    }

    /// 書かれた値なら、その値。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 書かれた値なら、その値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> Option<u32>)]
    pub(super) const fn as_word(self) -> Option<u32> {
        match self.base {
            Base::Word(value) => Some(value),
            Base::Lane(..) | Base::Input(..) | Base::Constant(..) | Base::Table(..) | Base::Special(_) | Base::Thing(..) | Base::Unset(_) | Base::Lost => None,
        }
    }

    /// 書かれた小数なら、その値。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 書かれた小数なら、その値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> Option<f32>)]
    pub(super) fn as_real(self) -> Option<f32> {
        self.as_word().map(f32::from_bits)
    }

    /// 小数として符号を変える。
    ///
    /// # 契約
    /// - 後: 小数として符号を変える @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(super) const fn negate(self) -> Self {
        match self.base {
            Base::Word(value) => Self::word(value ^ 0x8000_0000),
            Base::Lane(..) | Base::Input(..) | Base::Special(_) | Base::Constant(..) | Base::Table(..) | Base::Thing(..) | Base::Unset(_) | Base::Lost => Self { negative: !self.negative, ..self },
        }
    }

    /// 小数として絶対値を取る。
    ///
    /// # 契約
    /// - 後: 小数として絶対値を取る @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(super) const fn positive(self) -> Self {
        match self.base {
            Base::Word(value) => Self::word(value & 0x7fff_ffff),
            Base::Lane(..) | Base::Input(..) | Base::Special(_) | Base::Constant(..) | Base::Table(..) | Base::Thing(..) | Base::Unset(_) | Base::Lost => Self { negative: false, absolute: true, ..self },
        }
    }

    /// 整数として符号を変える。
    ///
    /// # 契約
    /// - 後: 整数として符号を変える @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(super) const fn minus(self) -> Self {
        match self.base {
            Base::Word(value) => Self::word(value.wrapping_neg()),
            Base::Lane(..) | Base::Input(..) | Base::Special(_) | Base::Constant(..) | Base::Table(..) | Base::Thing(..) | Base::Unset(_) | Base::Lost => Self { negative: !self.negative, ..self },
        }
    }

    /// 符号も絶対値も付かないか。
    ///
    /// # 契約
    /// - 後: 符号も絶対値も付かないなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn bare(self) -> bool {
        !self.negative && !self.absolute
    }

    /// 足す番号に使っている値の成分。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 足す番号に使っている値の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> Option<(usize, u8)>)]
    pub(super) const fn index(self) -> Option<(usize, u8)> {
        match self.base {
            Base::Constant(_, _, _, index) | Base::Table(_, _, index) => index,
            Base::Word(_) | Base::Lane(..) | Base::Input(..) | Base::Special(_) | Base::Thing(..) | Base::Unset(_) | Base::Lost => None,
        }
    }

    /// 読む値の成分。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 読む値の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> Option<(usize, u8)>)]
    pub(super) const fn lane(self) -> Option<(usize, u8)> {
        if let Base::Lane(value, lane) = self.base { Some((value, lane)) } else { None }
    }

    /// 同じレジスタから、同じ読み方で読めるか。
    ///
    /// # 契約
    /// - 後: 同じレジスタから、同じ読み方で読めるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self, Self) -> bool)]
    pub(super) fn mates(self, other: Self) -> bool {
        let same = match (self.base, other.base) {
            (Base::Word(_) | Base::Unset(_), Base::Word(_) | Base::Unset(_)) => true,
            (Base::Lane(left, _), Base::Lane(right, _)) => left == right,
            (Base::Input(left, _), Base::Input(right, _)) => left == right,
            (Base::Constant(left, slot, _, index), Base::Constant(right, other, _, at)) => left == right && slot == other && index == at,
            (Base::Table(slot, _, index), Base::Table(other, _, at)) => slot == other && index == at,
            (left, right) => left == right,
        };
        same && self.negative == other.negative && self.absolute == other.absolute
    }
}

impl Inst {
    /// 書き先の成分ごとの、命令の成分。
    ///
    /// # 契約
    /// - 後: 書き先の成分ごとの、命令の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    pub(super) fn lanes_from(&self) -> Vec<u8> {
        let mut found = Vec::new();
        for out in self.outs.iter().flatten() {
            for (_, from) in &out.lanes {
                found.push(*from);
            }
        }
        found
    }
}

impl Op {
    /// 成分ごとに計算するか。
    ///
    /// # 契約
    /// - 後: 成分ごとに計算するなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn lanewise(self) -> bool {
        !matches!(
            self,
            Self::DP2
                | Self::DP3
                | Self::DP4
                | Self::LD
                | Self::LDMS
                | Self::RESINFO
                | Self::SAMPLE
                | Self::SAMPLE_C
                | Self::SAMPLE_C_LZ
                | Self::SAMPLE_L
                | Self::SAMPLE_D
                | Self::SAMPLE_B
                | Self::LOD
                | Self::GATHER
                | Self::GATHER_C
                | Self::GATHER_PO
                | Self::GATHER_PO_C
                | Self::SAMPLE_POS
                | Self::SAMPLE_INFO
                | Self::BUFINFO
        ) || self.evaluates()
    }

    /// 入力を補間し直すか。
    ///
    /// # 契約
    /// - 後: 入力を補間し直すなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn evaluates(self) -> bool {
        matches!(self, Self::EVAL_SNAPPED | Self::EVAL_SAMPLE_INDEX | Self::EVAL_CENTROID)
    }

    /// 引数に整数の符号を付けられるか。
    ///
    /// # 契約
    /// - 後: 引数に整数の符号を付けられるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn signs(self) -> bool {
        matches!(
            self,
            Self::IADD | Self::IMAD | Self::IMUL | Self::IMAX | Self::IMIN | Self::ITOF | Self::ILT | Self::IGE | Self::IEQ | Self::INE
        )
    }

    /// ビットをずらすか。
    ///
    /// # 契約
    /// - 後: ビットをずらすなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn shifts(self) -> bool {
        matches!(self, Self::ISHL | Self::ISHR | Self::USHR)
    }

    /// 1つの成分を 4 つの点から集めるか。
    ///
    /// # 契約
    /// - 後: 1つの成分を 4 つの点から集めるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn gathers(self) -> bool {
        matches!(self, Self::GATHER | Self::GATHER_C | Self::GATHER_PO | Self::GATHER_PO_C)
    }

    /// 小数を計算して丸めるか、小数を比べるか。
    ///
    /// # 契約
    /// - 後: 小数を計算して丸めるか、小数を比べるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn rounds(self) -> bool {
        matches!(
            self,
            Self::ADD | Self::MUL | Self::MAD | Self::DIV | Self::FRC | Self::EXP | Self::LOG | Self::SQRT | Self::RSQ | Self::LT | Self::GE | Self::EQ | Self::NE
        )
    }

    /// 初めの2つの引数を入れ替えても同じか。
    ///
    /// # 契約
    /// - 後: 初めの2つの引数を入れ替えても同じなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn swaps(self) -> bool {
        matches!(
            self,
            Self::ADD | Self::MUL | Self::MAD | Self::IADD | Self::IMUL | Self::IMAD | Self::AND | Self::OR | Self::XOR | Self::MIN | Self::MAX
        )
    }

    /// 内積か。
    ///
    /// # 契約
    /// - 後: 2 個から 4 個の成分の内積の命令なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn dots(self) -> bool {
        matches!(self, Self::DP2 | Self::DP3 | Self::DP4)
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
