//! 文字のレイアウトの寸法: まとまりを行に分け、行を箱の中に置く (IDWriteTextLayout::GetMetrics・GetLineMetrics・GetClusterMetrics)。
//!
//! 決まりは Windows 実機 (guest/dwlines.golden・dwspacing.golden・dwjustcl.golden) で測った:
//! - 折り返しの方法が WRAP でも、切り詰める性質があれば単語を割らない。最後の行を折り返さない性質なら、高さの下の端に掛かる行だけ単語を割らない。
//! - 切り詰める性質があれば、箱より広い行は箱に入るまとまりまでに切れる (印の無いとき)。
//! - 両端揃えは、折り返して続く行を箱の幅まで広げ、箱より広い行を縮める。まとまりの幅も変わる。

use sake_num::{Absent, OrAbsent as _};
use super::api::E_INVALIDARG;
use super::Dwrite;
use super::api::works;
use super::cases::DwriteCase;
use super::first::Work;
use super::format::{Choice, Trimming};
use sake_dwrite_core::grains::{Grain, grains};
use sake_dwrite_core::ink::is_bare;
use sake_dwrite_core::justify::{Page, Seat, justified, stretch_of};
use sake_dwrite_core::levels::{is_backward, turned};
use sake_dwrite_core::place::{Across, Rise, Row, top_of};
use sake_dwrite_core::shaping::Spread;
use super::layout::state::Layout;
use sake_dwrite_core::wrap::{Line, Role, wrapping_of};
use super::typeset::{Piece, pieces, text_points};
use sake::end::End;
use sake::guest::host_len;
use sake::run::CodePage;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_dwrite_core::trim::{CutAt, Kept, Trim, Unit, inked};

mod answers;
mod frame;

pub(super) use answers::{conflicts, get_cluster_metrics, get_layout_metrics, get_layout_metrics_1, get_line_metrics, get_line_metrics_1, measured_answer};
pub(super) use frame::Frame;
use frame::{Sign, placed};

/// 読む向きと行の進む向きの食い違い (DWRITE_E_FLOWDIRECTIONCONFLICTS)。
const FLOW_CONFLICTS: u32 = 0x8898_500B;

/// 入れ物の足りない失敗 (HRESULT_FROM_WIN32(ERROR_INSUFFICIENT_BUFFER))。
const E_NOT_SUFFICIENT_BUFFER: u32 = 0x8007_007A;

/// 置いた一つの行。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Placed {
    /// 文字の数え方と、元の幅。
    pub(super) line: Line,
    /// 縦の寸法。
    pub(super) row: Row,
    /// 横の寸法。
    pub(super) across: Across,
    /// 切り詰めたか。
    pub(super) trimmed: bool,
    /// 描くまとまり。
    pub(super) kept: Kept,
    /// 切り詰めの印 (印の無い行は `None`)。
    pub(super) sign: Option<Piece>,
}

/// 置いたレイアウト。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Composed {
    /// 文字のまとまり。幅は行の中で占める幅。
    pub(super) pieces: Vec<Piece>,
    /// 行。
    pub(super) lines: Vec<Placed>,
    /// 行の並びの上の端。
    pub(super) top: f32,
    /// 右から読むときの、まとまりごとの、右から並ぶか (左から読むなら空)。
    pub(super) turned: Vec<bool>,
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

/// ANSI コードページ `page` の機械で、行 `pieces` の後ろの空白を除くまとまりを、箱の幅 `side` に揃えて広げるか縮める。
///
/// # 契約
/// - 拒む: 広がり方の決まりに合わない文字なら `End`
/// - 後: 最後のタブより後ろのまとまりの縁へ余りを分けた幅。分ける縁を返す @test(sake::guests dwjustcl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&str, CodePage, &mut [Piece], f32) -> Result<(), End>)]
fn stretched(api: &'static str, page: CodePage, pieces: &mut [Piece], slack: f32) -> Result<(), End> {
    let end = inked(pieces.iter().map(|piece| &piece.cluster));
    let first = pieces.iter().take(end).rposition(|piece| piece.cluster.role == Role::Tab).map(|tab| tab.saturating_add(1)).absent(Absent::NotFound, 0);
    let Some(row) = pieces.get_mut(first..end) else { return Ok(()) };
    let page = match page {
        CodePage::Western => Page::Western,
        CodePage::Japanese => Page::Japanese,
    };
    let mut seats = Vec::with_capacity(row.len());
    for piece in row.iter() {
        let stretch = stretch_of(page, piece.point).ok_or(unsupported(api, DwriteCase::StrangeStretch))?;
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
/// - 拒む: [`pieces`] の `End`。縦書き・字の余白を除く揃え・[`turned`] の知らない右から読む文字・両端揃えの切り詰めなら `End`
/// - 後: 向きが食い違えば DWRITE_E_FLOWDIRECTIONCONFLICTS、合わせる画素の比が 0 以下なら E_INVALIDARG。他は行と、行の中のまとまり @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwspacing::the_default_host_matches_windows) @test(sake::guests dwjustcl::the_default_host_matches_windows)
pub(super) fn composed(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, layout: &Layout) -> Result<Result<Composed, u32>, End> {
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
        return Err(unsupported(api, strange));
    }
    if is_analysed(layout) {
        works(ctx, Work::Shaping)?;
    }
    let (pieces, empty) = pieces(ctx, api, layout)?;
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
        page: ctx.core().code_page,
    };
    let mut composed = placed(api, frame, pieces, empty)?;
    let [_, side] = frame.sides;
    let paragraph = ends.get(host_len(choices.get(Choice::Paragraph))).copied().absent_default(Absent::PastEnd);
    composed.top = top_of(composed.height(), side, paragraph);
    if backward {
        let clusters: Vec<(u32, Role)> = composed.pieces.iter().map(|piece| (piece.point, piece.cluster.role)).collect();
        composed.turned = turned(&clusters, &composed.counts()).ok_or(unsupported(api, DwriteCase::BackwardText))?;
    }
    Ok(Ok(composed))
}

/// DWRITE_TEXT_ALIGNMENT_JUSTIFIED。
pub(super) const JUSTIFIED: u32 = 3;

/// 文字と字を一対一に置く近道を使えないレイアウトか: 字を描かない文字、二つ以上の単位で一まとまりの文字、字の間隔、両端揃え、右から読む向きの
/// どれかがある。Windows 実機では、プロセスで初めてこうしたレイアウトを置くときに最後のエラーが 0 になる (guest/dwfirstdraw.golden)。
///
/// # 契約
/// - 後: 上のどれかがあれば真 @test(sake::guests dwfirstdraw::the_default_host_matches_windows)
fn is_analysed(layout: &Layout) -> bool {
    let simple = |grain: &Grain| grain.length == 1 && !grain.points.iter().any(|point| is_bare(*point));
    layout.format.choices.get(Choice::Text) == JUSTIFIED || layout.format.choices.get(Choice::Reading) == 1 || layout.styles.all().iter().any(|span| span.value.gaps != [0.0; 3]) || !grains(&layout.text, &[]).iter().all(simple)
}
