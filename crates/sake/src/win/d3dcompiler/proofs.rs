//! シェーダーの入れ物を確かめる計算と、部品の番号・剥がす旗、反映の読み取り。ゲストのメモリとヒープは範囲外 (guest/d3dparts.golden・
//! d3dstrip.golden・d3dbox.golden・d3dreflect.golden・d3dreflectedge.golden)。

use crate::guest::Va;
use crate::win::ole32::com::Counted;

use super::api::blob_refused;
use super::blob::{Blob, answers};
use super::container::{chunk_end, head, head_fits};
use super::body::{Body, Place};
use super::files::failure;
use super::part::{Part, part, settable, stripped};
use super::program::{Level, declared, declares, level, read_program};
use super::reflect::{answers as reflects, made_by, named};
use super::reflection::{Statistics, address};
use super::resources::{Name, Resources, Type, interface_slot, read_binding};
use super::signature::{holds, pixel_system};

/// 全ての頭: 受ける頭は DXBC・版 1・言われた大きさのもので、位置の表は (32 ビットの計算のまま) 入れ物に収まる。
#[kani::proof]
#[kani::unwind(5)]
fn d3dcompiler_heads() {
    let words: [u32; 8] = kani::any();
    let size: u32 = kani::any();
    let good = words[0].to_le_bytes() == *b"DXBC" && words[5] == 1 && words[6] == size;
    match head(&words, size) {
        Some((count, first)) => {
            assert!(good && count == words[7] && first <= size);
            assert!(count >= 0x3FFF_FFF8 || u64::from(first) == 32 + 4 * u64::from(count));
        }
        None => assert!(!good || 32u32.wrapping_add(words[7].wrapping_mul(4)) > size),
    }
}

/// 全ての位置と大きさ: あふれない区画は、終わりが全体の大きさ + 1 までのときだけ受ける。あふれる区画は、終わりが自分の頭の中に
/// 戻るときだけ受け、その中身の大きさは必ず入れ物より大きい (写すときに見分けられる)。
#[kani::proof]
#[kani::unwind(1)]
fn d3dcompiler_chunk_ends() {
    let (at, size, total): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    kani::assume(at >= 32 && total < 0xFFFF_FFF0);
    assert_eq!(head_fits(at, total), u64::from(at) + 8 <= u64::from(total));
    if head_fits(at, total) {
        let whole = u64::from(at) + 8 + u64::from(size);
        match chunk_end(at, size, total) {
            Some(end) if whole <= u64::from(u32::MAX) => assert!(u64::from(end) == whole && whole <= u64::from(total) + 1),
            Some(end) => assert!(end >= at && end < at + 8 && size > total),
            None => assert!(whole > u64::from(total) + 1),
        }
    }
}

/// 全ての番号: 部品は 17 個だけで、置けるのはそのうちの、中身をそのまま渡す二つだけ。
#[kani::proof]
#[kani::unwind(5)]
fn d3dcompiler_part_numbers() {
    let number: u32 = kani::any();
    let known = part(number);
    assert_eq!(known.is_some(), number <= 12 || (0x8000..=0x8003).contains(&number));
    match (settable(number), known) {
        (Some(tag), Some(Part::Raw(raw))) => assert!((number == 10 || number == 12) && tag == raw),
        (None, _) => assert!(number != 10 && number != 12),
        _ => unreachable!(),
    }
}

/// 全ての旗と印: 剥がすのは下の五つの旗だけで、一つの印を剥がす旗は多くても一つ。
#[kani::proof]
#[kani::unwind(5)]
fn d3dcompiler_strip_flags() {
    let (flags, tag): (u32, [u8; 4]) = (kani::any(), kani::any());
    let gone = stripped(flags, tag);
    assert_eq!(gone, stripped(flags & 0x1F, tag));
    assert!(!stripped(0, tag));
    if gone && flags.is_power_of_two() {
        assert!(!stripped(!flags, tag));
    }
}

/// IID_IUnknown。
const UNKNOWN: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];

/// 全ての IID: ID3DBlob が答えるのは IUnknown と自分の IID だけ。
#[kani::proof]
#[kani::unwind(17)]
fn d3dcompiler_blob_interfaces() {
    let wanted: [u8; 16] = kani::any();
    let blob = [0x08, 0xFB, 0xA5, 0x8B, 0x95, 0x51, 0xE2, 0x40, 0xAC, 0x58, 0x0D, 0x98, 0x9C, 0x3A, 0x01, 0x02];
    assert_eq!(answers(&wanted), wanted == UNKNOWN || wanted == blob);
}

/// 全ての大きさと出力先: NULL の出力先が先で、頭の 0x1F バイトを足して 32 ビットをあふれる大きさだけを、他に断る。
#[kani::proof]
#[kani::unwind(1)]
fn d3dcompiler_blob_refusals() {
    let (size, out): (u32, u32) = (kani::any(), kani::any());
    match blob_refused(size, Va::new(out)) {
        Some(0x8876_086C) => assert!(out == 0),
        Some(answer) => assert!(answer == 0x8007_000E && out != 0 && size >= 0xFFFF_FFE1),
        None => assert!(out != 0 && size < 0xFFFF_FFE1),
    }
}

/// 覚えた ID3DBlob は、覚えた番地で引いたときだけ、覚えたとおりの中身の番地と大きさを答える。
#[kani::proof]
#[kani::unwind(2)]
fn d3dcompiler_blob_contents() {
    let (made, asked, data, size): (u32, u32, u32, u32) = kani::any();
    let mut blobs = Counted::default();
    blobs.counted_insert(made, Blob { data, size });
    match blobs.counted_value(asked) {
        Some(found) => assert!(asked == made && found.data == data && found.size == size),
        None => assert!(asked != made),
    }
}

/// 全ての IID: D3DReflect が作るのは 11 と 12 の反映だけで、照会はその二つと IUnknown にだけ答える。
#[kani::proof]
#[kani::unwind(17)]
fn d3dcompiler_reflection_interfaces() {
    let wanted: [u8; 16] = kani::any();
    let eleven = [0xA1, 0x6C, 0x53, 0x8D, 0xCA, 0x0C, 0x56, 0x49, 0xA8, 0x37, 0x78, 0x69, 0x63, 0x75, 0x55, 0x84];
    let twelve = [0x7D, 0x79, 0x58, 0x5A, 0x2C, 0xA7, 0x8D, 0x47, 0x8B, 0xA2, 0xEF, 0xC6, 0xB0, 0xEF, 0xE8, 0x8E];
    assert_eq!(made_by(&wanted), if wanted == eleven { Some(false) } else if wanted == twelve { Some(true) } else { None });
    assert_eq!(reflects(&wanted), wanted == UNKNOWN || wanted == eleven || wanted == twelve);
}

/// 全ての統計: 区画の 37 語は、答えの語と方法のどちらかに一度だけ現れる (24 から 28 語目の並べ替えも含めて、消える語は 26 と 27 だけ)。
#[kani::proof]
#[kani::unwind(38)]
fn d3dcompiler_statistics_order() {
    let words: [u32; 37] = kani::any();
    let patches: u32 = kani::any();
    let read = Statistics::of(words);
    let shown = read.described(patches);
    let counts = read.counts();
    assert_eq!(shown[22], patches);
    let at: usize = kani::any();
    kani::assume(at < 37);
    let kept = shown.iter().any(|&word| word == words[at]) || counts.iter().any(|&word| word == words[at]);
    assert!(kept || at == 26 || at == 27);
}

/// 全ての版の語: 答えは知っている機能レベルだけで、UAV の二つの旗は、機能レベルのある版だけを 11.0 か 11.1 まで上げ、他の答えを変えない。
#[kani::proof]
#[kani::unwind(1)]
fn d3dcompiler_levels() {
    let (version, nine, features): (u32, Option<u32>, u32) = (kani::any(), kani::any(), kani::any());
    let plain = level(version, nine, features & !12);
    let anywhere = level(version, nine, features & !8 | 4);
    let many = level(version, nine, features | 8);
    match plain {
        Level::Known(found) => {
            assert!(matches!(found, 0x9000 | 0x9100 | 0x9300 | 0xA000 | 0xA100 | 0xB000));
            assert_eq!(anywhere, Level::Known(0xB000));
            assert_eq!(many, Level::Known(0xB100));
        }
        other => assert!(many == other && anywhere == other),
    }
    if let Some(token) = nine
        && token != 0
    {
        assert_eq!(plain, level(kani::any(), nine, 0));
    } else {
        assert_eq!(plain, level(version & 0xFFFF_00FF, None, 0));
    }
}

/// 全ての宣言の語: 要る機能は、五つの旗のそれぞれから一つのビットだけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3dcompiler_global_flags() {
    let token: u32 = kani::any();
    let bit = |from: u32, to: u32| if token & from != 0 { to } else { 0 };
    assert_eq!(declared(token), bit(0x1000, 1) | bit(0x2000, 2) | bit(0x1_0000, 0x10) | bit(0x2_0000, 0x20) | bit(0x4_0000, 0x40));
}

/// 全ての本体 (5 語まで): 宣言の並びの読み取りは必ず終わり、版の語は決まったビットだけで、旗と組の大きさは宣言があるときだけ付く。
#[kani::proof]
#[kani::unwind(21)]
fn d3dcompiler_programs() {
    let bytes: [u8; 20] = kani::any();
    let body = Body::new(&bytes, 0);
    if let Some(program) = read_program(&body) {
        assert_eq!(program.version & 0xFF00, 0);
        assert_eq!(program.needs & !0x73, 0);
        let [_, end, token] = body.words(0).unwrap_or_default();
        if end <= 2 || !declares(token & 0x7FF) {
            assert!(program.needs == 0 && program.group == [0; 3]);
        }
    }
}

/// 全ての位置: 収まる語だけを小さい桁から読み、外は断る。
#[kani::proof]
#[kani::unwind(13)]
fn d3dcompiler_body_words() {
    let (bytes, at, start): ([u8; 12], u32, u32) = (kani::any(), kani::any(), kani::any());
    let body = Body::new(&bytes, start);
    match body.words::<2>(at) {
        Some([one, two]) => {
            assert!(at <= 4);
            let from = crate::guest::host_len(at);
            assert_eq!((u64::from(two) << 32 | u64::from(one)).to_le_bytes()[..], bytes[from..from + 8]);
        }
        None => assert!(at > 4),
    }
    match body.place(at) {
        Some(place) => assert!(at < 12 && address(0, Some(place)) == start + at),
        None => assert!(at >= 12 || start.checked_add(at).is_none()),
    }
    if let Some(text) = body.text(at) {
        assert!(!text.contains(&0) && crate::guest::host_len(at) + text.len() < 12);
    }
}

/// 全ての表: 記録の位置は、32 ビットに収まるときだけ、表の先頭と番号の積の和。
#[kani::proof]
#[kani::unwind(7)]
fn d3dcompiler_body_entries() {
    let (table, index): (u32, u16) = (kani::any(), kani::any());
    for stride in [4, 12, 24, 28, 32, 40] {
        let exact = u64::from(table) + u64::from(stride) * u64::from(index);
        assert_eq!(Body::entry(table, stride, u32::from(index)).map(u64::from), u32::try_from(exact).ok().map(u64::from));
    }
}

/// 全ての変数: インターフェイスの番号は、配列の中の番号のときだけ始まりからの番号で、他は -1。
#[kani::proof]
#[kani::unwind(1)]
fn d3dcompiler_interface_slots() {
    let (first, size, index): (Option<u32>, u32, u32) = (kani::any(), kani::any(), kani::any());
    let slot = interface_slot(first, size, index);
    match first {
        Some(first) if index < size => assert_eq!(slot, first.wrapping_add(index)),
        _ => assert_eq!(slot, u32::MAX),
    }
}

/// 画素シェーダーの決まった名前は、どの大文字と小文字の組でも同じ番号。
#[kani::proof]
#[kani::unwind(21)]
fn d3dcompiler_pixel_names() {
    let upper: [bool; 9] = kani::any();
    let spelled = |name: &[u8; 9]| {
        let mut text = *name;
        for (letter, upper) in text.iter_mut().zip(upper) {
            *letter = if upper { letter.to_ascii_uppercase() } else { letter.to_ascii_lowercase() };
        }
        text
    };
    assert_eq!(pixel_system(&spelled(b"SV_Target")), 0x40);
    assert_eq!(pixel_system(&spelled(b"SV_Targe_")), 0);
    assert_eq!(pixel_system(&spelled(b"SV_Depth_")), 0);
}

/// 全ての二つの名前: 同じ名前が二つあれば先のものを、どちらとも違えば無いと答える。
#[kani::proof]
#[kani::unwind(4)]
fn d3dcompiler_reflection_names() {
    let texts: [[u8; 2]; 3] = kani::any();
    let [one, two, label] = texts.map(|text| text.to_vec());
    let names = [Name { place: Place(0), text: one }, Name { place: Place(3), text: two }];
    let expected = if texts[2] == texts[0] {
        Some(0)
    } else if texts[2] == texts[1] {
        Some(1)
    } else {
        None
    };
    assert_eq!(named(names.iter(), Some(&label)), expected);
    assert_eq!(named(names.iter(), None), None);
}

/// 全ての記録の位置: 派生のクラスは自分と基のクラスの記録の型だけで、実装は自分と基のクラスのインターフェイスだけ。
#[kani::proof]
#[kani::unwind(5)]
fn d3dcompiler_type_relations() {
    let at: [u32; 3] = kani::any();
    let wanted: u32 = kani::any();
    let kind = |at, base, interfaces| Type { at, shape: [0; 6], offset: 0, name: None, members: Vec::new(), under: None, base, interface_count: 0, interfaces };
    let resources = Resources { types: vec![kind(at[0], Some(1), Vec::new()), kind(at[1], None, vec![2]), kind(at[2], None, Vec::new())], ..Resources::default() };
    assert_eq!(resources.descends(0, wanted), wanted == at[0] || wanted == at[1]);
    assert_eq!(resources.descends(1, wanted), wanted == at[1]);
    assert_eq!(resources.implements(0, wanted), wanted == at[2]);
    assert!(!resources.implements(2, wanted));
}

/// 全ての割り当ての記録: 答えの語は記録の語の並べ替えで、空間と番号の無い版の番号は始まりと同じ。
#[kani::proof]
#[kani::unwind(29)]
fn d3dcompiler_bindings() {
    let words: [u32; 8] = kani::any();
    let mut bytes = [0u8; 40];
    for (to, from) in bytes.chunks_exact_mut(4).zip(words) {
        to.copy_from_slice(&from.to_le_bytes());
    }
    kani::assume(words[0] == 32);
    let body = Body::new(&bytes, 0);
    let Some(read) = read_binding(&body, false, 0) else { panic!("中身に収まる記録") };
    assert!(read.shape == [words[1], words[5], words[6], words[7], words[2], words[3], words[4]] && read.space == [0, words[5]]);
    assert!(read.name.place == Place(32) && read.name.text.is_empty());
}

/// 全ての数と大きさ: 数が増えても大きさが減っても受けられるようにはならず、0 個は先頭の 2 語、1 個はそれに要素を足した大きさから受ける。
#[kani::proof]
#[kani::unwind(4)]
fn d3dcompiler_signature_sizes() {
    let (count, size): (u32, u32) = (kani::any(), kani::any());
    let bytes = crate::guest::host_len(size);
    for (tag, least) in [(*b"ISGN", 32), (*b"OSG5", 36), (*b"PSG1", 40)] {
        assert_eq!(holds(0, tag, bytes), size >= 8);
        assert_eq!(holds(1, tag, bytes), size >= least);
        if count > 0 && holds(count, tag, bytes) {
            assert!(holds(count - 1, tag, bytes) && u64::from(count) * 24 + 8 <= u64::from(size));
        }
    }
}

/// 全ての番号: Win32 のエラーの HRESULT は失敗で、下の 16 ビットが番号。
#[kani::proof]
#[kani::unwind(1)]
fn d3dcompiler_error_results() {
    let error: u32 = kani::any();
    let result = failure(error);
    assert!(result.cast_signed() < 0 && result & 0xFFFF == error & 0xFFFF && result >> 16 == 0x8007);
}
