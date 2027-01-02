//! 子に作るクラスが、ゲストのクラスに無いシステムのクラスかを調べる ([`super`])。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake_user32_core::template::ItemClass;

use crate::class::{class_key, class_name};
use crate::{Encoding, User};

/// ComboBox のクラスの大文字の名前。
const COMBO_KEY: &[u8] = b"COMBOBOX";

/// 子に作るクラスの名前 `name` が、ゲストのクラスに無いシステムのクラスなら、大文字にしたその名前。
///
/// # 契約
/// - 拒む: [`class_name`] の拒むもの
/// - 後: ゲストのクラスか引けない名前なら `None`。名前を読めなければ access violation の答え @test(sake::guests listwide::the_default_host_matches_windows) @test(sake::guests listview::the_default_host_matches_windows)
pub(super) fn system_class(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (name, instance): (u32, u32)) -> Result<Result<Option<Vec<u8>>, Reply>, End> {
    Ok(match class_name(ctx, encoding.create_window(), encoding, name)? {
        Ok(Ok(text)) => {
            let key = class_key(text);
            Ok(ctx.dll().find_class(&key, instance).is_none().then_some(key))
        }
        Ok(Err(_)) => Ok(None),
        Err(reply) => Err(reply),
    })
}

/// CreateWindowExW で親を渡して作るウィンドウ: 持ち主のあるもの ([`wide_popup`])、comctl32 の一覧か、ゲストのクラスの子。
///
/// # 契約
/// - 拒む: [`wide_popup`] と [`crate::child::create`] の拒むものなら `End`
/// - 後: 子を作り始める @test(sake::guests listwide::the_default_host_matches_windows) @test(sake::guests widewin::the_default_host_matches_windows)
pub(super) fn wide_child(ctx: &mut Ctx<'_, '_, User>, args: [u32; 12]) -> Result<Reply, End> {
    let [_, name, _, style, _, _, _, _, _, _, instance, _] = args;
    if style & crate::family::WS_CHILD == 0 {
        return wide_popup(ctx, args);
    }
    match system_class(ctx, Encoding::Wide, (name, instance))? {
        Ok(system) if system.as_deref() == Some(crate::inherited::listview::CLASS_KEY) && crate::needs::comctl32_loaded(ctx) => {
            crate::inherited::listview::create_window(ctx, Encoding::Wide, args)
        }
        Ok(system) if system.as_deref() == Some(crate::inherited::tab::CLASS_KEY) && crate::needs::comctl32_loaded(ctx) => {
            crate::inherited::tab::create_window(ctx, Encoding::Wide, args)
        }
        Ok(system) if system.as_deref() == Some(COMBO_KEY) => crate::control::child::create_child(ctx, Encoding::Wide, args, &ItemClass::ComboBox),
        Ok(_) => crate::child::create(ctx, Encoding::Wide, args),
        Err(reply) => Ok(reply),
    }
}

/// CreateWindowExW で持ち主を渡して作るウィンドウ (ゲストのクラスか comctl32 の tooltips_class32)。
///
/// # 契約
/// - 拒む: [`super::owner_of`] の拒む持ち主、[`super::create_top`] の拒むもの (他のシステムのクラスも) なら `End`
/// - 後: 持ち主のあるウィンドウを作り始める @test(sake::guests tooltip::the_default_host_matches_windows) @test(sake::guests themepop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`super::create_top`] の失敗
fn wide_popup(ctx: &mut Ctx<'_, '_, User>, args: [u32; 12]) -> Result<Reply, End> {
    let [_, _, _, _, _, _, _, _, parent, _, _, _] = args;
    let owner = sake_user32_core::creating::owner_of(&ctx.dll().windows, ctx.at().thread, sake_winapi::args::Hwnd(parent)).map_err(|case| unsupported(Encoding::Wide.create_window(), case))?;
    super::create_top(ctx, Encoding::Wide, args, crate::Family::Owned { owner })
}
