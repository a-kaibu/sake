//! 組んだ行の、寸法の枠と切り詰めの印。

use sake_num::{Absent, OrAbsent as _};
use super::super::cases::DwriteCase;
use super::super::format::Trimming;
use sake_dwrite_core::place::{Across, Depth, Pitch, Rise, Room, bounds, left_of, parts, rows, spaced};
use super::super::layout::state::Layout;
use sake_dwrite_core::wrap::{Cluster, Role, Wrapping, lines};
use super::super::typeset::Piece;
use sake::end::End;
use sake::run::CodePage;
use sake::win::api::unsupported;
use sake::win::state;
use sake_dwrite_core::trim::{Kept, cut, inked};
use super::{Placed, Composed, tallest, units, trim_of, stretched};

/// 切り詰めの印のオブジェクトと幅。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sign {
    /// ゲストのオブジェクト。
    object: u32,
    /// 幅。
    width: f32,
    /// 基線。
    baseline: f32,
}

impl Sign {
    /// レイアウト `layout` の、測った印。印が無ければ `None`。
    pub(crate) fn of(layout: &Layout) -> Result<Option<Sign>, End> {
        let object = layout.format.sign;
        if object == 0 || layout.format.trimming.granularity == 0 {
            return Ok(None);
        }
        let [width, _, baseline, _] = layout.measured.as_ref().and_then(|measured| measured.sign).ok_or(state("測っていない切り詰めの印"))?;
        Ok(Some(Sign { object, width: f32::from_bits(width), baseline: f32::from_bits(baseline) }))
    }

    /// 行のまとまり `like` の書体と寸法を借りた、印のまとまり。
    const fn piece(self, like: &Piece) -> Piece {
        let cluster = Cluster { width: self.width, length: 0, role: Role::Plain, wraps: false, forced: false };
        Piece { cluster, rise: Rise { ascent: self.baseline, descent: like.rise.descent }, size: like.size, look: like.look, shift: 0.0, point: like.point, drawn: Vec::new(), object: self.object }
    }
}

/// 行を置く箱と性質。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    /// 箱の幅と高さ。
    pub(crate) sides: [f32; 2],
    /// タブの止まりの間隔。
    pub(crate) tab: f32,
    /// 行の間隔。
    pub(crate) spacing: Pitch,
    /// 折り返しの方法。
    pub(crate) wrapping: Wrapping,
    /// 入りきらない文字の切り方。
    pub(crate) trimming: Trimming,
    /// 切り詰めの印。
    pub(crate) sign: Option<Sign>,
    /// 高さに入る最後の行を、折り返せる所まで続けるか。
    pub(crate) strict: bool,
    /// 行の中の揃え (DWRITE_TEXT_ALIGNMENT)。
    pub(crate) alignment: u32,
    /// 読む向きが右からか。
    pub(crate) backward: bool,
    /// 機械の ANSI コードページ。
    pub(crate) page: CodePage,
}

impl Composed {
    /// 行ごとのまとまりの数。
    ///
    /// # 契約
    /// - 後: 行の順のまとまりの数 @test(sake::guests dwturn::the_default_host_matches_windows)
    pub(crate) fn counts(&self) -> Vec<usize> {
        self.lines.iter().map(|line| line.line.clusters).collect()
    }

    /// 行の高さの和。
    ///
    /// # 契約
    /// - 後: 見える行の高さの和 @test(sake::guests dwspacing::the_default_host_matches_windows)
    pub(crate) fn height(&self) -> f32 {
        self.lines.iter().map(|line| line.row.height).sum()
    }

    /// 全体の左の端と、空白を除く幅と含む幅。
    ///
    /// # 契約
    /// - 後: 見える行の [`bounds`] @test(sake::guests dwspacing::the_default_host_matches_windows)
    pub(crate) fn bounds(&self) -> Across {
        let shown: Vec<Across> = self.lines.iter().filter_map(|line| line.row.shown.then_some(line.across)).collect();
        bounds(&shown)
    }
}

/// まとまりの並び `pieces` を `frame` の行に置く。`empty` は文字の無い行の書体の寸法。
///
/// # 契約
/// - 拒む: [`stretched`] の `End`。両端揃えの行を切り詰めるなら `End`
/// - 後: 上の端を除く寸法 @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwspacing::the_default_host_matches_windows) @test(sake::guests dwjustcl::the_default_host_matches_windows)
pub(crate) fn placed(api: &'static str, frame: Frame, mut pieces: Vec<Piece>, empty: Rise) -> Result<Composed, End> {
    let [side, tall] = frame.sides;
    let clusters: Vec<Cluster> = pieces.iter().map(|piece| piece.cluster).collect();
    let mut depth = Depth::new(tall, frame.strict);
    let lines = lines(&clusters, side, frame.wrapping, frame.tab, |range| {
        let first = range.start == 0;
        depth.crosses(spaced(tallest(pieces.get(range).absent_default(Absent::PastEnd), empty), frame.spacing).height, first)
    });
    let ranges = parts(lines.iter().map(|line| line.clusters));
    let rises: Vec<Rise> = ranges.iter().map(|range| tallest(pieces.get(range.clone()).absent_default(Absent::PastEnd), empty)).collect();
    let rows = rows(&rises, frame.spacing, (frame.trimming.granularity != 0).then_some(tall));
    let count = pieces.len();
    let box_width = Room { side, sign: frame.sign.map(|sign| sign.width) };
    let mut placed: Vec<Placed> = Vec::with_capacity(lines.len());
    let below = rows.iter().skip(1).map(Some).chain([None]);
    for (((line, row), range), below) in lines.iter().zip(&rows).zip(ranges).zip(below) {
        let next = range.end;
        let own = pieces.get_mut(range).absent_default(Absent::PastEnd);
        let hidden = frame.trimming.delimiter == 0 && below.is_some_and(|below| !below.shown);
        let wide = frame.trimming.granularity != 0 && line.width > side;
        let trimmed = wide || !row.shown || hidden;
        let mut across = Across { left: 0.0, width: line.width, whole: line.whole };
        let stretches = frame.alignment == 3 && (line.width > side || line.newline == 0 && next < count);
        if stretches {
            if trimmed {
                return Err(unsupported(api, DwriteCase::JustifiedTrim));
            }
            stretched(api, frame.page, own, box_width.slack(line.width))?;
        }
        let (mut at, end) = (0.0, inked(own.iter().map(|piece| &piece.cluster)));
        for (index, piece) in own.iter_mut().enumerate() {
            at = piece.cluster.seat(at, frame.tab);
            if stretches {
                across.whole = at;
                across.width = if index < end { at } else { across.width };
            }
        }
        let (mut kept, mut sign) = (Kept { head: own.len(), tail: own.len() }, None);
        if trimmed {
            let width;
            (kept, width) = if wide || hidden { cut(&units(own), box_width.left(), trim_of(frame.trimming)) } else { (kept, line.width) };
            sign = frame.sign.zip(own.first()).map(|(sign, like)| sign.piece(like));
            across.width = box_width.signed(width);
            across.whole = across.width;
        }
        if sign.is_some() && frame.backward {
            return Err(unsupported(api, DwriteCase::BackwardText));
        }
        across.left = left_of((across.width, across.whole), side, frame.alignment, frame.backward);
        placed.push(Placed { line: *line, row: *row, across, trimmed, kept, sign });
    }
    Ok(Composed { pieces, lines: placed, top: 0.0, turned: Vec::new() })
}
