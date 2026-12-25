//! 状態の番号の証明: 初めの値の語の数と、塊の種類の覚える状態。Windows 実機との照合は guest/d3d8state.c の縦断試験。

use super::state::Key;

/// 初めの値の語の数は状態の種類で決まり、描画の状態と段の状態は数の中の番号だけにある。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_initial_values() {
    let (index, state): (u32, u32) = (kani::any(), kani::any());
    let words = |key: Key| key.initial().map(<[u32]>::len);
    assert!(words(Key::Render(index)).is_none_or(|len| len == 1 && index < 256));
    assert_eq!(words(Key::Stage(index, state)), (index < 8 && state < 30).then_some(1));
    assert_eq!(words(Key::Transform(index)), Some(16));
    assert_eq!(words(Key::Material), Some(17));
    assert_eq!((words(Key::Plane(index)), words(Key::VertexConstant(index)), words(Key::PixelConstant(index))), (Some(4), Some(4), Some(4)));
    assert_eq!((words(Key::Texture(index)), words(Key::VertexShader), words(Key::PixelShader), words(Key::Palette)), (Some(1), Some(1), Some(1), Some(1)));
    assert_eq!((words(Key::Stream(index)), words(Key::Indices)), (Some(2), Some(2)));
    assert_eq!((words(Key::Viewport), words(Key::Light(index)), words(Key::LightOn(index))), (None, None, None));
}

/// 表を引かない状態は、全ての塊 (1) が覚え、画素の塊 (2) と頂点の塊 (3) のどちらか一つだけが覚える。知らない種類は何も覚えない。
#[kani::proof]
#[kani::unwind(1)]
fn d3d8_block_kinds() {
    let (index, kind): (u32, u32) = (kani::any(), kani::any());
    let (key, own) = match kani::any::<u8>() % 9 {
        0 => (Key::VertexShader, 3),
        1 => (Key::VertexConstant(index), 3),
        2 => (Key::Light(index), 3),
        3 => (Key::LightOn(index), 3),
        4 => (Key::PixelShader, 2),
        5 => (Key::PixelConstant(index), 2),
        6 => (Key::Transform(index), 1),
        7 => (Key::Viewport, 1),
        _ => (Key::Material, 1),
    };
    assert_eq!(key.covered(kind), kind == 1 || kind == own);
}
