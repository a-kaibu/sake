//! MCI の構造体の命令の引数を、幅の形で読み書きする。欄の位置は [`sake_winmm_core::mciparams`]。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::guest::Va;
use sake_winapi::portable::MciParamsAt;
use sake_winapi::word::Word;
use sake::win::step::{Guest, ended};
use sake_winmm_core::mciparams::{Field, Params, size};

use crate::cases::WinmmCase;

use super::Winmm;
use super::api::write_word;

/// 構造体の欄 `index` の番地。
pub(super) fn address(params: MciParamsAt, fields: &[Field], index: usize) -> Va {
    sake_winmm_core::mciparams::address(params.width(), params.at(), fields, index)
}

/// 欄の並び `fields` の初めの `N` 個を、32 ビットの値にして読む ([`Params::read`])。
///
/// # 契約
/// - 拒む: 読めなければ `Unsupported`
/// - 後: 各欄の値 @test(sake::guests x64mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読む途中の kome の失敗
pub(super) fn read<const N: usize>(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, params: MciParamsAt, fields: &[Field]) -> Result<[u32; N], End> {
    let process = ctx.process();
    let mut guest = Guest::new(ctx.env(), process);
    places(params).read(&mut guest, fields).map_err(|halt| ended(api, halt))
}

/// 呼び出しの構造体の幅と番地。
pub(super) const fn places(params: MciParamsAt) -> Params {
    Params { width: params.width(), at: Va::new(params.at().get()) }
}

/// 欄 `index` に値を書く。番地の幅の欄は上の語を 0 にする。
///
/// # 契約
/// - 拒む: 書けなければ `Unsupported`
/// - 後: 欄に `value` がある @test(sake::guests x64mciwave::the_default_host_matches_windows)
pub(super) fn write(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, params: MciParamsAt, (fields, index): (&[Field], usize), value: u32) -> Result<(), End> {
    let at = address(params, fields, index).get();
    let wide = fields.get(index).is_some_and(|field| size(params.width(), *field) == 8) && params.width() == Word::Wide;
    let (_, core, env) = ctx.parts();
    let written = write_word(core.process, env, at, value)? && (!wide || write_word(core.process, env, at.wrapping_add(4), 0)?);
    if written { Ok(()) } else { Err(unsupported(api, WinmmCase::UnwritableMciStruct)) }
}
