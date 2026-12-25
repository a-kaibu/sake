//! Direct2D の行列・色の規則の証明。曲線と三角関数の値は範囲外 (guest/d2dmath.golden の全てのビットの照合)。

use super::straight::{Described, judge as straight};
use super::surface::{Asked, judge};
use sake_d3d11_core::resource::{BIND_SHADER, BIND_TARGET};
use super::brush::{Linear, Look, Stops};
use super::context::Modes;
use super::device::{Device, known_device};
use super::color::{Level, Route, clamped};
use super::factory::{DPI, PLAIN_STATE, error_after_creation, known_factory, known_fill, raw, reals};
use super::ids::{CONTEXT, Class, Face, INTEROP, MEASURED, MULTITHREAD, OWNER_MEASURED, UNKNOWN, Wanted, answered, wanted};
use super::matrix::{invertible, leaning, sine_cosine};
use super::object::{Body, Group, Object, Thing};
use super::path::{Counts, Fault, Path, Step};
use super::sink::drawable;
use super::stroke::{acceptable, pattern};
use super::target::Place;
use sake::win::error::WinError;
use sake_vector::real::Real;

fn any() -> Real {
    Real::from_bits(kani::any())
}

/// 直角の倍数の正弦と余弦は正確で、回転を重ねると (正弦, 余弦) が (余弦, -正弦) へ一つずつ進む (0 の符号は正)。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_right_angles() {
    let turns = [0.0, 90.0, 180.0, 270.0, 0.0].map(|angle| sine_cosine(Real::of(angle)));
    for pair in turns.windows(2) {
        let ((s0, c0), (s1, c1)) = (pair[0], pair[1]);
        assert_eq!(s1, c0);
        assert!(c1 == -s0 || (c1 == Real::ZERO && s0 == Real::ZERO));
    }
}

/// 対角の一方が 1 で他方が有限の全ての対角行列: 0 には逆行列が無く、逆数が必ず収まる大きさ (正規化数から上) にはある。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_invertible_diagonals() {
    let (value, zero, one) = (any(), Real::ZERO, Real::ONE);
    kani::assume(value.is_finite());
    let matrix = if kani::any() { [value, zero, zero, one, zero, zero] } else { [one, zero, zero, value, zero, zero] };
    let answer = invertible(matrix);
    if value.is_zero() {
        assert!(!answer);
    }
    if value.bits() & 0x7FFF_FFFF >= 0x0080_0000 {
        assert!(answer);
    }
}

/// 全ての番号の組: 変換できるのは両方が sRGB (1) か scRGB (2) のときだけで、同じならそのまま、向きは入れ替えると逆になる。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_color_routes() {
    let (from, to): (u32, u32) = (kani::any(), kani::any());
    let known = |space: u32| space == 1 || space == 2;
    let route = Route::between(from, to);
    assert_eq!(route.is_some(), known(from) && known(to));
    assert_eq!(route == Some(Route::Same), known(from) && from == to);
    assert_eq!(route == Some(Route::Decode), Route::between(to, from) == Some(Route::Encode));
    assert_eq!(route == Some(Route::Decode), from == 1 && to == 2);
}

/// 全ての値: 0 と 1 の間の値だけがそのまま曲線へ渡り、他 (NaN を含む) は 0 か 1 の端になる。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_channel_is_clamped() {
    let value = any();
    let expected = if Real::ZERO.below(value) && value.below(Real::ONE) {
        Level::Inside(value)
    } else if Real::ONE.at_most(value) {
        Level::End(Real::ONE)
    } else {
        Level::End(Real::ZERO)
    };
    assert_eq!(clamped(value), expected);
}

/// 原点 (どちらの符号の 0 でも) の周りの傾けは、全ての係数のビット列をそのまま要素に置いて移動を持たず、係数が 0 の傾けは、有限の全ての点の
/// 周りで何も動かさない。
#[kani::proof]
#[kani::unwind(7)]
fn d2d_leaning_fixes_its_center() {
    let (first, second, zero, one) = (any(), any(), Real::ZERO, Real::ONE);
    if first.is_zero() && second.is_zero() {
        let (along, down) = (any(), any());
        assert_eq!(leaning(along, down, first, second), [one, down, along, one, zero, zero]);
    }
    kani::assume(first.is_finite() && second.is_finite());
    let [m11, m12, m21, m22, dx, dy] = leaning(zero, zero, first, second);
    assert_eq!((m11, m22), (one, one));
    assert!(m12.is_zero() && m21.is_zero() && dx.is_zero() && dy.is_zero());
}

/// 種類ごとの照会: IUnknown と自分のインターフェイスは作ったときのポインタ、ID2D1Multithread は工場だけが別のポインタで答え、答えに拒みと
/// 答えの両方があることは無い。測った IID は必ず決まった答えを持つ。
#[kani::proof]
#[kani::unwind(31)]
fn d2d_interfaces() {
    let at: usize = kani::any();
    kani::assume(at < MEASURED.len());
    let iid = MEASURED[at];
    for class in [Class::Factory, Class::Rectangle, Class::Rounded, Class::Ellipse, Class::Group, Class::Transformed, Class::Path, Class::Sink, Class::Stroke, Class::Block, Class::Device, Class::WindowTarget, Class::BitmapTarget, Class::Context, Class::Bitmap, Class::Solid, Class::Linear, Class::Stops] {
        let target = matches!(class, Class::WindowTarget | Class::BitmapTarget | Class::Context);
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
}

/// 全ての三つの呼び出しの並び: 覚えた誤りはその後の呼び出しで変わらず、Close がそれを返して数を残さない。
#[kani::proof]
#[kani::unwind(5)]
fn d2d_first_fault_stays() {
    let mut path = Path::New;
    assert!(path.open() == Ok(()));
    let mut fault = None;
    for _ in 0..3 {
        path.take(kani::any());
        let mut ended = path;
        let now = ended.close();
        if let Some(first) = fault {
            assert!(now == Err(first));
        } else if let Err(found) = now
            && (found == Fault::Argument || path.failed())
        {
            fault = Some(found);
        }
        assert!(ended.counts().is_ok() == now.is_ok());
    }
}

/// 道は一度だけ開き、一度だけ閉じる。閉じた後の呼び出しは数を変えない。
#[kani::proof]
#[kani::unwind(3)]
fn d2d_paths_open_once() {
    let mut path = Path::New;
    path.take(kani::any());
    assert!(path == Path::New);
    assert!(path.close() == Err(Fault::State));
    assert!(path.counts() == Err(Fault::State));
    assert!(path.open() == Ok(()));
    assert!(path.open() == Err(Fault::State));
    let count: u32 = kani::any();
    let closed: bool = kani::any();
    kani::assume(count < u32::MAX);
    path.take(Step::Begin(true));
    path.take(Step::Segments(count));
    path.take(Step::End(Some(closed)));
    assert!(path.counts() == Err(Fault::State));
    assert!(path.close() == Ok(()));
    let counts = path.counts();
    assert!(counts == Ok(Counts { figures: 1, segments: count + u32::from(closed) }));
    path.take(kani::any());
    assert!(path.close() == Err(Fault::State));
    assert!(path.open() == Err(Fault::State));
    assert!(path.counts() == counts);
}

/// 全ての記述と並び: 作れるのは列挙が全て知っている番号のときだけで、自分で決めた点線だけが並びを求める。決まった点線は偶数個の長さを持つ。
#[kani::proof]
#[kani::unwind(8)]
fn d2d_stroke_styles() {
    let properties: [u32; 7] = kani::any();
    let (given, count): (bool, u32) = (kani::any(), kani::any());
    let [start, end, dash, join, miter, style, offset] = properties;
    let answer = acceptable(properties, given, count);
    let known = [start, end, dash, join].iter().all(|shape| matches!(shape, 0..=3)) && matches!(style, 0..=5);
    assert!(answer == (known && if style == 5 { given && count > 0 } else { !given }));
    let [other, shift]: [u32; 2] = kani::any();
    assert!(acceptable([start, end, dash, join, other, style, shift], given, count) == answer);
    let _ = (miter, offset);
    match pattern(style) {
        Some(dashes) => assert!(style < 5 && dashes.len() % 2 == 0 && (style == 0) == dashes.is_empty()),
        None => assert!(style >= 5),
    }
}

/// 全ての種類と度合い: 工場を作れるのは二つの種類と四つの度合いだけ。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_factory_arguments() {
    let (kind, level): (u32, u32) = (kani::any(), kani::any());
    assert!(known_factory(kind, level) == (matches!(kind, 0 | 1) && matches!(level, 0..=3)));
    let error = error_after_creation(kind, level, false);
    assert!((error == WinError::FILE_NOT_FOUND) == (kind > 1 || (kind == 0 && level == 0)));
    assert!(error_after_creation(kind, level, true) == WinError::SUCCESS);
}

/// 全ての語: 図形の数と行列は、渡した語がそのまま返る。初めの描画の状態は単位行列で、画面の 1 インチの点の数は 96。
#[kani::proof]
#[kani::unwind(49)]
fn d2d_values_are_kept() {
    let (four, six): ([u32; 4], [u32; 6]) = (kani::any(), kani::any());
    assert!(raw(reals(four)) == four);
    assert!(raw(reals(six)) == six);
    let one = Real::ONE.bits();
    assert!(PLAIN_STATE == [0, 0, 0, 0, 0, 0, one, 0, 0, one, 0, 0]);
    assert!(DPI == Real::of(96.0));
}

/// 全ての塗り方の番号と、二つの図形の並びの全ての番号: 知っている塗り方は二つで、並びの後は無い。
#[kani::proof]
#[kani::unwind(4)]
fn d2d_group_sources() {
    let (mode, at, sources): (u32, u32, [u32; 2]) = (kani::any(), kani::any(), kani::any());
    assert!(known_fill(mode) == matches!(mode, 0 | 1));
    let group = Group { mode, sources: sources.to_vec() };
    let expected = match at {
        0 => Some(sources[0]),
        1 => Some(sources[1]),
        _ => None,
    };
    assert!(group.source(at) == expected);
}

/// 物の持つ参照。描画先のキューまで解く後始末の分岐が証明を大きくするので、物は放さない。
fn held(object: Object) -> Vec<u32> {
    core::mem::ManuallyDrop::new(object).holds()
}

/// 全ての番地: 工場と口。工場は何も持たず、口は道を持つ。
#[kani::proof]
#[kani::unwind(13)]
fn d2d_factory_objects_hold_their_parts() {
    let [factory, path]: [u32; 2] = kani::any();
    assert!(held(Object::Factory).is_empty());
    assert!(held(Object::Sink(path)) == [path]);
    assert!(held(Object::Made(factory, Body::Block(PLAIN_STATE))) == [factory]);
}

/// 全ての番地: 変換した図形と集まりは、工場に続けて元の図形を (同じ図形でも並びの数だけ) 持つ。
#[kani::proof]
#[kani::unwind(13)]
fn d2d_objects_hold_their_parts() {
    let [factory, source]: [u32; 2] = kani::any();
    let matrix = reals::<6>(kani::any());
    assert!(held(Object::Made(factory, Body::Transformed(source, matrix))) == [factory, source]);
    let group = Body::Group(Group { mode: 0, sources: vec![source, source] });
    assert!(held(Object::Made(factory, group)) == [factory, source, source]);
}

/// 全ての番地: 線の書式と描画の状態の他の、工場の作った物は図形。
#[kani::proof]
#[kani::unwind(7)]
fn d2d_geometries_are_told_apart() {
    let source: u32 = kani::any();
    let matrix = reals::<6>(kani::any());
    let group = core::mem::ManuallyDrop::new(Body::Group(Group { mode: 0, sources: Vec::new() }));
    assert!(group.is_geometry());
    assert!(core::mem::ManuallyDrop::new(Body::Transformed(source, matrix)).is_geometry());
    assert!(!core::mem::ManuallyDrop::new(Body::Block(PLAIN_STATE)).is_geometry());
}

/// 全ての番地: 装置は工場を持ち、装置の物は装置と、ブラシは色の並びを持つ。
#[kani::proof]
#[kani::unwind(13)]
fn d2d_device_objects_hold_their_parts() {
    let [factory, source, path]: [u32; 3] = kani::any();
    let matrix = reals::<6>(kani::any());
    assert!(held(Object::Device(Device::new(factory, None))) == [factory]);
    assert!(core::mem::ManuallyDrop::new(Object::Device(Device::new(factory, None))).outside().is_none());
    let look = Look { opacity: Real::ONE, matrix };
    let point = [Real::ZERO; 2];
    assert!(held(Object::Owned(source, Thing::Linear(Linear { look, start: point, end: point, stops: path }))) == [source, path]);
    assert!(held(Object::Owned(source, Thing::Stops(Stops { stops: Vec::new(), gamma: 0, extend: 0 }))) == [source]);
}

/// 全ての番号: 色の並びは、色が一つはあり、混ぜ方と外の塗り方が知る値のときだけ作れる。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_stop_collections() {
    let (count, gamma, extend): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    assert!(Stops::acceptable(count, gamma, extend) == (count > 0 && matches!(gamma, 0 | 1) && matches!(extend, 0..=2)));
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

/// 全ての記述: 装置を作れるかは、スレッドの使い方と調べる度合いだけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_device_properties() {
    let [threading, level, options, other]: [u32; 4] = kani::any();
    let answer = known_device([threading, level, options]);
    assert!(answer == (matches!(threading, 0 | 1) && matches!(level, 0..=3)));
    assert!(known_device([threading, level, other]) == answer);
}

/// 全ての二つの語: 置いた上限の下と上の語がそのまま返る。初めは 128 MiB。工場と元の装置は変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_device_texture_memory() {
    let [factory, low, high]: [u32; 3] = kani::any();
    let mut device = Device::new(factory, None);
    assert!(device.limited() == 128 << 20);
    device.limit(low, high);
    assert!(u32::try_from(device.limited() >> 32) == Ok(high));
    assert!(u32::try_from(device.limited() & u64::from(u32::MAX)) == Ok(low));
    assert!(device.factory == factory && device.source.is_none());
}

/// 装置と描画先で測った IID: 装置は ID2D1Device と ID2D1Device1、文脈は ID2D1DeviceContext1 に作ったときのポインタで、文脈でない描画先は ID2D1DeviceContext1 に文脈のポインタで答え、他は拒む。工場では測っていない。
#[kani::proof]
#[kani::unwind(27)]
fn d2d_device_interfaces() {
    let at: usize = kani::any();
    kani::assume(at < OWNER_MEASURED.len());
    let iid = OWNER_MEASURED[at].to_le_bytes();
    let expected = |own: bool| if own { Wanted::Face(Face::Main) } else { Wanted::Refused };
    assert!(wanted(Class::Device, iid) == Ok(expected(at < 2)));
    assert!(wanted(Class::Context, iid) == Ok(expected(at == 2)));
    assert!(wanted(Class::Factory, iid).is_err());
    for class in [Class::WindowTarget, Class::BitmapTarget] {
        let expected = if at == 2 { Wanted::Face(Face::Context) } else { Wanted::Refused };
        assert!(wanted(class, iid) == Ok(expected));
    }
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

/// 全てのビットマップのポインタ: 描く先を持たないのは文脈だけで、装置の参照の数は描く先の種類だけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn d2d_places() {
    let [kind, hwnd, bitmap]: [u32; 3] = kani::any();
    let window = core::mem::ManuallyDrop::new(Place::Window { kind, hwnd, lost: kani::any(), bitmap, inline: super::image::Image::empty() });
    assert!(window.bitmap() == (bitmap != 0).then_some(bitmap) && window.device_refs() == 5);
    let child = Place::Bitmap(bitmap);
    assert!(child.bitmap() == Some(bitmap) && child.device_refs() == 3);
    assert!(Place::Context.bitmap().is_none() && Place::Context.device_refs() == 5);
    assert!(Place::Bound(bitmap).bitmap() == Some(bitmap) && Place::Bound(bitmap).device_refs() == 5);
}

/// 全ての記述・形式・結び付け: 面へ直に描く描画先は、面の形式で、描く先にできる面にだけ作れる。
#[kani::proof]
#[kani::unwind(6)]
fn d2d_straight_targets() {
    let wanted: Described = kani::any();
    let (format, bind): (u32, u32) = (kani::any(), kani::any());
    let valid: bool = kani::any();
    let dots = valid.then_some([DPI; 2]);
    if let Ok(Ok((made, _))) = straight(wanted, dots, format, bind) {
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
    if let Ok(Ok((made, options))) = judge(format, bind, asked) {
        assert!(made.code == format && options < 4);
        assert!(options & 1 == 0 || bind & BIND_TARGET != 0);
        assert!(options & 2 != 0 || bind & BIND_SHADER != 0);
        assert!(!matches!(format, 61 | 88) || (made.alpha == 3 && options & 1 == 0));
        assert!(format != 65 || made.alpha == 1);
    }
}
