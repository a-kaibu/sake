//! ビューポートと、点の投影と逆。

use super::*;

/// D3DVIEWPORT9 の 6 語。
#[derive(Clone, Copy, Debug)]
pub struct ViewportWords {
    /// X。
    pub left: u32,
    /// Y。
    pub top: u32,
    /// Width。
    pub width: u32,
    /// Height。
    pub height: u32,
    /// MinZ の単精度のビット。
    pub near: u32,
    /// MaxZ の単精度のビット。
    pub far: u32,
}

/// D3DVIEWPORT9。
#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    /// 左上 (画素)。
    pub origin: [u32; 2],
    /// 幅と高さ (画素)。
    pub size: [u32; 2],
    /// 奥行きの範囲。
    pub depth: Depth,
}

impl Viewport {
    /// ゲストの 6 語の並び (左・上・幅・高さ・近い奥行き・遠い奥行き) のビューポート。
    ///
    /// # 契約
    /// - 後: 左・上・幅・高さは整数、奥行きの範囲は単精度のビューポート @test(sake::guests dxnear::the_default_host_matches_windows)
    #[must_use]
    pub const fn read(floats: Floats, ViewportWords { left, top, width, height, near, far }: ViewportWords) -> Viewport {
        Viewport { origin: [left, top], size: [width, height], depth: Depth { near: floats.single(near), far: floats.single(far) } }
    }

    /// 近い奥行きの他の欄と点を x87 の登録に読む (FILD と FLD)。
    ///
    /// # 契約
    /// - 後: 同じ値の登録の値 @test(sake::guests dxnear::the_default_host_matches_windows)
    pub(super) fn loaded(self, floats: Floats, point: [Single; 3]) -> Loaded {
        let whole = |value: u32| floats.integer(value);
        Loaded {
            origin: self.origin.map(whole),
            size: self.size.map(whole),
            near: self.depth.near,
            far: self.depth.far.wide(),
            one: floats.one().wide(),
            point: point.map(Single::wide),
        }
    }

    /// 射影した座標を画面の座標にする。
    ///
    /// # 契約
    /// - 後: 画面の座標 (画素) と奥行き @test(sake::guests dxnear::the_default_host_matches_windows)
    pub(super) fn screen(self, floats: Floats, point: [Single; 3]) -> [Single; 3] {
        let Loaded { origin: [left, top], size: [width, height], near, far, one, point: [x, y, z] } = self.loaded(floats, point);
        let half = floats.single(HALF).wide();
        [
            (((one + x) * width) * half + left).single(),
            (((one - y) * height) * half + top).single(),
            (z * (far - near) + near).single(),
        ]
    }

    /// 画面の座標を射影した座標に戻す。
    ///
    /// # 契約
    /// - 後: 画面の左上と右下を -1 から 1 に戻した座標 @test(sake::guests dxnear::the_default_host_matches_windows)
    pub(super) fn flattened(self, floats: Floats, point: [Single; 3]) -> [Single; 3] {
        let two = floats.single(TWO).wide();
        let Loaded { origin: [left, top], size: [width, height], near, far, one, point: [x, y, z] } = self.loaded(floats, point);
        [
            (((x - left) * two) / width - one).single(),
            (-(((y - top) * two) / height) + one).single(),
            ((z - near) / (far - near)).single(),
        ]
    }
}

/// x87 の登録に読んだビューポートと点。
pub(super) struct Loaded {
    /// 左上。
    pub(super) origin: [Wide; 2],
    /// 幅と高さ。
    pub(super) size: [Wide; 2],
    /// 近い奥行き。登録に読まず、メモリから直に計算に使う (他が NaN なら非正規化数の旗が起きない)。
    pub(super) near: Single,
    /// 遠い奥行き。
    pub(super) far: Wide,
    /// 1。
    pub(super) one: Wide,
    /// 点。
    pub(super) point: [Wide; 3],
}

/// 行列と、それで一つの点を変換する計算の順。
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    /// 行列。
    pub matrix: Matrix,
    /// ゲストの行列なら番地で決まる順、計算した行列なら [`Route::Aligned`]。
    pub route: Route,
}

/// 与えられた行列を順に掛けた積。一つも無ければ `None`。
///
/// # 契約
/// - 拒む: 一つも無ければ `None`
/// - 後: 在る行列だけを前から順に掛けた積 @test(sake::guests dxnear::the_default_host_matches_windows)
pub(super) fn chained(matrices: [Option<Placed>; 3]) -> Option<Placed> {
    matrices.into_iter().flatten().reduce(|Placed { matrix: first, .. }, Placed { matrix: second, .. }| {
        Placed { matrix: multiply(&first, &second), route: Route::Aligned }
    })
}

/// 点を世界・視点・射影の行列 `matrices` で変換し、画面の座標にする。
///
/// # 契約
/// - 後: 画面の座標。ビューポートが無ければ射影した座標 @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn project(floats: Floats, point: [Single; 3], viewport: Option<Viewport>, matrices: [Option<Placed>; 3]) -> [Single; 3] {
    let Placed { matrix, route } = chained(matrices).absent(Absent::Omitted, Placed { matrix: identity(floats), route: Route::Aligned });
    let moved = coord3(point, &matrix, route);
    viewport.map(|viewport| viewport.screen(floats, moved)).absent(Absent::Omitted, moved)
}

/// 画面の座標を世界の座標へ戻せない (行列が一つだけで逆にできない)。実機は初期化しない記憶の行列で変換する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Irreversible;

/// 画面の座標を世界の座標へ戻す。行列の積が逆にできなければ、積のまま変換する (実機と同じ)。
///
/// # 契約
/// - 拒む: 行列が一つだけで逆にできなければ [`Irreversible`]
/// - 後: 世界の座標。行列が二つ以上で積が逆にできなければ、積のまま変換した座標 @test(sake::guests dxnear::the_default_host_matches_windows)
pub fn unproject(floats: Floats, point: [Single; 3], viewport: Option<Viewport>, matrices: [Option<Placed>; 3]) -> Result<[Single; 3], Irreversible> {
    let several = matrices.iter().flatten().count() > 1;
    let (matrix, raised) = match chained(matrices) {
        None => (identity(floats), Raised::default()),
        Some(Placed { matrix: product, .. }) => {
            let Inverse { matrix: inverse, determinant } = inverse(product);
            match inverse {
                Some(inverse) => (inverse, Raised::default()),
                None if several => (product, Raised::of(&[determinant])),
                None => return Err(Irreversible),
            }
        }
    };
    let point = viewport.map(|viewport| viewport.flattened(floats, point)).absent(Absent::Omitted, point);
    Ok(coord3(point, &matrix, Route::Aligned).map(|value| value.after(raised)))
}
