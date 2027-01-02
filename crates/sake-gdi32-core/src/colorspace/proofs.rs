//! 論理的な色空間の証明。

use sake_winapi::encoding::Encoding;
use super::{ColorSpace, ICM_NOT_ENABLED, LENGTH_A, LENGTH_W, Transform, checked, told_words, selected_error};
use sake_winapi::error::WinError;

/// LOGCOLORSPACE の見出し: 任意の 17 語で、受けるのは測った署名・版・大きさ・種類・意図のときだけで、残りの語は変わらない。
#[kani::proof]
#[kani::unwind(18)]
fn gdi_color_space_head() {
    let head: [u32; 17] = kani::any();
    let length: u32 = kani::any();
    let space = checked(head, length);
    let kind = head[3] == 0 || head[3] == 0x7352_4742 || head[3] == 0x5769_6E20;
    let intent = head[4] == 1 || head[4] == 2 || head[4] == 4 || head[4] == 8;
    assert_eq!(space.is_some(), head[0] == 0x5053_4F43 && head[1] == 0x400 && head[2] == length && kind && intent);
    if let Some(space) = space {
        assert_eq!((space.kind, space.intent), (head[3], head[4]));
        assert_eq!(space.profiled(), head[3] != 0);
        let at: usize = kani::any();
        kani::assume(at < 12);
        assert_eq!(space.shape[at], head[5 + at]);
    }
}

/// SetColorSpace の最後のエラー: 同じ色空間なら変えず、色の管理を ON にしたことの無い DC の、標準でない色空間のときだけ ERROR_ICM_NOT_ENABLED。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_color_space_selected() {
    let (same, managed, standard): (bool, bool, bool) = kani::any();
    let error = selected_error(same, managed, standard);
    assert_eq!(error.is_none(), same);
    assert_eq!(error == Some(ICM_NOT_ENABLED), !same && !managed && !standard);
    assert_eq!(error == Some(WinError::SUCCESS), !same && (managed || standard));
}

/// 色の変換の作り方: 任意の色空間で、作れないのは標準でも名前のあるものでもなく、端点とガンマの全てが 0 のときだけ。
#[kani::proof]
#[kani::unwind(13)]
fn gdi_color_transform() {
    let space = ColorSpace { kind: kani::any(), intent: kani::any(), shape: kani::any() };
    let stock: bool = kani::any();
    let made = space.transform(stock);
    assert_eq!(made == Transform::Ready, stock);
    assert_eq!(made == Transform::Named, !stock && space.kind != 0);
    let at: usize = kani::any();
    kani::assume(at < 12);
    if !stock && space.kind == 0 && space.shape[at] == 0 {
        assert!(made == Transform::Invalid || made == Transform::Unmeasured);
    }
    if !stock && space.kind == 0 && space.shape[at] != 0 {
        assert!(made == Transform::Denied || made == Transform::Unmeasured);
    }
}

/// 答える見出しは、作るときに受ける見出しのまま: 任意の受けた色空間と A・W で、並べた 17 語が受けた 17 語と同じ (大きさの語は A か W の長さ)。
#[kani::proof]
#[kani::unwind(18)]
fn gdi_color_space_told() {
    let head: [u32; 17] = kani::any();
    let made = if kani::any() { Encoding::Wide } else { Encoding::Ansi };
    let encoding = if kani::any() { Encoding::Wide } else { Encoding::Ansi };
    let length = |encoding: Encoding| encoding.pick(LENGTH_A, LENGTH_W);
    let Some(space) = checked(head, length(made)) else { return };
    let told = told_words(&space, encoding);
    let at: usize = kani::any();
    kani::assume(at < 17);
    assert_eq!(told[at], if at == 2 { length(encoding) } else { head[at] });
}
