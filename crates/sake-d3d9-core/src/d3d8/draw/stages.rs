//! 描画が使う段。

use smallvec::SmallVec;

use super::stages_on;
use crate::d3d8::state::{Key, STAGE_COUNT, State};

/// 段ごとに一つずつの並び。段の数 ([`STAGE_COUNT`] の 8) までしか無いので、ヒープに置かない。
pub(in crate::d3d8) type Bound<T> = SmallVec<[T; 8]>;

/// 状態 `state` の使う段ごとの、据えたテクスチャのオブジェクト (0 は無い)。
///
/// # 契約
/// - 後: 段の順のオブジェクト @test(sake::guests d3d8scene::the_default_host_matches_windows)
#[must_use]
pub fn bound(state: &State) -> Bound<u32> {
    // 画素シェーダーは段の演算を読まず、どの段のテクスチャも標本できる。
    let used = if state.word(Key::PixelShader, 0) == 0 { stages_on(state) } else { STAGE_COUNT };
    (0..used).map(|stage| state.word(Key::Texture(stage), 0)).collect()
}
