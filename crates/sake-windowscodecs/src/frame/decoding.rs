//! 絵の行を要る所まで復号する。

use super::*;

/// 縮めて読んだ JPEG の絵。
///
/// # 契約
/// - 拒む: 絵のポインタでなければ `NotWicObject` で止まる
/// - 後: `shrink` に縮めた絵。初めて使う割合なら読んで覚える @test(sake::guests wicshrink::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Shrink) -> Result<std::rc::Rc<Picture>, Halt>)]
pub(super) fn shrunk(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, shrink: Shrink) -> Result<Rc<Picture>, Halt> {
    let decoding = framed(ctx, api, this)?.0;
    if let Some((_, shot)) = decoding.shrunk.iter().find(|(at, _)| *at == shrink) {
        return Ok(Rc::clone(shot));
    }
    let shot = Rc::new(sake_image::shrunk(&decoding.data, shrink).map_err(|_| state("一度読めた JPEG"))?);
    settle(ctx, api, this)?.shrunk.push((shrink, Rc::clone(&shot)));
    Ok(shot)
}

/// 絵の矩形の画素。行は `seen` の番目。
///
/// # 契約
/// - 前: `rect` は絵に収まる空でない矩形 @caller
/// - 拒む: 画素の壊れたファイルは [`faulted`]
/// - 後: 詰めた行の画素 @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake::guests wicpng::the_default_host_matches_windows)
pub(crate) fn drawn(shot: &Picture, rect: Rect, seen: &[u32]) -> Result<Rows, Halt> {
    let format = shot.format;
    let held = shot.pixels.as_ref().map_err(|fault| faulted(*fault))?;
    let row = source::row_len(format, rect.size.width)?;
    let mut bytes = Vec::new();
    for &y in seen {
        let start = bytes.len();
        bytes.extend(std::iter::repeat_n(0, row));
        bytes.get_mut(start..).and_then(|target| sake_image::copy_row(format, held.row(y), sake_image::Columns { x: rect.x, width: rect.size.width }, target)).ok_or(state("絵の行"))?;
    }
    Ok(Rows { bytes, whole: column(format, rect.x).aligned })
}

/// 絵の矩形を写す前に、Windows の読み手が流れを読むところを読む。
///
/// # 契約
/// - 拒む: 読んだ中身が作ったときと違うか、続きを読むのに流れの位置が動いていれば `ChangedFile`、途中から始まる JPEG の戻りは `EmbeddedJpeg` で止まる
/// - 後: 見える行の番目。流れの位置と最後のエラーは Windows と同じ。測っていない位置は読み手だけが知る所にする @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake::guests wicrooms::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, (Rect, Shrink), (Reads, bool)) -> Result<Vec<u32>, Halt>)]
pub(super) fn caught_up(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, (rect, shrink): (Rect, Shrink), (reads, all): (Reads, bool)) -> Result<Vec<u32>, Halt> {
    let (decoding, number) = framed(ctx, api, this)?;
    let before = decoding.copied.get(&number).copied();
    let (container, reader, turn) = (decoding.file.container, decoding.reader, turn_of(before, shrink, rect.y));
    let len = decoding.data.len();
    if container == Container::Png && !decoding.roomy {
        settle(ctx, api, this)?.roomy = true;
        if ctx.dll_mut().rooms.take() {
            ctx.set_last_error(WinError::SUCCESS)?;
        }
    }
    match reads {
        Reads::Lines { .. } => {
            for y in lines(rect) {
                let (start, end) = reads.line(y).ok_or(state("絵の行の場所"))?;
                again(ctx, api, this, start, end)?;
            }
        }
        Reads::Once => {
            if turn == Turn::First {
                again(ctx, api, this, 0, u64::MAX)?;
            }
        }
        Reads::Ahead { end } => match (turn, end) {
            (Turn::First | Turn::Back, Some(end)) => again(ctx, api, this, 0, end)?,
            (Turn::First | Turn::Back, None) => {
                again(ctx, api, this, 0, u64::MAX)?;
                adrift(ctx, api, this, reader)?;
            }
            (Turn::On, Some(_)) => {}
            (Turn::On, None) => went_on(ctx, api, this, all)?,
        },
        Reads::Blocks { .. } => {
            if container == Container::Jpeg && turn == Turn::Back && framed(ctx, api, this)?.0.base != 0 {
                return Err(unsupported(api, WindowscodecsCase::EmbeddedJpeg).into());
            }
            match turn {
                Turn::First | Turn::On if len <= BLOCK => {}
                // 全てを一度に写すなら、二つ目の塊から後を必ず読む。
                Turn::First if rect.y == 0 && all => {
                    unmoved(ctx, api, this)?;
                    again(ctx, api, this, 0, u64::MAX)?;
                    adrift(ctx, api, this, reader)?;
                }
                Turn::First | Turn::On => went_on(ctx, api, this, all)?,
                Turn::Back => {
                    again(ctx, api, this, 0, u64::MAX)?;
                    if len > BLOCK {
                        adrift(ctx, api, this, reader)?;
                    }
                }
            }
        }
    }
    let before = if turn == Turn::On { before } else { None };
    let (seen, progress) = before.absent(Absent::Unset, Progress { shrink, reading: Reading::default() }).seen(reads, rect);
    let left = flow::spot(ctx, api, framed(ctx, api, this)?.0.tap)?;
    let decoding = settle(ctx, api, this)?;
    decoding.left = left;
    decoding.copied.insert(number, progress);
    Ok(seen)
}

/// `this` の絵のデコーダーの状態を、書き換えられる形で借りる。
///
/// # 契約
/// - 拒む: デコーダーの物でなければ `NotWicObject` で止まる
/// - 後: デコーダーの状態を貸す @test(sake::guests wicframe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<&mut Decoding, End>)]
pub(crate) fn settle<'c>(ctx: &'c mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c mut Decoding, End> {
    if let Object::Decoder(decoding) = object_mut(ctx, api, this)? { Ok(decoding) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// GIF を読み進めた所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) enum Scanned {
    /// 番目 (1 から) の絵の見出しまで。
    #[save(1)]
    Upto(#[save(1)] usize),
    /// 無い絵を探して終わりまで。次に探すか数えるときは、終わりの絵の後から読み直す。
    #[save(2)]
    Missed,
    /// 終わりまで。もう読まない。
    #[save(3)]
    Whole,
}

/// GIF の `upto` 番目 (1 から) の絵の見出しまで、絵の数より多ければ終わりまで、流れを読み進める。`counts` は絵の数を数えるためか。
///
/// # 契約
/// - 拒む: 数えるためでなく無い絵を探したときは [`beyond`]。流れの位置か中身が、前に読んだときと違えば `ChangedFile` で止まる
/// - 後: 前に読んだ所より先のときだけ流れが進む。無い絵を探した後は一度だけ、印の無いファイルでは毎回、終わりの絵の後から読み直す @test(sake::guests wicreach::the_default_host_matches_windows) @test(sake::guests wicrecount::the_default_host_matches_windows) @test(sake::guests wicphantom::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを読んだ後で断る
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, usize, bool) -> Result<(), Halt>)]
pub(crate) fn scanned(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, upto: usize, counts: bool) -> Result<(), Halt> {
    let decoding = settle(ctx, api, this)?;
    let Some(scan) = &decoding.file.scan else { return Ok(()) };
    let (tap, before) = (decoding.tap, decoding.scanned);
    let place = |at: usize| at.checked_sub(1).and_then(|at| scan.shots.get(at)).map(|&at| len64(at));
    let (count, end) = (scan.shots.len(), scan.end);
    if upto <= count {
        let Scanned::Upto(at) = before else { return Ok(()) };
        if upto > at {
            let (from, to) = (place(at), place(upto));
            decoding.scanned = Scanned::Upto(upto);
            went_to(ctx, api, this, from.zip(to))?;
        }
        return Ok(());
    }
    let next = match before {
        Scanned::Whole => return if counts { Ok(()) } else { Err(Refusal::FrameMissing.into()) },
        Scanned::Upto(_) if !counts => Scanned::Missed,
        Scanned::Upto(_) | Scanned::Missed => Scanned::Whole,
    };
    let passed = matches!(before, Scanned::Upto(at) if at < count);
    let from = if let Scanned::Upto(at) = before { place(at) } else { None };
    decoding.scanned = if matches!(end.close, Close::Fault(_)) { Scanned::Missed } else { next };
    match before {
        Scanned::Upto(_) => went_to(ctx, api, this, from.zip(Some(len64(end.first))))?,
        Scanned::Missed | Scanned::Whole => {
            again(ctx, api, this, len64(end.back), len64(end.again))?;
            let left = flow::spot(ctx, api, tap)?;
            settle(ctx, api, this)?.left = left;
        }
    }
    if counts { Ok(()) } else { Err(beyond(api, end.close, passed)) }
}

/// 数える前の GIF で、無い絵を探した答え。`passed` は、探す途中でまだ読んでいない絵を通ったか。
///
/// # 契約
/// - 後: 読み進められない区画で終われば [`faulted`]。絵を通らなければ FRAMEMISSING、通れば印でないバイトは BADIMAGE で、終わりの印は (Windows が中身の無い絵を返す) `EmptyFrame` で止まる @test(sake::guests wicphantom::the_default_host_matches_windows)
pub(super) fn beyond(api: &'static str, close: Close, passed: bool) -> Halt {
    match (close, passed) {
        (Close::Fault(fault), _) => faulted(fault).into(),
        (Close::Trailer | Close::Broken, false) => Refusal::FrameMissing.into(),
        (Close::Broken, true) => Refusal::BadImage.into(),
        (Close::Trailer, true) => unsupported(api, WindowscodecsCase::EmptyFrame).into(),
    }
}

/// 流れを、前に読み終えた `from` から `to` まで読み進める。
///
/// # 契約
/// - 拒む: 流れの位置か中身が、前に読んだときと違えば `ChangedFile` で止まる
/// - 後: 二つの位置が同じなら何も読まない @test(sake::guests wicreach::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 流れを読んだ後で止まる
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Option<(u64, u64)>) -> Result<(), Halt>)]
pub(super) fn went_to(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, range: Option<(u64, u64)>) -> Result<(), Halt> {
    let (from, to) = range.ok_or(state("絵の見出しの位置"))?;
    if from == to {
        return Ok(());
    }
    unmoved(ctx, api, this)?;
    again(ctx, api, this, from, to)?;
    let left = flow::spot(ctx, api, held(ctx, api, this)?.tap)?;
    settle(ctx, api, this)?.left = left;
    Ok(())
}
