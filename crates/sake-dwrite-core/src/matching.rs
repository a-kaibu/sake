//! 頼まれた太さ・幅・傾きと書体の合い方、一番合うものの選び方と並べ方。書体の表とゲストのメモリに触れない。
//!
//! Windows 実機 (CI の guest/dwmatch.golden の 13 の家族の 1235 組と、guest/dwbold.golden の 98 組) の全てに一致する規則:
//! - 候補は、家族の模倣していない書体を一つずつ。頼まれた太さが 550 を超え、書体の太さが 550 以下で、差が 100 を超えれば太く模倣し
//!   (太さは 700 になる)、傾きを頼まれて書体が立っていれば斜めに模倣する。
//! - 近さは、幅の差の 11 倍・傾きの差の 7 倍・太さの差の 100 分の 5 倍を並べた矢の長さの二乗。普通の書体 (太さ 400・幅 5・立体) から見て
//!   頼まれた向きに近い方、数が大きい方、模倣の印の小さい方の順で同着を分ける。計算は全て 100 倍した 32 ビットの符号付きの整数で、あふれは折り返す。
//! - 幅と傾きが同じなら、太さが 550 を超える本物は、太く模倣した書体より、遠くてもよい。この決まりのため順序は推移的でなく、
//!   並びは比べ方だけでなく、並べ替えの手順 ([`crate::sorting`]) と、並べる前の並びでも決まる。

use crate::sorting::sorted;
use sake_save::Save;

/// 太字の模倣 (DWRITE_FONT_SIMULATIONS_BOLD)。
pub const BOLD: u32 = 1;
/// 斜体の模倣 (DWRITE_FONT_SIMULATIONS_OBLIQUE)。
pub const OBLIQUE: u32 = 2;

/// 太さの模倣をする境: これを超える太さは太字とみなす。
const BOLDER: i32 = 550;
/// 模倣した太さ。
const SIMULATED: i32 = 700;
/// 書体との差がこれを超える太さを頼まれたら模倣する。
const FAR: i32 = 100;

/// 太さ・幅・傾き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Shape {
    /// 太さ (DWRITE_FONT_WEIGHT)。
    #[save(1)]
    pub weight: i32,
    /// 幅 (DWRITE_FONT_STRETCH)。
    #[save(2)]
    pub stretch: i32,
    /// 傾き (DWRITE_FONT_STYLE)。
    #[save(3)]
    pub style: i32,
}

/// 書体と、頼まれた形のために足した模倣。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn {
    /// 模倣の後の形。
    pub shape: Shape,
    /// 模倣 (DWRITE_FONT_SIMULATIONS)。
    pub simulations: u32,
}

impl Shape {
    /// 普通の書体からの矢: 幅・傾き・太さの順の 100 倍の重み付きの差。
    ///
    /// # 契約
    /// - 後: 折り返す 32 ビットの (幅 - 5) * 1100、傾き * 700、(太さ - 400) * 5 @kani(dwrite_match_arrows)
    ///
    /// 篩型で絞らない: 頼まれる値はどの値でも (折り返して計算する)
    #[must_use]
    pub const fn arrow(self) -> [i32; 3] {
        [self.stretch.wrapping_sub(5).wrapping_mul(1100), self.style.wrapping_mul(700), self.weight.wrapping_sub(400).wrapping_mul(5)]
    }

    /// 模倣 `simulations` をした形。
    ///
    /// # 契約
    /// - 後: 太字の模倣は太さを 700 に、斜体の模倣は傾きを 1 にする。他は変えない @kani(dwrite_match_simulations)
    ///
    /// 篩型で絞らない: 印はどの並びでも (場合を分けるだけ)
    #[must_use]
    pub const fn simulated(self, simulations: u32) -> Self {
        Self {
            weight: if simulations & BOLD == 0 { self.weight } else { SIMULATED },
            stretch: self.stretch,
            style: if simulations & OBLIQUE == 0 { self.style } else { 1 },
        }
    }

    /// 書体の形が `self` のとき、頼まれた形 `wanted` のために模倣した書体。
    ///
    /// # 契約
    /// - 後: 太さは 550 以下の書体に、550 を超えて差が 100 を超える太さを頼まれたときだけ 700、傾きは立った書体に 0 でない傾きを頼まれたときだけ 1。幅は変えない @kani(dwrite_match_simulations) @test(sake::guests dwbold::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 頼まれる値はどの値でも (比べるだけ)
    #[must_use]
    pub const fn drawn(self, wanted: Shape) -> Drawn {
        let bold = wanted.weight > BOLDER && self.weight <= BOLDER && wanted.weight.wrapping_sub(self.weight) > FAR;
        let oblique = wanted.style != 0 && self.style == 0;
        let simulations = if bold { BOLD } else { 0 } | if oblique { OBLIQUE } else { 0 };
        Drawn { shape: self.simulated(simulations), simulations }
    }
}

/// 二つの矢の内積。
///
/// # 契約
/// - 後: 折り返す 32 ビットの積の和 @kani(dwrite_match_arrows)
///
/// 篩型で絞らない: 矢はどの値でも (折り返して計算する)
pub(crate) const fn dot([a, b, c]: [i32; 3], [d, e, f]: [i32; 3]) -> i32 {
    a.wrapping_mul(d).wrapping_add(b.wrapping_mul(e)).wrapping_add(c.wrapping_mul(f))
}

/// 二つの矢の差。
///
/// # 契約
/// - 後: 折り返す 32 ビットの成分ごとの差 @kani(dwrite_match_arrows)
///
/// 篩型で絞らない: 矢はどの値でも (折り返して計算する)
pub(crate) const fn apart([a, b, c]: [i32; 3], [d, e, f]: [i32; 3]) -> [i32; 3] {
    [a.wrapping_sub(d), b.wrapping_sub(e), c.wrapping_sub(f)]
}

/// 頼まれた矢 `wanted` に、`a` が `b` より合うか。
///
/// # 契約
/// - 後: 差の長さの二乗と、`wanted` との内積で [`preferred`] を決めた答え @test(sake::guests dwmatch::the_default_host_matches_windows) @test(sake::guests dwtypomatch::the_default_host_matches_windows)
///
/// 篩型で絞らない: 矢はどの値でも (折り返して計算する)
fn better(a: Drawn, b: Drawn, wanted: [i32; 3]) -> bool {
    let judged = |arrow: [i32; 3]| {
        let gap = apart(arrow, wanted);
        Judged { gap: dot(gap, gap), toward: dot(arrow, wanted) }
    };
    preferred((a, judged(a.shape.arrow())), (b, judged(b.shape.arrow())))
}

/// 頼まれた矢への、書体の矢の合い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Judged {
    /// 差の長さの二乗。
    pub(crate) gap: i32,
    /// 頼まれた矢との内積。
    pub(crate) toward: i32,
}

/// 合い方の分かった書体 `a` が `b` より合うか。
///
/// # 契約
/// - 後: 幅と傾きが同じで片方だけが太い模倣なら、もう片方が 550 を超える太さのとき、その本物が合う。他は差が小さい方、同じなら内積が大きい方、同じなら幅・傾き・太さの順に大きい方、形も同じなら模倣の印が小さい方 (本物の斜体が斜めの模倣より先)。互いに合うことも、自分より合うことも無い @kani(dwrite_match_order)
///
/// 篩型で絞らない: 合い方はどの値でも (比べるだけ)
pub(crate) fn preferred((a, near): (Drawn, Judged), (b, far): (Drawn, Judged)) -> bool {
    let alike = a.shape.stretch == b.shape.stretch && a.shape.style == b.shape.style;
    match (a.simulations & BOLD == 0, b.simulations & BOLD == 0) {
        (true, false) if alike && a.shape.weight > BOLDER => return true,
        (false, true) if alike && b.shape.weight > BOLDER => return false,
        (true | false, true | false) => {}
    }
    if near.gap != far.gap {
        near.gap < far.gap
    } else if near.toward != far.toward {
        near.toward > far.toward
    } else if a.shape != b.shape {
        a.shape.arrow() > b.shape.arrow()
    } else {
        a.simulations < b.simulations
    }
}

/// 持つか持たないかの分からない書体があり、その違いで答えが変わること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Undecided;

/// 候補の書体。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// 模倣していない形。
    pub shape: Shape,
    /// 選んでよいか (分からなければ `None`)。
    pub held: Option<bool>,
}

/// 並びの番号と、その書体に足した模倣をした形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen {
    /// 候補の並びの番号。
    pub at: usize,
    /// 頼まれた形のために模倣した書体。
    pub drawn: Drawn,
}

/// 今の一番 `winner` と `made` のうち、残る方。
///
/// # 契約
/// - 後: 一番が無いか、`made` が [`better`] なら `made`、他は一番 @test(a_known_set_always_decides)
///
/// 篩型で絞らない: 矢はどの値でも (比べるだけ)
fn challenge(winner: Option<Chosen>, made: Chosen, arrow: [i32; 3]) -> Chosen {
    match winner {
        Some(best) if !better(made.drawn, best.drawn, arrow) => best,
        Some(_) | None => made,
    }
}

/// 候補 `candidates` (もとの並びの順) から、頼まれた形 `wanted` に最も合う一つ。
///
/// もとの並びの順に、それまでの一番より合うものへ替えていく。家族が斜めに模倣した行を持てば (`slanted`)、斜めに模倣する書体は、
/// しないものの後に見る。分からない書体は「入れる」と「除く」の両方の勝ち残りを辿る。
///
/// # 契約
/// - 拒む: 分からない書体の扱いで答えが変わるなら [`Undecided`]
/// - 後: 選んでよい書体の中で上の規則で残ったもの。無ければ `None` @test(an_unknown_face_matters_only_when_the_answer_depends_on_it) @test(sake::guests dwgdiseg::the_default_host_matches_windows) @test(sake::guests dwfall::the_default_host_matches_windows)
///
/// 篩型で絞らない: 頼まれる値はどの値でも (折り返して計算する)
pub fn survivor(candidates: &[Candidate], wanted: Shape, slanted: bool) -> Result<Option<Chosen>, Undecided> {
    let arrow = wanted.arrow();
    let (mut order, mut last) = (Vec::new(), Vec::new());
    for (at, candidate) in candidates.iter().enumerate() {
        let made = Chosen { at, drawn: candidate.shape.drawn(wanted) };
        if slanted && made.drawn.simulations & OBLIQUE != 0 {
            last.push((made, candidate.held));
        } else {
            order.push((made, candidate.held));
        }
    }
    order.append(&mut last);
    // 勝ち残りのあり得る値。
    let mut winners: Vec<Option<Chosen>> = vec![None];
    for (made, held) in order {
        let challenged: Vec<_> = winners.iter().map(|winner| Some(challenge(*winner, made, arrow))).collect();
        winners = match held {
            Some(true) => challenged,
            Some(false) => winners,
            None => winners.into_iter().chain(challenged).collect(),
        };
        let mut seen: Vec<Option<usize>> = Vec::with_capacity(winners.len());
        winners.retain(|winner| {
            let at = winner.map(|chosen| chosen.at);
            let new = !seen.contains(&at);
            seen.push(at);
            new
        });
    }
    match winners.as_slice() {
        [winner] => Ok(*winner),
        _ => Err(Undecided),
    }
}

/// 形の並び `shapes` (もとの並びの順) を、頼まれた形 `wanted` に合う順に並べる。
///
/// # 契約
/// - 後: 書体を一つずつ、足した模倣と共に、[`better`] の順に [`sorted`] で並べたもの @test(every_face_is_ranked_once) @test(sake::guests dwmatch::the_default_host_matches_windows) @test(sake::guests dwbold::the_default_host_matches_windows) @test(sake::guests dwtypomatch::the_default_host_matches_windows)
///
/// 篩型で絞らない: 頼まれる値はどの値でも (折り返して計算する)
#[must_use]
pub fn ranking(shapes: &[Shape], wanted: Shape) -> Vec<Chosen> {
    let arrow = wanted.arrow();
    let mut order: Vec<Chosen> = shapes.iter().enumerate().map(|(at, shape)| Chosen { at, drawn: shape.drawn(wanted) }).collect();
    sorted(&mut order, &|a: Chosen, b: Chosen| better(a.drawn, b.drawn, arrow));
    order
}

#[cfg(test)]
mod tests;
