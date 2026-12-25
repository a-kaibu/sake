//! 一つのテクスチャ: 見つけ方の値と、段ごとの画像 (kikizake の opengl の tex-open-0・tex-open-state・tex-open-errors、
//! Windows 実機)。

use sake_save::Save;
use crate::command::Given;
use crate::error::GlError;
use crate::names::gl_enum;
use crate::texture::level::Level;
use crate::texture::{LEVELS, Target, chosen};
use crate::value::Value;

gl_enum! {
    /// 縮めるときの見つけ方 (GL_TEXTURE_MIN_FILTER)。
    Shrink {
        /// 最も近い一つ。
        Nearest = 0x2600,
        /// 周りの四つ。
        Linear = 0x2601,
        /// 一つの段の最も近い一つ。
        NearestMipmapNearest = 0x2700,
        /// 一つの段の周りの四つ。
        LinearMipmapNearest = 0x2701,
        /// 二つの段の最も近い一つずつ。
        NearestMipmapLinear = 0x2702,
        /// 二つの段の周りの四つずつ。
        LinearMipmapLinear = 0x2703,
    }
}

gl_enum! {
    /// 広げるときの見つけ方 (GL_TEXTURE_MAG_FILTER)。
    Grow {
        /// 最も近い一つ。
        Nearest = 0x2600,
        /// 周りの四つ。
        Linear = 0x2601,
    }
}

gl_enum! {
    /// 端の外の見つけ方。
    Wrap {
        /// 端に止める。
        Clamp = 0x2900,
        /// 繰り返す。
        Repeat = 0x2901,
    }
}

gl_enum! {
    /// テクスチャの値の名前 (glTexParameter)。
    ParamName {
        /// 縁の色。
        Border = 0x1004,
        /// 広げるときの見つけ方。
        Grow = 0x2800,
        /// 縮めるときの見つけ方。
        Shrink = 0x2801,
        /// 横の端。
        WrapS = 0x2802,
        /// 縦の端。
        WrapT = 0x2803,
        /// 優先度。
        Priority = 0x8066,
    }
}

/// 見つけ方の値。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
pub struct Params {
    /// 縮めるとき。
    #[save(1)]
    pub shrink: Shrink,
    /// 広げるとき。
    #[save(2)]
    pub grow: Grow,
    /// 横と縦の端の外。
    #[save(3)]
    pub wrap: [Wrap; 2],
    /// 縁の色。
    #[save(4)]
    pub border: [f32; 4],
    /// 優先度。
    #[save(5)]
    pub priority: f32,
}

impl Params {
    /// 作ったときの値。
    pub const START: Params = Params { shrink: Shrink::NearestMipmapLinear, grow: Grow::Linear, wrap: [Wrap::Repeat; 2], border: [0.0; 4], priority: 1.0 };

    /// 名前 `name` の値を変える (glTexParameter)。
    ///
    /// # 契約
    /// - 拒む: 知らない語と、一つの数で渡した縁の色は [`GlError::InvalidEnum`]
    /// - 後: その値だけが変わる。色と優先度は 0 から 1 @test(sake-gl texture::tests::parameters_are_read_back)
    /// - 失敗: 何も変えない @test(sake-gl texture::tests::parameters_are_read_back)
    #[flux_rs::spec(fn(&mut Self, u32, Given) -> Result<(), GlError>)]
    pub fn set(&mut self, name: u32, value: Given) -> Result<(), GlError> {
        let [across, up] = &mut self.wrap;
        match ParamName::new(name).ok_or(GlError::InvalidEnum)? {
            ParamName::Border => self.border = value.many()?.map(|part| part.clamp(0.0, 1.0)),
            ParamName::Grow => self.grow = Grow::new(chosen(value.first())).ok_or(GlError::InvalidEnum)?,
            ParamName::Shrink => self.shrink = Shrink::new(chosen(value.first())).ok_or(GlError::InvalidEnum)?,
            ParamName::WrapS => *across = Wrap::new(chosen(value.first())).ok_or(GlError::InvalidEnum)?,
            ParamName::WrapT => *up = Wrap::new(chosen(value.first())).ok_or(GlError::InvalidEnum)?,
            ParamName::Priority => self.priority = value.first().clamp(0.0, 1.0),
        }
        Ok(())
    }

    /// 名前 `name` の値 (glGetTexParameter)。
    ///
    /// # 契約
    /// - 拒む: 知らない語は [`GlError::InvalidEnum`]
    /// - 後: 色と優先度は成分の値、他は語 @test(sake-gl texture::tests::parameters_are_read_back)
    pub fn get(&self, name: u32) -> Result<Vec<Value>, GlError> {
        let word = |word: u32| vec![Value::Int(word.cast_signed())];
        let [across, up] = self.wrap;
        Ok(match ParamName::new(name).ok_or(GlError::InvalidEnum)? {
            ParamName::Border => self.border.map(Value::Color).to_vec(),
            ParamName::Grow => word(self.grow.word()),
            ParamName::Shrink => word(self.shrink.word()),
            ParamName::WrapS => word(across.word()),
            ParamName::WrapT => word(up.word()),
            ParamName::Priority => vec![Value::Color(self.priority)],
        })
    }
}

/// テクスチャ。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Object {
    /// 種類。
    #[save(1)]
    pub target: Target,
    /// 見つけ方の値。
    #[save(2)]
    pub params: Params,
    /// 画像を渡したことがあるか (glAreTexturesResident)。
    #[save(3)]
    pub resident: bool,
    /// 段ごとの画像。
    #[save(4, absent = [const { None }; LEVELS])]
    levels: [Option<Level>; LEVELS],
}

impl Object {
    /// 種類 `target` の、画像の無いテクスチャ。
    ///
    /// # 契約
    /// - 後: 値は [`Params::START`] @test(sake-gl texture::tests::parameters_are_read_back)
    #[must_use]
    pub const fn new(target: Target) -> Object {
        Object { target, params: Params::START, resident: false, levels: [const { None }; LEVELS] }
    }

    /// 段 `at` の画像。
    ///
    /// # 契約
    /// - 拒む: 画像の無い段は `None`
    /// - 後: 最後に渡した画像 @test(sake-gl texture::upload::tests::images_are_kept_as_their_format)
    #[must_use]
    pub fn level(&self, at: usize) -> Option<&Level> {
        self.levels.get(at)?.as_ref()
    }

    /// 段 `at` の画像を変えるもの。
    ///
    /// # 契約
    /// - 拒む: 画像の無い段は `None`
    /// - 後: 最後に渡した画像 @test(sake-gl texture::upload::tests::parts_of_images_are_replaced)
    #[flux_rs::spec(fn(&mut Self, usize) -> Option<&mut Level>)]
    pub fn level_mut(&mut self, at: usize) -> Option<&mut Level> {
        self.levels.get_mut(at)?.as_mut()
    }

    /// 段 `at` の画像を `level` にする。
    ///
    /// # 契約
    /// - 後: その段だけが変わる @test(sake-gl texture::upload::tests::images_are_kept_as_their_format)
    #[flux_rs::spec(fn(&mut Self, usize, Level))]
    pub fn load(&mut self, at: usize, level: Level) {
        if let Some(slot) = self.levels.get_mut(at) {
            *slot = Some(level);
            self.resident = true;
        }
    }
}
