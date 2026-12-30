//! IDWriteFactory から IDWriteFactory3 の、[`sake_dwrite_core::factory::makers`] に貸すもの。

use sake::win::portable::WordOut;
use sake_dwrite_core::strings::STRING_LIMIT;
use super::api::{created, works};
use super::cases::DwriteCase;
use super::first::Work;
use super::held::kind_at;
use super::object::{Face, Kind};
use super::{Dwrite, needs};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest as _};
use sake::win::api::unsupported;
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_dwrite_core::factory::makers::{Makers, Table, Wanted};
use sake_dwrite_core::locales::names::Found;
use sake_save::Save;
use core::fmt::Debug;

/// `this` が工場であることを確かめ、出力先を NULL にする。
///
/// # 契約
/// - 拒む: `this` が工場でなければ `End`
/// - 後: 出力先が NULL。書けなければ access violation の答え @test(sake::guests dwparams::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, WordOut) -> Result<Result<(), Reply>, End>)]
pub(super) fn begun(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, this: u32, out: WordOut) -> Result<Result<(), Reply>, End> {
    let Kind::Factory(_) = kind_at(ctx, api, this)? else { return Err(unsupported(api, DwriteCase::NotObject)) };
    ctx.write_or_raise(out.at(), &out.encoded(0))
}

/// 0 で終わる UTF-16 の文字列の引数を読む。
///
/// # 契約
/// - 拒む: 0x100000 単位までに終わらなければ `End`
/// - 後: 終わりの 0 を含めない単位の並び。読めなければ access violation の答え @test(sake::guests dwformat::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, Va) -> Result<Result<Vec<u16>, Reply>, End>)]
pub(super) fn string(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, at: Va) -> Result<Result<Vec<u16>, Reply>, End> {
    let (process, place) = (ctx.process(), ctx.at());
    match abi::read_wide(process, ctx.env(), at, STRING_LIMIT).or_raise(place)? {
        Ok(Some(text)) => Ok(Ok(text.into_units())),
        Ok(None) => Err(unsupported(api, DwriteCase::LongString)),
        Err(reply) => Ok(Err(reply)),
    }
}

/// 工場の方法に貸すオブジェクトの表と呼び出し元のメモリ。
pub(super) fn makers<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Makers<'a> {
    let process = ctx.process();
    let (dwrite, _, _, env) = ctx.layers();
    Makers { table: dwrite, primary: sake_user32::monitors::PRIMARY, guest: Guest::new(env, process) }
}

impl Table for Dwrite {
    fn is_factory(&self, this: ComObject) -> bool {
        matches!(self.objects.kind_ref(this.0), Some(Kind::Factory(_)))
    }

    fn find_name(&mut self, name: &[u16]) -> Found {
        self.names.find(name, needs::is_installed_locale)
    }
}

impl Carry<Dwrite> for Wanted {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        let address = match self {
            Self::Params(work, params) => {
                works(ctx, work)?;
                created(ctx, Face::Main, Kind::Params(params))?
            }
            Self::Substitution => created(ctx, Face::Main, Kind::Substitution)?,
            Self::Thrown(error) => {
                if let Some(error) = error {
                    ctx.set_last_error(error)?;
                }
                works(ctx, Work::Throw)?;
                0
            }
        };
        Ok(Carried::Now(address, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("工場の頼みは後から届かない"))
    }
}
