//! ID3DBlob と反映の照会の番号と、反映の名前の引き方。ゲストのメモリとヒープは範囲外 (guest/d3dbox.golden・d3dreflect.golden)。

use sake::win::ole32::com::Counted;

use super::blob::{Blob, answers};
use super::body::Place;
use super::reflect::{answers as reflects, made_by, named};
use super::resources::Name;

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
