//! 絵のファイルの中の絵 (IWICBitmapFrameDecode)。
//!
//! 全て Windows 実機 (guest/wicframe.golden・guest/wicrooms.golden・guest/wicdecoder.golden・guest/wicpng.golden・guest/wicjpeg.golden) で測った。
//! - 画素は写すたびに読む。BMP は写す行だけ、PNG は初めと上の行へ戻るときに画素の全て、GIF と JPEG は上の行へ戻るときに初めから読み直し、
//!   流れの位置と最後のエラーに見える ([`caught_up`])。
//! - 縦に粗い部品を持つ JPEG は、行を飛ばして写すと前の行が見えることがある ([`Progress::seen`]、guest/wicskip.golden)。
//! - 読み直す所の流れの中身が、作ったときと違えば止まる。
//! - 4096 バイトを超える GIF と JPEG の途中までの写しは、どこまで読んだかを測っていないので、流れの位置を読み手だけが知る所にする。

use std::rc::Rc;

use sake_image::{Close, Container, Picture, Reading, Reads, Rect, Shrink};

use super::Windowscodecs;
use super::cases::WindowscodecsCase;
use super::decoder::{Decoding, faulted};
use super::flow;
use super::needs;
use super::objects::{Face, Facts, Halt, Object, add_ref, given, object, object_mut, query_interface, release, settled, write};
use super::reader;
use super::rules::Refusal;
use super::source::{self, Rows, copy_palette, copy_pixels, get_pixel_format, get_resolution, get_size};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, Dll, api, unsupported};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::com::{Interface, Slot};
use crate::win::ole32::flow::Spot;
use crate::win::state;

/// IWICBitmapFrameDecode。並びは wincodec.h の宣言の順。
pub static IWICBITMAPFRAMEDECODE: Interface = Interface {
    module: Dll::Windowscodecs,
    name: "IWICBitmapFrameDecode",
    slots: &[
        Slot::Api(api!(Windowscodecs, "IWICUnknown::QueryInterface", query_interface)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::AddRef", add_ref)),
        Slot::Api(api!(Windowscodecs, "IWICUnknown::Release", release)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetSize", get_size)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetPixelFormat", get_pixel_format)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::GetResolution", get_resolution)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPalette", copy_palette)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapSource::CopyPixels", copy_pixels)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameDecode::GetMetadataQueryReader", get_picture_metadata)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameDecode::GetColorContexts", get_picture_contexts)),
        Slot::Api(api!(Windowscodecs, "IWICBitmapFrameDecode::GetThumbnail", get_picture_thumbnail)),
    ],
};

/// GIF と JPEG を一度に読むバイト数。
const BLOCK: usize = 4096;

/// 絵のどこまでを写したか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Progress {
    /// 縮めて読んだ割合。
    shrink: Shrink,
    /// 読んでいる所。
    reading: Reading,
}

impl Progress {
    /// ここから、`reads` の絵の矩形 `rect` の行を上から順に写すとき、見える行と、写し終えた所。
    ///
    /// # 契約
    /// - 後: 見える行は、前の組の残る所の他は求めた行 @test(sake::guests wicskip::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 矩形はどの値でも (行を数えるだけ)
    #[flux_rs::spec(fn(Self, Reads, Rect) -> (Vec<u32>, Self))]
    fn seen(self, reads: Reads, rect: Rect) -> (Vec<u32>, Progress) {
        let groups = match reads {
            Reads::Blocks { groups } => groups,
            Reads::Lines { .. } | Reads::Once | Reads::Ahead { .. } => None,
        };
        let mut reading = self.reading;
        let mut rows = Vec::new();
        for y in rect.y..rect.y.saturating_add(rect.size.height) {
            let (row, next) = match groups {
                Some(groups) => groups.read(reading, y),
                None => (y, Reading::after(y)),
            };
            rows.push(row);
            reading = next;
        }
        (rows, Progress { reading, ..self })
    }
}

/// 写しの前の、読み手の居る所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    /// 初めての写し。
    First,
    /// 前の続きか、より下の行。
    On,
    /// 前に写した行へ戻るか、割合を変える。
    Back,
}

/// 前に `progress` まで写した絵の、`shrink` の割合の `first` 行目からの写し。
///
/// # 契約
/// - 後: 写し終えた行へ戻るか割合が違えば `Back`、他は `On`。初めてなら `First` @kani(wic_copies_go_on_or_back)
///
/// 篩型で絞らない: 行はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Option<Progress>, Shrink, u32) -> Turn)]
fn turn_of(progress: Option<Progress>, shrink: Shrink, first: u32) -> Turn {
    let Some(progress) = progress else { return Turn::First };
    if progress.shrink != shrink || first < progress.reading.next() { Turn::Back } else { Turn::On }
}

/// デコーダーの `number` 番目の絵。
///
/// # 契約
/// - 拒む: 無い番目は `None`
/// - 後: その絵 @test(sake::guests wicframe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番目はどの値でも (拒む)
#[flux_rs::spec(fn(&Decoding, u32) -> Option<&Picture>)]
pub(super) fn picture(decoding: &Decoding, number: u32) -> Option<&Picture> {
    decoding.file.pictures.get(usize::try_from(number).ok()?)
}

/// `this` の絵のデコーダーと番目。
///
/// # 契約
/// - 拒む: 絵のポインタでなければ `NotWicObject` で止まる
/// - 後: デコーダーの状態と絵の番目 @test(sake::guests wicframe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&Ctx<Windowscodecs>, &str, u32) -> Result<(&Decoding, u32), End>)]
pub(super) fn framed<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<(&'c Decoding, u32), End> {
    match (ctx.dll().objects.face_at(this), object(ctx, api, this)?) {
        (Some(Face::Frame(number)), Object::Decoder(decoding)) => Ok((decoding, number)),
        _ => Err(unsupported(api, WindowscodecsCase::NotWicObject)),
    }
}

/// `this` の絵。
///
/// # 契約
/// - 拒む: 絵のポインタでなければ `NotWicObject` で止まる
/// - 後: 絵 @test(sake::guests wicframe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&Ctx<Windowscodecs>, &str, u32) -> Result<&Picture, End>)]
pub(super) fn shot<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c Picture, End> {
    let (decoding, number) = framed(ctx, api, this)?;
    picture(decoding, number).ok_or(state("デコーダーの絵"))
}

/// 番地 `this` が JPEG の絵か。
///
/// # 契約
/// - 後: JPEG のデコーダーの絵なら真 @test(sake::guests wicframe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Windowscodecs>, u32) -> bool)]
pub(super) fn is_jpeg(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> bool {
    matches!(ctx.dll().objects.kind_ref(this), Some(Object::Decoder(decoding)) if decoding.file.container == Container::Jpeg)
}

/// 番地 `this` が、絵を縮めながら読む物 (IWICBitmapSourceTransform) に答える絵か。
///
/// # 契約
/// - 後: JPEG と PNG の絵なら真。縮めるのは JPEG だけで、PNG は元の大きさだけを渡す @test(sake::guests wicweave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Windowscodecs>, u32) -> bool)]
pub(super) fn transforms(ctx: &Ctx<'_, '_, Windowscodecs>, this: u32) -> bool {
    matches!(ctx.dll().objects.kind_ref(this), Some(Object::Decoder(decoding)) if matches!(decoding.file.container, Container::Jpeg | Container::Png))
}

/// 絵の大きさ・形式・解像度。
///
/// # 契約
/// - 後: 解像度は double の小さい桁の語から @test(sake::guests wicframe::the_default_host_matches_windows)
///
/// 篩型で絞らない: 絵はどれでも (写すだけ)
#[flux_rs::spec(fn(&Picture) -> Facts)]
pub(super) fn facts_of(picture: &Picture) -> Facts {
    let [across, down] = picture.resolution.map(f64::to_le_bytes);
    let ([a, b, c, d, e, f, g, h], [i, j, k, l, m, n, o, p]) = (across, down);
    let resolution = [u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]), u32::from_le_bytes([i, j, k, l]), u32::from_le_bytes([m, n, o, p])];
    Facts { size: picture.size, format: picture.format, resolution }
}

/// 絵の矩形の画素を読む。流れの位置と最後のエラーは Windows の読み手と同じに変わる。
///
/// # 契約
/// - 前: `rect` は `shrink` に縮めた絵に収まる空でない矩形。縮めるのは JPEG だけ @caller
/// - 拒む: 画素の壊れたファイルは [`faulted`]。流れの中身が変わっていれば `ChangedFile` で止まる
/// - 後: 詰めた行の画素 @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake::guests wicpng::the_default_host_matches_windows) @test(sake::guests wicshrink::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを読んだ後で断る
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Rect, Shrink) -> Result<Rows, Halt>)]
pub(super) fn rows(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, rect: Rect, shrink: Shrink) -> Result<Rows, Halt> {
    let small = if shrink == Shrink::Whole { None } else { Some(shrunk(ctx, api, this, shrink)?) };
    let whole = shot(ctx, api, this)?;
    let shown = small.as_deref().unwrap_or(whole);
    let (reads, below) = (shown.reads, rect.y.saturating_add(rect.size.height) == shown.size.height);
    let seen = caught_up(ctx, api, this, (rect, shrink), (reads, below))?;
    drawn(match &small {
        Some(small) => small,
        None => shot(ctx, api, this)?,
    }, rect, &seen)
}

/// 縮めて読んだ JPEG の絵。
///
/// # 契約
/// - 拒む: 絵のポインタでなければ `NotWicObject` で止まる
/// - 後: `shrink` に縮めた絵。初めて使う割合なら読んで覚える @test(sake::guests wicshrink::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Shrink) -> Result<std::rc::Rc<Picture>, Halt>)]
fn shrunk(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, shrink: Shrink) -> Result<Rc<Picture>, Halt> {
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
///
/// 篩型で絞らない: 絵はどれでも (写すだけ)
#[flux_rs::spec(fn(&Picture, Rect, &[u32]) -> Result<Rows, Halt>)]
fn drawn(shot: &Picture, rect: Rect, seen: &[u32]) -> Result<Rows, Halt> {
    let format = shot.format;
    let held = shot.pixels.as_ref().map_err(|fault| faulted(*fault))?;
    let row = source::row_len(format, rect.size.width)?;
    let mut bytes = Vec::new();
    for &y in seen {
        let start = bytes.len();
        bytes.resize(start.saturating_add(row), 0);
        bytes.get_mut(start..).and_then(|target| sake_image::copy_row(format, held.row(y), rect.x, rect.size.width, target)).ok_or(state("絵の行"))?;
    }
    Ok(Rows { bytes, whole: u64::from(rect.x).wrapping_mul(u64::from(format.bits())) % 8 == 0 })
}

/// 絵の矩形を写す前に、Windows の読み手が流れを読むところを読む。
///
/// # 契約
/// - 拒む: 読んだ中身が作ったときと違うか、続きを読むのに流れの位置が動いていれば `ChangedFile`、途中から始まる JPEG の戻りは `EmbeddedJpeg` で止まる
/// - 後: 見える行の番目。流れの位置と最後のエラーは Windows と同じ。測っていない位置は読み手だけが知る所にする @test(sake::guests wicframe::the_default_host_matches_windows) @test(sake::guests wicrooms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, (Rect, Shrink), (Reads, bool)) -> Result<Vec<u32>, Halt>)]
fn caught_up(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, (rect, shrink): (Rect, Shrink), (reads, all): (Reads, bool)) -> Result<Vec<u32>, Halt> {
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
            for y in rect.y..rect.y.saturating_add(rect.size.height) {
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
    let (seen, progress) = before.unwrap_or(Progress { shrink, reading: Reading::default() }).seen(reads, rect);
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
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<&mut Decoding, End>)]
pub(super) fn settle<'c>(ctx: &'c mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c mut Decoding, End> {
    if let Object::Decoder(decoding) = object_mut(ctx, api, this)? { Ok(decoding) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// GIF を読み進めた所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scanned {
    /// 番目 (1 から) の絵の見出しまで。
    Upto(usize),
    /// 無い絵を探して終わりまで。次に探すか数えるときは、終わりの絵の後から読み直す。
    Missed,
    /// 終わりまで。もう読まない。
    Whole,
}

/// GIF の `upto` 番目 (1 から) の絵の見出しまで、絵の数より多ければ終わりまで、流れを読み進める。`counts` は絵の数を数えるためか。
///
/// # 契約
/// - 拒む: 数えるためでなく無い絵を探したときは [`beyond`]。流れの位置か中身が、前に読んだときと違えば `ChangedFile` で止まる
/// - 後: 前に読んだ所より先のときだけ流れが進む。無い絵を探した後は一度だけ、印の無いファイルでは毎回、終わりの絵の後から読み直す @test(sake::guests wicreach::the_default_host_matches_windows) @test(sake::guests wicrecount::the_default_host_matches_windows) @test(sake::guests wicphantom::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを読んだ後で断る
///
/// 篩型で絞らない: 番目はどの値でも (終わりに収める)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, usize, bool) -> Result<(), Halt>)]
pub(super) fn scanned(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, upto: usize, counts: bool) -> Result<(), Halt> {
    let decoding = settle(ctx, api, this)?;
    if decoding.file.container != Container::Gif {
        return Ok(());
    }
    let (tap, reader, before, scan) = (decoding.tap, decoding.reader, decoding.scanned, &decoding.file.scan);
    let place = |at: usize| at.checked_sub(1).and_then(|at| scan.shots.get(at)).copied();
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
    let Some(end) = end else {
        decoding.scanned = Scanned::Whole;
        flow::cast_off(ctx, api, tap, reader)?;
        return if counts { Ok(()) } else { Err(unsupported(api, WindowscodecsCase::UnmeasuredFile).into()) };
    };
    let passed = matches!(before, Scanned::Upto(at) if at < count);
    let from = if let Scanned::Upto(at) = before { place(at) } else { None };
    decoding.scanned = if end.close == Close::Cut { Scanned::Missed } else { next };
    match before {
        Scanned::Upto(_) => went_to(ctx, api, this, from.zip(Some(end.first)))?,
        Scanned::Missed | Scanned::Whole => {
            again(ctx, api, this, end.back, end.again)?;
            let left = flow::spot(ctx, api, tap)?;
            settle(ctx, api, this)?.left = left;
        }
    }
    if counts { Ok(()) } else { Err(beyond(api, end.close, passed)) }
}

/// 数える前の GIF で、無い絵を探した答え。`passed` は、探す途中でまだ読んでいない絵を通ったか。
///
/// # 契約
/// - 後: ファイルの終わりは STREAMREAD。絵を通らなければ FRAMEMISSING、通れば印でないバイトは BADIMAGE で、終わりの印は (Windows が中身の無い絵を返す) `EmptyFrame` で止まる @test(sake::guests wicphantom::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列挙の値だけ
#[flux_rs::spec(fn(&str, Close, bool) -> Halt)]
fn beyond(api: &'static str, close: Close, passed: bool) -> Halt {
    match (close, passed) {
        (Close::Cut, _) => Refusal::StreamRead.into(),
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを読んだ後で止まる
///
/// 篩型で絞らない: 位置はどの値でも (ファイルに収める)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, Option<(u64, u64)>) -> Result<(), Halt>)]
fn went_to(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, range: Option<(u64, u64)>) -> Result<(), Halt> {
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

/// `this` のデコーダーの状態。`this` はデコーダーか、その絵のポインタ。
///
/// # 契約
/// - 拒む: デコーダーの物でなければ `NotWicObject` で止まる
/// - 後: デコーダーの状態を貸す @test(sake::guests wicreach::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&Ctx<Windowscodecs>, &str, u32) -> Result<&Decoding, End>)]
fn held<'c>(ctx: &'c Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<&'c Decoding, End> {
    if let Object::Decoder(decoding) = object(ctx, api, this)? { Ok(decoding) } else { Err(unsupported(api, WindowscodecsCase::NotWicObject)) }
}

/// ファイルの `start` から `end` までを流れから読み直す。
///
/// # 契約
/// - 拒む: 作ったときの中身と違えば `ChangedFile` で止まる
/// - 後: 流れの位置は `end` かファイルの終わり。読むと最後のエラーを変える流れなら変わる @test(sake::guests wicframe::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを読んだ後で止まる
///
/// 篩型で絞らない: 範囲はどの値でも (ファイルに収める)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u64, u64) -> Result<(), Halt>)]
pub(super) fn again(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, start: u64, end: u64) -> Result<(), Halt> {
    let decoding = held(ctx, api, this)?;
    let (tap, base, data) = (decoding.tap, decoding.base, Rc::clone(&decoding.data));
    let within = |at: u64| usize::try_from(at).unwrap_or(usize::MAX).min(data.len());
    let known = data.get(within(start)..within(end)).unwrap_or(&[]);
    flow::placed_at(ctx, api, tap, base.saturating_add(start))?;
    let bytes = flow::pull(ctx, api, tap, u32::try_from(known.len()).unwrap_or(u32::MAX))?;
    if bytes == known { Ok(()) } else { Err(unsupported(api, WindowscodecsCase::ChangedFile).into()) }
}

/// 流れの位置を、このデコーダーだけが知る所にする。
///
/// # 契約
/// - 拒む: 流れが表に無ければ `End`
/// - 後: 位置は `reader` の読み終えた所 @test(sake::guests wicjpeg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, u32) -> Result<(), Halt>)]
fn adrift(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, reader: u32) -> Result<(), Halt> {
    let tap = framed(ctx, api, this)?.0.tap;
    flow::cast_off(ctx, api, tap, reader)
}

/// 流れの位置が、前に読み終えた所のままであること。
///
/// # 契約
/// - 拒む: 動いていれば `ChangedFile` で止まる
/// - 後: 流れは読み終えた所に居る @test(sake::guests wicjpeg::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&Ctx<Windowscodecs>, &str, u32) -> Result<(), Halt>)]
fn unmoved(ctx: &Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<(), Halt> {
    let decoding = held(ctx, api, this)?;
    let spot: Spot<u64> = flow::spot(ctx, api, decoding.tap)?;
    if spot == decoding.left { Ok(()) } else { Err(unsupported(api, WindowscodecsCase::ChangedFile).into()) }
}

/// 続きの塊を読んだか分からない写し: 読めば変わる最後のエラーが、変わっても同じであること。
///
/// # 契約
/// - 拒む: 読むと最後のエラーを変える流れで、最後のエラーが 0 でなければ `ReadCount` で止まる
/// - 後: 読んでも読まなくても最後のエラーは同じ @test(sake::guests wicjpeg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32) -> Result<(), Halt>)]
fn perhaps(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32) -> Result<(), Halt> {
    let tap = framed(ctx, api, this)?.0.tap;
    if flow::resets_error(ctx, api, tap)? && needs::last_error(ctx)? != 0 { Err(unsupported(api, WindowscodecsCase::ReadCount).into()) } else { Ok(()) }
}

/// 前の続きを、どこまで読んだか分からないまま写した。絵の終わりまで写したなら、ファイルの中身を確かめる。
///
/// # 契約
/// - 拒む: 流れが動いているか中身が変わっていれば `ChangedFile`、最後のエラーが決まらなければ `ReadCount` で止まる
/// - 後: 位置は読み手だけが知る所 @test(sake::guests wicjpeg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 流れを読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, &str, u32, bool) -> Result<(), Halt>)]
fn went_on(ctx: &mut Ctx<'_, '_, Windowscodecs>, api: &'static str, this: u32, all: bool) -> Result<(), Halt> {
    unmoved(ctx, api, this)?;
    perhaps(ctx, api, this)?;
    if all {
        again(ctx, api, this, 0, u64::MAX)?;
    }
    let reader = framed(ctx, api, this)?.0.reader;
    adrift(ctx, api, this, reader)
}

/// IWICBitmapFrameDecode::GetMetadataQueryReader。
///
/// # 契約
/// - 拒む: 絵でない物なら `End`。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG、BMP は UNSUPPORTEDOPERATION @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (u32, Va)) -> Result<Reply, End>)]
fn get_picture_metadata(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapFrameDecode::GetMetadataQueryReader";
    let (decoding, number) = framed(ctx, API, this)?;
    let container = decoding.file.container;
    settled(given(out).and_then(|()| match container {
        Container::Bmp => Err(Refusal::UnsupportedOperation.into()),
        Container::Gif | Container::Jpeg | Container::Png => reader::from_picture(ctx, API, this, Some(number), out),
    }))
}

/// IWICBitmapFrameDecode::GetColorContexts。
///
/// # 契約
/// - 拒む: 絵でない物と、色のプロファイルを持つ絵なら `End`。書けなければ access violation
/// - 後: BMP と GIF は引数を見ずに UNSUPPORTEDOPERATION。PNG と JPEG は数の出力先の NULL が E_INVALIDARG で、他は 0 を書いて S_OK (渡した物は触らない)。JPEG は初めて答えるときに最後のエラーを 0 にする @test(sake::guests wicdecoder::the_default_host_matches_windows) @test(sake::guests wicjpeg::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (u32, u32, Va, Va)) -> Result<Reply, End>)]
fn get_picture_contexts(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, _, _, count): (u32, u32, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapFrameDecode::GetColorContexts";
    let decoding = framed(ctx, API, this)?.0;
    let (container, profile, profiled) = (decoding.file.container, decoding.file.extras.profile, decoding.profiled);
    if matches!(container, Container::Bmp | Container::Gif) {
        return Ok(Reply::Return(Refusal::UnsupportedOperation.code()));
    }
    settled(given(count).and_then(|()| {
        if profile {
            return Err(unsupported(API, WindowscodecsCase::ColorProfile).into());
        }
        if container == Container::Jpeg && !profiled {
            settle(ctx, API, this)?.profiled = true;
            ctx.set_last_error(WinError::SUCCESS)?;
        }
        write(ctx, count, &[0; 4])
    }))
}

/// IWICBitmapFrameDecode::GetThumbnail。
///
/// # 契約
/// - 拒む: 絵でない物と、小さい絵を持つ絵なら `End`。書けなければ access violation
/// - 後: CODECNOTHUMBNAIL。JPEG だけは出力先の NULL を E_INVALIDARG で断り、NULL を書く @test(sake::guests wicdecoder::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, (u32, Va)) -> Result<Reply, End>)]
fn get_picture_thumbnail(ctx: &mut Ctx<'_, '_, Windowscodecs>, (this, out): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "IWICBitmapFrameDecode::GetThumbnail";
    let file = Rc::clone(&framed(ctx, API, this)?.0.file);
    if file.container != Container::Jpeg {
        return Ok(Reply::Return(Refusal::NoThumbnail.code()));
    }
    settled(given(out).and_then(|()| {
        if file.extras.thumbnail {
            return Err(unsupported(API, WindowscodecsCase::FileThumbnail).into());
        }
        write(ctx, out, &[0; 4])?;
        Err(Refusal::NoThumbnail.into())
    }))
}

#[cfg(kani)]
mod proofs;
