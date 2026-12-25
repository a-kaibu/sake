//! 宣言の頭に付く指定の語。

/// 指定の語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Word {
    /// const
    Const,
    /// static
    Static,
    /// uniform
    Uniform,
    /// extern
    Extern,
    /// volatile
    Volatile,
    /// shared
    Shared,
    /// groupshared
    Group,
    /// inline
    Inline,
    /// precise
    Precise,
    /// nointerpolation
    Flat,
    /// linear
    Linear,
    /// noperspective
    Screen,
    /// centroid
    Centroid,
    /// sample
    Sample,
    /// globallycoherent
    Coherent,
    /// row_major
    Row,
    /// column_major
    Column,
    /// in
    In,
    /// out
    Out,
    /// inout
    Both,
    /// point
    Point,
    /// line
    Line,
    /// triangle
    Triangle,
    /// lineadj
    LineAdjacent,
    /// triangleadj
    TriangleAdjacent,
    /// export
    Export,
}

/// 指定の語の集まり。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Usage(u32);

/// 語と、その書き方。
const WORDS: [(&str, Word); 26] = [
    ("const", Word::Const),
    ("static", Word::Static),
    ("uniform", Word::Uniform),
    ("extern", Word::Extern),
    ("volatile", Word::Volatile),
    ("shared", Word::Shared),
    ("groupshared", Word::Group),
    ("inline", Word::Inline),
    ("precise", Word::Precise),
    ("nointerpolation", Word::Flat),
    ("linear", Word::Linear),
    ("noperspective", Word::Screen),
    ("centroid", Word::Centroid),
    ("sample", Word::Sample),
    ("globallycoherent", Word::Coherent),
    ("row_major", Word::Row),
    ("column_major", Word::Column),
    ("in", Word::In),
    ("out", Word::Out),
    ("inout", Word::Both),
    ("point", Word::Point),
    ("line", Word::Line),
    ("triangle", Word::Triangle),
    ("lineadj", Word::LineAdjacent),
    ("triangleadj", Word::TriangleAdjacent),
    ("export", Word::Export),
];

/// 語が書ける場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Spot {
    /// 大域の変数と関数。
    Global,
    /// 関数の中の変数。
    Local,
    /// 構造体の要素。
    Member,
    /// 関数の引数。
    Parameter,
    /// typedef と型の変換。
    Bare,
}

impl Word {
    /// 語 `text` の指定。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 語 `text` の指定 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&[u8]) -> Option<Self>)]
    pub(super) fn of(text: &[u8]) -> Option<Self> {
        WORDS.iter().find(|(name, _)| name.as_bytes() == text).map(|&(_, word)| word)
    }

    /// 場所 `spot` に書けるか。
    ///
    /// # 契約
    /// - 後: 場所 `spot` に書けるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self, Spot) -> bool)]
    pub(super) const fn allowed(self, spot: Spot) -> bool {
        match self {
            Self::Const | Self::Row | Self::Column => true,
            Self::Precise | Self::Flat | Self::Linear | Self::Screen | Self::Centroid | Self::Sample | Self::Uniform => {
                !matches!(spot, Spot::Bare)
            }
            Self::Static | Self::Extern | Self::Volatile | Self::Shared | Self::Group | Self::Inline | Self::Coherent => {
                matches!(spot, Spot::Global | Spot::Local | Spot::Member)
            }
            Self::In | Self::Out | Self::Both | Self::Point | Self::Line | Self::Triangle | Self::LineAdjacent | Self::TriangleAdjacent => {
                matches!(spot, Spot::Parameter)
            }
            Self::Export => matches!(spot, Spot::Global),
        }
    }

    /// 集まりの中の1つ分。
    ///
    /// # 契約
    /// - 後: 集まりの中の1つ分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn bit(self) -> u32 {
        match self {
            Self::Const => 1,
            Self::Static => 1 << 1,
            Self::Uniform => 1 << 2,
            Self::Extern => 1 << 3,
            Self::Volatile => 1 << 4,
            Self::Shared => 1 << 5,
            Self::Group => 1 << 6,
            Self::Inline => 1 << 7,
            Self::Precise => 1 << 8,
            Self::Flat => 1 << 9,
            Self::Linear => 1 << 10,
            Self::Screen => 1 << 11,
            Self::Centroid => 1 << 12,
            Self::Sample => 1 << 13,
            Self::Coherent => 1 << 14,
            Self::Row => 1 << 15,
            Self::Column => 1 << 16,
            Self::In => 1 << 17,
            Self::Out => 1 << 18,
            Self::Both => (1 << 17) | (1 << 18),
            Self::Point => 1 << 19,
            Self::Line => 1 << 20,
            Self::Triangle => 1 << 21,
            Self::LineAdjacent => 1 << 22,
            Self::TriangleAdjacent => 1 << 23,
            Self::Export => 1 << 24,
        }
    }
}

impl Usage {
    /// `word` があるか。
    ///
    /// # 契約
    /// - 後: `word` があるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self, Word) -> bool)]
    pub(super) const fn has(self, word: Word) -> bool {
        self.0 & word.bit() == word.bit()
    }

    /// `word` の一部でもあるか。
    ///
    /// # 契約
    /// - 後: `word` の一部でもあるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self, Word) -> bool)]
    pub(super) const fn touches(self, word: Word) -> bool {
        self.0 & word.bit() != 0
    }

    /// `word` を足す。
    ///
    /// # 契約
    /// - 後: `word` を足す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(Self, Word) -> Self)]
    pub(super) const fn with(self, word: Word) -> Self {
        Self(self.0 | word.bit())
    }
}
