//! 描画の状態の写し方と、IsSupported の証明。

use super::*;

/// 全ての記述: 語の並びにすると元の並びに戻る。
#[kani::proof]
#[kani::unwind(49)]
fn d2d_states_round_trip() {
    let words: [u32; 12] = kani::any();
    assert!(State::new(words).words() == words);
}

/// 全ての記述の組: 戻した滑らかさは必ず知る値で、知らない値を頼むと元のまま残る。印と変換は頼んだとおり。
#[kani::proof]
#[kani::unwind(25)]
fn d2d_states_keep_known_modes() {
    let (held, asked) = (State::new(kani::any()), State::new(kani::any()));
    kani::assume(held.smoothing <= 1 && held.text <= 3);
    let after = held.restored(asked);
    assert!(after.smoothing <= 1 && after.text <= 3);
    assert!(after.smoothing == if asked.smoothing < 2 { asked.smoothing } else { held.smoothing });
    assert!(after.text == if asked.text < 4 { asked.text } else { held.text });
    assert!(after.tags == asked.tags && after.matrix == asked.matrix);
}

/// 全ての描画先と頼み: 何も頼まなければ必ず合い、頼んだ番号は一つでも違えば合わない。種類を頼まずに作った描画先は D2D1_RENDER_TARGET_TYPE_HARDWARE。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_supported_targets() {
    let (held, format) = (kani::any::<u32>(), form::Format { code: kani::any(), alpha: kani::any() });
    let [kind, code, alpha]: [u32; 3] = kani::any();
    assert!(supports((held, format), [0; 3]));
    let same = |asked: u32, held: u32| asked == 0 || asked == held;
    let expected = same(kind, if held == 0 { 2 } else { held }) && same(code, format.code) && same(alpha, format.alpha);
    assert!(supports((held, format), [kind, code, alpha]) == expected);
}
