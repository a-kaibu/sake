//! ncrypt の関数の行。処理と状態は [`sake_advapi32_core::ncrypt`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_advapi32_core::ncrypt::agreement::{derive_key, secret_agreement};
use sake_advapi32_core::ncrypt::crypt::{decrypt, encrypt};
use sake_advapi32_core::ncrypt::keys::{create_persisted_key, export_key, finalize_key, import_key, sign_hash, verify_signature};
use sake_advapi32_core::ncrypt::listing::{EnumAlgorithms, EnumStorageProviders, FreeBuffer};
use sake_advapi32_core::ncrypt::named::{EnumKeys, open_key};
use sake_advapi32_core::ncrypt::objects::{delete_key, free_object, is_alg_supported, is_key_handle, open_storage_provider};
use sake_advapi32_core::ncrypt::properties::{get_property, set_property};
use sake_advapi32_core::ncrypt::{self as core, View};
use sake_save::Save;

/// ncrypt の状態 (プロセスごと)。
#[derive(Debug, Default, Save)]
pub struct Ncrypt {
    /// 提供者と鍵と乱数の番号。
    core: core::Ncrypt,
}

sake::win::leaf::leaf!(Ncrypt, Ncrypt);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

static APIS: [Api; 22] = [
    api!(Ncrypt, "NCryptCreatePersistedKey", pure(view) create_persisted_key),
    api!(Ncrypt, "NCryptDecrypt", pure(view) decrypt),
    api!(Ncrypt, "NCryptDeleteKey", pure(view) delete_key),
    api!(Ncrypt, "NCryptDeriveKey", pure(view) derive_key),
    api!(Ncrypt, "NCryptEncrypt", pure(view) encrypt),
    api!(Ncrypt, "NCryptEnumAlgorithms", step(view) EnumAlgorithms),
    api!(Ncrypt, "NCryptEnumKeys", step(view) EnumKeys),
    api!(Ncrypt, "NCryptEnumStorageProviders", step(view) EnumStorageProviders),
    api!(Ncrypt, "NCryptExportKey", pure(view) export_key),
    api!(Ncrypt, "NCryptFinalizeKey", pure(view) finalize_key),
    api!(Ncrypt, "NCryptFreeBuffer", step(view) FreeBuffer),
    api!(Ncrypt, "NCryptFreeObject", pure(view) free_object),
    api!(Ncrypt, "NCryptGetProperty", pure(view) get_property),
    api!(Ncrypt, "NCryptImportKey", pure(view) import_key),
    api!(Ncrypt, "NCryptIsAlgSupported", pure(view) is_alg_supported),
    api!(Ncrypt, "NCryptIsKeyHandle", pure(view) is_key_handle),
    api!(Ncrypt, "NCryptOpenKey", pure(view) open_key),
    api!(Ncrypt, "NCryptOpenStorageProvider", pure(view) open_storage_provider),
    api!(Ncrypt, "NCryptSecretAgreement", pure(view) secret_agreement),
    api!(Ncrypt, "NCryptSetProperty", pure(view) set_property),
    api!(Ncrypt, "NCryptSignHash", pure(view) sign_hash),
    api!(Ncrypt, "NCryptVerifySignature", pure(view) verify_signature),
];

impl sake::win::ctx::SetsLastError for Ncrypt {}

/// ncrypt の関数が借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Ncrypt>) -> View<'a> {
    let process = ctx.process();
    let (ncrypt, _, env) = ctx.neighbours();
    View { guest: Guest::new(env, process), state: &mut ncrypt.core }
}
