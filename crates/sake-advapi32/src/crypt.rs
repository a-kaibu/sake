//! 暗号のサービスの関数の行。処理と状態は [`sake_advapi32_core::crypt`]。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_advapi32_core::crypt::Crypto;
use sake_advapi32_core::crypt::cipher::{crypt_decrypt, crypt_destroy_key, crypt_encrypt};
use sake_advapi32_core::crypt::derive::crypt_derive_key;
use sake_advapi32_core::crypt::hashes::{crypt_create_hash, crypt_destroy_hash, crypt_get_hash_param, crypt_hash_data};
use sake_advapi32_core::crypt::pairs::{crypt_gen_key, crypt_get_user_key, crypt_sign_hash};
use sake_advapi32_core::crypt::params::{crypt_get_key_param, crypt_set_key_param};
use sake_advapi32_core::crypt::provider::{crypt_acquire_context_a, crypt_acquire_context_w, crypt_gen_random, crypt_release_context, rtl_gen_random};
use sake_advapi32_core::crypt::public::{crypt_export_key, crypt_import_key, crypt_verify_signature};

use crate::Advapi32;

/// 暗号のサービスの関数。
pub static APIS: [Api; 23] = [
    api!(Advapi32, "SystemFunction036", pure(crypto) rtl_gen_random),
    api!(Advapi32, "CryptAcquireContextA", pure(crypto) crypt_acquire_context_a, loads CryptProvider),
    api!(Advapi32, "CryptAcquireContextW", pure(crypto) crypt_acquire_context_w, loads CryptProvider),
    api!(Advapi32, "CryptGenRandom", pure(crypto) crypt_gen_random),
    api!(Advapi32, "CryptReleaseContext", pure(crypto) crypt_release_context),
    api!(Advapi32, "CryptCreateHash", pure(crypto) crypt_create_hash),
    api!(Advapi32, "CryptHashData", pure(crypto) crypt_hash_data),
    api!(Advapi32, "CryptGetHashParam", pure(crypto) crypt_get_hash_param),
    api!(Advapi32, "CryptDestroyHash", pure(crypto) crypt_destroy_hash),
    api!(Advapi32, "CryptDeriveKey", pure(crypto) crypt_derive_key),
    api!(Advapi32, "CryptEncrypt", pure(crypto) crypt_encrypt),
    api!(Advapi32, "CryptDecrypt", pure(crypto) crypt_decrypt),
    api!(Advapi32, "CryptGetKeyParam", pure(crypto) crypt_get_key_param),
    api!(Advapi32, "CryptSetKeyParam", pure(crypto) crypt_set_key_param),
    api!(Advapi32, "CryptDestroyKey", pure(crypto) crypt_destroy_key),
    api!(Advapi32, "CryptImportKey", pure(crypto) crypt_import_key),
    api!(Advapi32, "CryptExportKey", pure(crypto) crypt_export_key),
    api!(Advapi32, "CryptVerifySignatureA", pure(crypto) crypt_verify_signature),
    api!(Advapi32, "CryptVerifySignatureW", pure(crypto) crypt_verify_signature),
    api!(Advapi32, "CryptGenKey", pure(crypto) crypt_gen_key),
    api!(Advapi32, "CryptGetUserKey", pure(crypto) crypt_get_user_key),
    api!(Advapi32, "CryptSignHashA", pure(crypto) crypt_sign_hash),
    api!(Advapi32, "CryptSignHashW", pure(crypto) crypt_sign_hash),
];

/// 暗号のサービスの関数が借りるもの。
fn crypto<'a>(ctx: &'a mut Ctx<'_, '_, Advapi32>) -> Crypto<'a> {
    let process = ctx.process();
    let wide = ctx.view().is_wide();
    let (advapi, _, _, env) = ctx.layers();
    Crypto { guest: Guest::new(env, process), state: &mut advapi.crypt, wide }
}
