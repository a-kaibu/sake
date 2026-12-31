//! GIF の絵の見出しまで流れを読み進める。

use sake_image::Close;

use super::reading::{again, unmoved};
use super::*;
use crate::decoder::state::Scanned;

/// GIF の `upto` 番目 (1 から) の絵の見出しまで、絵の数より多ければ終わりまで、流れを読み進める。`counts` は絵の数を数えるためか。
///
/// # Errors
///
/// 数えるためでなく無い絵を探した ([`beyond`])。流れの位置か中身が、前に読んだときと違えば `ChangedFile`。
///
/// # 契約
/// - 後: 前に読んだ所より先のときだけ流れが進む。無い絵を探した後は一度だけ、印の無いファイルでは毎回、終わりの絵の後から読み直す @test(sake::guests wicreach::the_default_host_matches_windows) @test(sake::guests wicrecount::the_default_host_matches_windows) @test(sake::guests wicphantom::the_default_host_matches_windows) @test(sake_windowscodecs_core::frame::tests::a_reached_picture_reads_nothing)
/// - 失敗: 変えうる host — 流れを読んだ後で断る
pub fn scanned<H: Frames>(host: &mut H, this: u32, upto: usize, counts: bool) -> Result<(), Stopped<H::Error>> {
    let decoding = held(host, this)?;
    let Some(scan) = &decoding.file.scan else { return Ok(()) };
    let (tap, before) = (decoding.tap, decoding.scanned);
    let wide = |at: usize| u64::try_from(at).map_err(|_| Stopped::Broken("GIF の位置"));
    let place = |at: usize| at.checked_sub(1).and_then(|at| scan.shots.get(at)).map(|&at| wide(at)).transpose();
    let (count, end) = (scan.shots.len(), scan.end);
    if upto <= count {
        let Scanned::Upto(at) = before else { return Ok(()) };
        if upto > at {
            let (from, to) = (place(at)?, place(upto)?);
            decoding.scanned = Scanned::Upto(upto);
            went_to(host, this, from.zip(to))?;
        }
        return Ok(());
    }
    let next = match before {
        Scanned::Whole => return if counts { Ok(()) } else { Err(Refusal::FrameMissing.into()) },
        Scanned::Upto(_) if !counts => Scanned::Missed,
        Scanned::Upto(_) | Scanned::Missed => Scanned::Whole,
    };
    let passed = matches!(before, Scanned::Upto(at) if at < count);
    let from = if let Scanned::Upto(at) = before { place(at)? } else { None };
    decoding.scanned = if matches!(end.close, Close::Fault(_)) { Scanned::Missed } else { next };
    match before {
        Scanned::Upto(_) => went_to(host, this, from.zip(Some(wide(end.first)?)))?,
        Scanned::Missed | Scanned::Whole => {
            again(host, this, wide(end.back)?..wide(end.again)?)?;
            let left = host.spot(tap).map_err(Stopped::Host)?;
            held(host, this)?.left = left;
        }
    }
    if counts { Ok(()) } else { Err(beyond(end.close, passed)) }
}

/// 数える前の GIF で、無い絵を探した答え。`passed` は、探す途中でまだ読んでいない絵を通ったか。
fn beyond<E>(close: Close, passed: bool) -> Stopped<E> {
    match (close, passed) {
        (Close::Fault(fault), _) => faulted(fault).into(),
        (Close::Trailer | Close::Broken, false) => Refusal::FrameMissing.into(),
        (Close::Broken, true) => Refusal::BadImage.into(),
        (Close::Trailer, true) => WindowscodecsCase::EmptyFrame.into(),
    }
}

/// 流れを、前に読み終えた `from` から `to` まで読み進める。二つの位置が同じなら何も読まない。
fn went_to<H: Frames>(host: &mut H, this: u32, range: Option<(u64, u64)>) -> Stepped<H, ()> {
    let (from, to) = range.ok_or(Stopped::Broken("絵の見出しの位置"))?;
    if from == to {
        return Ok(());
    }
    unmoved(host, this)?;
    again(host, this, from..to)?;
    let tap = held(host, this)?.tap;
    let left = host.spot(tap).map_err(Stopped::Host)?;
    held(host, this)?.left = left;
    Ok(())
}
