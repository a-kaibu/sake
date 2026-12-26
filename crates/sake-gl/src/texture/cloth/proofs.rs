//! テクスチャを貼る計算の Kani の証明: 画素の番号が画像と縁の中に、速い掛け算がバイトに収まる。

use super::Quick;
use crate::texture::object::Wrap;
use crate::texture::weave::{between, nearest};

/// 画素の番号は、繰り返すなら画像の中、止めるなら縁まで。
#[kani::proof]
#[kani::unwind(4)]
fn gl_texture_columns() {
    let at: f32 = kani::any();
    kani::assume(!at.is_nan());
    for size in [1u32, 4, 1024] {
        let within = |column: i64, edge: i64| -edge <= column && column < i64::from(size) + edge;
        assert!(within(nearest(at, size, Wrap::Repeat), 0) && within(nearest(at, size, Wrap::Clamp), 0));
        let (low, high, _) = between(at, size, Wrap::Repeat);
        assert!(within(low, 0) && within(high, 0));
        let (low, high, part) = between(at, size, Wrap::Clamp);
        assert!(within(low, 1) && within(high, 1) && high == low + 1 && 0.0 <= part && part <= 1.0);
    }
}

/// 速い道の成分は、テクスチャのバイトを超えない。そのままの道は同じバイト。
#[kani::proof]
#[kani::unwind(1)]
fn gl_texture_quick() {
    let (color, texel, smooth): (f32, u8, bool) = kani::any();
    kani::assume(0.0 <= color && color <= 255.0);
    assert!(Quick::Times { smooth }.channel(color, texel) <= texel);
    assert!(Quick::Copy.channel(color, texel) == texel);
    assert!(Quick::Whole.channel(color, texel) == texel.saturating_sub(1));
}
