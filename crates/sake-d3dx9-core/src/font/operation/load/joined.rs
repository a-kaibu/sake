//! 並びを一度に描く字の読み込み。字の画素を一枚の絵に集めてから、字ごとの升を順にテクスチャに書く。

use sake_winapi::step::Halt;

use super::{Job, Pending, Stage, advance, ask, create, fits, lock};
use crate::font::atlas::Raster;
use crate::font::joined::Joining;
use crate::font::operation::{FontCase, Request, Screen, Stepped};

/// 次の字の画素を頼む。全て描いたら升を置き始める。
pub(super) fn next(screen: &mut Screen<'_>, job: Job, joining: Box<Joining>) -> Stepped {
    let Some(glyph) = joining.pending() else { return cell(screen, job, joining) };
    let held = screen.font(job.this)?.held();
    ask(Request::Raster { held, glyph }, job, Stage::Joining(joining))
}

/// 字の画素を受けた後。
pub(super) fn drawn(screen: &mut Screen<'_>, job: Job, mut joining: Box<Joining>, raster: &Raster) -> Stepped {
    joining.draw(raster).ok_or(Halt::Refused(FontCase::LargeGlyph.into()))?;
    next(screen, job, joining)
}

/// 次の升を置く。全て置いたら、並びの升を覚えて次の字へ。
pub(super) fn cell(screen: &mut Screen<'_>, job: Job, joining: Box<Joining>) -> Stepped {
    if joining.cells.len() >= joining.run.glyphs.len() {
        let joining = *joining;
        screen.font(job.this)?.atlas.joined.runs.insert(joining.run.glyphs, joining.cells);
        return advance(screen, job);
    }
    let side = joining.side();
    fits(side)?;
    if screen.font(job.this)?.atlas.joined.full(side) {
        return create(screen, job, Pending::Cell(joining));
    }
    put(screen, job, joining)
}

/// 升をテクスチャに置いて、書くためにロックする。画素の無い升もロックする (字を一つずつ置くときと同じ)。
pub(super) fn put(screen: &mut Screen<'_>, job: Job, mut joining: Box<Joining>) -> Stepped {
    let joined = &mut screen.font(job.this)?.atlas.joined;
    let (found, texels) = joined.place(&joining).ok_or(Halt::Refused(FontCase::NoTexture.into()))?;
    let texture = joined.texture;
    joining.cells.push(found);
    ask(lock(texture), job, Stage::Writing { texture, texels, rest: Some(joining) })
}
