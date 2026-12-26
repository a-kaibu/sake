//! 頂点のテクスチャの座標の作り方 (glTexGen。kikizake の opengl の tex-open-gen-*、Windows 実機)。

use crate::query::Ask;
use crate::number::narrow;
use sake_save::Save;
use crate::command::Given;
use crate::error::GlError;
use crate::matrix::Matrix;
use crate::names::gl_enum;
use crate::texture::chosen;
use crate::value::Value;

gl_enum! {
    /// 座標 (GL_S から GL_Q)。
    Axis {
        /// 横。
        S = 0x2000,
        /// 縦。
        T = 0x2001,
        /// 奥。
        R = 0x2002,
        /// 割る数。
        Q = 0x2003,
    }
}

gl_enum! {
    /// 作り方 (GL_TEXTURE_GEN_MODE)。
    Mode {
        /// 目の座標と面の内積。
        Eye = 0x2400,
        /// 物の座標と面の内積。
        Object = 0x2401,
        /// 目の向きを法線で返した向き。
        Sphere = 0x2402,
    }
}

gl_enum! {
    /// 作り方の値の名前 (glTexGen)。
    GenName {
        /// 作り方。
        Mode = 0x2500,
        /// 物の座標の面。
        Object = 0x2501,
        /// 目の座標の面。
        Eye = 0x2502,
    }
}

/// 一つの座標の作り方。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Gen {
    /// 作り方。
    #[save(1)]
    mode: Mode,
    /// 物の座標の面。
    #[save(2)]
    object: [f32; 4],
    /// 目の座標の面 (渡されたときの物の座標の行列の逆を掛けたもの)。
    #[save(3)]
    eye: [f32; 4],
}

impl Gen {
    /// 面 `plane` の、作ったときの値。
    ///
    /// # 契約
    /// - 後: 目の座標の面から作る @test(sake-gl texture::tests::coordinates_are_generated)
    const fn new(plane: [f32; 4]) -> Gen {
        Gen { mode: Mode::Eye, object: plane, eye: plane }
    }
}

/// 変える値。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    /// 作り方。
    Mode(Mode),
    /// 物の座標の面。
    Object([f32; 4]),
    /// 目の座標の面。
    Eye([f32; 4]),
}

/// 確かめた、一つの座標の一つの値の変え方 (glTexGen)。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GenChange {
    /// 座標。
    axis: Axis,
    /// 変える値。
    part: Part,
}

impl GenChange {
    /// 座標 `axis` の値 `name` を `value` にする変え方。
    ///
    /// # 契約
    /// - 拒む: 知らない語と、R と Q の球の写像と、一つの数で渡した面は [`GlError::InvalidEnum`]
    /// - 後: 渡された値のままの変え方 @test(sake-gl texture::tests::coordinates_are_generated)
    pub fn new(Ask { of: axis, name }: Ask, value: Given) -> Result<GenChange, GlError> {
        let axis = Axis::new(axis).ok_or(GlError::InvalidEnum)?;
        let part = match GenName::new(name).ok_or(GlError::InvalidEnum)? {
            GenName::Mode => match (Mode::new(chosen(value.first())).ok_or(GlError::InvalidEnum)?, axis) {
                (Mode::Sphere, Axis::R | Axis::Q) => return Err(GlError::InvalidEnum),
                (mode, _) => Part::Mode(mode),
            },
            GenName::Object => Part::Object(value.many()?),
            GenName::Eye => Part::Eye(value.many()?),
        };
        Ok(GenChange { axis, part })
    }

    /// 目の座標の面を、物の座標の行列の逆行列の転置 `inverse` で写したもの。
    ///
    /// # 契約
    /// - 後: 目の座標の面だけを写す。他の値では `inverse` を呼ばない @test(sake-gl texture::tests::coordinates_are_generated)
    #[must_use]
    pub fn seen(self, inverse: impl FnOnce() -> Matrix) -> GenChange {
        match self.part {
            Part::Eye(plane) => GenChange { part: Part::Eye(inverse().apply(plane)), ..self },
            Part::Mode(_) | Part::Object(_) => self,
        }
    }
}

/// 頂点の、座標を作る元。
#[derive(Clone, Copy, Debug)]
pub struct Source {
    /// 物の座標。
    pub place: [f32; 4],
    /// 目の座標。
    pub eye: [f32; 4],
    /// 目の座標の法線。
    pub normal: [f32; 3],
}

/// 四つの座標の作り方 (S・T・R・Q の順)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Gens(#[save(1)] [Gen; 4]);

/// 面 `plane` と点 `place` の内積。
///
/// # 契約
/// - 後: 初めの成分から足した和 @test(sake-gl texture::tests::coordinates_are_generated)
const fn dot([a, b, c, d]: [f32; 4], [x, y, z, w]: [f32; 4]) -> f32 {
    ((a * x + b * y) + c * z) + d * w
}

impl Source {
    /// 球の写像の横と縦 (GL_SPHERE_MAP)。
    ///
    /// # 契約
    /// - 後: 目から点への向きを法線で返した向きを、球の絵の 0 から 1 の座標にしたもの @test(sake-gl texture::tests::coordinates_are_generated)
    fn sphere(&self) -> [f32; 2] {
        // 長さ・向き・内積は倍精度で続け、反射の向きで単精度に戻す (途中で丸めると下の桁が Windows と違う)。
        let [x, y, z, _] = self.eye.map(f64::from);
        let length = ((x * x + y * y) + z * z).sqrt();
        let toward = if length > 0.0 { [x / length, y / length, z / length] } else { [0.0; 3] };
        let [ux, uy, uz] = toward;
        let [across, up, out] = self.normal;
        let along = (f64::from(across) * ux + f64::from(up) * uy) + f64::from(out) * uz;
        let reflected = |toward: f64, normal: f32| narrow(toward - f64::from(narrow(f64::from(2.0 * normal) * along)));
        let [rx, ry, rz] = [reflected(ux, across), reflected(uy, up), reflected(uz, out)];
        let scale = 2.0 * ((rx * rx + ry * ry) + (rz + 1.0) * (rz + 1.0)).sqrt();
        [rx / scale + 0.5, ry / scale + 0.5]
    }
}

impl Gens {
    /// 作ったときの値。
    pub const START: Gens = Gens([Gen::new([1.0, 0.0, 0.0, 0.0]), Gen::new([0.0, 1.0, 0.0, 0.0]), Gen::new([0.0; 4]), Gen::new([0.0; 4])]);

    /// 座標 `axis` の作り方。
    ///
    /// # 契約
    /// - 後: その座標のもの @test(sake-gl texture::tests::coordinates_are_generated)
    /// - 変える: なし
    const fn get_mut(&mut self, axis: Axis) -> &mut Gen {
        let Gens([across, up, deep, by]) = self;
        match axis {
            Axis::S => across,
            Axis::T => up,
            Axis::R => deep,
            Axis::Q => by,
        }
    }

    /// 一つの値を変える (glTexGen)。
    ///
    /// # 契約
    /// - 後: その値だけが変わる @test(sake-gl texture::tests::coordinates_are_generated)
    pub const fn set(&mut self, change: GenChange) {
        let one = self.get_mut(change.axis);
        match change.part {
            Part::Mode(mode) => one.mode = mode,
            Part::Object(plane) => one.object = plane,
            Part::Eye(plane) => one.eye = plane,
        }
    }

    /// 座標 `axis` の値 `name` (glGetTexGen)。
    ///
    /// # 契約
    /// - 拒む: 知らない語は [`GlError::InvalidEnum`]
    /// - 後: 作り方は語、面は四つの係数 @test(sake-gl texture::tests::coordinates_are_generated)
    pub fn get(mut self, Ask { of: axis, name }: Ask) -> Result<Vec<Value>, GlError> {
        let one = *self.get_mut(Axis::new(axis).ok_or(GlError::InvalidEnum)?);
        Ok(match GenName::new(name).ok_or(GlError::InvalidEnum)? {
            GenName::Mode => vec![Value::Int(one.mode.word().cast_signed())],
            GenName::Object => one.object.map(Value::Float).to_vec(),
            GenName::Eye => one.eye.map(Value::Float).to_vec(),
        })
    }

    /// 有効な S と T のどれかを球の写像で作るか。
    ///
    /// # 契約
    /// - 後: 有効な座標のどれかが球の写像なら真 @test(sake::guests gltexenv::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn spheres(&self, on: [bool; 2]) -> bool {
        self.0.iter().zip(on).any(|(one, on)| on && one.mode == Mode::Sphere)
    }

    /// 今の座標 `coords` のうち、`on` の入っている座標を `source` から作ったもの。
    ///
    /// # 契約
    /// - 後: 切れている座標はそのまま @test(sake-gl texture::tests::coordinates_are_generated) @test(sake::guests gltexenv::the_default_host_matches_windows)
    #[must_use]
    pub fn made(&self, coords: [f32; 4], on: [bool; 4], source: &Source) -> [f32; 4] {
        let sphere = if self.0.iter().zip(on).any(|(one, on)| on && one.mode == Mode::Sphere) { source.sphere() } else { [0.0; 2] };
        let ([s, t, r, q], [first, second, third, fourth], [across, up], Gens([a, b, c, d])) = (coords, on, sphere, self);
        let one = |held: f32, on: bool, by: &Gen, sphere: f32| match by.mode {
            _ if !on => held,
            Mode::Eye => dot(by.eye, source.eye),
            Mode::Object => dot(by.object, source.place),
            Mode::Sphere => sphere,
        };
        [one(s, first, a, across), one(t, second, b, up), one(r, third, c, 0.0), one(q, fourth, d, 0.0)]
    }
}
