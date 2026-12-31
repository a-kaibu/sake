//! 字の組の詰め幅: 続けて組む並びの送り幅へ足す。
//!
//! Windows 実機 (guest/dwkern.golden): 同じ書体・大きさ・地域の名前の続く並びに、書体の GPOS の kern (無ければ kern の表) を掛ける。下線・取り消し線・
//! 効果・字の間隔の違いでは切れず、改行・タブ・幅の無い字・行の中のオブジェクトで切れる。GDI に合わせたレイアウトは詰め幅を画素に丸める。

use sake_font::sysface::FontFile;
use sake_num::{Absent, OrAbsent as _};
use sake_shape::{Positioning, begins_pair, kern_design};
use sake_winapi::step::Halt;

use super::fit::Fit;
use super::{Strip, refused};
use crate::cases::DwriteCase;
use crate::faces::calls::file_of;
use crate::shaping::Drawn;

/// 並び一つの、グリフと元の文字の数の並びと、画素に合わせる元。
pub(super) struct Run<'a> {
    /// 描くグリフ。
    pub(super) glyphs: Vec<(Drawn, usize)>,
    /// 画素に合わせるレイアウトの寸法の元。
    pub(super) fit: Option<Fit<'a>>,
    /// 続けて組む並びのグリフが、詰める組の初めになれる。
    pub(super) paired: bool,
}

/// 二つの並びを続けて組むか。
fn joined_with(before: &Strip<'_>, after: &Strip<'_>) -> bool {
    !before.bare && !after.bare && before.object == 0 && after.object == 0 && before.look == after.look && before.style.size.to_bits() == after.style.size.to_bits() && before.style.locale == after.style.locale
}

/// `strips` の並びの送り幅に詰め幅を足す。`runs` は並びごとのグリフ。
///
/// # 契約
/// - 拒む: 機械に無いか読めない書体のファイル、[`kern_design`] の組み立てられない並びなら `End`
/// - 後: 続けて組む並びごとに、詰める組の初めのグリフの送りに詰め幅を足す @test(sake::guests dwkern::the_default_host_matches_windows)
pub(super) fn kern(files: &[FontFile], strips: &[Strip<'_>], runs: &mut [Run<'_>]) -> Result<(), Halt> {
    let (mut rest, mut remaining) = (runs, strips);
    while let Some(head) = remaining.first() {
        let count = joined_run(remaining);
        let (held, after) = rest.split_at_mut_checked(count).ok_or_else(|| refused(DwriteCase::BrokenFontFile))?;
        rest = after;
        remaining = remaining.get(count..).absent_default(Absent::PastEnd);
        if !head.bare && head.object == 0 {
            kern_group(files, head, held)?;
        }
    }
    Ok(())
}

/// `strips` の初めから続けて組む並びの数 (一つ以上)。
fn joined_run(strips: &[Strip<'_>]) -> usize {
    let mut count = 1_usize;
    for pair in strips.windows(2) {
        let [before, after] = pair else { break };
        if !joined_with(before, after) {
            break;
        }
        count = count.saturating_add(1);
    }
    count
}

/// 続けて組む並びの一まとまり `held` (初めの並びが `head`) の送り幅に詰め幅を足す。
fn kern_group(files: &[FontFile], head: &Strip<'_>, held: &mut [Run<'_>]) -> Result<(), Halt> {
    let (file, face) = file_of(files, head.look)?;
    let (gpos, pairs) = (file.table(face, *b"GPOS"), file.table(face, *b"kern"));
    if gpos.is_none() && pairs.is_none() {
        return Ok(());
    }
    let mut glyphs = Vec::new();
    for run in held.iter() {
        for (drawn, _) in &run.glyphs {
            glyphs.push(drawn.glyph);
        }
    }
    let tables = Positioning { gpos, gdef: file.table(face, *b"GDEF"), kern: pairs };
    let paired = begins_pair(tables, &glyphs).ok_or_else(|| refused(DwriteCase::BrokenFontFile))?;
    let deltas = kern_design(tables, &glyphs).ok_or_else(|| refused(DwriteCase::BrokenFontFile))?;
    let [unit, ..] = head.look.row.metrics;
    let size = head.style.size;
    let mut next = 0_usize;
    for run in held {
        run.paired = paired;
        for (drawn, _) in &mut run.glyphs {
            let delta = deltas.get(next).copied().absent_default(Absent::PastEnd);
            next = next.saturating_add(1);
            if delta != 0 {
                let delta = i16::try_from(delta).map_err(|_| refused(DwriteCase::BrokenFontFile))?;
                drawn.advance += match &run.fit {
                    Some(fit) => fit.kern(delta)?,
                    None => f32::from(delta) * size / f32::from(unit),
                };
            }
        }
    }
    Ok(())
}
