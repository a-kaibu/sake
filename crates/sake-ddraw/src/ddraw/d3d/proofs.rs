//! Direct3D 7 の装置の状態と、HAL の装置の一対一の写しの証明。

/// 装置の持つ本体の参照は、ソフトウェアの装置が 6、ハードウェアの装置が 7。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_device_holds() {
    use super::super::Rasterizer;
    let rasterizer = match kani::any::<u8>() % 4 {
        0 => Rasterizer::Rgb,
        1 => Rasterizer::Mmx,
        2 => Rasterizer::Hal,
        _ => Rasterizer::Tnl,
    };
    let holds = rasterizer.holds();
    assert_eq!(holds, if matches!(rasterizer, Rasterizer::Rgb | Rasterizer::Mmx) { 6 } else { 7 });
}

/// レンダーステートの既定: 描く仕組みに依らず同じステートが有効で、値が違うのはハードウェアの装置の 2 と 40 だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_state_defaults() {
    use super::super::Rasterizer;
    use super::super::tables::state_default;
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
    use super::hal::pixel_edge;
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
    use super::hal::texel_edge;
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

/// シーンの出入り: 四つの組で、答えが DD_OK なのは中と外が変わるときだけで、断っても状態は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_scenes_open_and_close() {
    let (inside, begin): (bool, bool) = kani::any();
    let (after, answer) = super::device::scene(inside, begin);
    assert_eq!(after, begin);
    assert_eq!(answer, if inside != begin { 0 } else if begin { 0x8876_02f8 } else { 0x8876_02f9 });
}

/// テクスチャのステージの書き込み: 任意のステートで自らを必ず書き、他を書くのは ADDRESS (12) の両軸だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_stage_writes() {
    let index: u32 = kani::any();
    let [own, u, v] = super::super::tex::written(index);
    assert_eq!(own, Some(index));
    assert_eq!((u, v), if index == 12 { (Some(13), Some(14)) } else { (None, None) });
}

/// テクスチャのステージの既定: 任意の段とステートで、段による違いは COLOROP (1) と ALPHAOP (4) だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_stage_defaults() {
    let (stage, state): (u32, u32) = kani::any();
    let value = super::super::texstate_default(stage, state);
    if stage != 0 && (state == 1 || state == 4) {
        assert_eq!(value, 1);
    } else {
        assert_eq!(value, super::super::texstate_default(0, state));
    }
    if state == 0 || state > 21 {
        assert_eq!(value, if state == 0 { 0xffff_ffff } else { 0 });
    }
}

/// 三角形の並びは (n + 1) / 3 個の三角形の頂点を使い、渡した数より多く使うのは 3 で割って 2 余るときの一つだけ。索引つきの点は描かない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lists_read_whole_triangles() {
    use super::figures::Reading;
    let (kind, count, picks, at): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    kani::assume(count < u32::MAX && picks < u32::MAX);
    let used = |given: u32| if kind == 4 { if given % 3 == 2 { given + 1 } else { given - given % 3 } } else { given };
    match Reading::of(kind, count, None) {
        Some(reading) => assert!((1..=6).contains(&kind) && (reading.count, reading.used, reading.indices) == (count, used(count), None)),
        None => assert!(!(1..=6).contains(&kind)),
    }
    match Reading::of(kind, count, Some((at, picks))) {
        Some(reading) => assert!((2..=6).contains(&kind) && (reading.count, reading.used, reading.indices) == (count, count, Some((at, used(picks))))),
        None => assert!(!(2..=6).contains(&kind)),
    }
}

/// ビューポートの左下の隅は、w の逆数に依らず、左と下の境から 10^-6 を丸めた分より離れない。
#[kani::proof]
#[kani::unwind(7)]
fn ddraw_the_corner_of_a_viewport_is_nudged() {
    use sake_raster::soft3d::clip::Screen;
    let (left, top, width, height): (u8, u8, u16, u16) = (kani::any(), kani::any(), kani::any(), kani::any());
    let rhw: f32 = kani::any();
    kani::assume(rhw.is_finite() && height <= 4096);
    let screen = Screen::of(&[left.into(), top.into(), width.into(), height.into(), 0, 0]);
    let [x, y] = screen.placed([0.0, 0.0], rhw);
    let (left, bottom) = (f32::from(left), f32::from(u16::from(top) + height));
    assert!(left <= x && x <= left + 2.0e-6);
    assert!(bottom <= y && y <= bottom + 2.0e-6);
}
