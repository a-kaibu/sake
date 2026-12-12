//! win32k の HFD32 前進差分ベジェ平坦化 — `pathflat.cxx` の写し。
//!
//! 28.4 固定小数点の制御点から 18.14→15.17 の前進差分で適応的に歩き、
//! 誤差 2/3 画素 (TEST_MAGNITUDE_INITIAL = 6*0x2aa0) で段を増減する。
//! 実機 (win32kbase.sys) のプローブ 15/15・掃引 21/21 で厳密一致を確認済み。
//! 大きい座標 (下位 14 ビットに収まらないもの) では実機は 64 ビットのエンジンに切り替わるが、
//! ここでは境界を外れたとき `None` を返し、呼び出し側が実数の再帰で退く。

const INIT_SHIFT: i32 = 10;
const ADD_SHIFT: i32 = 3;
const SHIFT: i32 = 13;
const ROUND: i32 = 1 << (SHIFT - 1);
const TEST_INITIAL: i32 = 6 * 0x2aa0;
const TEST_NORMAL: i32 = TEST_INITIAL << ADD_SHIFT;
// mozilla 版は 24 << 6 — 発火したら呼び出し側の退避が走る
const MAX_ERROR: i32 = 24 << ((2 * INIT_SHIFT) / 3);

#[derive(Default, Clone, Copy)]
struct Hfd {
    e0: i32,
    e1: i32,
    e2: i32,
    e3: i32,
}

impl Hfd {
    /// 誤差 — 二次と三次の差分の大きいほう。
    /// # 契約
    /// - 前: なし
    /// - 拒む: 失敗しない
    /// - 後: max(|e2|, |e3|)
    fn error(&self) -> i32 {
        self.e2.abs().max(self.e3.abs())
    }
    /// 親の段の誤差の 1/4 相当 — 倍に戻せるかの判定に使う。
    /// # 契約
    /// - 前: なし
    /// - 拒む: 失敗しない
    /// - 後: max(|e3|, |2·e2-e3|)
    fn parent_error_div4(&self) -> i32 {
        self.e3.abs().max((2 * self.e2 - self.e3).abs())
    }
    /// 出力の値 — 15.17 の位置を丸めて整数に。
    /// # 契約
    /// - 前: なし
    /// - 拒む: 失敗しない
    /// - 後: (e0 + ROUND) >> SHIFT
    fn value(&self) -> i32 {
        (self.e0 + ROUND) >> SHIFT
    }
    /// 28.4 の 4 つの制御点のひとつの座標で初期化。MAX_ERROR を超えたら false。
    /// # 契約
    /// - 前: p1..p4 は 28.4 固定小数点
    /// - 拒む: 初期の誤差が MAX_ERROR を超えたら false (呼び出し側は 64 ビットパス相当に退く)
    /// - 後: e0..e3 を前進差分の初期値に据える
    /// - 変える: self
    fn init(&mut self, p1: i32, p2: i32, p3: i32, p4: i32) -> bool {
        self.e0 = p1 << INIT_SHIFT;
        self.e1 = (p4 - p1) << INIT_SHIFT;
        self.e2 = 6 * (p2 - p3 - p3 + p4);
        self.e3 = 6 * (p1 - p2 - p2 + p3);
        if self.error() >= MAX_ERROR {
            return false;
        }
        self.e2 <<= INIT_SHIFT;
        self.e3 <<= INIT_SHIFT;
        true
    }
    /// 初期分割 — 誤差が収まるまで段を半分にするときの差分の更新。
    /// # 契約
    /// - 前: なし
    /// - 拒む: 失敗しない
    /// - 後: e1・e2 を半分の段の値に更新する
    /// - 変える: self
    fn lazy_halve(&mut self, cshift: i32) {
        self.e2 = (self.e2 + self.e3) >> 1;
        self.e1 = (self.e1 - (self.e2 >> cshift)) >> 1;
    }
    /// 定常状態への変換 — 初期の 18.14 から 15.17 の差分の桁に移す。
    /// # 契約
    /// - 前: init と必要なだけの lazy_halve が済んでいること
    /// - 拒む: 失敗しない
    /// - 後: e0..e3 を定常の桁に移す
    /// - 変える: self
    fn steady_state(&mut self, cshift: i32) {
        self.e0 <<= ADD_SHIFT;
        self.e1 <<= ADD_SHIFT;
        let lshift = cshift - ADD_SHIFT;
        if lshift < 0 {
            self.e2 <<= -lshift;
            self.e3 <<= -lshift;
        } else {
            self.e2 >>= lshift;
            self.e3 >>= lshift;
        }
    }
    /// 歩幅を半分に — 誤差が大きいときの差分の更新。
    /// # 契約
    /// - 前: なし
    /// - 拒む: 失敗しない
    /// - 後: 半分の歩幅の差分に更新する
    /// - 変える: self
    fn halve_step(&mut self) {
        self.e2 = (self.e2 + self.e3) >> 3;
        self.e1 = (self.e1 - self.e2) >> 1;
        self.e3 >>= 2;
    }
    /// 歩幅を倍に — 誤差が十分小さいときの差分の更新。
    /// # 契約
    /// - 前: なし
    /// - 拒む: 失敗しない
    /// - 後: 倍の歩幅の差分に更新する
    /// - 変える: self
    fn double_step(&mut self) {
        self.e1 += self.e1 + self.e2;
        self.e3 <<= 2;
        self.e2 = (self.e2 << 3) - self.e3;
    }
    /// 一歩進める — 位置と差分を次の値に。
    /// # 契約
    /// - 前: なし
    /// - 拒む: 失敗しない
    /// - 後: e0..e3 を一歩先に進める
    /// - 変える: self
    fn take_step(&mut self) {
        self.e0 += self.e1;
        let t = self.e2;
        self.e1 += t;
        self.e2 += t - self.e3;
        self.e3 = t;
    }
}

/// 4 制御点 (装置座標の連続値) のベジェを HFD32 で展開し、1/16 に量子化された
/// 装置座標の列を返す (始点を除き終点を含む)。実機が 64 ビットのエンジンに切り替わる境界を外れるときは None
/// (呼び出し側は実数の再帰で退く)。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 展開した点の列 (始点を除く)。座標が HFD32 の境界を外れるときは None
pub(crate) fn hfd32_flatten(p: [(f64, f64); 4]) -> Option<Vec<(f64, f64)>> {
    let tofix = |v: f64| -> i32 { i32::try_from(super::xform::round_half_up(v * 16.0)).unwrap_or(i32::MAX) };
    let fx: [(i32, i32); 4] = [
        (tofix(p[0].0), tofix(p[0].1)),
        (tofix(p[1].0), tofix(p[1].1)),
        (tofix(p[2].0), tofix(p[2].1)),
        (tofix(p[3].0), tofix(p[3].1)),
    ];
    let left = fx.iter().map(|q| q.0).min().unwrap_or(0);
    let top = fx.iter().map(|q| q.1).min().unwrap_or(0);
    let a: [(i32, i32); 4] = [
        (fx[0].0 - left, fx[0].1 - top),
        (fx[1].0 - left, fx[1].1 - top),
        (fx[2].0 - left, fx[2].1 - top),
        (fx[3].0 - left, fx[3].1 - top),
    ];
    let mut fxor = 0i32;
    for q in a {
        fxor |= q.0 | q.1;
    }
    // HFD32_MAX_SIZE = 0xffffc000 — 下位 14 ビットに収まらないと 64 ビットパス
    if fxor & !0x3fff != 0 {
        return None;
    }
    let mut x = Hfd::default();
    let mut y = Hfd::default();
    if !x.init(a[0].0, a[1].0, a[2].0, a[3].0) || !y.init(a[0].1, a[1].1, a[2].1, a[3].1) {
        return None;
    }
    let mut cshift = 0i32;
    let mut csteps: i32 = 1;
    loop {
        let ltest = TEST_INITIAL.wrapping_shl(cshift as u32);
        if x.error() <= ltest && y.error() <= ltest {
            break;
        }
        cshift += 2;
        x.lazy_halve(cshift);
        y.lazy_halve(cshift);
        csteps <<= 1;
        if csteps > (1 << 24) {
            return None;
        }
    }
    x.steady_state(cshift);
    y.steady_state(cshift);
    x.take_step();
    y.take_step();
    csteps -= 1;
    let mut out = Vec::new();
    loop {
        out.push(((x.value() + left) as f64 / 16.0, (y.value() + top) as f64 / 16.0));
        if csteps == 0 {
            return Some(out);
        }
        if x.error().max(y.error()) > TEST_NORMAL {
            x.halve_step();
            y.halve_step();
            csteps <<= 1;
        }
        while csteps & 1 == 0
            && x.parent_error_div4() <= (TEST_NORMAL >> 2)
            && y.parent_error_div4() <= (TEST_NORMAL >> 2)
        {
            x.double_step();
            y.double_step();
            csteps >>= 1;
        }
        csteps -= 1;
        x.take_step();
        y.take_step();
        if out.len() > 4096 {
            return None;
        }
    }
}

