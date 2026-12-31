//! X3DAudio の構造体 (詰めて並べた 4 バイトの欄) を読んだもの。

use sake_float::Single;

/// 方向か位置 (x・y・z)。
pub type Vector = [Single; 3];

/// ベクトルの差 `a` - `b`。
///
/// # 契約
/// - 後: 欄ごとの差 @test(sake::guests x3dplace::the_default_host_matches_windows)
pub fn minus([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> Vector {
    [ax - bx, ay - by, az - bz]
}

/// 外積 `a` × `b`。
///
/// # 契約
/// - 後: 欄ごとに二つの積の差 @test(sake::guests x3dscene::the_default_host_matches_windows)
pub fn cross([ax, ay, az]: Vector, [bx, by, bz]: Vector) -> Vector {
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

/// X3DAUDIO_HANDLE の中身。
#[derive(Clone, Copy, Debug)]
pub struct Handle {
    /// 話者の配置 (SPEAKER_* の組)。
    pub mask: u32,
    /// 低音の話者の欄。無ければ 0xFFFFFFFF。
    pub lfe: u32,
    /// 音の速さ。
    pub speed: Single,
    /// 速さの上限 (音の速さのすぐ下の値)。
    pub limit: Single,
}

/// X3DAUDIO_LISTENER。
#[derive(Clone, Copy, Debug)]
pub struct Listener {
    /// 向き。
    pub front: Vector,
    /// 上の向き。
    pub top: Vector,
    /// 位置。
    pub position: Vector,
    /// 速度。
    pub velocity: Vector,
    /// 円錐 (X3DAUDIO_CONE) の番地。無ければ 0。
    pub cone: u32,
}

/// X3DAUDIO_EMITTER。
#[derive(Clone, Copy, Debug)]
pub struct Emitter {
    /// 円錐の番地。無ければ 0。
    pub cone: u32,
    /// 向き。
    pub front: Vector,
    /// 上の向き。
    pub top: Vector,
    /// 位置。
    pub position: Vector,
    /// 速度。
    pub velocity: Vector,
    /// 内側の半径と、内側の角。
    pub inner: (Single, Single),
    /// チャンネルの数。
    pub channels: u32,
    /// チャンネルの半径。
    pub radius: Single,
    /// チャンネルの方位の並びの番地。
    pub azimuths: u32,
    /// 音量・低音・直接音の減衰・残響の減衰・残響の曲線 (X3DAUDIO_DISTANCE_CURVE) の番地。無ければ 0。
    pub curves: [u32; 5],
    /// 曲線の距離の単位。
    pub scaler: Single,
    /// ドップラーの強さ。
    pub doppler: Single,
}

/// X3DAUDIO_DSP_SETTINGS のうち、計算の前から決まっている欄。
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// 答えの欄を 32 ビットの構造体の欄の位置で指すための番地 (x64 は構造体の番地から二つの番地の欄の広がった分だけ後ろ)。
    pub answers: u32,
    /// 行列の番地。
    pub matrix: u32,
    /// 元のチャンネルの数 (行列の列の数)。
    pub from: u32,
    /// 先のチャンネルの数 (行列の行の数)。
    pub to: u32,
}

/// 行列の一つの欄。
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    /// 先のチャンネル。
    pub row: u32,
    /// 元のチャンネル。
    pub column: u32,
}

impl Settings {
    /// 行列の欄 `cell` の番地。
    ///
    /// # 契約
    /// - 後: 32 ビットで回る番地 @kani(x3d_cell)
    #[must_use]
    pub const fn cell(&self, Cell { row, column }: Cell) -> u32 {
        self.matrix.wrapping_add(row.wrapping_mul(self.from).wrapping_add(column).wrapping_mul(4))
    }
}
