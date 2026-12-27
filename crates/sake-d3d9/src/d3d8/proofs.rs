//! Direct3D 8 の規則の証明: 版と振る舞いの旗、画素の並び、Lock の旗と範囲、段の数、書き換えた所の段の矩形、色の丸め、シェーダーの語。
//! Windows 実機との照合は guest/d3d8caps.c・d3d8init.c・d3d8state.c・d3d8lock.c・d3d8reset.c の縦断試験。

use super::adapter::TABLES;
use sake_d3d9_core::d3d8::adapter::{DepthQuery, DeviceType, SampleQuery, TypeQuery};
use super::bind::within;
use super::buffer::placeable;
use super::factory::accepts;
use super::image::Shape;
use sake_d3d9_core::d3d8::render::stage_key;
use sake_d3d9_core::d3d8::state::Fixed;
use super::settle::{settled_count};
use sake_d3d9_core::common::{Answer, is_transform};

/// A8R8G8B8・R5G6B5・DXT1 のどれか。塊の一辺が 1 と 4、塊のバイト数が 2・4・8 の形式を含む。
fn any_format() -> u32 {
    match kani::any::<u8>() % 3 {
        0 => 21,
        1 => 23,
        _ => 0x3154_5844,
    }
}

/// `format` の、任意の大きさの形。
fn any_shape(format: u32) -> Shape {
    Shape { format, usage: 0, pool: 0, samples: 0, width: kani::any(), height: kani::any(), depth: kani::any() }
}

/// Direct3DCreate8 が受ける版は 120・220・221 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_versions() {
    let version: u32 = kani::any();
    assert_eq!(accepts(version), version == 120 || version == 220 || version == 221);
}

/// 裏の面の数は 1 から 3 で、写す出し方では 1。受ける数は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_back_counts() {
    let (asked, swap): (u32, u32) = (kani::any(), kani::any());
    let Some(count) = settled_count(asked, swap) else {
        assert!(swap == 0 || swap > 4);
        return;
    };
    let most = if swap <= 2 { 3 } else { 1 };
    assert!((1..=most).contains(&count));
    assert!(!(1..=most).contains(&asked) || count == asked);
    assert!(asked <= most || count == most);
}

/// バッファは SCRATCH に置けず、MANAGED は D3DUSAGE_DYNAMIC を受けない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_buffer_usages() {
    let (usage, pool): (u32, u32) = (kani::any(), kani::any());
    if placeable(usage, pool) {
        assert!(pool <= 2);
        assert!(usage & 0xFFFF_FC07 == 0);
        assert!(pool != 1 || usage & 0x200 == 0);
    } else {
        assert!(usage != 0 || pool > 2);
    }
}

/// 変換の番号は、見る・映す・テクスチャの八つ・世界の 256 個。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_transforms() {
    let state: u32 = kani::any();
    let world = state.checked_sub(256).is_some_and(|index| index < 256);
    let texture = state.checked_sub(16).is_some_and(|stage| stage < 8);
    assert_eq!(is_transform(state), state == 2 || state == 3 || world || texture);
}

/// 段と流れの番号は数より小さいものだけ、段の状態は 8 段の 30 個だけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_state_numbers() {
    let (index, count): (u32, u32) = (kani::any(), kani::any());
    let taken = within("d3d8", index, count);
    assert_eq!(taken.is_ok(), index < count);
    std::mem::forget(taken);
    let (stage, state): (u32, u32) = (kani::any(), kani::any());
    let key = stage_key(sake::win::args::Index(stage), sake::win::args::Number(state));
    assert_eq!(key.is_some(), stage < 8 && state < 30);
    assert!(key.is_none() || matches!(key, Some(Fixed::Stage(at, number)) if (at, number) == (stage, state)));
}

/// 表示モードは数より小さい番号の全てにあり、大きさは 0 でなく、後ろの半分が R5G6B5。
#[kani::proof]
#[kani::unwind(32)]
fn d3d8_display_modes() {
    let index: u32 = kani::any();
    let count = TABLES.mode_count();
    let made = TABLES.mode(index);
    assert_eq!(made.is_some(), index < count);
    if let Some([width, height, rate, format]) = made {
        assert!(width >= 640 && height >= 480 && rate > 0);
        assert_eq!(format, if index < count / 2 { 22 } else { 23 });
    }
}

/// 実機が受けるのは HAL (1) と REF (2) の装置だけで、標本の数は 16 まで。GetDeviceCaps の答えは種類 5 まである。
#[kani::proof]
#[kani::unwind(90)]
fn d3d8_adapter_answers() {
    let (kind, display, format): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let real = kind == 1 || kind == 2;
    match kani::any::<u8>() % 4 {
        0 => assert_eq!(TABLES.adapter_caps(DeviceType(kind)).is_some(), kind <= 5),
        1 => assert!(TABLES.device_type(TypeQuery { device: DeviceType(kind), display, back: format, windowed: kani::any() }) != Some(Answer::Ok) || real),
        2 => assert!(TABLES.depth_match(DepthQuery { device: DeviceType(kind), display, target: kani::any(), depth: format }) != Some(Answer::Ok) || real),
        _ => {
            let count: u32 = kani::any();
            assert!(TABLES.samples(SampleQuery { device: DeviceType(kind), format, windowed: kani::any(), count }) != Some(Answer::Ok) || (count <= 16 && real));
        }
    }
}

