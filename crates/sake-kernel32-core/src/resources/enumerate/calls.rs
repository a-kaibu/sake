//! 資源を列挙する関数の、呼び返しの進め方。呼び返しの中で起きた例外は関数が受け止める ([`Guarded`])。

use core::marker::PhantomData;

use sake_winapi::args::Hinstance;
use sake_winapi::encoding::Form;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::invoke::Guarded;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE};

use super::{Enumeration, Listed, languages, names, types};
use crate::callbacks::{Endings, List};
use crate::resources::calls::Modules;

/// 呼び返しが 0 を返せば FALSE と ERROR_RESOURCE_ENUM_USER_STOP、呼び尽くせば TRUE (最後のエラーは変えない)。
const ENDINGS: Endings = Endings { stopped: Answer::fail(WinError::RESOURCE_ENUM_USER_STOP, FALSE), listed: Answer::new(TRUE) };
/// 言語の列挙は、呼び尽くすと最後のエラーを 0 にする。
const LANGUAGE_ENDINGS: Endings = Endings { listed: Answer::fail(WinError::SUCCESS, TRUE), ..ENDINGS };

/// `EnumResourceTypes`。
///
/// # 契約
/// - 後: [`types`] の列を呼び、0 が返れば FALSE と ERROR_RESOURCE_ENUM_USER_STOP、尽きれば TRUE @test(sake::guests enumres::the_default_host_matches_windows) @test(a_zero_stops_the_listing)
pub struct EnumResourceTypes<F>(PhantomData<F>);

impl<F: Form> List for EnumResourceTypes<F> {
    type Args = (Hinstance, Va, Va);
    type State<'a> = &'a mut dyn Modules;
    type Ask = Guarded;
    const ENDINGS: Endings = ENDINGS;

    fn list(state: &mut dyn Modules, (module, proc, param): Self::Args) -> Result<Listed, Halt> {
        let call = Enumeration { width: F::ENCODING, module, proc, param: param.get() };
        types(state, call)
    }
}

/// `EnumResourceNames`。
///
/// # 契約
/// - 後: [`names`] の列を呼び、0 が返れば FALSE と ERROR_RESOURCE_ENUM_USER_STOP、尽きれば TRUE @test(sake::guests enumres::the_default_host_matches_windows) @test(a_zero_stops_the_listing)
pub struct EnumResourceNames<F>(PhantomData<F>);

impl<F: Form> List for EnumResourceNames<F> {
    type Args = (Hinstance, Va, Va, Va);
    type State<'a> = &'a mut dyn Modules;
    type Ask = Guarded;
    const ENDINGS: Endings = ENDINGS;

    fn list(state: &mut dyn Modules, (module, kind, proc, param): Self::Args) -> Result<Listed, Halt> {
        let call = Enumeration { width: F::ENCODING, module, proc, param: param.get() };
        names(state, call, kind)
    }
}

/// `EnumResourceLanguages`。
///
/// # 契約
/// - 後: [`languages`] の列を呼び、0 が返れば FALSE と ERROR_RESOURCE_ENUM_USER_STOP、尽きれば TRUE で最後のエラーは 0 @test(sake::guests enumres::the_default_host_matches_windows) @test(a_zero_stops_the_listing)
pub struct EnumResourceLanguages<F>(PhantomData<F>);

impl<F: Form> List for EnumResourceLanguages<F> {
    type Args = (Hinstance, Va, Va, Va, Va);
    type State<'a> = &'a mut dyn Modules;
    type Ask = Guarded;
    const ENDINGS: Endings = LANGUAGE_ENDINGS;

    fn list(state: &mut dyn Modules, (module, kind, name, proc, param): Self::Args) -> Result<Listed, Halt> {
        let call = Enumeration { width: F::ENCODING, module, proc, param: param.get() };
        languages(state, call, (kind, name))
    }
}
