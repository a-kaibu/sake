//! 写した絵の行を、ゲームの置き場へ書く。

use std::rc::Rc;

use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_image::{Partial, Picture, Rect};
use sake_windowscodecs_core::grid::lines;

use super::{API, Copying, fetched, headed};
use crate::Windowscodecs;
use crate::cases::WindowscodecsCase;
use crate::frame;
use crate::objects::Halt;
use crate::source;

/// 読んだ中身の絵から、写しの矩形を置き場へ書いて S_OK。`whole` でなければ流れの失敗で止まった写しで、次は初めから読む。
///
/// # 契約
/// - 拒む: 画素の壊れた絵は `UnmeasuredFile`、失敗で止まった組み込んだ絵も同じ
/// - 後: 流れが届く行は絵の画素、届かない行は 0 @test(sake::guests wicpixels::the_default_host_matches_windows)
pub(super) fn written(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: &Copying, whole: bool) -> Result<Reply, Halt> {
    let (head, idat) = headed(ctx, copying.this)?;
    let pixels = fetched(idat.fetching.as_ref());
    let read = Partial { head: &head, pixels };
    if !whole && read.needed(0).map_err(|_| state("一度読めた PNG の見出し"))?.woven {
        return Err(unsupported(API, WindowscodecsCase::UnmeasuredFile).into());
    }
    let length = pixels.len();
    let picture = match &idat.picture {
        Some((made, picture)) if *made == length => Rc::clone(picture),
        Some(_) | None => {
            let picture = Rc::new(read.picture().map_err(|_| state("一度読めた PNG の見出し"))?);
            idat.picture = Some((length, Rc::clone(&picture)));
            picture
        }
    };
    if whole {
        idat.next = lines(copying.rect()).end;
    } else {
        idat.restart();
    }
    placed(ctx, copying, &picture, copying.rect())?;
    Ok(Reply::Return(S_OK))
}

/// 絵 `picture` の矩形 `rect` の行を置き場へ書く。
///
/// # 契約
/// - 拒む: 絵の外の矩形と書けない置き場は [`frame::drawn`] と [`source::laid`] の答え
/// - 後: 矩形の行の画素 @test(sake::guests wicpixels::the_default_host_matches_windows) @test(sake::guests wicstreambmp::the_default_host_matches_windows) @test(sake::guests wicstreamjpg::the_default_host_matches_windows)
pub(in crate::incoming) fn placed(ctx: &mut Ctx<'_, '_, Windowscodecs>, copying: &Copying, picture: &Picture, rect: Rect) -> Result<(), Halt> {
    let seen: Vec<u32> = lines(rect).collect();
    let rows = frame::drawn(picture, rect, &seen)?;
    source::laid(ctx, &rows, (picture.format, rect.size.width), (copying.out, copying.stride))?;
    Ok(())
}
