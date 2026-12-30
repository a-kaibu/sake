//! 色空間の表の行と、Gdi の表の結び付け。規則と処理は [`sake_gdi32_core::colorspace`]。

use sake_gdi32_core::colorspace::calls::{self, Colors, Selection, Spaces};
pub(crate) use sake_gdi32_core::colorspace::{ColorSpace, LENGTH_A, LENGTH_W, Transform, log_bytes};
use sake_gdi32_core::objects::Deletion;
use super::dcattr::default_color_space;
use super::{Gdi, Hgdi, Life, Object};
use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::step::{Guest, concluded};
use sake::win::Reply;

/// 色空間の関数。
pub static APIS: [Api; 7] = [
    api!(Gdi32, "CreateColorSpaceA", narrow pure(colors) calls::create_color_space_a),
    api!(Gdi32, "CreateColorSpaceW", narrow pure(colors) calls::create_color_space_w),
    api!(Gdi32, "GetColorSpace", narrow pure(colors) calls::get_color_space),
    api!(Gdi32, "SetColorSpace", narrow pure(colors) calls::set_color_space),
    api!(Gdi32, "GetLogColorSpaceA", narrow pure(colors) calls::get_log_color_space_a),
    api!(Gdi32, "GetLogColorSpaceW", narrow pure(colors) calls::get_log_color_space_w),
    api!(Gdi32, "DeleteColorSpace", narrow pure(colors) calls::delete_color_space),
];

/// 色空間の関数の借りる状態。
fn colors<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Colors<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Colors { spaces: gdi, guest: Guest::new(env, process) }
}

/// SelectObject の色空間。
///
/// # 契約
/// - 拒む: DC でないハンドル (Windows で測っていない) なら `End`
/// - 後: [`calls::choose`] の答え @test(sake::guests colorsp::the_default_host_matches_windows)
pub(super) fn choose(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, space: u32) -> Result<Reply, End> {
    let answer = calls::choose(ctx.dll_mut(), Selection { dc: Hgdi(dc), space: Hgdi(space) });
    concluded(ctx, api, answer)
}

/// sRGB のプロファイルの名前を求める。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: プロセスで初めてなら最後のエラーを 2 (ERROR_FILE_NOT_FOUND) にする。二度目からは何も変えない @test(sake::guests colorsp::the_default_host_matches_windows) @test(sake::guests colorspw::the_default_host_matches_windows)
pub(super) fn name_profile(ctx: &mut Ctx<'_, '_, Gdi>) -> Result<(), End> {
    if ctx.dll_mut().first_profile_name() {
        ctx.set_last_error(WinError::FILE_NOT_FOUND)?;
    }
    Ok(())
}

impl Spaces for Gdi {
    fn add_space(&mut self, space: ColorSpace) -> Option<Hgdi> {
        self.insert(Object::ColorSpace(space, Life::Live))
    }

    fn space(&self, handle: Hgdi) -> Option<ColorSpace> {
        self.color_space(handle)
    }

    fn standard_space(&self) -> Hgdi {
        default_color_space()
    }

    fn first_profile_name(&mut self) -> bool {
        !std::mem::replace(&mut self.profile_named, true)
    }

    fn chosen(&self, dc: Hgdi) -> Option<Hgdi> {
        self.dc_ref(dc).map(|state| state.attributes.color_space())
    }

    fn swap(&mut self, Selection { dc, space }: Selection) -> Option<Hgdi> {
        self.dc_state_mut(dc).map(|state| state.attributes.set_color_space(space))
    }

    fn is_managed(&self, dc: Hgdi) -> bool {
        self.managed.contains(&dc)
    }

    fn delete_space(&mut self, handle: Hgdi) -> Deletion {
        let deletion = self.deletion(handle);
        if matches!(deletion, Deletion::Keep | Deletion::Doom | Deletion::Remove) {
            self.keep_deleted(handle);
        }
        deletion
    }
}

impl Gdi {
    /// 色空間。
    ///
    /// # 契約
    /// - 拒む: 色空間でないか、消した色空間なら `None`
    /// - 後: 色空間 @test(sake::guests colorsp::the_default_host_matches_windows)
    pub(super) fn color_space(&self, handle: Hgdi) -> Option<ColorSpace> {
        match self.get(handle) {
            Some(Object::ColorSpace(space, Life::Live)) => Some(*space),
            _ => None,
        }
    }

    /// 色空間を選んでいる DC があるか。
    ///
    /// # 契約
    /// - 後: 色空間 `handle` を選んでいる DC があるか (SaveDC で積んだ状態も) @test(sake::guests colorsp::the_default_host_matches_windows)
    pub(super) fn color_space_in_use(&self, handle: Hgdi) -> bool {
        self.selected(handle, |state| state.attributes.color_space())
    }
}
