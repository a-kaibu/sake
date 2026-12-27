//! 呼び出しを出す所と、周の分割の角。

use super::*;

/// 角の正弦と余弦。
#[derive(Clone, Copy)]
pub(super) struct Turn {
    /// 正弦。
    pub(super) sine: f32,
    /// 余弦。
    pub(super) cosine: f32,
}

impl Turn {
    /// 単精度の角 `angle` の正弦と余弦を倍精度で求めて、`scale` を掛けて丸める。
    ///
    /// # 契約
    /// - 後: Windows の glu32 の表の値 @test(windows_issues_the_same_calls)
    pub(super) fn scaled(angle: f32, scale: f64) -> Turn {
        Turn { sine: narrow(scale * libm::sin(f64::from(angle))), cosine: narrow(scale * libm::cos(f64::from(angle))) }
    }

    /// 単精度の角の正弦と余弦 (単精度に丸める)。
    ///
    /// # 契約
    /// - 後: 倍率 1 の [`Turn::scaled`] @test(windows_issues_the_same_calls)
    pub(super) fn of(angle: f32) -> Turn {
        Turn::scaled(angle, 1.0)
    }
}

/// 周を `count` に分けた所 `at` の角 (`shift` は分割の幅で数えたずれ)。
///
/// # 契約
/// - 後: 2π (at - shift) / count を単精度に丸めた値 @test(windows_issues_the_same_calls)
pub(super) fn around([at, count]: [i32; 2], shift: f64) -> f32 {
    narrow(2.0 * core::f64::consts::PI * (f64::from(at) - shift) / f64::from(count))
}

/// 整数の比を単精度にする。
///
/// # 契約
/// - 後: at / of @test(windows_issues_the_same_calls)
pub(super) fn ratio([at, of]: [i32; 2]) -> f32 {
    narrow(f64::from(at) / f64::from(of))
}

/// 呼び出しを出す所。
pub(super) struct Pen<'a, S: Sink> {
    /// 設定。
    pub(super) quadric: Quadric,
    /// 受け取る側。
    pub(super) sink: &'a mut S,
}

impl<S: Sink> Pen<'_, S> {
    /// glBegin。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn begin(&mut self, outline: Outline) -> Result<(), S::Stop> {
        self.sink.put(Stroke::Begin(outline))
    }

    /// glEnd。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn end(&mut self) -> Result<(), S::Stop> {
        self.sink.put(Stroke::End)
    }

    /// glVertex3f。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn vertex(&mut self, at: [f32; 3]) -> Result<(), S::Stop> {
        self.sink.put(Stroke::Vertex(at))
    }

    /// テクスチャの座標を出す設定なら glTexCoord2f。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn texture(&mut self, at: [f32; 2]) -> Result<(), S::Stop> {
        if self.quadric.textured { self.sink.put(Stroke::TexCoord(at)) } else { Ok(()) }
    }

    /// glNormal3f。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn normal(&mut self, to: [f32; 3]) -> Result<(), S::Stop> {
        self.sink.put(Stroke::Normal(to))
    }
}

/// 法線の向きの符号。
///
/// # 契約
/// - 後: 外向きなら 1、内向きなら -1 @test(windows_issues_the_same_calls)
pub(super) const fn sign(orientation: Orientation) -> f32 {
    match orientation {
        Orientation::Outside => 1.0,
        Orientation::Inside => -1.0,
    }
}

/// 周の分割の表。`at` は 0 から分割の数までで、最後は最初と同じ。
pub(super) struct Ring {
    /// 分割の数。
    pub(super) slices: i32,
}

impl Ring {
    /// 所 `at` の頂点の向き。
    ///
    /// # 契約
    /// - 後: 角 2π at / slices の正弦と余弦 @test(windows_issues_the_same_calls)
    pub(super) fn corner(&self, at: i32) -> Turn {
        Turn::of(around([if at == self.slices { 0 } else { at }, self.slices], 0.0))
    }

    /// 所 `at` の手前の面の中ほどの向き。
    ///
    /// # 契約
    /// - 後: 角 2π (at - 1/2) / slices の正弦と余弦 @test(windows_issues_the_same_calls)
    pub(super) fn face(&self, at: i32) -> Turn {
        Turn::of(around([if at == self.slices { 0 } else { at }, self.slices], 0.5))
    }
}

/// 出力の順の所。`outward` なら 0 から `last` まで、そうでなければ逆。
///
/// # 契約
/// - 後: 0 以上 last 以下 @test(windows_issues_the_same_calls)
pub(super) const fn ordered([at, last]: [i32; 2], forward: bool) -> i32 {
    if forward { at } else { last.saturating_sub(at) }
}
