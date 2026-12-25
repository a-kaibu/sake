//! 面の判定と、描画の状態の Kani の証明。

use super::state::{Modes, State, supports};
use super::wic::Source;
use super::straight::{Described, judge as straight};
use super::surface::{Asked, judge};
use sake_d3d11_core::resource::{BIND_SHADER, BIND_TARGET};
use sake_vector::form;
use sake_vector::real::Real;

/// 全ての記述・形式・結び付け: 面へ直に描く描画先は、面の形式で、描く先にできる面にだけ作れる。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_straight_targets() {
    let wanted: Described = kani::any();
    let (format, bind): (u32, u32) = (kani::any(), kani::any());
    let valid: bool = kani::any();
    let dots = valid.then_some([Real::from_int(96); 2]);
    if let Ok((made, _)) = straight(wanted, dots, format, bind) {
        assert!(valid && made.code == format && matches!(made.alpha, 1 | 3) && bind != BIND_SHADER);
        assert!(matches!(format, 28 | 87) && matches!(wanted.kind, 0 | 2) && wanted.usage < 2);
    }
}

/// 全ての形式・結び付け・記述: 面のビットマップは面の形式で、選択肢は面の結び付けに合い、描く先になるのは透けを扱える形式だけ。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_surface_bitmaps() {
    let (format, bind): (u32, u32) = (kani::any(), kani::any());
    let asked: Option<Asked> = kani::any();
    if let Ok((made, options)) = judge(format, bind, asked) {
        assert!(made.code == format && options < 4);
        assert!(options & 1 == 0 || bind & BIND_TARGET != 0);
        assert!(options & 2 != 0 || bind & BIND_SHADER != 0);
        assert!(!matches!(format, 61 | 88) || (made.alpha == 3 && options & 1 == 0));
        assert!(format != 65 || made.alpha == 1);
    }
}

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

/// 全ての二つの番号: 混ぜ方は 0 から 4、長さの単位は 0 と 1 だけが置かれ、他の番号と、もう一方を置くことでは変わらない。
#[kani::proof]
#[kani::unwind(9)]
fn d2d_context_modes() {
    let [blend, unit, late, wide]: [u32; 4] = kani::any();
    assert!(Modes::PLAIN.numbers() == [0, 0]);
    let held = Modes::PLAIN.blending(blend).measuring(unit);
    let [kept, scale] = held.numbers();
    assert!(kept == if blend <= 4 { blend } else { 0 });
    assert!(scale == if unit <= 1 { unit } else { 0 });
    kani::assume(late > 4 && wide > 1);
    assert!(held.blending(late).measuring(wide) == held);
}

/// 全ての源の形式と記述: 作るビットマップの形式は記述の形式が 0 か一致するときだけで、透けの扱いは頼んだものか源のもの。
#[kani::proof]
#[kani::unwind(9)]
fn d2d_wic_bitmaps() {
    let at: usize = kani::any();
    kani::assume(at < Source::ALL.len());
    let (format, alpha): (u32, u32) = (kani::any(), kani::any());
    if let Ok(made) = Source::ALL[at].bitmap(format, alpha) {
        assert!(format == 0 || format == made.code);
        assert!(alpha == 0 || alpha == made.alpha);
        assert!(made.alpha >= 1 && made.alpha <= 3);
    }
}
