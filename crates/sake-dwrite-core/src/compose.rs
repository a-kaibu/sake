//! 文字のレイアウトの寸法: まとまりを行に分け、行を箱の中に置く (IDWriteTextLayout::GetMetrics・GetLineMetrics・GetClusterMetrics)。
//!
//! 決まりは Windows 実機 (guest/dwlines.golden・dwspacing.golden・dwjustcl.golden) で測った:
//! - 折り返しの方法が WRAP でも、切り詰める性質があれば単語を割らない。最後の行を折り返さない性質なら、高さの下の端に掛かる行だけ単語を割らない。
//! - 切り詰める性質があれば、箱より広い行は箱に入るまとまりまでに切れる (印の無いとき)。
//! - 両端揃えは、折り返して続く行を箱の幅まで広げ、箱より広い行を縮める。まとまりの幅も変わる。

mod frame;
#[cfg(test)]
mod tests;

use sake_kernel32_core::codepage::CodePage;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::Halt;

use crate::cases::DwriteCase;
use crate::format::{Choice, Trimming};
use crate::grains::{Grain, grains};
use crate::ink::is_bare;
use crate::justify::{Seat, justified, stretch_of};
use crate::layout::state::Layout;
use crate::levels::{is_backward, turned};
use crate::place::{Across, Rise, Row, top_of};
use crate::shaping::{Spread, text_points};
use crate::trim::{CutAt, Kept, Trim, Unit, inked};
use crate::typeset::{Piece, Setting, pieces};
use crate::wrap::{Line, Role, wrapping_of};

use frame::{Frame, Sign, placed};

/// 読む向きと行の進む向きの食い違い (DWRITE_E_FLOWDIRECTIONCONFLICTS)。
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 読む向きと行の進む向きの食い違い (DWRITE_E_FLOWDIRECTIONCONFLICTS)。
const FLOW_CONFLICTS: u32 = 0x8898_500B;


/// 置いた一つの行。
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// 文字の数え方と、元の幅。
    pub line: Line,
    /// 縦の寸法。
    pub row: Row,
    /// 横の寸法。
    pub across: Across,
    /// 切り詰めたか。
    pub trimmed: bool,
    /// 描くまとまり。
    pub kept: Kept,
    /// 切り詰めの印 (印の無い行は `None`)。
    pub sign: Option<Piece>,
}

/// 置いたレイアウト。
#[derive(Clone, Debug, PartialEq)]
pub struct Composed {
    /// 文字のまとまり。幅は行の中で占める幅。
    pub pieces: Vec<Piece>,
    /// 行。
    pub lines: Vec<Placed>,
    /// 文字の無い所の書体の上下。
    pub empty: Rise,
    /// 行の並びの上の端。
    pub top: f32,
    /// 右から読むときの、まとまりごとの、右から並ぶか (左から読むなら空)。
    pub turned: Vec<bool>,
}

/// まとまりの並び `pieces` の書体の寸法。空の並びなら `empty`。
///
/// # 契約
/// - 後: 上がりと下がりの、それぞれの最も大きいもの @test(sake::guests dwspacing::the_default_host_matches_windows)
fn tallest(pieces: &[Piece], empty: Rise) -> Rise {
    let Some((first, rest)) = pieces.split_first() else { return empty };
    rest.iter().fold(first.rise, |rise, piece| rise.with(piece.rise))
}

/// 切り詰めで見る、行 `pieces` のまとまり。
fn units(pieces: &[Piece]) -> Vec<Unit> {
    pieces.iter().map(|piece| Unit { cluster: piece.cluster, point: piece.point }).collect()
}

/// 据えた切り方 `trimming` (単位は 1 か 2: 0 の行は切らない)。
const fn trim_of(trimming: Trimming) -> Trim {
    let grain = if trimming.granularity == 1 { CutAt::Character } else { CutAt::Word };
    Trim { grain, delimiter: trimming.delimiter, count: trimming.count }
}

/// 地域 `page` の機械で、行 `pieces` の後ろの空白を除くまとまりを、箱の幅 `side` に揃えて広げるか縮める。
///
/// # 契約
/// - 拒む: 広がり方の決まりに合わない文字なら拒む
/// - 後: 最後のタブより後ろのまとまりの縁へ余りを分けた幅。分ける縁を返す @test(sake::guests dwjustcl::the_default_host_matches_windows)
#[flux_rs::spec(fn(CodePage, &mut [Piece], f32) -> Result<(), Halt>)]
fn stretched(page: CodePage, pieces: &mut [Piece], slack: f32) -> Result<(), Halt> {
    let end = inked(pieces.iter().map(|piece| &piece.cluster));
    let first = pieces.iter().take(end).rposition(|piece| piece.cluster.role == Role::Tab).map(|tab| tab.saturating_add(1)).absent(Absent::NotFound, 0);
    let Some(row) = pieces.get_mut(first..end) else { return Ok(()) };
    let mut seats = Vec::with_capacity(row.len());
    for piece in row.iter() {
        let stretch = stretch_of(page, piece.point).ok_or_else(|| refused(DwriteCase::StrangeStretch))?;
        seats.push(Seat { stretch, size: piece.size });
    }
    for (piece, edges) in row.iter_mut().zip(justified(&seats, slack)) {
        let spread = edges.onto(Spread { width: piece.cluster.width, shift: piece.shift });
        (piece.cluster.width, piece.shift) = (spread.width, spread.shift);
    }
    Ok(())
}

/// レイアウト `layout` の行の寸法を求める。
///
/// # 契約
/// - 拒む: [`pieces`] の拒むもの。縦書き・字の余白を除く揃え・[`turned`] の知らない右から読む文字・両端揃えの切り詰めなら拒む
/// - 後: 向きが食い違えば DWRITE_E_FLOWDIRECTIONCONFLICTS、合わせる画素の比が 0 以下なら E_INVALIDARG。他は行と、行の中のまとまり @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwspacing::the_default_host_matches_windows) @test(sake::guests dwjustcl::the_default_host_matches_windows)
pub fn composed(setting: &Setting<'_>, layout: &Layout) -> Result<Result<Composed, u32>, Halt> {
    let choices = &layout.format.choices;
    let (reading, flow) = (choices.get(Choice::Reading), choices.get(Choice::Flow));
    if conflicts(layout) {
        return Ok(Err(FLOW_CONFLICTS));
    }
    if layout.compatible.is_some_and(|compatible| compatible.scale <= 0.0) {
        return Ok(Err(E_INVALIDARG));
    }
    let backward = reading == 1;
    let points = text_points(&layout.text);
    let strange = if reading >= 2 {
        Some(DwriteCase::VerticalLayout)
    } else if choices.get(Choice::Optical) != 0 {
        Some(DwriteCase::OpticalLayout)
    } else if points.iter().any(|point| is_backward(*point)) {
        Some(DwriteCase::BackwardText)
    } else {
        None
    };
    if let Some(strange) = strange {
        return Err(refused(strange));
    }
    let (pieces, empty) = pieces(setting, layout)?;
    let ends = if flow == 1 { [1, 0, 2] } else { [0, 1, 2] };
    let frame = Frame {
        sides: layout.sides.map(f32::from_bits),
        tab: f32::from_bits(layout.format.tab),
        spacing: layout.format.spacing.pitch(),
        wrapping: wrapping_of(choices.get(Choice::Wrapping), layout.format.trimming.granularity != 0),
        trimming: layout.format.trimming,
        sign: Sign::of(layout)?,
        strict: choices.get(Choice::LastLine) == 0,
        alignment: choices.get(Choice::Text),
        backward,
        page: setting.page,
    };
    let mut composed = placed(frame, pieces, empty)?;
    let [_, side] = frame.sides;
    let paragraph = ends.get(usize::try_from(choices.get(Choice::Paragraph)).map_err(|_| refused(DwriteCase::LongString))?).copied().absent_default(Absent::PastEnd);
    composed.top = top_of(composed.height(), side, paragraph);
    if backward {
        let clusters: Vec<(u32, Role)> = composed.pieces.iter().map(|piece| (piece.point, piece.cluster.role)).collect();
        // 「…」だけの文章は右から並ぶ (guest/dwsign.golden)。字の無い他の記号の並びは測っていない。
        composed.turned = if layout.text == [ELLIPSIS] { vec![true; clusters.len()] } else { turned(&clusters, &composed.counts()).ok_or_else(|| refused(DwriteCase::BackwardText))? };
    }
    Ok(Ok(composed))
}

/// HORIZONTAL ELLIPSIS。
pub const ELLIPSIS: u16 = 0x2026;

/// DWRITE_TEXT_ALIGNMENT_JUSTIFIED。
pub const JUSTIFIED: u32 = 3;

/// 文字と字を一対一に置く近道を使えないレイアウトか: 字を描かない文字、二つ以上の単位で一まとまりの文字、字の間隔、両端揃え、右から読む向きの
/// どれかがある。Windows 実機では、プロセスで初めてこうしたレイアウトを置くときに最後のエラーが 0 になる (guest/dwfirstdraw.golden)。
///
/// # 契約
/// - 後: 上のどれかがあれば真 @test(sake::guests dwfirstdraw::the_default_host_matches_windows)
#[must_use]
pub fn is_analysed(layout: &Layout) -> bool {
    let simple = |grain: &Grain| grain.length == 1 && !grain.points.iter().any(|point| is_bare(*point));
    layout.format.choices.get(Choice::Text) == JUSTIFIED || layout.format.choices.get(Choice::Reading) == 1 || layout.styles.all().iter().any(|span| span.value.gaps != [0.0; 3]) || !grains(&layout.text, &[]).iter().all(simple)
}

/// 読む向きと行の進む向きが食い違うか。
///
/// # 契約
/// - 後: 縦の向きが片方だけなら真 @test(tests::conflicting_directions_are_reported)
#[must_use]
pub const fn conflicts(layout: &Layout) -> bool {
    let choices = &layout.format.choices;
    (choices.get(Choice::Reading) >= 2) != (choices.get(Choice::Flow) >= 2)
}

fn refused(case: DwriteCase) -> Halt {
    Halt::Refused(case.into())
}
