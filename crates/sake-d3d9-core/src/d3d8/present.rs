//! Present の矩形と、大きさの違う行き先への引き伸ばし。横と縦は別々に決まるので、一本の軸ずつ扱う。
//!
//! 引き伸ばしの位置は 16.16 の固定小数点で、行き先の左端の画素の中心の位置を一度だけ丸めて求め、そこから丸めた歩幅を足していく。画素は縦、横の順に
//! 8 ビットの重みで混ぜる (guest/d3d8flip.golden の Windows の画素と一致する式)。

#[cfg(test)]
mod tests;

/// D3DSWAPEFFECT_DISCARD。
const DISCARD: u32 = 1;
/// D3DSWAPEFFECT_FLIP。
pub const FLIP: u32 = 2;
/// 固定小数点の 1。
const ONE: i64 = 0x1_0000;

/// 一本の軸の区間 [`start`, `end`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 初めの位置。
    pub start: i64,
    /// 終わりの次の位置。
    pub end: i64,
}

impl Span {
    /// 長さ。逆向きの区間は 0 以下。
    ///
    /// # 契約
    /// - 後: `end - start` @test(sake_d3d9_core::d3d8::present)
    ///
    /// 篩型で絞らない: どの区間でも (引き算は飽和する)
    #[must_use]
    pub const fn len(self) -> i64 {
        self.end.saturating_sub(self.start)
    }

    /// 長さが 0 以下か。
    ///
    /// # 契約
    /// - 後: [`Span::len`] が 0 以下なら真 @test(sake_d3d9_core::d3d8::present)
    ///
    /// 篩型で絞らない: どの区間でも
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.len() <= 0
    }
}

/// 一本の軸の、裏の面の区間とそれを映す窓の区間。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Axis {
    /// 裏の面の区間。
    pub from: Span,
    /// 窓の区間。
    pub to: Span,
}

/// 矩形の引数を使える出し方 `swap` と裏の面の数 `backs` か。
///
/// # 契約
/// - 後: 写す出し方 (3 と 4) か、裏の面が一つの DISCARD なら真 @test(sake_d3d9_core::d3d8::present) @test(sake::guests d3d8flip::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも
#[must_use]
pub const fn takes_rects(swap: u32, backs: usize) -> bool {
    match swap {
        DISCARD => backs == 1,
        FLIP => false,
        _ => true,
    }
}

/// 裏の面の矩形 `source` を窓の矩形 `target` へ出すときの写し方。矩形は左・上・右・下で、無ければ全体。`surface` は裏の面、`client` は窓の大きさ。
///
/// # 契約
/// - 後: 窓からはみ出る分を切り、次に裏の面からはみ出る分を切る。相手の区間は切った長さの割合 (切り捨て) だけ縮む。指した矩形が空か逆向き、または
///   切るとどれかの区間が空になるなら `None` (Windows 実機は D3DERR_INVALIDCALL) @test(sake_d3d9_core::d3d8::present) @test(sake::guests d3d8flip::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (32 ビットの座標と大きさは 64 ビットの計算に収まる)
#[must_use]
pub fn placed(source: Option<[i32; 4]>, target: Option<[i32; 4]>, surface: (u32, u32), client: (u32, u32)) -> Option<(Axis, Axis)> {
    let spans = |rect: [i32; 4]| {
        let [left, top, right, bottom] = rect.map(i64::from);
        (Span { start: left, end: right }, Span { start: top, end: bottom })
    };
    let whole = |(width, height): (u32, u32)| (Span { start: 0, end: i64::from(width) }, Span { start: 0, end: i64::from(height) });
    let given = |rect: Option<[i32; 4]>, size| rect.map_or_else(|| whole(size), spans);
    let (from_across, from_down) = given(source, surface);
    let (to_across, to_down) = given(target, client);
    if [from_across, from_down, to_across, to_down].iter().any(|span| span.is_empty()) {
        return None;
    }
    Some((axis(from_across, to_across, surface.0, client.0)?, axis(from_down, to_down, surface.1, client.1)?))
}

/// 空でない一本の軸を、裏の面の長さ `surface` と窓の長さ `client` に収める。
///
/// 篩型で絞らない: 引数はどの値でも (空になれば `None`)
fn axis(mut from: Span, mut to: Span, surface: u32, client: u32) -> Option<Axis> {
    clip(&mut to, &mut from, i64::from(client))?;
    clip(&mut from, &mut to, i64::from(surface))?;
    Some(Axis { from, to })
}

/// 区間 `held` を [0, `limit`) に切り、相手 `other` を切った割合だけ縮める。
///
/// 篩型で絞らない: 引数はどの値でも (空になれば `None`)
fn clip(held: &mut Span, other: &mut Span, limit: i64) -> Option<()> {
    let (length, partner) = (held.len(), other.len());
    let low = held.start.saturating_neg().clamp(0, length.max(0));
    let high = held.end.saturating_sub(limit).clamp(0, length.max(0));
    held.start = held.start.saturating_add(low);
    held.end = held.end.saturating_sub(high);
    let share = |cut: i64| cut.saturating_mul(partner).checked_div(length);
    other.start = other.start.saturating_add(share(low)?);
    other.end = other.end.saturating_sub(share(high)?);
    (!held.is_empty() && !other.is_empty()).then_some(())
}

/// 窓の画素 1 つが混ぜる裏の面の二つの画素と、後の方の重み (0 から 256)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sample {
    /// 前の画素の位置。
    first: usize,
    /// 後の画素の位置。
    second: usize,
    /// 後の画素の重み。
    weight: u32,
}

/// 軸 `axis` の窓の区間の画素ごとの混ぜ方。`size` は裏の面の長さで、面の外の位置は端の画素にする。
///
/// 篩型で絞らない: 引数はどの値でも (空の区間は空の並び)
fn samples(axis: Axis, size: u32) -> Vec<Sample> {
    let (length, count) = (axis.from.len(), axis.to.len());
    let twice = count.saturating_mul(2);
    let scaled = length.saturating_mul(ONE);
    let (Some(step), Some(half)) = (scaled.saturating_mul(2).saturating_add(count).checked_div(twice), scaled.saturating_add(count).checked_div(twice)) else {
        return Vec::new();
    };
    let start = axis.from.start.saturating_mul(ONE).saturating_add(half).saturating_sub(ONE / 2);
    let last = i64::from(size).saturating_sub(1).max(0);
    let held = |place: i64| usize::try_from(place.clamp(0, last)).unwrap_or(0);
    (0..count)
        .map(|at| {
            let place = start.saturating_add(at.saturating_mul(step));
            let index = place >> 16;
            let weight = u32::try_from(((place & (ONE - 1)) + 0x80) >> 8).unwrap_or(0);
            Sample { first: held(index), second: held(index.saturating_add(1)), weight }
        })
        .collect()
}

/// 二つの値を重み `weight` (0 から 256) で混ぜる。
///
/// 篩型で絞らない: どの値でも (重みは 256 で切る)
fn mix(first: u8, second: u8, weight: u32) -> u8 {
    let weight = weight.min(256);
    let sum = u32::from(first).saturating_mul(256_u32.saturating_sub(weight)).saturating_add(u32::from(second).saturating_mul(weight));
    u8::try_from(sum.saturating_add(128) >> 8).unwrap_or(u8::MAX)
}

/// 裏の面の画素 `from` (大きさ `surface`) を、[`placed`] の写し方で窓の画素 `into` (幅 `width`) へ書く。画素は青・緑・赤・予備の 4 byte で、予備は 0 にする。
///
/// # 契約
/// - 後: 窓の区間の画素だけが変わる @test(sake_d3d9_core::d3d8::present) @test(sake::guests d3d8flip::the_default_host_matches_windows)
/// - 変える: into
///
/// 篩型で絞らない: 長さも区間もどの値でも (並びに無い画素は読まず書かない)
pub fn stretch(from: &[u8], surface: (u32, u32), (across, down): (Axis, Axis), into: &mut [u8], width: u32) {
    let pitch = |width: u32| usize::try_from(width).unwrap_or(0).saturating_mul(4).max(4);
    let (columns, rows) = (samples(across, surface.0), samples(down, surface.1));
    let pixel = |x: usize, y: usize| -> [u8; 4] {
        let at = y.saturating_mul(pitch(surface.0)).saturating_add(x.saturating_mul(4));
        from.get(at..).and_then(|rest| rest.first_chunk()).copied().unwrap_or_default()
    };
    let (left, top) = (usize::try_from(across.to.start).unwrap_or(0), usize::try_from(down.to.start).unwrap_or(0));
    for (row, down) in into.chunks_exact_mut(pitch(width)).skip(top).zip(&rows) {
        for (target, across) in row.as_chunks_mut::<4>().0.iter_mut().skip(left).zip(&columns) {
            let [a, b, c, d] = [pixel(across.first, down.first), pixel(across.second, down.first), pixel(across.first, down.second), pixel(across.second, down.second)];
            let channel = |k: usize| {
                let at = |p: [u8; 4]| p.get(k).copied().unwrap_or(0);
                mix(mix(at(a), at(c), down.weight), mix(at(b), at(d), down.weight), across.weight)
            };
            *target = [channel(0), channel(1), channel(2), 0];
        }
    }
}
