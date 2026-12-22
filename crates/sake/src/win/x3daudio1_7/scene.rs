//! X3DAudio の構造体 (詰めて並べた 4 バイトの欄) を読んだもの。

use crate::win::float::Single;

/// 方向か位置 (x・y・z)。
pub(super) type Vector = [Single; 3];

/// ベクトルの差 `a` - `b`。
///
/// # 契約
/// - 後: 欄ごとの差 @test(sake::guests x3dplace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(Vector, Vector) -> Vector)]
pub(super) fn minus([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> Vector {
    [ax - bx, ay - by, az - bz]
}

/// 外積 `a` × `b`。
///
/// # 契約
/// - 後: 欄ごとに二つの積の差 @test(sake::guests x3dscene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(Vector, Vector) -> Vector)]
pub(super) fn cross([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> Vector {
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

/// X3DAUDIO_HANDLE の中身。
#[derive(Clone, Copy, Debug)]
pub(super) struct Handle {
    /// 話者の配置 (SPEAKER_* の組)。
    pub(super) mask: u32,
    /// 低音の話者の欄。無ければ 0xFFFFFFFF。
    pub(super) lfe: u32,
    /// 音の速さ。
    pub(super) speed: Single,
    /// 速さの上限 (音の速さのすぐ下の値)。
    pub(super) limit: Single,
}

/// X3DAUDIO_LISTENER。
#[derive(Clone, Copy, Debug)]
pub(super) struct Listener {
    /// 向き。
    pub(super) front: Vector,
    /// 上の向き。
    pub(super) top: Vector,
    /// 位置。
    pub(super) position: Vector,
    /// 速度。
    pub(super) velocity: Vector,
    /// 円錐 (X3DAUDIO_CONE) の番地。無ければ 0。
    pub(super) cone: u32,
}

/// X3DAUDIO_EMITTER。
#[derive(Clone, Copy, Debug)]
pub(super) struct Emitter {
    /// 円錐の番地。無ければ 0。
    pub(super) cone: u32,
    /// 向き。
    pub(super) front: Vector,
    /// 上の向き。
    pub(super) top: Vector,
    /// 位置。
    pub(super) position: Vector,
    /// 速度。
    pub(super) velocity: Vector,
    /// 内側の半径と、内側の角。
    pub(super) inner: (Single, Single),
    /// チャンネルの数。
    pub(super) channels: u32,
    /// チャンネルの半径。
    pub(super) radius: Single,
    /// チャンネルの方位の並びの番地。
    pub(super) azimuths: u32,
    /// 音量・低音・直接音の減衰・残響の減衰・残響の曲線 (X3DAUDIO_DISTANCE_CURVE) の番地。無ければ 0。
    pub(super) curves: [u32; 5],
    /// 曲線の距離の単位。
    pub(super) scaler: Single,
    /// ドップラーの強さ。
    pub(super) doppler: Single,
}

/// X3DAUDIO_DSP_SETTINGS のうち、計算の前から決まっている欄。
#[derive(Clone, Copy, Debug)]
pub(super) struct Settings {
    /// 構造体の番地。
    pub(super) at: u32,
    /// 行列の番地。
    pub(super) matrix: u32,
    /// 元のチャンネルの数 (行列の列の数)。
    pub(super) from: u32,
    /// 先のチャンネルの数 (行列の行の数)。
    pub(super) to: u32,
}

impl Settings {
    /// 行列の `row` 行 `column` 列の番地。
    ///
    /// # 契約
    /// - 後: 32 ビットで回る番地 @kani(x3d_cell)
    ///
    /// 篩型で絞らない: 行と列はどの値でも (実機と同じく 32 ビットで回る)
    #[flux_rs::spec(fn(&Settings, u32, u32) -> u32)]
    pub(super) const fn cell(&self, row: u32, column: u32) -> u32 {
        self.matrix.wrapping_add(row.wrapping_mul(self.from).wrapping_add(column).wrapping_mul(4))
    }
}
