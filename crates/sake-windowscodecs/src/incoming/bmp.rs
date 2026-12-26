//! ゲームの流れの BMP の画素の写し。
//!
//! 写しのたびに、矩形の行を [`sake_windowscodecs_core::incoming::lines`] の順に読み、読んだ行だけの絵から置き場へ書く。行は
//! 覚えない (Windows も次の写しでもう一度読む)。

use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_image::{Reads, Rect, Size};
use sake_windowscodecs_core::incoming::Answer;
use sake_windowscodecs_core::incoming::lines::{Layout, Lines, Scanned, Span};

use super::copy::{Copying, asked};
use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;
use crate::objects::Halt;
use crate::{frame, source};

/// 呼ばれた関数。
const API: &str = "IWICBitmapSource::CopyPixels";

/// `this` の絵の、写しの行を読み始める。
///
/// # 契約
/// - 拒む: 行を読む所を持たない絵は `UnmeasuredFile`
/// - 後: 一番上の行への移動 @test(sake::guests wicstreambmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
///
/// 篩型で絞らない: 写しはどれでも
pub(super) fn started(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, mut copying: Copying) -> Result<Reply, Halt> {
    let reads = frame::framed(ctx, API, copying.this)?.0.file.pictures.first().ok_or(state("BMP の絵"))?.reads;
    let Reads::Lines { first, height, upward, stride, row } = reads else {
        return Err(sake::win::api::unsupported(API, WindowscodecsCase::UnmeasuredFile).into());
    };
    let Ok(row) = u32::try_from(row) else { return Err(state("BMP の行の幅").into()) };
    let (lines, ask) = Lines::new(Layout { first, height, upward, stride, row }, Span { top: copying.y, count: copying.height });
    copying.lines = Some(lines);
    asked(ctx, ticket, copying, ask)
}

/// 流れの方法の答え `answer` を受けて、次の行を読むか、読んだ行を書く。
///
/// # 契約
/// - 拒む: 短い読みは `UnmeasuredFile`
/// - 後: 流れの呼び出しか、読んだ行を置き場へ書いた答え (失敗なら流れの HRESULT) @test(sake::guests wicstreambmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを呼んだ後で断る
///
/// 篩型で絞らない: 答えはどの値でも (流れの答えはゲームが決める)
pub(super) fn returned(ctx: &mut Ctx<'_, '_, Windowscodecs>, ticket: u32, mut copying: Copying, mut lines: Lines, answer: &Answer) -> Result<Reply, Halt> {
    let result = match lines.step(answer) {
        Scanned::Ask(ask) => {
            copying.lines = Some(lines);
            return asked(ctx, ticket, copying, ask);
        }
        Scanned::Done => S_OK,
        Scanned::Failed(result) => result,
        Scanned::Unmeasured => return Err(sake::win::api::unsupported(API, WindowscodecsCase::UnmeasuredFile).into()),
    };
    written(ctx, &copying, lines.rows())?;
    Ok(Reply::Return(result))
}

/// 読んだ行 `rows` を、写しの矩形の上から置き場へ書く。
///
/// # 契約
/// - 拒む: 行から絵が作れなければ `End`
/// - 後: 読んだ行の画素 @test(sake::guests wicstreambmp::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 行を書く途中で止まる
///
/// 篩型で絞らない: 行はどれでも
fn written(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: &Copying, rows: &[Vec<u8>]) -> Result<(), Halt> {
    let Ok(count) = u32::try_from(rows.len()) else { return Err(state("読んだ行の数").into()) };
    if count == 0 {
        return Ok(());
    }
    let data = std::rc::Rc::clone(&frame::framed(ctx, API, copying.this)?.0.data);
    let lines: Vec<&[u8]> = rows.iter().map(Vec::as_slice).collect();
    let picture = sake_image::cut_bmp(&data, &lines).map_err(|_| state("一度読めた BMP の見出し"))?;
    let rect = Rect { x: copying.x, y: 0, size: Size { width: copying.width, height: count } };
    let seen: Vec<u32> = (0..count).collect();
    let drawn = frame::drawn(&picture, rect, &seen)?;
    source::laid(ctx, &drawn, (picture.format, rect.size.width), (copying.out, copying.stride))?;
    Ok(())
}
