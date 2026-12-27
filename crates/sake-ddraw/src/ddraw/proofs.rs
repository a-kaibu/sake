//! DirectDraw の色のキー・転送の縮尺と重なり・Lock の矩形・色表・画素の形式の検査と、モードの列挙の旗の性質。呼び出しとメモリ転送の全体は確かめない。

mod surfaces;
use surfaces::{ddraw_lock_rectangles, ddraw_palettes_fit_indexed_surfaces, ddraw_ways_keep_the_pixel_size, ddraw_lock_flags, ddraw_color_key_flags, ddraw_attachments_hold_every_asked_bit, ddraw_attached_kinds};

use super::faces::{DrawVersion, SurfaceVersion};
use sake_raster::surface::plane::{Format, Rect};
use sake_raster::surface::proofs::any_color;

/// 任意の DirectDraw の版。
pub(super) fn any_draw() -> DrawVersion {
    match kani::any::<u8>() {
        0 => DrawVersion::First,
        1 => DrawVersion::Second,
        2 => DrawVersion::Fourth,
        _other => DrawVersion::Seventh,
    }
}

/// 任意の面の版。
pub(super) fn any_surface() -> SurfaceVersion {
    match kani::any::<u8>() {
        0 => SurfaceVersion::First,
        1 => SurfaceVersion::Second,
        2 => SurfaceVersion::Third,
        3 => SurfaceVersion::Fourth,
        _other => SurfaceVersion::Seventh,
    }
}

/// 最初の表示の装置の説明は、どのコードページでも終わりにだけ 0 を持つ空でない文字列で、1252 では ASCII。全てのコードページ。
#[kani::proof]
#[kani::unwind(48)]
fn ddraw_primary_description() {
    let western: bool = kani::any();
    let page = if western { sake::run::CodePage::Western } else { sake::run::CodePage::Japanese };
    let text = super::api::primary_description(page);
    let at: usize = kani::any();
    kani::assume(at < text.len());
    assert!(text.len() > 1);
    assert_eq!(text[at] == 0, at + 1 == text.len());
    assert!(!western || text[at].is_ascii());
}

/// 主面への転送が DDERR_INVALIDRECT で拒む矩形は、画素を一つも含まない矩形だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_empty_rects_hold_no_pixel() {
    let (left, top, right, bottom): (i32, i32, i32, i32) = kani::any();
    let (x, y): (i32, i32) = kani::any();
    let holds = |x: i32, y: i32| left <= x && x < right && top <= y && y < bottom;
    let empty = Rect { left, top, right, bottom }.is_empty();
    assert!(!(empty && holds(x, y)));
    assert!(empty || holds(left, top));
}

/// EnumSurfaces の旗: 任意の旗で、受けるのは測った四つの組だけで、作れる面の列挙は CANBECREATED のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_search_flags() {
    use super::search::Search;
    let flags: u32 = kani::any();
    let found = Search::of_flags(flags);
    assert_eq!(found.is_some(), flags == 0x11 || flags == 0x12 || flags == 0x14 || flags == 0x0a);
    assert_eq!(found == Some(Search::Creatable), flags & 0x18 == 0x08 && found.is_some());
}

/// 面に付けたデータの写し: 渡された大きさが足りるときだけ DD_OK。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_private_data_needs_room() {
    let (needed, room): (u32, u32) = kani::any();
    let result = super::surface::private_room(needed, room);
    assert_eq!(result == 0, needed <= room);
    assert!(result == 0 || result == 0x8876_02b2);
}

/// 版ごとのインターフェイスは、作った本体を指す: 面の版・DirectDraw の版・テクスチャ・明るさの表のどの番地も、覚えた本体の番地へ戻る。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_faces_lead_to_their_core() {
    use super::Kind;
    let core: u32 = kani::any();
    let surface = any_surface();
    let draw = any_draw();
    let kind = match kani::any::<u8>() {
        0 => Kind::SurfaceFace { core, version: surface },
        1 => Kind::DrawFace { core, version: draw },
        2 => Kind::Texture { core },
        _other => Kind::Gamma { core },
    };
    assert_eq!(kind.core(), Some(core));
    core::mem::forget(kind);
}

/// 参照を持たない持ち主が手放しても、本体の参照の数はどの値でも変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_copies_hold_nothing() {
    let (refs, face): (u32, u32) = kani::any();
    let owner = super::Owner::borrowed(face);
    assert_eq!(owner.face, face);
    assert_eq!(sake_ddraw_core::sizes::dropped(sake_ddraw_core::sizes::Refs(refs), owner.refs), Some(refs));
}

/// 装置を指す GUID は二つだけ: 列挙が渡す GUID (guest/ddenumex.golden の guid の四つの語) と全て 0。どのビットを変えても指さなくなる。
#[kani::proof]
#[kani::unwind(17)]
fn ddraw_two_guids_name_the_display() {
    let words: [u32; 4] = kani::any();
    let [first, second, third, fourth] = words.map(u32::to_le_bytes);
    let mut guid = [0; 16];
    guid[..4].copy_from_slice(&first);
    guid[4..8].copy_from_slice(&second);
    guid[8..12].copy_from_slice(&third);
    guid[12..].copy_from_slice(&fourth);
    let listed = words == [0x6768_5559, 0x11d0_3106, 0xaa00_71b9, 0x9f2f_3400];
    assert_eq!(super::drivers::names_display(&guid), listed || words == [0; 4]);
}

/// DirectDrawEnumerateExA の旗: 三つの旗だけを受け、モニターに付いた装置を渡すかは DDENUM_ATTACHEDSECONDARYDEVICES (1) だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_enumerate_flags() {
    let flags: u32 = kani::any();
    assert_eq!(super::drivers::lists_attached(flags), if flags < 8 { Some(flags & 1 != 0) } else { None });
}

/// 本体は版ごとに一つの番地を持つ: 作った版は本体の番地、後から足した版は足した番地で、足しても先の版の番地は変わらず、足していない版は番地を持たない。
#[kani::proof]
#[kani::unwind(4)]
fn ddraw_older_faces_are_apart() {
    use super::faces::Faces;
    let (made, second, third, asked) = (any_draw(), any_draw(), any_draw(), any_draw());
    let (core, at, later): (u32, u32, u32) = kani::any();
    kani::assume(made != second && made != third && second != third);
    let mut faces = Faces::new(made);
    assert!(faces.add(second, at).is_ok());
    assert!(faces.add(third, later).is_ok());
    let expected = if asked == made {
        Some(core)
    } else if asked == second {
        Some(at)
    } else if asked == third {
        Some(later)
    } else {
        None
    };
    assert_eq!(faces.find(core, asked), expected);
}

/// 出力先へ書くのは、集約でなく出力先が NULL でないときだけ。受けるのは旗も集約も無く出力先があるときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_clipper_refusals() {
    let (flags, out, outer): (u32, u32, u32) = kani::any();
    let expected = if outer != 0 {
        Some(ClipperRefusal::Untouched(0x8004_0110))
    } else if out == 0 {
        Some(ClipperRefusal::Untouched(0x8007_0057))
    } else if flags != 0 {
        Some(ClipperRefusal::Cleared(0x8007_0057))
    } else {
        None
    };
    assert_eq!(super::api::clipper_refusal(flags, out, outer), expected);
}

/// 版と記述: 全ての版で、GetCaps の語の数と記述の大きさは DDSCAPS2 の版かどうかで一緒に決まり、作る面・付いている面を渡すときの版の記述も同じ形になる。
/// 記述の大きさから戻した形は元の形で、ほかの大きさは形にならない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_faces_join() {
    use super::query::DescForm;
    use super::surface::form_of;
    let surface = any_surface();
    let later = matches!(surface, SurfaceVersion::Fourth | SurfaceVersion::Seventh);
    assert_eq!((surface.form().size(), surface.caps_words()), if later { (0x7c, 4) } else { (0x6c, 1) });
    assert_eq!(surface.attached().form(), surface.form());
    assert_eq!(surface.attached(), if later { surface } else { SurfaceVersion::First });
    let (draw, made) = match kani::any::<u8>() {
        0 => (DrawVersion::First, SurfaceVersion::First),
        1 => (DrawVersion::Second, SurfaceVersion::First),
        2 => (DrawVersion::Fourth, SurfaceVersion::Fourth),
        _other => (DrawVersion::Seventh, SurfaceVersion::Seventh),
    };
    assert_eq!(draw.surface(), made);
    let size: u32 = kani::any();
    match form_of(size) {
        Some(form) => assert_eq!(form.size(), size),
        None => assert!(size != DescForm::First.size() && size != DescForm::Second.size()),
    }
}

/// HAL の装置の caps: 任意の列挙の値で、D3DDEVCAPS_HWTRANSFORMANDLIGHT (0x10000) だけを立て、他のビットは変えない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_hardware_transform() {
    let caps: [u8; 236] = kani::any();
    let out = super::tables::with_transform(&caps);
    let at: usize = kani::any();
    kani::assume(at < 236);
    assert_eq!(out[at], if at == 2 { caps[at] | 1 } else { caps[at] });
}

use super::api::ClipperRefusal;
/// 貸した DC の有無とハンドルの全ての組。記録と同じ数値で照合する (DDERR_NODC・DDERR_INVALIDPARAMS)。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_returnable_dc() {
    let lent: Option<u32> = kani::any();
    let hdc: u32 = kani::any();
    let expected = match lent {
        None => Err(0x8876_024A),
        Some(dc) => if dc == hdc { Ok(()) } else { Err(0x8007_0057) },
    };
    assert_eq!(super::lock::returnable(lent, hdc), expected);
}

/// 標準の 256 色の一つから DIB の色へ: 任意の 32 ビットの値で、三つの色はそれぞれの桁に残り、余りは 0。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_standard_colors_keep_their_channels() {
    let color: u32 = kani::any();
    let quad = super::lock::quad_of_rgb(color);
    assert_eq!((u32::from(quad.red), u32::from(quad.green), u32::from(quad.blue)), (color >> 16 & 0xFF, color >> 8 & 0xFF, color & 0xFF));
    assert_eq!(quad.reserved, 0);
}
