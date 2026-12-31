//! ゲストのクラスの登録と W の照会。A と W は同じ名前とアトムの表を使う。
//! 手続きは登録した文字種でだけ返す。文字種をまたぐ手続きや CREATESTRUCT は作らない。

use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::abi::{self, Guest};
use super::api::{NAME_LIMIT, name};
use sake_user32_core::classes::Registration;
use sake_user32_core::classes::register::{Registering, Registrable};
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_save::Save;
use core::fmt::Debug;
use super::{Encoding, User};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::unsupported;
use sake::win::state;

/// クラスの名前を比べるための形 (ASCII の大文字)。渡した名前の領域をそのまま使い、写さない。元の綴りも要るなら、呼ぶ側が写しを渡す。
///
/// # 契約
/// - 後: ASCII の大文字にした名前 (冪等) @test(class_names_compare_in_ascii_upper_case)
#[must_use]
pub fn class_key(mut name: Vec<u8>) -> Vec<u8> {
    name.make_ascii_uppercase();
    name
}
use sake::win::Reply;

/// 関数の文字種 `encoding` のクラスの名前の引数 (綴りのままの ASCII か ANSI のバイト)。HIWORD が 0 ならアトムとして `Err(atom)`。
///
/// # 契約
/// - 拒む: A 版は [`name`] の拒むもの、W 版は ASCII でない名前か終わりの 0 を含めて 256 語を超える名前なら `End`
/// - 後: HIWORD が 0 ならアトム、他は終わりの 0 の前までの名前。読めなければ access violation の答え @test(sake::classexw measured_registration_rows_match_windows) @test(sake::guests widewin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。クラスの表は変えない
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End>)]
pub(super) fn class_name(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, addr: u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End> {
    if encoding == Encoding::Ansi || sake_user32_core::control::calc::high_word(addr) == 0 {
        return name(ctx, api, addr);
    }
    let at = ctx.at();
    let text = match abi::read_wide(ctx.core().process, ctx.env(), Va::new(addr), NAME_LIMIT).or_raise(at)? {
        Ok(Some(text)) => text,
        Ok(None) => return Err(unsupported(api, User32Case::ClassNameOver256Words)),
        Err(reply) => return Ok(Err(reply)),
    };
    text.ascii().map(|text| Ok(Ok(text))).ok_or(unsupported(api, User32Case::NonAsciiClassName))
}

impl Carry<User> for Registrable {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<bool, N>, End> {
        let Registration { big, small } = self.0;
        let registrable = icon::registrable(ctx.dll(), big, small).map_err(|case| unsupported(keep.api(), case))?;
        Ok(Carried::Now(registrable, keep))
    }

    fn received(_: Arrived<'_>) -> Result<bool, End> {
        Err(state("その場で済むアイコンの尋ねに、済んだ知らせが届いた"))
    }
}

/// クラスの登録の借りる状態。
pub(super) fn registering<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Registering<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    let User { local, atoms, .. } = user;
    Registering { classes: &mut local.classes, extras: &mut local.class_bytes, atoms, guest: sake::win::step::Guest::new(env, process) }
}

/// 文字種 `encoding` の関数 `api` が使うクラスの文字種を確かめる。
///
/// # 契約
/// - 拒む: 関数と文字種の違うクラスなら、W で登録したクラスは `WideClass`、A で登録したクラスは `OtherEncodingClass` (手続きの引数の変換を測っていない) @kani(user_ansi_class_gate)
/// - 後: 文字種の同じクラスだけを通す @test(sake::classexw unsupported_crossings_stop_by_name_and_atom)
pub(super) fn require_encoding(api: &'static str, encoding: Encoding, class: Encoding) -> Result<(), End> {
    match (encoding, class) {
        (Encoding::Ansi, Encoding::Ansi) | (Encoding::Wide, Encoding::Wide) => Ok(()),
        (Encoding::Ansi, Encoding::Wide) => Err(unsupported(api, User32Case::WideClass)),
        (Encoding::Wide, Encoding::Ansi) => Err(unsupported(api, User32Case::OtherEncodingClass)),
    }
}

pub(crate) mod icon;

impl User {
    /// アトム `atom` のクラスがモジュール `instance` から引けるならそのアトム (全体のクラスはどのモジュールからも。guest/globalclass.golden)。
    #[must_use]
    pub fn atom_class(&self, atom: u16, instance: u32) -> Option<u16> {
        sake_user32_core::classscope::atomic(&self.local.classes, atom, instance)
    }

    /// 名前とモジュールでクラスを探す。そのモジュールの全体でないクラスが先で、無ければ全体のクラス (guest/globalclass.golden)。
    ///
    /// # 契約
    /// - 拒む: その名前とモジュールのクラスが無ければ `None`
    /// - 後: そのクラスのアトム @test(the_gui_scenario_matches_windows)
    #[must_use]
    pub fn find_class(&self, key: &[u8], instance: u32) -> Option<u16> {
        sake_user32_core::classscope::named(&self.local.classes, key, instance)
    }
}

mod query;
pub(super) use query::class_info;
#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    #[test]
    fn unmeasured_first_calls_stop_window_creation() {
        let mut metrics = super::super::frame::MetricsOnce::default();
        metrics.saw(super::super::frame::FirstUse::UNMEASURED);
        assert!(metrics.first("CreateWindowExA").is_err());
    }
}
