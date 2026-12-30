//! 書体に無い文字の代わりの書体を探すのに使う機械の表を貸し、[`sake_dwrite_core::mapping`] の頼みを運ぶ。

use core::fmt::Debug;

use super::Dwrite;
use super::api::aimed;
use super::cases::DwriteCase;
use super::collection::{family_made, font_made, machine as collections, system_collection, usual_families};
use super::held::{dropped, referenced};
use super::object::{Home, Kind};
use sake::end::End;
use sake::run::CodePage;
use sake::win::Reply;
use sake::win::args::ComObject;
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_dwrite_core::factory::system::Asked;
use sake_dwrite_core::fallback::covering::{Lookup, covering as covered};
use sake_dwrite_core::fallback::{Fallbacks, Halt, JAPANESE_FALLBACK, Tongue, WESTERN_FALLBACK};
use sake_dwrite_core::first::Work;
use sake_dwrite_core::mapping::{Asking, Mapper, Seek, Sought, Table};
use sake_save::Save;

pub(super) use sake_dwrite_core::fallback::covering::{Cover, Spoken, Wish, tongue_of};

/// IDWriteFontFallback::MapCharacters。
const API: &str = "IDWriteFontFallback::MapCharacters";

/// 渡し手に、読む前に一度だけ照会されるインターフェイス (公開されていない。guest/dwfallrun.golden の query)。
const ASKED_SOURCE: [u32; 4] = [0x4A1B_37B6, 0x494D_E40B, 0xB1F5_5195, 0x7753_E9BA];

/// 機械の、代わりの書体の表。
///
/// # 契約
/// - 後: ANSI コードページごとの、測った機械の表 @test(sake::guests dwfall::the_default_host_matches_windows)
const fn machine(page: CodePage) -> &'static Fallbacks {
    match page {
        CodePage::Western => &WESTERN_FALLBACK,
        CodePage::Japanese => &JAPANESE_FALLBACK,
    }
}

/// 利用者の地域の言語。
///
/// # 契約
/// - 後: 機械の ANSI コードページの言語 @test(sake::guests dwfall::the_default_host_matches_windows)
pub(super) const fn user_tongue(page: CodePage) -> Tongue {
    match page {
        CodePage::Western => Tongue::Other,
        CodePage::Japanese => Tongue::Japanese,
    }
}

/// [`covered`] を、この機械の表と書体のファイルと、工場 `factory` のいつもの集まりの家族で。
///
/// # 契約
/// - 拒む: [`covered`] の止まる理由と、工場でないポインタ
/// - 後: [`covered`] の答え @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfallrun::the_default_host_matches_windows)
pub(super) fn covering(ctx: &Ctx<'_, '_, Dwrite>, factory: u32, wish: Wish<'_>) -> Result<Option<(usize, Cover)>, Halt> {
    let rows = usual_families(ctx, API, factory).map_err(|_| Halt::Stop(sake::win::step::Halt::Refused(DwriteCase::NotObject.into())))?;
    covered(Lookup { tables: machine(ctx.core().code_page), files: &ctx.under().system, rows }, wish)
}

impl Table for Dwrite {
    fn fallback_factory(&self, this: ComObject) -> Option<u32> {
        match self.objects.kind_ref(this.0)? {
            Kind::Fallback { factory } => Some(*factory),
            Kind::Factory(_) | Kind::Format(_) | Kind::Layout(_) | Kind::Params(_) | Kind::Substitution | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Strings(_) => None,
        }
    }

    fn renewed(&self, factory: u32) -> Option<bool> {
        match self.objects.kind_ref(factory)? {
            Kind::Factory(body) => Some(body.system.renewed()),
            Kind::Format(_) | Kind::Layout(_) | Kind::Params(_) | Kind::Substitution | Kind::Fallback { .. } | Kind::Collection { .. } | Kind::Family { .. } | Kind::List { .. } | Kind::Font { .. } | Kind::FontFace { .. } | Kind::File { .. } | Kind::Loader | Kind::Strings(_) => None,
        }
    }
}

/// MapCharacters に貸すオブジェクトの表と機械の表と呼び出し元のメモリ。
pub(super) fn mapper<'a>(ctx: &'a mut Ctx<'_, '_, Dwrite>) -> Mapper<'a> {
    let (process, page) = (ctx.process(), ctx.core().code_page);
    let (dwrite, under, _, env) = ctx.layers();
    Mapper { table: dwrite, fallbacks: machine(page), user: user_tongue(page), machine: collections(page), files: &under.system, guest: Guest::new(env, process) }
}

/// 渡し手の方法を呼ぶ。
fn called<N: Save + Clone + Debug + 'static>(ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>, (source, asking, position): (u32, Asking, u32)) -> Result<Reply, End> {
    let empty = || Arg::Block(vec![0; 4]);
    let (slot, args) = match asking {
        Asking::Query => (0u32, vec![Arg::Block(sake::guest::le_bytes(&ASKED_SOURCE)), empty()]),
        Asking::Text(_) => (3, vec![Arg::Value(position), empty(), empty()]),
        Asking::Locale => (6, vec![Arg::Value(position), empty(), empty()]),
    };
    let (target, args) = match aimed(ctx, source, slot, args)? {
        Ok(aimed) => aimed,
        Err(reply) => return Ok(reply),
    };
    Ok(Reply::Call(Callback { target, args, then: keep.then() }))
}

impl Carry<Dwrite> for Seek {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<Sought, N>, End> {
        let made = match self {
            Self::Source { source, asking, position } => return called(ctx, keep, (source, asking, position)).map(Carried::Later),
            Self::Private => {
                if ctx.dll_mut().first.does(Work::Private) {
                    ctx.set_last_error(WinError::FILE_NOT_FOUND)?;
                }
                0
            }
            Self::Font { factory, collection, row, look } => {
                let collection = if let Some(collection) = collection {
                    referenced(ctx, API, collection)?;
                    collection
                } else {
                    system_collection(ctx, API, factory, Asked::USUAL)?
                };
                let family = family_made(ctx, API, collection, row)?;
                let font = font_made(ctx, API, (Home { collection, family }, look))?;
                dropped(ctx, API, family)?;
                dropped(ctx, API, collection)?;
                font
            }
        };
        Ok(Carried::Now(Sought::Made(made), keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Sought, End> {
        match arrived {
            Arrived::Returned(result, contents) => Ok(Sought::Answered { result, contents: contents.to_vec() }),
            Arrived::Woken(_) => Err(state("渡し手の戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}
