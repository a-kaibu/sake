//! IDWriteTextLayout::Draw の描く位置の計算: まとまりを置く横の位置、用字系の引き継ぎ、下線と取り消し線の太さと位置。
//!
//! Windows 実機 (guest/dwdrawn.golden・dwseams.golden・dwunder.golden) に一致する規則。

use crate::scripts::{Script, script_of};
use crate::shaping::Drawn;
use sake_num::{Absent, OrAbsent as _};

/// まとまりの幅と、右から並ぶか。
#[derive(Clone, Copy, Debug)]
pub struct Width {
    /// 幅。
    pub width: f32,
    /// 右から並ぶか。
    pub turned: bool,
}

/// 長さ `lengths` の項目の並びの、それぞれの初めの単位の位置と、並びの終わり。
///
/// # 契約
/// - 後: 0 から始まり、隣との差が長さ。数は項目より一つ多い @test(the_starts_step_by_the_lengths)
///
/// 篩型で絞らない: 長さはどの値でも (飽和して足すだけ)
#[must_use]
pub fn starts(lengths: impl IntoIterator<Item = u16>) -> Vec<usize> {
    let mut first = 0_usize;
    let after = lengths.into_iter().map(|length| {
        first = first.saturating_add(usize::from(length));
        first
    });
    core::iter::once(0).chain(after).collect()
}

/// 上の端 `top` から高さ `heights` の行を順に積んだ、それぞれの行の上の端。
///
/// # 契約
/// - 後: 初めは `top`、次は前の行の上の端に前の高さを足した所 @test(the_tops_step_by_the_heights)
///
/// 篩型で絞らない: 小数はどの値でも (足すだけ)
#[must_use]
pub fn tops(top: f32, heights: impl IntoIterator<Item = f32>) -> Vec<f32> {
    let mut next = top;
    let one = |height| {
        let own = next;
        next += height;
        own
    };
    heights.into_iter().map(one).collect()
}

/// 行の中のまとまりの、行の左の端と上の端と基線。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Under {
    /// 行の左の端からの位置。
    pub left: f32,
    /// 行の上の端。
    pub top: f32,
    /// 行の上の端から基線まで。
    pub baseline: f32,
}

impl Under {
    /// レイアウトを置いた点 `origin` からの、まとまりの基線の点。
    ///
    /// # 契約
    /// - 後: 横は左の位置を、縦は上の端と基線を順に足した所 @test(a_baseline_point_adds_the_line_place_to_the_origin) @test(sake::guests dwdraw::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 小数はどの値でも (足すだけ)
    #[must_use]
    pub fn from(self, [x, y]: [f32; 2]) -> [f32; 2] {
        [x + self.left, y + self.top + self.baseline]
    }
}

/// 点 `at` を横に `across` 進めた点。
///
/// # 契約
/// - 後: 縦は変わらない @test(a_baseline_point_adds_the_line_place_to_the_origin) @test(sake::guests dwinline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (足すだけ)
#[must_use]
pub fn slid([x, y]: [f32; 2], across: f32) -> [f32; 2] {
    [x + across, y]
}

/// 幅 `width` の線の左の端。`at` は初めのまとまりの点で、右から並ぶ (`turned`) ならそれが右の端。
///
/// # 契約
/// - 後: 右から並ぶなら点から幅だけ左、他は点 @test(a_baseline_point_adds_the_line_place_to_the_origin) @test(sake::guests dwunder::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (引くだけ)
#[must_use]
pub fn leftmost([x, _]: [f32; 2], width: f32, turned: bool) -> f32 {
    if turned { x - width } else { x }
}

/// 点 `at` を `rise` だけ上げた縦の位置。
///
/// # 契約
/// - 後: 縦の位置から引く @test(a_baseline_point_adds_the_line_place_to_the_origin) @test(sake::guests dwinline::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数はどの値でも (引くだけ)
#[must_use]
pub fn lifted([_, y]: [f32; 2], rise: f32) -> f32 {
    y - rise
}

/// 行の中のまとまりの置き場所。`left` は行の左の端、`backward` は右から読むか。
///
/// # 契約
/// - 後: まとまりの順の位置。右から読む行の右から並ぶまとまりは右の端、他は左の端で、まとまりは重ならず `left` から幅の和を隙間なく埋める
///   @test(the_clusters_tile_the_line)
///
/// 篩型で絞らない: 幅はどの値でも (足し引きするだけ)
#[must_use]
pub fn spots(widths: &[Width], left: f32, backward: bool) -> Vec<f32> {
    let mut spots = Vec::with_capacity(widths.len());
    let mut across: f32 = if backward { widths.iter().map(|one| one.width).sum() } else { 0.0 };
    let mut rest = widths;
    while let Some(head) = rest.first() {
        let length = rest.iter().position(|one| one.turned != head.turned).absent(Absent::NotFound, rest.len());
        let (run, after) = rest.split_at_checked(length).absent(Absent::PastEnd, (rest, &[]));
        rest = after;
        let forward = !backward || !head.turned;
        if backward && forward {
            across -= run.iter().map(|one| one.width).sum::<f32>();
        }
        let begun = across;
        for Width { width, .. } in run {
            spots.push(left + across);
            across = if forward { across + width } else { across - width };
        }
        if backward && forward {
            across = begun;
        }
    }
    spots
}

/// 左から並ぶ行のまとまりの幅と、字の並びの始めか。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    /// 幅。
    pub width: f32,
    /// ここから次の字の並びか。
    pub starts: bool,
}

/// 行の始まりの位置: 描く原点と、行の左の端。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    /// 描く原点の横の位置。
    pub origin: f32,
    /// 原点から行の左の端まで。
    pub left: f32,
}

/// 左から順に並ぶまとまりの位置。字の並びの中の幅を足してから、並びの和を順に足す。
///
/// # 契約
/// - 後: まとまりごとの位置 @test(runs_are_summed_one_by_one) @test(sake::guests dwgdidraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅はどの値でも (足すだけ)
#[must_use]
pub fn stepped(steps: &[Step], Start { origin, left }: Start) -> Vec<f32> {
    let (mut before, mut within) = (0.0_f32, 0.0_f32);
    let mut spots = Vec::with_capacity(steps.len());
    for &Step { width, starts } in steps {
        if starts {
            before += within;
            within = 0.0;
        }
        spots.push(origin + (left + (before + within)));
        within += width;
    }
    spots
}

/// 字を描かない文字か。
///
/// # 契約
/// - 後: 改行・タブ・折り返せるハイフン・幅の無い空白なら真 @test(bare_characters_are_blank) @test(sake::guests dwlines::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (比べるだけ)
#[must_use]
pub const fn is_bare(point: u32) -> bool {
    matches!(point, 0x09..=0x0D | 0x85 | 0xAD | 0x200B | 0x2028 | 0x2029)
}

/// 用字系を引き継がせない文字か: 制御文字と、字を描かない文字。
const fn is_control(point: u32) -> bool {
    matches!(point, 0x00..=0x1F | 0x7F..=0x9F) || is_bare(point)
}

/// 文字の並びの、それぞれの用字系。用字系の決まらない文字は前の文字に、初めなら後の文字に従う。改行・タブなどの制御文字の続きの後は
/// 初めからやり直し、制御文字は前の文字に従う (guest/dwseams.golden)。
///
/// # 契約
/// - 後: 長さは `points` と同じ @test(neutrals_do_not_reach_across_controls) @test(controls_start_the_scripts_again)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[must_use]
pub fn settled_scripts(points: &[u32]) -> Vec<Option<Script>> {
    let mut scripts = Vec::with_capacity(points.len());
    let mut rest = points;
    while !rest.is_empty() {
        let (mut length, mut broke) = (0_usize, false);
        for point in rest {
            if broke && !is_control(*point) {
                break;
            }
            broke |= is_control(*point);
            length = length.saturating_add(1);
        }
        let (segment, after) = rest.split_at_checked(length).absent(Absent::PastEnd, (rest, &[]));
        rest = after;
        let mut script = None;
        for point in segment {
            if script.is_none() {
                script = script_of(*point);
            }
        }
        for point in segment {
            script = script_of(*point).or(script);
            scripts.push(script);
        }
    }
    scripts
}

/// 書体の設計の寸法 (GetMetrics の 10 語: 単位の数、上、下、行の間、大文字の高さ、小文字の高さ、下線の位置と太さ、取り消し線の位置と太さ)。
pub type Metrics = [u16; 10];

/// 字の大きさに合わせた下線か取り消し線の寸法。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rule {
    /// 太さ。
    pub thickness: f32,
    /// 基線からの下向きのずれ。
    pub offset: f32,
}

/// 書体の設計の寸法 `units` を字の大きさ `size` に合わせた長さ。
fn scaled(metrics: &Metrics, units: u16, size: f32) -> f32 {
    let [unit, ..] = *metrics;
    f32::from(units.cast_signed()) * size / f32::from(unit)
}

/// 書体 `metrics` の、大きさ `size` の下線と、大文字の高さ。
///
/// # 契約
/// - 後: 設計の寸法に比例した値 @test(the_rules_follow_the_size) @test(the_rules_grow_with_the_size)
///
/// 篩型で絞らない: 寸法はどの値でも (計算するだけ)
#[must_use]
pub fn underline(metrics: &Metrics, size: f32) -> (Rule, f32) {
    let [_, _, _, _, tall, _, place, thick, _, _] = *metrics;
    (Rule { thickness: scaled(metrics, thick, size), offset: -scaled(metrics, place, size) }, scaled(metrics, tall, size))
}

/// 書体 `metrics` の、大きさ `size` の取り消し線。
///
/// # 契約
/// - 後: 設計の寸法に比例した値 @test(the_rules_follow_the_size) @test(the_rules_grow_with_the_size)
///
/// 篩型で絞らない: 寸法はどの値でも (計算するだけ)
#[must_use]
pub fn strikethrough(metrics: &Metrics, size: f32) -> Rule {
    let [_, _, _, _, _, _, _, _, place, thick] = *metrics;
    Rule { thickness: scaled(metrics, thick, size), offset: -scaled(metrics, place, size) }
}

/// つながる下線の一つの部分。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// 幅。
    pub width: f32,
    /// その書体の下線。
    pub rule: Rule,
    /// その書体の大文字の高さ。
    pub height: f32,
}

/// 左から並ぶ、下線の途切れない `parts` の、幅で重みを付けた太さと位置の平均と、最も高い字の高さ。
///
/// # 契約
/// - 後: 太さと位置はそれぞれの部分の最小と最大の間 @test(the_joined_rule_stays_between_its_parts)
///
/// 篩型で絞らない: 寸法はどの値でも (計算するだけ)
#[must_use]
pub fn averaged(parts: &[Part]) -> (Rule, f32) {
    let (mut width, mut thickness, mut offset, mut tallest) = (0.0, 0.0, 0.0, 0.0_f32);
    for part in parts {
        width += part.width;
        thickness += part.rule.thickness * part.width;
        offset += part.rule.offset * part.width;
        tallest = tallest.max(part.height);
    }
    (Rule { thickness: thickness / width, offset: offset / width }, tallest)
}

/// 字の並びに描く、一つのまとまり。
#[derive(Clone, Copy, Debug)]
pub struct Cell<'a> {
    /// 単位の数。
    pub length: u16,
    /// 字の間隔を含む幅。
    pub width: f32,
    /// 初めのグリフのずれ。
    pub shift: f32,
    /// グリフ。
    pub drawn: &'a [Drawn],
}

/// DWRITE_GLYPH_RUN の並び。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    /// グリフの番号。
    pub numbers: Vec<u16>,
    /// グリフの送り幅。
    pub advances: Vec<f32>,
    /// グリフの横のずれ。
    pub offsets: Vec<f32>,
    /// 単位ごとの、まとまりの初めのグリフの番号。
    pub clusters: Vec<u16>,
}

/// まとまり `cells` の字の並び。`bare` なら単位ごとの番号は、グリフでなく単位の番号。
///
/// # 契約
/// - 拒む: 番号が 16 ビットに収まらなければ `None`
/// - 後: まとまりの幅と送り幅の和の差は初めのグリフの送りに足し、初めのグリフは `shift`、他はその差を引いたずれ @test(the_advances_of_a_cell_sum_to_its_width)
///
/// 篩型で絞らない: まとまりはどの並びでも (順に足すだけ)
#[must_use]
pub fn glyph_run(cells: &[Cell<'_>], bare: bool) -> Option<Run> {
    let mut run = Run::default();
    for cell in cells {
        let start = run.numbers.len();
        for _ in 0..cell.length {
            let glyph = if bare { run.clusters.len() } else { start };
            run.clusters.push(u16::try_from(glyph).ok()?);
        }
        let widened = cell.width - cell.drawn.iter().map(|drawn| drawn.advance).sum::<f32>();
        for (at, drawn) in cell.drawn.iter().enumerate() {
            let (after, offset) = if at == 0 { (widened, cell.shift) } else { (0.0, cell.shift - widened) };
            run.numbers.push(drawn.glyph);
            run.advances.push(drawn.advance + after);
            run.offsets.push(offset);
        }
    }
    Some(run)
}

#[cfg(test)]
mod tests;
