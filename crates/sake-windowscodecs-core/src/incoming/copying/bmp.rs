//! BMP の絵の写し。写しのたびに、矩形の行を [`crate::incoming::lines`] の順に読み、読んだ行だけの絵から置き場へ書く。行は覚え
//! ない (Windows も次の写しでもう一度読む)。

use std::rc::Rc;

use sake_image::{Reads, Rect, Size};

use super::{Copying, State, Stepped, asked, broken, ended, unsupported, write};
use crate::cases::WindowscodecsCase;
use crate::incoming::Answer;
use crate::incoming::lines::{Layout, Lines, Scanned, Span};
use crate::source::framed;

/// `this` の絵の、写しの行を読み始める。行を読む所を持たない絵は測っていない。
pub(super) fn started(state: &mut State<'_>, mut copying: Copying) -> Stepped {
    let reads = framed(state.objects, copying.this)?.0.file.pictures.first().ok_or_else(|| broken("BMP の絵"))?.reads;
    let Reads::Lines { first, height, upward, stride, row } = reads else { return Err(unsupported(WindowscodecsCase::UnmeasuredFile)) };
    let row = u32::try_from(row).map_err(|_| broken("BMP の行の幅"))?;
    let (lines, ask) = Lines::new(Layout { first, height, upward, stride, row }, Span { top: copying.rect.y, count: copying.rect.size.height });
    copying.lines = Some(lines);
    asked(&mut state.guest, state.word, copying, ask)
}

/// 流れの方法の答え `answer` を受けて、次の行を読むか、読んだ行を書く。失敗なら流れの HRESULT を答える。
pub(super) fn returned(state: &mut State<'_>, mut copying: Copying, mut lines: Lines, answer: &Answer) -> Stepped {
    let result = match lines.step(answer) {
        Scanned::Ask(ask) => {
            copying.lines = Some(lines);
            return asked(&mut state.guest, state.word, copying, ask);
        }
        Scanned::Done => 0,
        Scanned::Failed(result) => result,
        Scanned::Unmeasured => return Err(unsupported(WindowscodecsCase::UnmeasuredFile)),
    };
    written(state, &copying, lines.rows())?;
    Ok(ended(result))
}

/// 読んだ行 `rows` を、写しの矩形の上から置き場へ書く。
fn written(state: &mut State<'_>, copying: &Copying, rows: &[Vec<u8>]) -> Result<(), crate::answering::Stop> {
    let count = u32::try_from(rows.len()).map_err(|_| broken("読んだ行の数"))?;
    if count == 0 {
        return Ok(());
    }
    let data = Rc::clone(&framed(state.objects, copying.this)?.0.data);
    let lines: Vec<&[u8]> = rows.iter().map(Vec::as_slice).collect();
    let picture = sake_image::cut_bmp(&data, &lines).map_err(|_| broken("一度読めた BMP の見出し"))?;
    let rect = Rect { x: copying.rect.x, y: 0, size: Size { width: copying.rect.size.width, height: count } };
    write::placed(state, copying, &picture, rect)
}
