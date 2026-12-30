//! 待ち合わせのオブジェクト (イベント・セマフォ・mutex・待機可能タイマ) を、名前と権利で作る・開く・閉じる。
//!
//! 種類ごとの関数 (A 版・W 版・Ex 版) は引数を [`Recipe`] と権利にするだけで、名前空間・権利・ハンドルの数の規則はここに一度だけ書く
//! (guest/syncex.golden)。確かめる順は、作るときは、セマフォの数、監査の権利、
//! 名前の誤り、種類の違い、他の権利で、開くときは、名前の誤り、無い名前、種類の違い、監査の権利、他の権利である。

use sake::end::End;
use sake::win::Reply;
use sake::win::args::{AccessMask, Bool32};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::namespace::namespace;
use sake::win::kernel32::rights::Kind;
use sake::win::portable::SecurityIn;
use sake::win::step;
use sake_kernel32_core::sync::named::{self, Creation, Opening};

pub use sake_kernel32_core::sync::named::{Recipe, mode};

use crate::objects::NameIn;

/// 名前 `name` の `recipe` のオブジェクトを権利 `asked` で作るか、同じ名前のものを開く (`Create*` の関数)。
///
/// # 契約
/// - 拒む: 読めない名前と属性、NULL でない記述子は `api` の `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: 作れない数のセマフォは ERROR_INVALID_PARAMETER、名前を渡して監査の権利を求めれば ([`Rights::auditable`]) その最後のエラー、作れない名前はその最後のエラーで NULL。同じ名前のものがあれば、種類と権利 ([`Rights::opened`]) を確かめた新しいハンドルで最後のエラーは ERROR_ALREADY_EXISTS (初めの状態は見ない)、確かめて断ればその最後のエラーで NULL。無ければ、`recipe` のものを作って最後のエラーは 0。NULL と空の名前は名前の無いもの。属性の継承の印をハンドルに付ける @test(sake::guests syncex::the_default_host_matches_windows) @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests semname::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kome の資源が尽きれば ERROR_NO_SYSTEM_RESOURCES と NULL
pub fn create(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (security, name): (SecurityIn, NameIn), recipe: Recipe, asked: AccessMask) -> Result<Reply, End> {
    let process = ctx.process();
    let inherited = !security.is_null() && sake::win::security::attributes(process, ctx.env(), api, security)?;
    let answer = named::create(namespace(ctx), Creation { name: name.at(), recipe, asked, inherited });
    step::concluded(ctx, api, answer)
}

/// 全ての権利で作る ([`create`]。権利の引数の無い関数)。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: 種類の全ての権利を求めた [`create`] の答え @test(sake::guests syncex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`create`] の失敗
pub fn create_whole(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, place: (SecurityIn, NameIn), recipe: Recipe) -> Result<Reply, End> {
    create(ctx, api, place, recipe, AccessMask(recipe.kind().all()))
}

/// 名前 `name` の種類 `kind` のオブジェクトを、権利 `asked` で開く (`Open*` の関数)。
///
/// # 契約
/// - 拒む: 読めない名前は `api` の `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: 開けない名前 ([`objects::Name::into_opening`]) はその最後のエラー、無い名前は ERROR_FILE_NOT_FOUND、種類と権利の誤りは [`Rights::opened`] の最後のエラーで NULL。他は新しいハンドル (`inherit` が 0 でなければ継承の印を付ける) で、最後のエラーは変えない @test(sake::guests syncex::the_default_host_matches_windows) @test(sake::guests childproc::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kome の資源が尽きれば ERROR_NO_SYSTEM_RESOURCES と NULL
pub fn open(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, kind: Kind, (asked, inherit, name): (AccessMask, Bool32, NameIn)) -> Result<Reply, End> {
    let answer = named::open(namespace(ctx), Opening { name: name.at(), kind, asked, inherited: inherit.0 != 0 });
    step::concluded(ctx, api, answer)
}
