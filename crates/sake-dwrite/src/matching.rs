//! 家族から、頼まれた太さ・幅・傾きに合う書体を選ぶ規則 (GetFirstMatchingFont・GetMatchingFonts)。
//!
//! Windows 実機 (CI の guest/dwmatch.golden の 13 の家族の 1235 組と、guest/dwbold.golden の 98 組) の全てに一致する規則:
//! - 候補は、家族の模倣していない書体を一つずつ。頼まれた太さが 550 を超え、書体の太さが 550 以下で、差が 100 を超えれば太く模倣し
//!   (太さは 700 になる)、傾きを頼まれて書体が立っていれば斜めに模倣する。
//! - 近さは、幅の差の 11 倍・傾きの差の 7 倍・太さの差の 100 分の 5 倍を並べた矢の長さの二乗。普通の書体 (太さ 400・幅 5・立体) から見て
//!   頼まれた向きに近い方、数が大きい方、模倣の印の小さい方の順で同着を分ける。計算は全て 100 倍した 32 ビットの符号付きの整数で、あふれは折り返す。
//! - 幅と傾きが同じなら、太さが 550 を超える本物は、太く模倣した書体より、遠くてもよい。この決まりのため順序は推移的でなく、
//!   並びは比べ方だけでなく、並べ替えの手順 ([`super::sorting`]) と、並べる前の並びでも決まる。並べる前の並びは、家族の番号の順でなく、
//!   もとの書体の集まりの順 ([`super::fonts::FamilyRow`] の `real`)。

use sake_save::Save;
use super::fonts::{BOLD, FamilyRow, FontRow, Look, OBLIQUE};
use super::sorting::sorted;

/// 太さの模倣をする境: これを超える太さは太字とみなす。
const BOLDER: i32 = 550;
/// 模倣した太さ。
const SIMULATED: i32 = 700;
/// 書体との差がこれを超える太さを頼まれたら模倣する。
const FAR: i32 = 100;

/// 太さ・幅・傾き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Shape {
    /// 太さ (DWRITE_FONT_WEIGHT)。
    #[save(1)]
    pub(super) weight: i32,
    /// 幅 (DWRITE_FONT_STRETCH)。
    #[save(2)]
    pub(super) stretch: i32,
    /// 傾き (DWRITE_FONT_STYLE)。
    #[save(3)]
    pub(super) style: i32,
}

/// 書体と、頼まれた形のために足した模倣。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Drawn {
    /// 模倣の後の形。
    pub(super) shape: Shape,
    /// 模倣 (DWRITE_FONT_SIMULATIONS)。
    pub(super) simulations: u32,
}

impl Shape {
    /// 普通の書体からの矢: 幅・傾き・太さの順の 100 倍の重み付きの差。
    ///
    /// # 契約
    /// - 後: 折り返す 32 ビットの (幅 - 5) * 1100、傾き * 700、(太さ - 400) * 5 @kani(dwrite_match_arrows)
    ///
    /// 篩型で絞らない: 頼まれる値はどの値でも (折り返して計算する)
    pub(super) const fn arrow(self) -> [i32; 3] {
        [self.stretch.wrapping_sub(5).wrapping_mul(1100), self.style.wrapping_mul(700), self.weight.wrapping_sub(400).wrapping_mul(5)]
    }

    /// 模倣 `simulations` をした形。
    ///
    /// # 契約
    /// - 後: 太字の模倣は太さを 700 に、斜体の模倣は傾きを 1 にする。他は変えない @kani(dwrite_match_simulations)
    ///
    /// 篩型で絞らない: 印はどの並びでも (場合を分けるだけ)
    pub(super) const fn simulated(self, simulations: u32) -> Self {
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
    pub(super) const fn drawn(self, wanted: Shape) -> Drawn {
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
pub(super) const fn dot([a, b, c]: [i32; 3], [d, e, f]: [i32; 3]) -> i32 {
    a.wrapping_mul(d).wrapping_add(b.wrapping_mul(e)).wrapping_add(c.wrapping_mul(f))
}

/// 二つの矢の差。
///
/// # 契約
/// - 後: 折り返す 32 ビットの成分ごとの差 @kani(dwrite_match_arrows)
///
/// 篩型で絞らない: 矢はどの値でも (折り返して計算する)
pub(super) const fn apart([a, b, c]: [i32; 3], [d, e, f]: [i32; 3]) -> [i32; 3] {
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
pub(super) struct Judged {
    /// 差の長さの二乗。
    pub(super) gap: i32,
    /// 頼まれた矢との内積。
    pub(super) toward: i32,
}

/// 合い方の分かった書体 `a` が `b` より合うか。
///
/// # 契約
/// - 後: 幅と傾きが同じで片方だけが太い模倣なら、もう片方が 550 を超える太さのとき、その本物が合う。他は差が小さい方、同じなら内積が大きい方、同じなら幅・傾き・太さの順に大きい方、形も同じなら模倣の印が小さい方 (本物の斜体が斜めの模倣より先)。互いに合うことも、自分より合うことも無い @kani(dwrite_match_order)
///
/// 篩型で絞らない: 合い方はどの値でも (比べるだけ)
pub(super) fn preferred((a, near): (Drawn, Judged), (b, far): (Drawn, Judged)) -> bool {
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

/// 家族 `family` の模倣していない書体から、頼まれた形 `wanted` に最も合う一つ。家族が空なら `None`。
///
/// 並べる手順とは別に、もとの並びの順に、それまでの一番より合うものへ替えていく。家族が斜めに模倣した行を持てば
/// (太さ・幅・傾きの方式の集まり)、斜めに模倣する書体は、しないものの後に見る。順序が推移的でないので、[`ranked`] の先頭と違うことがある
/// (日本語版 Windows 11 の Franklin Gothic や Bookman Old Style の、太さ 750 の斜体。guest/dwfirstpick.ja-golden)。
///
/// # 契約
/// - 拒む: 家族に模倣していない書体が無ければ `None`
/// - 後: 上の順に、[`better`] なら替えて残ったもの @test(sake::guests dwmatch::the_default_host_matches_windows) @test(sake::guests dwmatch_matches_japanese_windows) @test(sake::guests dwtypomatch_matches_japanese_windows) @test(sake::guests dwfirstpick_matches_japanese_windows)
///
/// 篩型で絞らない: 頼まれる値はどの値でも (折り返して計算する)
pub(super) fn first_match(family: &'static FamilyRow, wanted: Shape) -> Option<Look> {
    first_of(family, family.real, wanted)
}

/// 家族 `family` の模倣していない書体の一部 `fonts` (もとの並びの順) から、[`first_match`] の順に選ぶ。
///
/// # 契約
/// - 拒む: `fonts` が空なら `None`
/// - 後: [`first_match`] の規則で残ったもの @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwmatch::the_default_host_matches_windows)
///
/// 篩型で絞らない: 頼まれる値はどの値でも (折り返して計算する)
pub(super) fn first_of(family: &FamilyRow, fonts: &[&'static FontRow], wanted: Shape) -> Option<Look> {
    let held: Vec<_> = fonts.iter().map(|row| (*row, Some(true))).collect();
    first_held(family, &held, wanted).ok().flatten()
}

/// 持つか持たないかの分からない書体があり、その違いで答えが変わること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Undecided;

/// 家族 `family` の書体 `fonts` (もとの並びの順) と、それぞれを選んでよいか (分からなければ `None`) から、[`first_match`] の順に選ぶ。
///
/// 選ぶのは並びを一度辿る勝ち残りなので、分からない書体は「入れる」と「除く」の両方の勝ち残りを辿る。
///
/// # 契約
/// - 拒む: 分からない書体の扱いで答えが変わるなら [`Undecided`]
/// - 後: 選んでよい書体の中で [`first_match`] の規則で残ったもの。無ければ `None` @test(sake::guests dwgdiseg::the_default_host_matches_windows) @test(sake::guests dwfall::the_default_host_matches_windows)
///
/// 篩型で絞らない: 頼まれる値はどの値でも (折り返して計算する)
pub(super) fn first_held(family: &FamilyRow, fonts: &[(&'static FontRow, Option<bool>)], wanted: Shape) -> Result<Option<Look>, Undecided> {
    let arrow = wanted.arrow();
    let slanted = family.fonts.iter().any(|font| font.simulations & OBLIQUE != 0);
    let (mut order, mut last) = (Vec::new(), Vec::new());
    for (row, held) in fonts {
        let drawn = row.shape.drawn(wanted);
        if slanted && drawn.simulations & OBLIQUE != 0 {
            last.push((*row, drawn, *held));
        } else {
            order.push((*row, drawn, *held));
        }
    }
    order.append(&mut last);
    // 勝ち残りのあり得る値。
    let mut winners = vec![None];
    for (row, made, held) in order {
        let challenged: Vec<_> = winners.iter().map(|winner| match winner {
            Some((_, drawn)) if !better(made, *drawn, arrow) => *winner,
            Some(_) | None => Some((row, made)),
        }).collect();
        winners = match held {
            Some(true) => challenged,
            Some(false) => winners,
            None => winners.into_iter().chain(challenged).collect(),
        };
        let mut seen: Vec<Option<(&FontRow, _)>> = Vec::with_capacity(winners.len());
        winners.retain(|winner| {
            let new = !seen.iter().any(|have| have.map(|(row, _)| std::ptr::from_ref(row)) == winner.map(|(row, _)| std::ptr::from_ref::<FontRow>(row)));
            seen.push(*winner);
            new
        });
    }
    match winners.as_slice() {
        [winner] => Ok(winner.map(|(row, drawn)| Look { row, added: drawn.simulations })),
        _ => Err(Undecided),
    }
}

/// 家族の模倣していない書体 `real` (もとの並びの順) を、頼まれた形 `wanted` に合う順に並べる。
///
/// # 契約
/// - 後: 書体を一つずつ、足した模倣と共に、[`better`] の順に [`sorted`] で並べたもの @test(sake::guests dwmatch::the_default_host_matches_windows) @test(sake::guests dwbold::the_default_host_matches_windows) @test(sake::guests dwtypomatch::the_default_host_matches_windows)
///
/// 篩型で絞らない: 頼まれる値はどの値でも (折り返して計算する)
pub(super) fn ranked(real: &[&'static FontRow], wanted: Shape) -> Vec<Look> {
    let arrow = wanted.arrow();
    let mut order: Vec<(&'static FontRow, Drawn)> = real.iter().map(|font| (*font, font.shape.drawn(wanted))).collect();
    sorted(&mut order, &|(_, a): (&'static FontRow, Drawn), (_, b): (&'static FontRow, Drawn)| better(a, b, arrow));
    order.into_iter().map(|(row, drawn)| Look { row, added: drawn.simulations }).collect()
}
