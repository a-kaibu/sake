//! 色空間の表の行と、Gdi の表の結び付け。規則と処理は [`sake_gdi32_core::colorspace`]。

use sake_gdi32_core::colorspace::calls::{self, Colors, Selection, Spaces};
use sake_gdi32_core::colorspace::profile;
pub(crate) use sake_gdi32_core::colorspace::{ColorSpace, Transform};
use sake_gdi32_core::metafile::Format;
use sake_gdi32_core::objects::Deletion;
use super::dcattr::default_color_space;
use super::{Gdi, Hgdi, Life, Object};
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::{Guest};

/// 色空間の関数。
pub static APIS: [Api; 9] = [
    api!(Gdi32, "CreateColorSpaceA", narrow pure(colors) calls::create_color_space_a),
    api!(Gdi32, "CreateColorSpaceW", narrow pure(colors) calls::create_color_space_w),
    api!(Gdi32, "GetColorSpace", narrow pure(colors) calls::get_color_space),
    api!(Gdi32, "SetColorSpace", narrow pure(colors) calls::set_color_space),
    api!(Gdi32, "GetLogColorSpaceA", narrow pure(colors) calls::get_log_color_space_a),
    api!(Gdi32, "GetLogColorSpaceW", narrow pure(colors) calls::get_log_color_space_w),
    api!(Gdi32, "DeleteColorSpace", narrow pure(colors) calls::delete_color_space),
    api!(Gdi32, "GetICMProfileA", narrow pure(colors) profile::get_icm_profile_a),
    api!(Gdi32, "GetICMProfileW", narrow pure(colors) profile::get_icm_profile_w),
];

/// 色空間の関数の借りる状態。
fn colors<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Colors<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Colors { spaces: gdi, guest: Guest::new(env, process) }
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

    fn has_profile(&self, handle: Hgdi) -> bool {
        match crate::metafile::recording_format(self, handle.0) {
            Some(format) => format == Format::Enhanced,
            None => self.dc_ref(handle).is_some(),
        }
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
