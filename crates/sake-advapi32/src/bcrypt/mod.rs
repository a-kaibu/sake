//! bcrypt の関数の行。処理と状態は [`sake_advapi32_core::bcrypt`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_advapi32_core::bcrypt::calls::{self, GenRandom, OpenAlgorithmProvider, View, close_algorithm_provider};
use sake_advapi32_core::bcrypt::hashes::{create_hash, destroy_hash, finish_hash, get_property, hash_data};
use sake_advapi32_core::bcrypt::keys::{destroy_key, export_key, finalize_key_pair, generate_key_pair, import_key_pair, sign_hash, verify_signature};
use sake_save::Save;

/// bcrypt の状態 (プロセスごと)。
#[derive(Debug, Default, Save)]
pub struct Bcrypt {
    /// 提供者・鍵・ハッシュと乱数の番号。
    core: calls::Bcrypt,
}

sake::win::leaf::leaf!(Bcrypt, Bcrypt);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

static APIS: [Api; 15] = [
    api!(Bcrypt, "BCryptCloseAlgorithmProvider", pure(view) close_algorithm_provider),
    api!(Bcrypt, "BCryptCreateHash", pure(view) create_hash),
    api!(Bcrypt, "BCryptDestroyHash", pure(view) destroy_hash),
    api!(Bcrypt, "BCryptDestroyKey", pure(view) destroy_key),
    api!(Bcrypt, "BCryptExportKey", pure(view) export_key),
    api!(Bcrypt, "BCryptFinalizeKeyPair", pure(view) finalize_key_pair),
    api!(Bcrypt, "BCryptFinishHash", pure(view) finish_hash),
    api!(Bcrypt, "BCryptGenRandom", step(view) GenRandom),
    api!(Bcrypt, "BCryptGenerateKeyPair", pure(view) generate_key_pair),
    api!(Bcrypt, "BCryptGetProperty", pure(view) get_property),
    api!(Bcrypt, "BCryptHashData", pure(view) hash_data),
    api!(Bcrypt, "BCryptImportKeyPair", pure(view) import_key_pair),
    api!(Bcrypt, "BCryptOpenAlgorithmProvider", step(view) OpenAlgorithmProvider),
    api!(Bcrypt, "BCryptSignHash", pure(view) sign_hash),
    api!(Bcrypt, "BCryptVerifySignature", pure(view) verify_signature),
];

impl sake::win::ctx::SetsLastError for Bcrypt {}

/// bcrypt の関数が借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Bcrypt>) -> View<'a> {
    let process = ctx.process();
    let (bcrypt, _, env) = ctx.neighbours();
    View { guest: Guest::new(env, process), state: &mut bcrypt.core }
}
