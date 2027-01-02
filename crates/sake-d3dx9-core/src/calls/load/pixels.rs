//! 読む元の画素を面の形式に直して書く。

use sake_core::end::Broken;
use sake_geom::{Rect, Size};
use sake_num::host_len;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::surface::{Locked, Target};
use super::{Job, Math, Rows, Source};
use crate::address::{Rows as Span, Stride, extent, signed_extent};
use crate::bitmap::{self, Bitmap, Part, Unread};
use crate::calls::outside::{INVALIDCALL, INVALIDDATA};
use crate::calls::refused;
use crate::cases::D3dx9Case;
use crate::dxt::{self, Codec};
use crate::image::{self, Info};
use crate::load::{self as rules, Colors, Filter, Format, Image, Refused};
use crate::texture::FORMATS;

/// E_FAIL。知らない形式の画素。
const E_FAIL: u32 = 0x8000_4005;

/// 直した画素か、書かずに終える呼び出しの答え。
type Made = Result<Vec<u8>, u32>;

/// 直す先の形式と大きさとフィルタと色抜き。
#[derive(Clone, Copy)]
struct Into {
    format: u32,
    size: Size<u32>,
    filter: Filter,
    key: u32,
}

/// RECT の語の並び (左・上・右・下) の矩形。
const fn sides([left, top, right, bottom]: [u32; 4]) -> Rect<u32> {
    Rect { left, top, right, bottom }
}

const fn short() -> Halt {
    Halt::Broken(Broken::State("読む画素が足りない"))
}

fn control(state: &Math<'_>) -> Result<u16, Halt> {
    state.cpu.as_deref().map(|cpu| cpu.fpu.control()).ok_or(Halt::Broken(Broken::State("呼んだスレッドの状態が無い")))
}

/// `bytes` の画像。読めなければ呼び出しの答え。
///
/// # 契約
/// - 拒む: 測っていない画像は `UnmeasuredImage`
/// - 後: 画像の情報と画素、読めない画像は D3DXERR_INVALIDDATA @test(tests::a_picture_is_checked_before_the_surface)
pub(super) fn loaded(bytes: &[u8]) -> Result<Result<(Info, Bitmap), u32>, Halt> {
    let Some(info) = image::info(bytes) else { return Ok(Err(INVALIDDATA)) };
    match bitmap::decode_level(bytes, info, 0) {
        Ok(picture) => Ok(Ok((bitmap::loaded_info(info, &picture), picture))),
        Err(Unread::Broken) => Ok(Err(INVALIDDATA)),
        Err(Unread::Unmeasured) => Err(refused(D3dx9Case::UnmeasuredImage)),
    }
}

/// ロックした面に画素を直して書く。答えは D3D_OK か、フィルタや形式を拒んだ値。
///
/// # 契約
/// - 拒む: 読めない画素と書けない面は access violation、測っていない形式とフィルタは止める
/// - 後: 書いて D3D_OK か、書かずに拒んだ値 @test(tests::the_surface_is_locked_written_and_released)
pub(super) fn store(state: &mut Math<'_>, job: &Job, target: Target, locked: Locked) -> Result<u32, Halt> {
    let filter = match Filter::read(job.request.filter) {
        Ok(filter) => filter,
        Err(Refused::Invalid) => return Ok(INVALIDCALL),
        Err(Refused::Unmeasured) => return Err(refused(D3dx9Case::UnmeasuredFilter)),
    };
    let into = Into { format: target.format, size: extent(sides(target.rect)), filter, key: job.request.key };
    let from = job.request.from;
    if let (Source::Surface(rows), Some(codec)) = (&job.source, Codec::from_code(target.format)) {
        store_blocks(state, *rows, from, (codec, into, target.rect), locked)?;
        return Ok(0);
    }
    let made = match &job.source {
        Source::Memory(rows) => from_rows(state, *rows, from, into)?,
        Source::Surface(rows) => match Codec::from_code(rows.format) {
            Some(codec) if FORMATS.contains(&into.format) => Ok(from_blocks(state, *rows, codec, from, into)?),
            Some(_) | None => from_rows(state, *rows, from, into)?,
        },
        Source::Picture { at, size } => {
            let bytes = state.guest.read_vec(*at, host_len(*size))?;
            from_picture(state, &bytes, from, into)?
        }
        Source::File(bytes) => from_picture(state, bytes, from, into)?,
    };
    let made = match made {
        Ok(made) => made,
        Err(answer) => return Ok(answer),
    };
    let format = Format::from_code(into.format).ok_or(refused(D3dx9Case::UnmeasuredSurfaceFormat))?;
    // LockRect に矩形を渡したので、番地は矩形の左上を指す。
    write_rows(&mut state.guest, &made, host_len(format.row_bytes(into.size.width)), locked)?;
    Ok(0)
}

/// ゲストのメモリの行の画素を直す。
fn from_rows(state: &mut Math<'_>, rows: Rows, from: [u32; 4], into: Into) -> Result<Made, Halt> {
    if !FORMATS.contains(&rows.format) || !FORMATS.contains(&into.format) {
        return Ok(Err(E_FAIL));
    }
    let (Some(source), Some(format)) = (Format::from_code(rows.format), Format::from_code(into.format)) else {
        return Err(refused(D3dx9Case::UnmeasuredSurfaceFormat));
    };
    let [left, top, ..] = from;
    let Some(Size { width, height }) = signed_extent(sides(from)) else {
        return Err(refused(D3dx9Case::UnmeasuredRect));
    };
    let bytes = if width == 0 || height == 0 {
        Vec::new()
    } else {
        let row = Stride { base: rows.at.get(), step: rows.pitch }.at(top);
        let start = Stride { base: row, step: source.bytes() }.at(left);
        let length = Span { pitch: rows.pitch, line: source.row_bytes(width), height }.length().ok_or(refused(D3dx9Case::UnmeasuredRect))?;
        state.guest.read_vec(Va::new(start), host_len(length))?
    };
    let image = Image { format: source, width, height, pitch: rows.pitch, bytes: &bytes };
    Ok(Ok(rules::load(image, format, into.size, into.filter, into.key).ok_or(short())?))
}

/// ロックした面の `count` 行 (一行 `line` バイト) の、詰めたバイト。
fn lines(guest: &mut Guest<'_>, rows: Rows, count: u32, line: u32) -> Result<Vec<u8>, Halt> {
    let mut bytes = Vec::new();
    for row in 0..count {
        let at = Stride { base: rows.at.get(), step: rows.pitch }.at(row);
        bytes.extend_from_slice(&guest.read_vec(Va::new(at), host_len(line))?);
    }
    Ok(bytes)
}

/// ロックした塊の面の画素を直す。
fn from_blocks(state: &mut Math<'_>, rows: Rows, codec: Codec, from: [u32; 4], into: Into) -> Result<Vec<u8>, Halt> {
    let format = Format::from_code(into.format).ok_or(refused(D3dx9Case::UnmeasuredSurfaceFormat))?;
    let [_, _, width, height] = from;
    let within = Size { width, height };
    let bytes = lines(&mut state.guest, rows, Codec::rows(height), codec.row_bytes(width))?;
    let colors = dxt::decode(codec, &bytes, within, control(state)?).ok_or(short())?;
    rules::load_colors(Colors { size: within, colors: &colors }, format, into.size, into.filter, into.key).ok_or(short())
}

/// 画像の矩形の画素を直す。
fn from_picture(state: &Math<'_>, bytes: &[u8], from: [u32; 4], into: Into) -> Result<Made, Halt> {
    if !FORMATS.contains(&into.format) {
        return Ok(Err(E_FAIL));
    }
    let format = Format::from_code(into.format).ok_or(refused(D3dx9Case::UnmeasuredSurfaceFormat))?;
    let (info, picture) = match loaded(bytes)? {
        Ok(found) => found,
        Err(answer) => return Ok(Err(answer)),
    };
    let part = Part { from: sides(from), width: info.width };
    let made = if let Some(codec) = picture.blocks {
        let whole = Size { width: info.width, height: info.height };
        let colors = dxt::decode(codec, &picture.bytes, whole, control(state)?).ok_or(short())?;
        let colors = part.cut(&colors, 1).ok_or(short())?;
        rules::load_colors(Colors { size: part.size(), colors: &colors }, format, into.size, into.filter, into.key)
    } else {
        let step = host_len(picture.format.bytes());
        let cut = part.cut(&picture.bytes, step).ok_or(short())?;
        let within = part.size();
        let image = Image { format: picture.format, width: within.width, height: within.height, pitch: picture.format.row_bytes(within.width), bytes: &cut };
        rules::load(image, format, into.size, into.filter, into.key)
    };
    Ok(Ok(made.ok_or(short())?))
}

/// 塊の形式の書く面に、大きさを変えずに書く。
fn store_blocks(state: &mut Math<'_>, rows: Rows, from: [u32; 4], (codec, into, rect): (Codec, Into, [u32; 4]), locked: Locked) -> Result<(), Halt> {
    let [_, _, width, height] = from;
    let Rect { left, top, .. } = sides(rect);
    if (width, height) != (into.size.width, into.size.height) || into.key != 0 || left != 0 || top != 0 {
        return Err(refused(D3dx9Case::UnmeasuredBlockLoad));
    }
    let source = Codec::from_code(rows.format);
    let (format, bytes) = if let Some(source) = source {
        (Format::A8R8G8B8, lines(&mut state.guest, rows, Codec::rows(height), source.row_bytes(width))?)
    } else {
        let format = Format::from_code(rows.format).ok_or(refused(D3dx9Case::UnmeasuredSurfaceFormat))?;
        (format, lines(&mut state.guest, rows, height, format.row_bytes(width))?)
    };
    let made = blocks_made(control(state)?, (codec, into.filter.dither), into.size, (source, format, &bytes))?;
    write_rows(&mut state.guest, &made, host_len(codec.row_bytes(into.size.width)), locked)
}

/// `size` の段の画素 (塊の形式 `source` の塊か、`format` の画素) を、塊の形式 `codec` の中身にする。
///
/// # 契約
/// - 拒む: A8R8G8B8 でない塊でない画素と、作れない大きさは `UnmeasuredBlockLoad`
/// - 後: 写せる塊はそのまま、他は展開して詰め直す @test(tests::blocks_of_the_same_form_are_copied)
pub fn blocks_made(control: u16, (codec, dither): (Codec, bool), size: Size<u32>, (source, format, bytes): (Option<Codec>, Format, &[u8])) -> Result<Vec<u8>, Halt> {
    if dxt::copied(source, codec, size) {
        return Ok(bytes.to_vec());
    }
    let colors = match source {
        Some(source) => dxt::decode(source, bytes, size, control),
        None if format == Format::A8R8G8B8 => bytes.as_chunks::<4>().0.iter().map(|pixel| Some(format.decode(pixel))).collect(),
        None => return Err(refused(D3dx9Case::UnmeasuredBlockLoad)),
    };
    let colors = colors.ok_or(short())?;
    dxt::encode(codec, &colors, size, dither, control).ok_or(refused(D3dx9Case::UnmeasuredBlockLoad))
}

/// `made` の行 (一行 `line` バイト) を、行の間が `pitch` の番地 `bits` から書く。
///
/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 行の頭が `pitch` ずつ離れる。一行が 0 バイトなら何も書かない @test(tests::rows_are_written_a_pitch_apart)
pub fn write_rows(guest: &mut Guest<'_>, made: &[u8], line: usize, Locked { pitch, bits }: Locked) -> Result<(), Halt> {
    if line == 0 {
        return Ok(());
    }
    for (row, pixels) in (0u32..).zip(made.chunks_exact(line)) {
        let at = Stride { base: bits, step: pitch }.at(row);
        guest.write(Va::new(at), pixels)?;
    }
    Ok(())
}
