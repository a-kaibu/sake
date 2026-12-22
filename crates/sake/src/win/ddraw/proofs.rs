//! DirectDraw の色のキーの検査と、モードの列挙の旗の性質。呼び出しとメモリ転送全体ではなく docs/proofs.tsv の範囲。

/// WAIT の有無、転送元・宛先の全指定、転送元のキーの有無と値。記録と同じ数値で照合する。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_fast_key() {
    let flags = kani::any::<u32>() & 0x13;
    let key: Option<u32> = kani::any();
    let expected = match (flags & 3, key) {
        (0 | 3, _) => Ok(None),
        (1, Some(value)) => Ok(Some(value)),
        _ => Err(0x8007_0057),
    };
    assert_eq!(super::surface::fast_key(flags, key), expected);
}

/// 最初の表示の装置の説明は、どのコードページでも終わりにだけ 0 を持つ空でない文字列で、1252 では ASCII。全てのコードページ。
#[kani::proof]
#[kani::unwind(48)]
fn ddraw_primary_description() {
    let western: bool = kani::any();
    let page = if western { crate::run::CodePage::Western } else { crate::run::CodePage::Japanese };
    let text = super::api::primary_description(page);
    let at: usize = kani::any();
    kani::assume(at < text.len());
    assert!(text.len() > 1);
    assert_eq!(text[at] == 0, at + 1 == text.len());
    assert!(!western || text[at].is_ascii());
}

/// 次のモードは、大きさの合う番号のうち `from` 以上で最も小さい (guest/ddvideo.golden の絞り込み)。全ての大きさと番号。
#[kani::proof]
#[kani::unwind(28)]
fn ddraw_next_mode() {
    let size: Option<(u32, u32)> = if kani::any() { Some((kani::any(), kani::any())) } else { None };
    let from: usize = kani::any();
    let other: usize = kani::any();
    let refresh = super::modes::Refresh::Unasked;
    let fits = |at: usize| super::modes::MODES.get(at).is_some_and(|(width, height, _)| size.is_none_or(|size| size == (*width, *height)));
    match super::modes::next_mode(refresh, size, from) {
        Some((at, _)) => {
            assert!(at >= from && fits(at));
            assert!(other < from || other >= at || !fits(other));
        }
        None => assert!(other < from || !fits(other)),
    }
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

/// 渡した後の数は渡す前より必ず一つ多い (0 へ回らない)。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lending_adds_one_reference() {
    let refs: u32 = kani::any();
    match super::api::lent(refs, 1) {
        Some(after) => assert_eq!(u64::from(after), u64::from(refs) + 1),
        None => assert_eq!(refs, u32::MAX),
    }
}

/// 全ての 32 ビットの参照の数と増やす数で、和が収まれば和、あふれれば断る。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lending_adds_the_references() {
    let (refs, more): (u32, u32) = kani::any();
    let sum = u64::from(refs) + u64::from(more);
    assert_eq!(super::api::lent(refs, more), u32::try_from(sum).ok());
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

/// 32 ビットの全ての座標の組で、隔たりは 64 ビットの差と同じ (あふれない)。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_distances_cover_every_coordinate() {
    let (from, to): (i32, i32) = kani::any();
    assert_eq!(super::blit::distance(from, to), u32::try_from(i64::from(to) - i64::from(from)).ok());
}

/// 面のメモリの場所: 任意の性質で、装置の側かシステムかが矛盾する組と作れる組を分け、作った面の性質は名指した場所の旗を含む。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_named_memory() {
    use super::memory::{Memory, Named, named};
    let caps: u32 = kani::any();
    let (system, video) = (caps & 0x800 != 0, caps & 0x4000 != 0);
    let (local, nonlocal) = (caps & 0x1000_0000 != 0, caps & 0x2000_0000 != 0);
    match named(caps) {
        Named::At(memory) => {
            assert_eq!(memory == Memory::System, system);
            assert_eq!(memory == Memory::NonLocal, nonlocal);
            assert!(!(system && (video || local || nonlocal)) && !(local && nonlocal) && (video || !(local || nonlocal)));
            let kept = memory.caps();
            assert_eq!(kept & caps & 0x3000_4800, caps & 0x3000_4800);
            assert_eq!((kept & 0x3000_4800, kept & 0x3000_0000 == 0), (kept, kept & 0x4000 == 0));
        }
        Named::Invalid => assert!((system && video && !local && !nonlocal) || (!system && ((local && nonlocal && video) || (local != nonlocal && !video)))),
        Named::Unmeasured => assert!((system && (local || nonlocal)) || (local && nonlocal && !video)),
    }
}

/// 面の種類: 任意の旗で、作れるのは旗の無い面とオフスクリーンとテクスチャの一つだけで、作った面は名指した旗を返す。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_surface_kind() {
    use super::memory::Shaped;
    let kind: u32 = kani::any();
    let shaped = super::memory::shaped(kind);
    assert_eq!(matches!(shaped, Shaped::As(_)), kind == 0 || kind == 0x40 || kind == 0x1000);
    assert_eq!(shaped == Shaped::Invalid, kind == 0x1040);
    if let Shaped::As(shape) = shaped {
        assert_eq!(shape.caps(), kind);
    }
}

/// 渡した版: 任意の二つの版で、合わせた版は順序に依らず、GetCaps の語の数は両方の版を渡したときだけ決まらない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_faces_join() {
    use super::faces::Faces;
    let pick = |which: u8| match which { 0 => Faces::First, 1 => Faces::Seventh, _other => Faces::Both };
    let (left, right) = (pick(kani::any()), pick(kani::any()));
    let joined = left.with(right);
    assert_eq!(joined, right.with(left));
    assert_eq!(joined.caps_words().is_none(), left != right || left == Faces::Both);
    if let Some(words) = joined.caps_words() {
        assert_eq!(words, if left == Faces::First { 1 } else { 4 });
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

/// EnumDisplayModes の旗: 任意の旗で、測った 0 から 3 だけを受け、レートを渡すかは DDEDM_REFRESHRATES (1) だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_mode_flags() {
    use super::modes::Refresh;
    let flags: u32 = kani::any();
    match Refresh::of_flags(flags) {
        Some(Refresh::Each) => assert!(flags < 4 && flags & 1 == 1),
        Some(Refresh::Unasked) => assert!(flags < 4 && flags & 1 == 0),
        None => assert!(flags >= 4),
    }
}

/// EnumDisplayModes の呼び返しの深さ: どちらの形の記述でも、枠・記述・引数二つと戻り先の和が、実機で測った深さになる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_callback_depth() {
    use super::query::DescForm;
    let (form, depth) = if kani::any() { (DescForm::First, 0x280) } else { (DescForm::Second, 0x1c0) };
    assert_eq!(form.frame() + form.size() + 12, depth);
    assert_eq!(form.frame() % 4, 0);
}

/// モードの記述の語: 任意の縦横と周波数で、縦横・行のバイト数・周波数・深さが実機の位置にあり、どの語も短い形 (0x6c) に収まり、
/// 二つの形の違いは大きさの語だけ。
#[kani::proof]
#[kani::unwind(13)]
fn ddraw_mode_words() {
    use super::query::{DescForm, mode_words};
    let (width, height, rate): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let second = mode_words((width, height, 32), rate, DescForm::Second);
    let first = mode_words((width, height, 32), rate, DescForm::First);
    assert_eq!((second[0], first[0]), ((0, 0x7c), (0, 0x6c)));
    assert_eq!((second[2], second[3], second[4], second[5]), ((8, height), (12, width), (16, width.wrapping_mul(4)), (24, rate)));
    assert_eq!(second[8], (0x54, 32));
    for index in 1..second.len() {
        assert_eq!(second[index], first[index]);
        assert!(second[index - 1].0 + 4 <= second[index].0 && second[index].0 + 4 <= 0x6c);
    }
}

use super::api::ClipperRefusal;
use super::blit::Rect;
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
    assert_eq!(super::surface::returnable(lent, hdc), expected);
}

/// 装置の持つ本体の参照は、RGB Emulation が 6、ハードウェアの装置が 7。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_device_holds() {
    use super::Rasterizer;
    let rasterizer = match kani::any::<u8>() % 3 {
        0 => Rasterizer::Rgb,
        1 => Rasterizer::Hal,
        _ => Rasterizer::Tnl,
    };
    let holds = super::life::device_holds(rasterizer);
    assert_eq!(holds, if rasterizer == Rasterizer::Rgb { 6 } else { 7 });
}

/// 版ごとの欄は重ならない: 任意の版に書いた番地はその版だけで読める。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_older_faces_are_apart() {
    use super::life::{Older, Version};
    let version = |pick: u8| match pick % 3 {
        0 => Version::First,
        1 => Version::Second,
        _ => Version::Fourth,
    };
    let (written, read) = (version(kani::any()), version(kani::any()));
    let addr: u32 = kani::any();
    let mut older = Older::default();
    assert!(older.is_empty());
    *older.of(written) = Some(addr);
    assert!(!older.is_empty());
    assert_eq!(*older.of(read), if read == written { Some(addr) } else { None });
}

/// レンダーステートの既定: 描く仕組みに依らず同じステートが有効で、値が違うのはハードウェアの装置の 2 と 40 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_state_defaults() {
    use super::Rasterizer;
    use super::tables::state_default;
    let index: usize = kani::any();
    let hardware = if kani::any() { Rasterizer::Hal } else { Rasterizer::Tnl };
    let (soft, hard) = (state_default(Rasterizer::Rgb, index), state_default(hardware, index));
    if index == 2 || index == 40 {
        assert_eq!((soft, hard), (Some(0), Some(0xffff_ffff)));
    } else {
        assert_eq!(soft, hard);
    }
    if index >= 256 {
        assert_eq!(soft, None);
    }
}

/// 境の座標: 任意の 16 ビットの整数から 0.5 を引いた f32 は、その整数に戻る。任意のビットで、答えがあれば座標はその整数の 0.5 手前。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_hal_edges_are_half_a_pixel_early() {
    use super::d3d::hal::pixel_edge;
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
    use super::d3d::hal::texel_edge;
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

/// DuplicateSurface の写しは、任意の本体で参照を持たない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_copies_hold_nothing() {
    use super::life::{Hold, loose};
    let body: u32 = kani::any();
    let maker = loose(body);
    assert_eq!((maker.body, maker.hold), (body, Hold::Loose { body }));
}

/// シーンの出入り: 四つの組で、答えが DD_OK なのは中と外が変わるときだけで、断っても状態は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_scenes_open_and_close() {
    let (inside, begin): (bool, bool) = kani::any();
    let (after, answer) = super::d3d::device::scene(inside, begin);
    assert_eq!(after, begin);
    assert_eq!(answer, if inside != begin { 0 } else if begin { 0x8876_02f8 } else { 0x8876_02f9 });
}

/// テクスチャのステージの書き込み: 任意のステートで自らを必ず書き、他を書くのは ADDRESS (12) の両軸だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_stage_writes() {
    let index: u32 = kani::any();
    let [own, u, v] = super::tex::written(index);
    assert_eq!(own, Some(index));
    assert_eq!((u, v), if index == 12 { (Some(13), Some(14)) } else { (None, None) });
}

/// テクスチャのステージの既定: 任意の段とステートで、段による違いは COLOROP (1) と ALPHAOP (4) だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_stage_defaults() {
    let (stage, state): (u32, u32) = kani::any();
    let value = super::texstate_default(stage, state);
    if stage != 0 && (state == 1 || state == 4) {
        assert_eq!(value, 1);
    } else {
        assert_eq!(value, super::texstate_default(0, state));
    }
    if state == 0 || state > 21 {
        assert_eq!(value, if state == 0 { 0xffff_ffff } else { 0 });
    }
}

/// DirectDrawEnumerateExA の旗: 三つの旗だけを受け、モニターに付いた装置を渡すかは DDENUM_ATTACHEDSECONDARYDEVICES (1) だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_enumerate_flags() {
    let flags: u32 = kani::any();
    assert_eq!(super::drivers::lists_attached(flags), if flags < 8 { Some(flags & 1 != 0) } else { None });
}

/// 本体の QueryInterface: 任意の 16 バイトで、Windows SDK の ddraw.h・d3d.h の五つの IID (メモリの並び) だけがそのインターフェイスを指す。
#[kani::proof]
#[kani::unwind(17)]
fn ddraw_asked_interface() {
    use super::iid::Asked;
    let iid: [u8; 16] = kani::any();
    let expected = match u128::from_be_bytes(iid) {
        0x80DB_146C_33A7_CE11_A521_0020_AF0B_E560 => Asked::First,
        0xE0F3_A6B3_432B_CF11_A2DE_00AA_00B9_3356 => Asked::Second,
        0x9A50_599C_BD39_D111_8C4A_00C0_4FD9_30C5 => Asked::Fourth,
        0xC05E_E615_9C3B_D211_B92F_0060_9797_EA5B => Asked::Seventh,
        0x779E_04F5_6148_D211_A407_00A0_C906_29A8 => Asked::Direct3d,
        _other => Asked::Unknown,
    };
    assert_eq!(Asked::of(&iid), expected);
}
