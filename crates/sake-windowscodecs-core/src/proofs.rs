//! 引数の受け方の性質。Windows 実機との照合は guest/wicbitmap.c と guest/wicedge.c。

use sake_image::{Size, Turn};

use super::buffer::{Lines, aligned, cached, scaled, wide_enough};
use super::holds::Kind;
use super::lock::{Access, Locks};
use super::rect::{Wish, clipped, cut, extent, inside, turned};
use super::mapping::{GRANULARITY, Pixels};
use super::refusal::Refusal;
use super::seek::{Cursor, Origin, Part, Stretch, moved, within};
use super::turned::Plan;
use super::words::{Halves, supplied};
use sake_image::Format;

/// 任意の大きさ。
fn any_size() -> Size {
    Size { width: kani::any(), height: kani::any() }
}

/// 任意の据え付け。
fn any_locks() -> Locks {
    match kani::any::<u8>() % 3 {
        0 => Locks::Free,
        1 => Locks::Exclusive,
        _ => Locks::Shared(kani::any()),
    }
}

/// 全ての矩形と絵で: 受けるのは絵に収まる空でない矩形だけで、二つの規則の違いは負の値の答えだけ。
#[kani::proof]
#[kani::unwind(5)]
fn wic_rectangles_are_checked() {
    let words: [i32; 4] = kani::any();
    let size = any_size();
    let [x, y, w, h] = words.map(i64::from);
    let negative = x < 0 || y < 0 || w < 0 || h < 0;
    let fits = !negative && w > 0 && h > 0 && x + w <= i64::from(size.width) && y + h <= i64::from(size.height);
    let answer = inside(words, size);
    assert_eq!(answer.is_ok(), fits);
    assert_eq!(answer == Err(Refusal::ValueOverflow), negative);
    if let Ok(rect) = answer {
        assert!(i64::from(rect.x) == x && i64::from(rect.y) == y && i64::from(rect.size.width) == w && i64::from(rect.size.height) == h);
    }
    assert_eq!(clipped(words, size), answer.map_err(|_| Refusal::InvalidArgument));
    match extent(words) {
        Ok(size) => assert!(i64::from(size.width) == w && i64::from(size.height) == h),
        Err(refused) => assert!(refused == Refusal::InvalidArgument && (w < 0 || h < 0)),
    }
}

/// 16 行までの全ての幅で: 受けた置き場には全ての行が入り、行は重ならない。切り上げた行の幅は一番小さい 4 の倍数。
#[kani::proof]
#[kani::unwind(5)]
fn wic_buffers_hold_the_rows() {
    let (row, stride, height, size): (u32, u32, u32, u32) = kani::any();
    let row = u64::from(row);
    let y: u32 = kani::any();
    kani::assume(y < height && height <= 16);
    let lines = Lines { row, stride, height };
    if wide_enough(row, stride).is_ok() && lines.long_enough(size).is_ok() {
        let start = u64::from(stride) * u64::from(y);
        assert!(start + row <= u64::from(size));
        assert!(row <= u64::from(stride));
        assert!(start + row <= lines.span());
    }
    assert_eq!(Lines { row, stride, height: 0 }.span(), 0);
    match aligned(row) {
        Ok(wide) => assert!(wide % 4 == 0 && u64::from(wide) >= row && u64::from(wide) - row < 4),
        Err(refused) => assert!(refused == Refusal::ValueOverflow && row > 0xFFFF_FFFC),
    }
}

/// 全ての語で: 受けるのは下の 28 ビットが 1 か 2 のときだけ。
#[kani::proof]
#[kani::unwind(5)]
fn wic_cache_options() {
    let option: u32 = kani::any();
    let low = option << 4 >> 4;
    let expected = match low {
        1 => Ok(false),
        2 => Ok(true),
        0 => Err(Refusal::InvalidArgument),
        _ => Err(Refusal::OutOfMemory),
    };
    assert_eq!(cached(option), expected);
}

/// 全ての範囲で: 受けた範囲は空でなく源に収まり、源の中の範囲はそのまま。
#[kani::proof]
#[kani::unwind(5)]
fn wic_ranges_are_cut() {
    let (start, count, length): (u32, u32, u32) = kani::any();
    let (first, wide) = (i64::from(start.cast_signed()), i64::from(count.cast_signed()));
    let end = first + wide;
    match cut(Wish { start, count }, length) {
        Ok((at, kept)) => {
            assert!(i64::from(at) == first.max(0) && kept > 0 && i64::from(kept) <= wide);
            assert_eq!(i64::from(at) + i64::from(kept), end.min(i64::from(length)));
        }
        Err(refused) => {
            assert!(wide <= 0 || end <= 0 || first.max(0) >= i64::from(length) || end > 0x7FFF_FFFF);
            assert!(refused == Refusal::InvalidArgument || refused == Refusal::ValueOverflow);
        }
    }
}

/// 全ての状態と旗で: 書く据え付けは他の据え付けと並ばず、足して外せば元に戻る。
#[kani::proof]
#[kani::unwind(5)]
fn wic_locks_exclude_writers() {
    let flags: u32 = kani::any();
    let before = any_locks();
    let Ok(access) = Access::of(flags) else {
        assert_eq!(flags & 3, 0);
        return;
    };
    match before.locked(access) {
        Ok(after) => {
            assert!(before == Locks::Free || (!access.write && matches!(before, Locks::Shared(_))));
            assert_eq!(after == Locks::Exclusive, access.write);
            assert!(after != Locks::Free);
            assert_eq!(after.unlocked(), before);
        }
        Err(refused) => {
            assert!(refused == Refusal::AlreadyLocked);
            assert!(access.write || before == Locks::Exclusive || matches!(before, Locks::Shared(count) if count.get() == u32::MAX));
        }
    }
}

/// 絵に収まる全ての矩形で: 語の計算は [`Turn::source`] の矩形と同じ。
#[kani::proof]
#[kani::unwind(5)]
fn wic_turned_words() {
    let (options, under): (u32, Size) = (kani::any(), any_size());
    let turn = Turn::of_options(options);
    let words: [i32; 4] = kani::any();
    if let Ok(shown) = inside(words, turn.size(under)) {
        let source = turn.source(under, shown);
        assert!(source.is_some());
        // 元の絵の位置が 31 ビットに収まるとき。
        if let Some(rect) = source {
            if rect.x <= 0x7FFF_FFFF && rect.y <= 0x7FFF_FFFF {
                assert_eq!(inside(turned(words, turn, under), under), Ok(rect));
            }
        }
    }
}

/// 全ての源の種類で: 形式を変える物は変えない物より参照を減らさず、数は一つから四つ。
#[kani::proof]
#[kani::unwind(4)]
fn wic_references_are_counted() {
    let kind = match kani::any::<u8>() % 3 {
        0 => Kind::Bitmap,
        1 => Kind::Clipper,
        _ => Kind::Filter,
    };
    for holds in [Kind::converter_holds, Kind::turner_holds, Kind::scaler_holds] {
        let (kept, changed) = (holds(kind, false), holds(kind, true));
        assert!(1 <= kept && kept <= changed && changed <= 4);
    }
    assert!(kind.scaler_holds(true) - kind.scaler_holds(false) == if kind == Kind::Bitmap { 2 } else { 1 });
}

/// 全ての幅と、知っている全てのビット数で: 受けた絵の行の幅と高さの積は 32 ビットに収まり、断るのは収まらないときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn wic_scaled_sizes() {
    let bits = [1u8, 2, 4, 8, 16, 24, 32, 48, 64][usize::from(kani::any::<u8>() % 9)];
    let width: u32 = kani::any();
    let height: u32 = kani::any();
    kani::assume(height <= 16 || height == u32::MAX);
    let row = u64::from(width) * u64::from(bits);
    let stride = row.div_ceil(32) * 4;
    let fits = row <= 0x7FFF_FFF8 && stride * u64::from(height) <= u64::from(u32::MAX);
    assert_eq!(scaled(bits, Size { width, height }), if fits { Ok(()) } else { Err(Refusal::ValueOverflow) });
}

/// 読みは源の矩形の行を、上から一度ずつ覆う。
#[kani::proof]
#[kani::unwind(20)]
fn turned_reads_cover_every_row() {
    let under = any_size();
    kani::assume(under.width <= 16 && under.height <= 16);
    let plan = Plan::new(Turn::of_options(kani::any()), Format::Gray8, [0, 0, kani::any::<u8>().into(), kani::any::<u8>().into()], under);
    kani::assume(plan.from.size.height <= 16 && plan.from.size.width <= 16);
    let mut done = 0;
    let mut rows = 0_u32;
    while let Ok(Some(piece)) = plan.piece(done) {
        assert_eq!(piece.rect.y, plan.from.y.wrapping_add(rows));
        rows += piece.rect.size.height;
        done = plan.after(done, piece);
    }
    assert_eq!(rows, plan.from.size.height);
}

/// 任意の起点。
fn any_origin() -> Origin {
    match kani::any::<u8>() % 3 {
        0 => Origin::Start,
        1 => Origin::Here,
        _ => Origin::End,
    }
}

/// 位置 `at`・大きさ `size` の流れの、`origin` の指す位置。
fn base_of(origin: Origin, at: u64, size: u64) -> u64 {
    match origin {
        Origin::Start => 0,
        Origin::Here => at,
        Origin::End => size,
    }
}

/// 全ての位置・大きさ・移動量で: 動いた先は 128 ビットの足し算と同じで、メモリの流れは大きさ以下、一部の流れは在る分以下に収まる。
/// 断りの種類は、負か大きすぎる位置と、終わりより先で違う。
#[kani::proof]
#[kani::unwind(9)]
fn wic_stream_moves() {
    let (origin, by): (Origin, i64) = (any_origin(), kani::any());
    assert_eq!(Origin::of(origin.word()), Ok(origin));
    let word: u32 = kani::any();
    assert_eq!(Origin::of(word).is_ok(), word < 3);
    let (at, size): (u64, u64) = (kani::any(), kani::any());
    let base = base_of(origin, at, size);
    let sum = i128::from(base) + i128::from(by);
    let fits = sum >= 0 && sum < 1 << 63;
    assert_eq!(moved(base, by).map(i128::from), if fits { Some(sum) } else { None });

    let (start, under): (u64, u64) = (kani::any(), kani::any());
    let there = Stretch { start, size }.present(under);
    assert_eq!(there.is_none(), start > under);
    let there = there.unwrap_or(0);
    assert!(there <= size && (there == size || start > under || there == under - start));
    let part = Part { at, size, present: there };
    match part.sought(origin, by) {
        Ok(to) => assert!(to <= there && (i128::from(to) == sum || (origin == Origin::End && there < size && to == there))),
        Err(refusal) => assert_eq!(refusal, if fits { Refusal::ValueOutOfRange } else { Refusal::ValueOverflow }),
    }

    let (count, left): (u32, u64) = (kani::any(), kani::any());
    assert_eq!(u64::from(within(count, left)), left.min(u64::from(count)));
}

/// 全ての 32 ビットの位置と大きさで: メモリの流れの動いた先は大きさ以下で、2^32 以上か負なら `ValueOverflow`、終わりより先なら `InvalidArgument`。
#[kani::proof]
#[kani::unwind(3)]
fn wic_memory_stream_moves() {
    let (origin, by): (Origin, i64) = (any_origin(), kani::any());
    let (at, size): (u32, u32) = (kani::any(), kani::any());
    let sum = i128::from(base_of(origin, at.into(), size.into())) + i128::from(by);
    let expected = if !(0..1 << 32).contains(&sum) {
        Err(Refusal::ValueOverflow)
    } else if sum > i128::from(size) {
        Err(Refusal::InvalidArgument)
    } else {
        Ok(sum)
    };
    assert_eq!(Cursor { at, size }.sought(origin, by).map(i128::from), expected);
}

/// 範囲は画素の全ての行を過不足なく含み、32 ビットに収まらないときだけ断る。
#[kani::proof]
#[kani::unwind(1)]
#[kani::solver(kissat)]
fn wic_section_windows_hold_the_rows() {
    let (stride, height, offset): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let rows = u64::from(stride) * u64::from(height);
    let inside = offset % GRANULARITY;
    match (Pixels { stride, height, offset }).view() {
        Ok(view) => {
            assert!(view.low % GRANULARITY == 0 && view.inner == inside && view.low + view.inner == offset);
            assert_eq!(u64::from(view.len), rows + u64::from(view.inner));
        }
        Err(refused) => assert!(refused == Refusal::ValueOverflow && rows + u64::from(inside) > u64::from(u32::MAX)),
    }
}

/// 全ての三つの引数と印で: 通るのは、印の付いた引数が全て 0 でないときだけ。
#[kani::proof]
#[kani::unwind(4)]
fn wic_proxies_need_their_arguments() {
    let args: [u32; 3] = kani::any();
    let needed: u32 = kani::any();
    let [a, b, c] = args;
    let passes = (needed & 1 == 0 || a != 0) && (needed & 2 == 0 || b != 0) && (needed & 4 == 0 || c != 0);
    assert_eq!(supplied(&args, needed), passes);
}

/// 全ての数で: 通るのは最小の解像度以上の数だけで、0・負の数・非数は通らない。
#[kani::proof]
#[kani::unwind(1)]
fn wic_resolutions_are_positive() {
    let (low, high): (u32, u32) = kani::any();
    let value = f64::from_bits(u64::from(high) << 32 | u64::from(low));
    if (Halves { low, high }).fine() {
        assert!(value.is_sign_positive() && !value.is_nan() && value >= f64::EPSILON);
    } else {
        assert!(value.is_nan() || value < f64::EPSILON);
    }
}
