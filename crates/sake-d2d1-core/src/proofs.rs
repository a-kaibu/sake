//! 面の判定と、描画の状態の Kani の証明。

use super::arguments::{Factory, drawable, known_factory, known_fill, succeeds_quietly};
use super::state::{Modes, Shape, State};
use super::wic::{Named, Source};
use super::stops::{LegacyAsked, legacy_acceptable};
use super::straight::{Described, judge as straight};
use super::surface::{Asked, Surface, judge};
use sake_d3d11_core::resource::{BIND_SHADER, BIND_TARGET};
use sake_vector::form;
use sake_vector::real::Real;
use crate::interfaces::{CONTEXT, Class, Face, INTEROP, MEASURED, MULTITHREAD, NEWER_MEASURED, OWNER_MEASURED, UNKNOWN, Wanted, answered, wanted};

/// 全ての記述・形式・結び付け: 面へ直に描く描画先は、面の形式で、描く先にできる面にだけ作れる。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_straight_targets() {
    let wanted: Described = kani::any();
    let (format, bind): (u32, u32) = (kani::any(), kani::any());
    let valid: bool = kani::any();
    let dots = valid.then_some([Real::from_int(96); 2]);
    if let Ok((made, _)) = straight(wanted, dots, Surface { format, bind }) {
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
    if let Ok((made, options)) = judge(Surface { format, bind }, asked) {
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
    let [has, wanted]: [u32; 2] = kani::any();
    let shape = Shape { kind: held, format, usage: has };
    assert!(shape.supports(Shape { kind: 0, format: form::Format { code: 0, alpha: 0 }, usage: 0 }));
    let same = |asked: u32, held: u32| asked == 0 || asked == held;
    let expected = same(kind, if held == 0 { 2 } else { held }) && same(code, format.code) && same(alpha, format.alpha);
    assert!(shape.supports(Shape { kind, format: form::Format { code, alpha }, usage: wanted }) == (expected && wanted & !has == 0));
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
    if let Ok(made) = Source::ALL[at].bitmap(Named { format, alpha }) {
        assert!(format == 0 || format == made.code);
        assert!(alpha == 0 || alpha == made.alpha);
        assert!(made.alpha >= 1 && made.alpha <= 3);
    }
}

/// 種類ごとの照会: IUnknown と自分のインターフェイスは作ったときのポインタ、ID2D1Multithread は工場だけが別のポインタで答え、答えに拒みと
/// 答えの両方があることは無い。測った IID は必ず決まった答えを持つ。
#[kani::proof]
#[kani::unwind(31)]
fn d2d_interfaces() {
    for class in [Class::Factory, Class::Rectangle, Class::Rounded, Class::Ellipse, Class::Group, Class::Transformed, Class::Path, Class::Sink, Class::Stroke, Class::Block, Class::Device, Class::Bitmap, Class::Solid, Class::Linear, Class::Stops, Class::Renderer, Class::Layer] {
        measured_answers(class, false);
    }
}

/// 描画先の照会: 上の決まりに加えて、ID2D1DeviceContext と ID2D1GdiInteropRenderTarget にも答える。
#[kani::proof]
#[kani::unwind(31)]
fn d2d_target_interfaces() {
    for class in [Class::WindowTarget, Class::BitmapTarget, Class::DcTarget, Class::WicTarget, Class::Context] {
        measured_answers(class, true);
    }
}

/// 種類 `class` (描画先なら `target`) の、測った IID の答え。
fn measured_answers(class: Class, target: bool) {
    let at: usize = kani::any();
    kani::assume(at < MEASURED.len());
    let iid = MEASURED[at];
    let own = iid == UNKNOWN || answered(class).contains(&iid);
    let expected = if own {
        Wanted::Face(Face::Main)
    } else if iid == MULTITHREAD && class == Class::Factory {
        Wanted::Face(Face::Multithread)
    } else if target && iid == CONTEXT {
        Wanted::Face(Face::Context)
    } else if target && iid == INTEROP {
        Wanted::Face(Face::Interop)
    } else {
        Wanted::Refused
    };
    assert!(wanted(class, iid.to_le_bytes()) == Ok(expected));
}

/// 新しい版の IID: 工場は初めの 6 個、装置は次の 6 個、文脈は残りの 6 個に作ったときのポインタで答え、WIC の描画先は文脈の版に作ったときのポインタで、他の文脈でない描画先は文脈のポインタで答え、他は拒む。
#[kani::proof]
#[kani::unwind(27)]
fn d2d_newer_interfaces() {
    let at: usize = kani::any();
    kani::assume(at < NEWER_MEASURED.len());
    let iid = NEWER_MEASURED[at].to_le_bytes();
    let expected = |own: bool| if own { Wanted::Face(Face::Main) } else { Wanted::Refused };
    assert!(wanted(Class::Factory, iid) == Ok(expected(at < 6)));
    assert!(wanted(Class::Device, iid) == Ok(expected((6..12).contains(&at))));
    assert!(wanted(Class::Context, iid) == Ok(expected(at >= 12)));
    assert!(wanted(Class::WicTarget, iid) == Ok(expected(at >= 12)));
    let target = if at >= 12 { Wanted::Face(Face::Context) } else { Wanted::Refused };
    assert!(wanted(Class::WindowTarget, iid) == Ok(target));
    assert!(wanted(Class::BitmapTarget, iid) == Ok(target));
}

/// 装置と描画先で測った IID: 装置は ID2D1Device と ID2D1Device1、文脈は ID2D1DeviceContext1 に作ったときのポインタで、WIC の描画先は ID2D1DeviceContext1 に作ったときのポインタで、他の文脈でない描画先は文脈のポインタで答え、他は拒む。工場も拒む。
#[kani::proof]
#[kani::unwind(27)]
fn d2d_device_interfaces() {
    let at: usize = kani::any();
    kani::assume(at < OWNER_MEASURED.len());
    let iid = OWNER_MEASURED[at].to_le_bytes();
    let expected = |own: bool| if own { Wanted::Face(Face::Main) } else { Wanted::Refused };
    assert!(wanted(Class::Device, iid) == Ok(expected(at < 2)));
    assert!(wanted(Class::Context, iid) == Ok(expected(at == 2)));
    assert!(wanted(Class::Factory, iid) == Ok(Wanted::Refused));
    assert!(wanted(Class::WicTarget, iid) == Ok(expected(at == 2)));
    for class in [Class::WindowTarget, Class::BitmapTarget, Class::DcTarget] {
        let expected = if at == 2 { Wanted::Face(Face::Context) } else { Wanted::Refused };
        assert!(wanted(class, iid) == Ok(expected));
    }
}

/// 全ての塗り方の番号: 知っている塗り方は二つ。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_fill_modes() {
    let mode: u32 = kani::any();
    assert!(known_fill(mode) == matches!(mode, 0 | 1));
}

/// 全ての種類と度合い: 工場を作れるのは二つの種類と四つの度合いだけ。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_factory_arguments() {
    let (kind, level): (u32, u32) = (kani::any(), kani::any());
    assert!(known_factory(Factory { kind, level }) == (matches!(kind, 0 | 1) && matches!(level, 0..=3)));
    assert!(!succeeds_quietly(Factory { kind, level }, false) == (kind > 1 || (kind == 0 && level == 0)));
    assert!(succeeds_quietly(Factory { kind, level }, true));
}

/// 全ての弧の記述: 受けるかは半径の符号と列挙だけで決まり、点と傾きでは変わらない。負の NaN と -0 は受ける。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_arcs() {
    let [x, y, width, height, tilt, sweep, size]: [u32; 7] = kani::any();
    let answer = drawable([x, y, width, height, tilt, sweep, size]);
    assert!(drawable([0, 0, width, height, 0, sweep, size]) == answer);
    let negative = |radius: u32| radius > 0x8000_0000 && radius <= 0xFF80_0000;
    assert!(answer == (!negative(width) && !negative(height) && matches!(sweep, 0 | 1) && matches!(size, 0 | 1)));
}

/// 全ての番号: 色の並びは、色が一つはあり、混ぜ方と外の塗り方が知る値のときだけ作れる。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_stop_collections() {
    let (count, gamma, extend): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    assert!(legacy_acceptable(LegacyAsked { count, gamma, extend }) == (count > 0 && matches!(gamma, 0 | 1) && matches!(extend, 0..=2)));
}
