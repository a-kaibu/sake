//! 頂点の列の分け方と Blt の計画の証明。

use crate::faces::{DrawVersion, SurfaceVersion};
use sake_raster::surface::proofs::any_color;

/// 三角形の並びは (n + 1) / 3 個の三角形の頂点を使い、渡した数より多く使うのは 3 で割って 2 余るときの一つだけ。索引つきの点は描かない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lists_read_whole_triangles() {
    use crate::figures::{Asked, Reading};
    let (kind, count, picks, at): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    kani::assume(count < u32::MAX && picks < u32::MAX);
    let used = |given: u32| if kind == 4 { if given % 3 == 2 { given + 1 } else { given - given % 3 } } else { given };
    match Reading::of(Asked { kind, count }, None) {
        Some(reading) => assert!((1..=6).contains(&kind) && (reading.count, reading.used, reading.indices) == (count, used(count), None)),
        None => assert!(!(1..=6).contains(&kind)),
    }
    match Reading::of(Asked { kind, count }, Some((at, picks))) {
        Some(reading) => assert!((2..=6).contains(&kind) && (reading.count, reading.used, reading.indices) == (count, count, Some((at, used(picks))))),
        None => assert!(!(2..=6).contains(&kind)),
    }
}

/// Blt の計画: 任意の旗と DDBLTFX で、転送元の無い写しは無く、写しのキーは差し替えの値か面のキーだけで、キーの旗が無ければキーも無い。
/// 塗りの旗で塗れるのは転送元の無いときだけで、値は渡された値。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_blt_plan() {
    use crate::blt::{Asked, Onto, Paint, SourceKey, Work, plan};
    let flags: u32 = kani::any();
    let (effects, fill, low): (u32, u32, u32) = kani::any();
    let asked = Asked { flags, effects, operation: kani::any(), fill, source_key: low };
    let onto = Onto { depth: kani::any(), format: any_color() };
    let from: Option<Option<u32>> = kani::any();
    let fills = flags & 0x200_0400;
    match plan(&asked, onto, from.map(SourceKey)) {
        Ok(Work::Copy { mirror, key }) => {
            assert!(from.is_some() && fills == 0);
            let expected = if flags & 0x1_0000 != 0 { Some(low) } else if flags & 0x8000 != 0 { from.unwrap() } else { None };
            assert_eq!(key, expected);
            assert_eq!((mirror.across, mirror.down), (flags & 0x800 != 0 && effects & 2 != 0, flags & 0x800 != 0 && effects & 4 != 0));
        }
        Ok(Work::Paint(Paint(value))) => {
            if fills != 0 {
                assert!(from.is_none() && value == fill);
                assert_eq!(onto.depth, fills == 0x200_0000);
            } else {
                assert!(flags & 0x2_0000 != 0 && (value == 0 || value == u32::MAX || value == 0xff_ffff));
            }
        }
        Ok(Work::MirrorOfNothing) => assert!(from.is_none() && flags & 0x800 != 0 && effects & 6 != 0),
        Err(refusal) => assert!(refusal.code() & 0x8000_0000 != 0),
    }
    // 転送先のキーはどの組でも受けない。
    if flags & 0x6000 != 0 {
        assert!(plan(&asked, onto, from.map(SourceKey)).is_err());
    }
}

/// ミップマップの段: 任意の辺で、数え終わりの段の辺は 1 画素で、その次は 0。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_mipmaps_end_at_one_pixel() {
    let side: u32 = kani::any();
    let levels = crate::creation::levels_of(side);
    assert_eq!(levels == 0, side == 0);
    if side > 0 {
        assert_eq!(side >> (levels - 1), 1);
    }
}

/// 境の座標: 任意の 16 ビットの整数から 0.5 を引いた f32 は、その整数に戻る。任意のビットで、答えがあれば座標はその整数の 0.5 手前。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_hal_edges_are_half_a_pixel_early() {
    use crate::quads::pixel_edge;
    let edge: i16 = kani::any();
    assert_eq!(pixel_edge((f32::from(edge) - 0.5).to_bits()), Some(i32::from(edge)));
    let bits: u32 = kani::any();
    let value = f32::from_bits(bits);
    if let Some(found) = pixel_edge(bits)
        && let Ok(near) = i16::try_from(found)
    {
        assert!(value + 0.5 == f32::from(near));
    }
}

/// テクセルの境: 800 と 600 の大きさ (体験版の描画先) と 40・32 (guest/d3d7halcopy) の全ての境が、割った座標から戻る。
/// 任意のビットで、答えがあれば座標はその境 ÷ 大きさを丸めた値である。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_hal_texels_come_back() {
    use crate::quads::texel_edge;
    let size = match kani::any::<u8>() % 4 {
        0 => 800,
        1 => 600,
        2 => 40,
        _ => 32,
    };
    let at: u16 = kani::any();
    kani::assume(at <= size);
    assert_eq!(texel_edge((f32::from(at) / f32::from(size)).to_bits(), size), Some(at));
    let bits: u32 = kani::any();
    if let Some(found) = texel_edge(bits, size) {
        assert!(found <= size && (f32::from(found) / f32::from(size)).to_bits() == bits);
    }
}

/// 参照を渡した後の数は渡した分だけ多く (0 へ回らない)、同じ分だけ手放せば元の数に戻る。持っている数より多くは手放せない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lending_adds_the_references() {
    use crate::sizes::{Refs, dropped, lent};
    let (refs, count): (u32, u32) = kani::any();
    match lent(Refs(refs), count) {
        Some(after) => {
            assert_eq!(u64::from(after), u64::from(refs) + u64::from(count));
            assert_eq!(dropped(Refs(after), count), Some(refs));
        }
        None => assert!(u64::from(refs) + u64::from(count) > u64::from(u32::MAX)),
    }
    assert_eq!(dropped(Refs(refs), count).is_some(), count <= refs);
}

/// 一つの参照を渡すと数は必ず一つ増え (0 へ回らない)、一つ手放せば元に戻る。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lending_adds_one_reference() {
    use crate::sizes::{Refs, dropped, lent};
    let refs: u32 = kani::any();
    match lent(Refs(refs), 1) {
        Some(after) => {
            assert_eq!(u64::from(after), u64::from(refs) + 1);
            assert_eq!(dropped(Refs(after), 1), Some(refs));
        }
        None => assert_eq!(refs, u32::MAX),
    }
}

/// 明るさを変えない表: 三つの色のどの番号の語も、番号を上と下のバイトに持つ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_identity_ramp() {
    let (color, number, side): (u32, u8, u32) = kani::any();
    kani::assume(color < 3 && side < 2);
    assert_eq!(crate::palette::identity_level(color * 0x200 + u32::from(number) * 2 + side), number);
}

/// 色表の範囲: 任意の色数・始まり・数で、受けるのは空でなく色数に収まるときだけで、範囲の長さは頼んだ数。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_palette_spans_stay_inside() {
    let (colors, first, count): (u32, u32, u32) = kani::any();
    let fits = count > 0 && u64::from(first) + u64::from(count) <= u64::from(colors);
    match crate::palette::span(colors, crate::palette::Run { first, count }) {
        Some(span) => assert!(fits && span.start == first && span.end - span.start == count),
        None => assert!(!fits),
    }
}

/// 色表の項目: 全ての性質と番号で、書き換えないのは 8 ビットで ALLOW256 の無い色表の両端だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_palette_keeps_black_and_white() {
    let (caps, index): (u32, u32) = kani::any();
    let reserved = caps & 0x4 != 0 && caps & 0x40 == 0;
    assert_eq!(crate::palette::writes(caps, crate::palette::Entry(index)), !(reserved && (index == 0 || index == 255)));
}

/// 作れる色表の旗: 任意の旗で、受けるのは深さが一つで、矛盾の無い組だけ。返す旗は INITIALIZE と ALPHA を落としたもの。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_palettes_take_one_depth() {
    use crate::palette::{colors, made};
    let flags: u32 = kani::any();
    let depth = u32::from(flags & 0x100 != 0) + u32::from(flags & 0x200 != 0) + u32::from(flags & 0x1 != 0) + u32::from(flags & 0x4 != 0);
    let eight = flags & 0x4 != 0;
    let accepted = flags & !0x75f == 0 && depth == 1 && flags & 0x10 == 0 && (flags & 0x40 == 0 || eight) && (flags & 0x2 == 0 || !eight);
    match made(flags) {
        Some(made) => {
            assert!(accepted);
            assert_eq!(made.caps, flags & !0x408);
            assert_eq!(made.indexed, flags & 0x2 != 0);
            assert_eq!(made.colors, colors(flags));
            let bits = if eight { 256 } else if flags & 0x1 != 0 { 16 } else if flags & 0x200 != 0 { 4 } else { 2 };
            assert_eq!(made.colors, bits);
        }
        None => assert!(!accepted),
    }
}

/// WAIT の有無、転送元・宛先の全指定、転送元のキーの有無と値。記録と同じ数値で照合する。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_fast_key() {
    let flags = kani::any::<u32>() & 0x13;
    let key: Option<u32> = kani::any();
    let expected = match (flags & 3, key) {
        (0 | 3, _) => Some(None),
        (1, Some(value)) => Some(Some(value)),
        _ => None,
    };
    assert_eq!(crate::blt::fast_key(flags, key), expected);
}

/// モードの行のバイト数は幅と画素のバイト数の積で、通しの番号は組と組の中の番号に分かれる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_mode_rows_and_pairs() {
    use crate::listing::{Nth, Row, paired, row_bytes};
    let (width, depth): (u16, u8) = (kani::any(), kani::any());
    kani::assume(depth == 1 || depth == 2 || depth == 4);
    let (width, bytes) = (u32::from(width), u32::from(depth));
    assert_eq!(row_bytes(Row { width, bpp: bytes * 8 }), width * bytes);
    let (next, each): (u8, u8) = (kani::any(), kani::any());
    let (next, each) = (usize::from(next), usize::from(each));
    match paired(Nth { next, each }) {
        Some(at) => assert!(at.inner < each && at.outer * each + at.inner == next),
        None => assert_eq!(each, 0),
    }
}

/// 能力の欄の書き込み: 大きさに収まる欄だけを書き、他のバイトは変えない。
#[kani::proof]
#[kani::unwind(10)]
fn ddraw_caps_stay_inside() {
    let mut out = [0xAAu8; 8];
    let size: usize = kani::any();
    let index: usize = kani::any();
    let value: u32 = kani::any();
    crate::caps::fill(&mut out, size, &[(index, value)]);
    let fits = index < 2 && size >= (index + 1) * 4;
    let byte: usize = kani::any();
    kani::assume(byte < 8);
    let written = fits && byte / 4 == index;
    assert_eq!(out[byte], if written { value.to_le_bytes()[byte % 4] } else { 0xAA });
}

/// 最初の表示の装置の説明は、どのコードページでも終わりにだけ 0 を持つ空でない文字列で、1252 では ASCII。全てのコードページ。
#[kani::proof]
#[kani::unwind(48)]
fn ddraw_primary_description() {
    let western: bool = kani::any();
    let page = if western { sake_kernel32_core::codepage::CodePage::Western } else { sake_kernel32_core::codepage::CodePage::Japanese };
    let text = crate::drivers::primary_description(page);
    let at: usize = kani::any();
    kani::assume(at < text.len());
    assert!(text.len() > 1);
    assert_eq!(text[at] == 0, at + 1 == text.len());
    assert!(!western || text[at].is_ascii());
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
    assert_eq!(crate::drivers::names_display(&guid), listed || words == [0; 4]);
}

/// DirectDrawEnumerateExA の旗: 三つの旗だけを受け、モニターに付いた装置を渡すかは DDENUM_ATTACHEDSECONDARYDEVICES (1) だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_enumerate_flags() {
    let flags: u32 = kani::any();
    assert_eq!(crate::drivers::lists_attached(flags), if flags < 8 { Some(flags & 1 != 0) } else { None });
}

/// 本体は版ごとに一つの番地を持つ: 作った版は本体の番地、後から足した版は足した番地で、足しても先の版の番地は変わらず、足していない版は番地を持たない。
#[kani::proof]
#[kani::unwind(4)]
fn ddraw_older_faces_are_apart() {
    use crate::faces::Faces;
    let (made, second, third, asked) = (kani::any::<DrawVersion>(), kani::any(), kani::any(), kani::any());
    let (core, at, later): (u32, u32, u32) = kani::any();
    kani::assume(made != second && made != third && second != third);
    let mut faces = Faces::new(made);
    assert!(faces.add(second, at));
    assert!(faces.add(third, later));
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

/// 版と記述: 全ての版で、GetCaps の語の数と記述の大きさは DDSCAPS2 の版かどうかで一緒に決まり、作る面・付いている面を渡すときの版の記述も同じ形になる。
/// 記述の大きさから戻した形は元の形で、ほかの大きさは形にならない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_faces_join() {
    use crate::faces::DescForm;
    use crate::faces::form_of;
    let surface: SurfaceVersion = kani::any();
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

/// EnumDisplayModes の呼び返しの深さ: どちらの形の記述でも、枠・記述・引数二つと戻り先の和が、実機で測った深さになる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_callback_depth() {
    use crate::faces::DescForm;
    let (form, depth) = if kani::any() { (DescForm::First, 0x280) } else { (DescForm::Second, 0x1c0) };
    assert_eq!(form.frame() + form.size() + 12, depth);
    assert_eq!(form.frame() % 4, 0);
}
