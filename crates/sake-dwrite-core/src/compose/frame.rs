//! 組んだ行の、寸法の枠と切り詰めの印。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::step::Halt;

use super::{Composed, Placed, refused, stretched, tallest, trim_of, units};
use crate::cases::DwriteCase;
use crate::format::Trimming;
use sake_kernel32_core::codepage::CodePage;
use crate::layout::state::Layout;
use crate::place::{Across, Depth, Pitch, Rise, Room, bounds, left_of, parts, rows, spaced};
use crate::trim::{Kept, cut, inked};
use crate::typeset::Piece;
use crate::wrap::{Cluster, Role, Wrapping, lines};

/// 切り詰めの印のオブジェクトと幅。
#[derive(Clone, Copy, Debug)]
pub(super) struct Sign {
    /// ゲストのオブジェクト。
    object: u32,
    /// 幅。
    width: f32,
    /// 基線。
    baseline: f32,
}

impl Sign {
    /// レイアウト `layout` の、測った印。印が無ければ `None`。
    pub(super) fn of(layout: &Layout) -> Result<Option<Sign>, Halt> {
        let object = layout.format.sign;
        if object == 0 || layout.format.trimming.granularity == 0 {
            return Ok(None);
        }
        let [width, _, baseline, _] = layout.measured.as_ref().and_then(|measured| measured.sign).ok_or_else(|| refused(DwriteCase::Unmeasured))?;
        Ok(Some(Sign { object, width: f32::from_bits(width), baseline: f32::from_bits(baseline) }))
    }

    /// 行のまとまり `like` の書体と寸法を借りた、印のまとまり。
    const fn piece(self, like: &Piece) -> Piece {
        let cluster = Cluster { width: self.width, length: 0, role: Role::Plain, wraps: false, forced: false };
        Piece { cluster, rise: Rise { ascent: self.baseline, descent: like.rise.descent }, size: like.size, look: like.look, shift: 0.0, point: like.point, drawn: Vec::new(), object: self.object, paired: false, stood: like.stood }
    }
}

/// 行を置く箱と性質。
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    /// 箱の幅と高さ。
    pub(super) sides: [f32; 2],
    /// タブの止まりの間隔。
    pub(super) tab: f32,
    /// 行の間隔。
    pub(super) spacing: Pitch,
    /// 折り返しの方法。
    pub(super) wrapping: Wrapping,
    /// 入りきらない文字の切り方。
    pub(super) trimming: Trimming,
    /// 切り詰めの印。
    pub(super) sign: Option<Sign>,
    /// 高さに入る最後の行を、折り返せる所まで続けるか。
    pub(super) strict: bool,
    /// 行の中の揃え (DWRITE_TEXT_ALIGNMENT)。
    pub(super) alignment: u32,
    /// 読む向きが右からか。
    pub(super) backward: bool,
    /// 機械の地域。
    pub(super) page: CodePage,
}

impl Composed {
    /// 行ごとのまとまりの数。
    ///
    /// # 契約
    /// - 後: 行の順のまとまりの数 @test(sake::guests dwturn::the_default_host_matches_windows)
    #[must_use]
    pub fn counts(&self) -> Vec<usize> {
        self.lines.iter().map(|line| line.line.clusters).collect()
    }

    /// 行の高さの和。
    ///
    /// # 契約
    /// - 後: 見える行の高さの和 @test(sake::guests dwspacing::the_default_host_matches_windows)
    #[must_use]
    pub fn height(&self) -> f32 {
        self.lines.iter().map(|line| line.row.height).sum()
    }

    /// 全体の左の端と、空白を除く幅と含む幅。
    ///
    /// # 契約
    /// - 後: 見える行の [`bounds`] @test(sake::guests dwspacing::the_default_host_matches_windows)
    #[must_use]
    pub fn bounds(&self) -> Across {
        let shown: Vec<Across> = self.lines.iter().filter_map(|line| line.row.shown.then_some(line.across)).collect();
        bounds(&shown)
    }
}

/// まとまりの並び `pieces` を `frame` の行に置く。`empty` は文字の無い行の書体の寸法。
///
/// # 契約
/// - 拒む: [`stretched`] の 拒む理由。両端揃えの行を切り詰めるなら 拒む理由
/// - 後: 上の端を除く寸法 @test(sake::guests dwlines::the_default_host_matches_windows) @test(sake::guests dwspacing::the_default_host_matches_windows) @test(sake::guests dwjustcl::the_default_host_matches_windows)
pub(super) fn placed(frame: Frame, mut pieces: Vec<Piece>, empty: Rise) -> Result<Composed, Halt> {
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
        let hidden = frame.trimming.delimiter == 0 && line.newline == 0 && below.is_some_and(|below| !below.shown);
        let wide = frame.trimming.granularity != 0 && line.width > side;
        let trimmed = wide || !row.shown || hidden;
        let mut across = Across { left: 0.0, width: line.width, whole: line.whole };
        let stretches = frame.alignment == 3 && (line.width > side || line.newline == 0 && next < count);
        if stretches {
            if trimmed {
                return Err(refused(DwriteCase::JustifiedTrim));
            }
            stretched(frame.page, own, box_width.slack(line.width))?;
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
            return Err(refused(DwriteCase::BackwardText));
        }
        across.left = left_of((across.width, across.whole), side, frame.alignment, frame.backward);
        placed.push(Placed { line: *line, row: *row, across, trimmed, kept, sign });
    }
    Ok(Composed { pieces, lines: placed, empty, top: 0.0, turned: Vec::new() })
}
