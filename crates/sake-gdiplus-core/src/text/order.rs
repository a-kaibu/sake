//! 呼び出しの引数を読んで、描く文章の条件にする。

use sake_gdiplus_rules::format::Generic;
use sake_gdiplus_rules::graphics::Graphics;
use sake_gdiplus_rules::numbering::utf16_bytes;
use sake_gdiplus_rules::page::Zoomed;
use sake_gdiplus_rules::status::Status;
use sake_num::host_len;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;
use sake_winapi::error::WinError;

use super::calls::State;
use super::*;
use sake_ordered::BTreeMap;

use crate::font::family::{Family, Given};
use crate::font::tables::use_cells;
use crate::objects::{held, rows};

/// 長さ `length` の文章 `text` を読む。
///
/// # 契約
/// - 拒む: 終わりの 0 が無ければ `OversizedText`、読めなければ access violation
/// - 後: -1 なら 0 の前まで、他は `length` 単位 @test(sake::guests gdipmeas::the_default_host_matches_windows)
pub(super) fn read_text(guest: &mut Guest<'_>, text: Va, length: i32) -> Result<Vec<u16>, Halt> {
    if length == TO_THE_END {
        return guest.wide_string(text, host_len(i32::MAX.cast_unsigned()))?.ok_or(Halt::Refused(GdiplusCase::OversizedText.into()));
    }
    let bytes = guest.read_vec(text, host_len(utf16_bytes(length)))?;
    Ok(bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect())
}

/// 場合 `case` で断る。
pub(super) fn refused(case: GdiplusCase) -> Halt {
    Halt::Refused(case.into())
}

/// 文章を置いた答えと、最後のエラーに入れる値。
pub(super) struct Set<T> {
    /// 置いた答え。空の文章は `None`。
    pub taken: Result<Option<T>, Status>,
    /// 最後のエラーに入れる値。
    pub error: Option<WinError>,
}

/// 族 `handle` の書体のファイルと面。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、面の無い族は `UnloadedFace`
/// - 後: ファイルから加えた族はそのファイルの面、機械の族はその名前の面 @test(sake::guests gdipstr::the_default_host_matches_windows)
pub(super) fn face_in<'a>(families: &'a BTreeMap<u32, Family>, files: &'a [FontFile], handle: u32) -> Result<(&'a FontFile, &'a Face), Halt> {
    let found = match families.get(&handle).ok_or_else(|| refused(GdiplusCase::UnknownObject))? {
        Family::Given(Given { font, index, .. }) => font.faces.get(*index).map(|face| (&**font, face)),
        Family::Machine(listed) => system_face(files, listed.names.first().map(|name| name.units).absent_default(Absent::Empty)),
    };
    found.ok_or_else(|| refused(GdiplusCase::UnloadedFace))
}

/// 機械の書体のうち、英語の名前が `name` のただ一つの面。
///
/// # 契約
/// - 後: 同じ名前の面が二つ以上なら `None` @test(sake::guests gdipstr::the_default_host_matches_windows)
fn system_face<'a>(files: &'a [FontFile], name: &[u16]) -> Option<(&'a FontFile, &'a Face)> {
    let mut only = None;
    for file in files {
        for face in &file.faces {
            if face.english == name && only.replace((file, face)).is_some() {
                return None;
            }
        }
    }
    only
}

/// 文章を置いた答えを `take` に渡す。空の文章では呼ばない。
///
/// # 契約
/// - 拒む: [`use_cells`] と [`face_in`] の拒むもの、測っていない文章と並べ方と、`take` の拒むものなら、その場合の `End`
/// - 後: 文章が空なら `None`。他は [`Text::summed`]、それが決めなければ [`Text::arranged`] の答えを渡した `take` の答え @test(sake::guests gdipsize::the_default_host_matches_windows) @test(sake::guests gdipmeas::the_default_host_matches_windows)。
///   起動してから初めて空でない文章を置くとき、[`Hint::system`] で滑らかさの既定の意味を決める @test(sake::guests gdipauto::the_default_host_matches_windows)
pub(super) fn set_text<T, F: FnOnce(&Text<'_>, Size, Setting) -> Result<T, GdiplusCase>>(state: &mut State<'_>, order: &Order, take: F) -> Result<Set<T>, Halt> {
    let Order { ref units, hint, font, ref format, dots, em, rect, .. } = *order;
    let (cells, error) = match use_cells(state.families, font.owner())? {
        Ok(used) => used,
        Err(status) => return Ok(Set { taken: Err(status), error: None }),
    };
    if units.is_empty() {
        return Ok(Set { taken: Ok(None), error });
    }
    let given = Hint::given(hint);
    let system = *state.system_hint.get_or_insert(Hint::system(given));
    if format.flags & TURNED != 0 {
        return Err(refused(GdiplusCase::TurnedText));
    }
    if format.digits.substitute == NATIONAL && !PLAIN_DIGITS.contains(&format.digits.language) && units.iter().any(|unit| (0x30..=0x39).contains(unit)) {
        return Err(refused(GdiplusCase::SubstitutedDigits));
    }
    let (file, face) = face_in(state.families, state.paint.gdi.system_fonts(), font.owner())?;
    let ruler = Ruler { size: em, cells, typographic: format.typographic };
    let place = Place { rect, align: format.align, line_align: format.line_align, clips: format.flags & NO_CLIP == 0 };
    let signs = signs(units, format.hotkey != 0);
    let text = Text { hint: given.absent(Absent::Unset, system), signs: &signs, font: (file, face), ruler, bold: font.emboldens(face), slanted: font.slants(face), marks: font.marks(face), format, place };
    let summed = if !order.laid && ruler.sums(dots) { text.summed().map_err(refused)? } else { None };
    let (size, setting) = if let Some((size, widths)) = summed {
        (size, Setting::Summed(widths))
    } else {
        if file.reshapes(face) {
            return Err(refused(GdiplusCase::ReshapingFace));
        }
        if !ruler.is_measurable() {
            return Err(refused(GdiplusCase::OversizedText));
        }
        let (size, laid) = text.arranged().map_err(refused)?;
        (size, Setting::Laid(laid))
    };
    take(&text, size, setting).map(|taken| Set { taken: Ok(Some(taken)), error }).map_err(refused)
}

/// ゲストの引数 (描く先, 文章, 長さ, フォント, 長方形, 並べ方) の、描く先と文章の頼み。
///
/// # 契約
/// - 拒む: [`held`] と [`rows`] と [`read_text`] の拒むもの
/// - 後: 描く先かフォントが NULL なら InvalidParameter、長さが -1 より小さければ OutOfMemory の答え。並べ方が NULL なら既定の並べ方 @test(sake::guests gdipmeas::the_default_host_matches_windows) @test(sake::guests gdipstr::the_default_host_matches_windows)
pub(super) fn order_of(state: &mut State<'_>, (graphics, text, length, font, rect, format): (u32, Va, i32, u32, Va, u32)) -> Result<Result<(Graphics, Order), Status>, Halt> {
    let Ok(graphics) = held(state.paint.image.graphics, graphics)? else { return Ok(Err(Status::InvalidParameter)) };
    let graphics = graphics.clone();
    let Ok(font) = held(state.fonts, font)? else { return Ok(Err(Status::InvalidParameter)) };
    let font = *font;
    let format = if format == 0 {
        Format::shared(Generic::Default)
    } else {
        match held(state.formats, format)? {
            Ok(format) => format.clone(),
            Err(status) => return Ok(Err(status)),
        }
    };
    if length < TO_THE_END {
        return Ok(Err(Status::OutOfMemory));
    }
    let rect = rows::<4>(&mut state.paint.image.guest, rect, 1)?.first().copied().absent(Absent::Empty, [0; 4]).map(Real::from_bits);
    let units = read_text(&mut state.paint.image.guest, text, length)?;
    // 縦横が同じ拡大の下の文章は、フォントと長方形を倍率だけ大きくした文章と同じ画素と寸法になる (guest/gdipzoomtext.golden)
    let Some((zoom, _)) = graphics.placing().uniform() else { return Err(refused(GdiplusCase::TransformedDrawing)) };
    if !graphics.converts(font.unit) {
        return Err(refused(GdiplusCase::ImageDpi));
    }
    let page = graphics.page.dots();
    let order = Order { units, hint: graphics.hint, font, format, dots: Zoomed { page, zoom }.dots(), em: font.sized(page), rect, laid: false };
    Ok(Ok((graphics, order)))
}
