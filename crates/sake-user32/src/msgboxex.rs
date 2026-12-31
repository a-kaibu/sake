//! MessageBoxExA・W と MessageBoxIndirectA・W。箱は [`super::msgbox`] が作り、ここは引数の読み方だけを持つ。
//!
//! MessageBoxEx の言語の番号は、欧米版の Windows では箱を変えない (guest/msgboxex.golden)。MSGBOXPARAMS の読み方は
//! [`sake_user32_core::msgboxparams`]。

use sake::end::End;
use sake::guest::Va;
use sake_num::{Absent, OrAbsent};
use sake::win::Reply;
use sake::win::api::{Api, unsupported};
use sake::win::args::{Flags, Hwnd as Handle};
use sake::win::ctx::Ctx;
use sake::win::abi::{self, Guest};
use sake::win::kernel32::codepage::ansi;
use sake_user32_core::msgboxparams::{self, SIZE, Source};

use crate::cases::User32Case;
use crate::msgbox::{message_box, pointed};
use crate::resource::{StringApi, string_resource};
use crate::{Encoding, User};

/// 関数の表。
pub static APIS: [Api; 4] = [
    row!(User32, "MessageBoxExA", message_box_ex_a, crate::frame::FirstUse::UNMEASURED, loads Unmeasured),
    row!(User32, "MessageBoxExW", message_box_ex_w, crate::frame::FirstUse::UNMEASURED, loads Unmeasured),
    row!(User32, "MessageBoxIndirectA", message_box_indirect_a, crate::frame::FirstUse::UNMEASURED, loads Unmeasured),
    row!(User32, "MessageBoxIndirectW", message_box_indirect_w, crate::frame::FirstUse::UNMEASURED, loads Unmeasured),
];

/// 終わりに書く API。
const API: &str = "MessageBoxIndirect";

/// MessageBoxExA と MessageBoxExW の引数。
type ExArgs = (Handle, Va, Va, Flags, Flags);

/// 番地で渡した本文と題の MessageBox。
fn boxed(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (owner, text, caption, flags, _): ExArgs) -> Result<Reply, End> {
    message_box(ctx, encoding, (owner, flags), |ctx| pointed(ctx, encoding, (text, caption)))
}

/// MessageBoxExA。
///
/// # 契約
/// - 後: 言語の番号を除いた MessageBoxA と同じ @test(sake::guests msgboxex::the_default_host_matches_windows)
fn message_box_ex_a(ctx: &mut Ctx<'_, '_, User>, args: ExArgs) -> Result<Reply, End> {
    boxed(ctx, Encoding::Ansi, args)
}

/// MessageBoxExW。
///
/// # 契約
/// - 後: 言語の番号を除いた MessageBoxW と同じ @test(sake::guests msgboxex::the_default_host_matches_windows)
fn message_box_ex_w(ctx: &mut Ctx<'_, '_, User>, args: ExArgs) -> Result<Reply, End> {
    boxed(ctx, Encoding::Wide, args)
}

/// MSGBOXPARAMS の文字列の引数 `source` の、既定の ANSI コードページのバイト。NULL は `None`。
///
/// # 契約
/// - 拒む: 読めない文字列、hInstance が NULL の資源の番号、ANSI にできない資源なら `End`
/// - 後: 番地の文字列か、`instance` の文字列の資源。無い番号の資源は空の文字列 (題なら "Error" にしない) @test(sake::guests msgboxex::the_default_host_matches_windows)
fn bytes(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, instance: u32, source: Source) -> Result<Option<Vec<u8>>, End> {
    match source {
        Source::Null => Ok(None),
        Source::Text(at) => crate::msgbox::read(ctx, encoding, at).map(Some),
        Source::Resource(id) => {
            if instance == 0 {
                return Err(unsupported(API, User32Case::MessageBoxResourceWithoutModule));
            }
            let api = match encoding {
                Encoding::Ansi => StringApi::Ansi,
                Encoding::Wide => StringApi::Wide,
            };
            let units = string_resource(api, ctx, instance, u32::from(id))?.absent_default(Absent::NotFound);
            ansi(&units, ctx.core().code_page).ok_or(unsupported(API, User32Case::CharNotAnsi)).map(Some)
        }
    }
}

/// MessageBoxIndirectA と MessageBoxIndirectW。
///
/// # 契約
/// - 拒む: 読めない構造体、[`bytes`] と [`message_box`] の拒むもの、本文が NULL なら `End`
/// - 後: 欄の持ち主・本文・題・旗の MessageBox @test(sake::guests msgboxex::the_default_host_matches_windows)
fn indirect(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, at: Va) -> Result<Reply, End> {
    let mut raw = [0u8; SIZE];
    abi::read_into(ctx.core().process, ctx.env(), at, &mut raw).or_unsupported(API, User32Case::UnreadableName)?;
    let params = msgboxparams::params(&raw);
    message_box(ctx, encoding, (Handle(params.owner), Flags(params.style)), |ctx| {
        let body = bytes(ctx, encoding, params.instance, params.text)?.ok_or(unsupported(API, User32Case::UnreadableName))?;
        let caption = bytes(ctx, encoding, params.instance, params.caption)?;
        Ok((body, caption))
    })
}

/// MessageBoxIndirectA。
///
/// # 契約
/// - 後: [`indirect`] の ANSI 版 @test(sake::guests msgboxex::the_default_host_matches_windows)
fn message_box_indirect_a(ctx: &mut Ctx<'_, '_, User>, (params,): (Va,)) -> Result<Reply, End> {
    indirect(ctx, Encoding::Ansi, params)
}

/// MessageBoxIndirectW。
///
/// # 契約
/// - 後: [`indirect`] の Unicode 版 @test(sake::guests msgboxex::the_default_host_matches_windows)
fn message_box_indirect_w(ctx: &mut Ctx<'_, '_, User>, (params,): (Va,)) -> Result<Reply, End> {
    indirect(ctx, Encoding::Wide, params)
}
