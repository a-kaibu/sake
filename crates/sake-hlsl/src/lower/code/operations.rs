//! 命令の種類ごとの性質。
use super::*;

impl Cell {
    /// 並び `cells` の成分 `lane`。無ければ [`Base::Lost`]。
    ///
    /// # 契約
    /// - 後: `lane` 番目の成分。並びの外なら `Lost` @test(sake-hlsl lower::code::tests::a_missing_lane_is_lost)
    #[flux_rs::spec(fn(&[Self], usize) -> Self)]
    pub(in crate::lower) fn at(cells: &[Self], lane: usize) -> Self {
        match cells.get(lane) {
            Some(cell) => *cell,
            None => Self::new(Base::Lost),
        }
    }

    /// 並び `cells` を全部の成分に配ったときの、成分 `lane`。1 つだけの並びは、どの成分でも同じ値。
    ///
    /// # 契約
    /// - 後: `lane` 番目の成分。並びの外なら最初の成分、空なら `Lost` @test(sake-hlsl lower::code::tests::a_missing_lane_is_lost)
    #[flux_rs::spec(fn(&[Self], usize) -> Self)]
    pub(in crate::lower) fn spread(cells: &[Self], lane: usize) -> Self {
        Self::at(cells, if lane < cells.len() { lane } else { 0 })
    }

    /// 並び `cells` の、`from` から `width` 個の成分。
    ///
    /// # 契約
    /// - 後: `width` 個の成分。並びの外は `Lost` @test(sake-hlsl lower::code::tests::a_missing_lane_is_lost)
    #[flux_rs::spec(fn(&[Self], usize, usize) -> Vec<Self>)]
    pub(in crate::lower) fn part(cells: &[Self], from: usize, width: usize) -> Vec<Self> {
        (from..from.saturating_add(width)).map(|lane| Self::at(cells, lane)).collect()
    }

    /// 書かれた小数。
    ///
    /// # 契約
    /// - 後: 書かれた小数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(f32) -> Self)]
    pub(in crate::lower) const fn real(value: f32) -> Self {
        Self::word(value.to_bits())
    }

    /// 書かれた値なら、その値。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 書かれた値なら、その値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> Option<u32>)]
    pub(in crate::lower) const fn as_word(self) -> Option<u32> {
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
    #[flux_rs::spec(fn(Self) -> Option<f32>)]
    pub(in crate::lower) fn as_real(self) -> Option<f32> {
        self.as_word().map(f32::from_bits)
    }

    /// 小数として符号を変える。
    ///
    /// # 契約
    /// - 後: 小数として符号を変える @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(in crate::lower) const fn negate(self) -> Self {
        match self.base {
            Base::Word(value) => Self::word(value ^ 0x8000_0000),
            Base::Lane(..) | Base::Input(..) | Base::Special(_) | Base::Constant(..) | Base::Table(..) | Base::Thing(..) | Base::Unset(_) | Base::Lost => Self { negative: !self.negative, ..self },
        }
    }

    /// 小数として絶対値を取る。
    ///
    /// # 契約
    /// - 後: 小数として絶対値を取る @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(in crate::lower) const fn positive(self) -> Self {
        match self.base {
            Base::Word(value) => Self::word(value & 0x7fff_ffff),
            Base::Lane(..) | Base::Input(..) | Base::Special(_) | Base::Constant(..) | Base::Table(..) | Base::Thing(..) | Base::Unset(_) | Base::Lost => Self { negative: false, absolute: true, ..self },
        }
    }

    /// 整数として符号を変える。
    ///
    /// # 契約
    /// - 後: 整数として符号を変える @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> Self)]
    pub(in crate::lower) const fn minus(self) -> Self {
        match self.base {
            Base::Word(value) => Self::word(value.wrapping_neg()),
            Base::Lane(..) | Base::Input(..) | Base::Special(_) | Base::Constant(..) | Base::Table(..) | Base::Thing(..) | Base::Unset(_) | Base::Lost => Self { negative: !self.negative, ..self },
        }
    }

    /// 符号も絶対値も付かないか。
    ///
    /// # 契約
    /// - 後: 符号も絶対値も付かないなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(in crate::lower) const fn bare(self) -> bool {
        !self.negative && !self.absolute
    }

    /// 足す番号に使っている値の成分。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 足す番号に使っている値の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> Option<(usize, u8)>)]
    pub(in crate::lower) const fn index(self) -> Option<(usize, u8)> {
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
    #[flux_rs::spec(fn(Self) -> Option<(usize, u8)>)]
    pub(in crate::lower) const fn lane(self) -> Option<(usize, u8)> {
        if let Base::Lane(value, lane) = self.base { Some((value, lane)) } else { None }
    }

    /// 同じレジスタから、同じ読み方で読めるか。
    ///
    /// # 契約
    /// - 後: 同じレジスタから、同じ読み方で読めるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, Self) -> bool)]
    pub(in crate::lower) fn mates(self, other: Self) -> bool {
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
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    pub(in crate::lower) fn lanes_from(&self) -> Vec<u8> {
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
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(in crate::lower) const fn lanewise(self) -> bool {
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
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(in crate::lower) const fn evaluates(self) -> bool {
        matches!(self, Self::EVAL_SNAPPED | Self::EVAL_SAMPLE_INDEX | Self::EVAL_CENTROID)
    }

    /// 引数に整数の符号を付けられるか。
    ///
    /// # 契約
    /// - 後: 引数に整数の符号を付けられるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(in crate::lower) const fn signs(self) -> bool {
        matches!(
            self,
            Self::IADD | Self::IMAD | Self::IMUL | Self::IMAX | Self::IMIN | Self::ITOF | Self::ILT | Self::IGE | Self::IEQ | Self::INE
        )
    }

    /// ビットをずらすか。
    ///
    /// # 契約
    /// - 後: ビットをずらすなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(in crate::lower) const fn shifts(self) -> bool {
        matches!(self, Self::ISHL | Self::ISHR | Self::USHR)
    }

    /// 1つの成分を 4 つの点から集めるか。
    ///
    /// # 契約
    /// - 後: 1つの成分を 4 つの点から集めるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(in crate::lower) const fn gathers(self) -> bool {
        matches!(self, Self::GATHER | Self::GATHER_C | Self::GATHER_PO | Self::GATHER_PO_C)
    }

    /// 小数を計算して丸めるか、小数を比べるか。
    ///
    /// # 契約
    /// - 後: 小数を計算して丸めるか、小数を比べるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(in crate::lower) const fn rounds(self) -> bool {
        matches!(
            self,
            Self::ADD | Self::MUL | Self::MAD | Self::DIV | Self::FRC | Self::EXP | Self::LOG | Self::SQRT | Self::RSQ | Self::LT | Self::GE | Self::EQ | Self::NE
        )
    }

    /// 初めの2つの引数を入れ替えても同じか。
    ///
    /// # 契約
    /// - 後: 初めの2つの引数を入れ替えても同じなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(in crate::lower) const fn swaps(self) -> bool {
        matches!(
            self,
            Self::ADD | Self::MUL | Self::MAD | Self::IADD | Self::IMUL | Self::IMAD | Self::AND | Self::OR | Self::XOR | Self::MIN | Self::MAX
        )
    }

    /// 内積か。
    ///
    /// # 契約
    /// - 後: 2 個から 4 個の成分の内積の命令なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(in crate::lower) const fn dots(self) -> bool {
        matches!(self, Self::DP2 | Self::DP3 | Self::DP4)
    }
}
