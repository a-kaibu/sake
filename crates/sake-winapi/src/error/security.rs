//! 署名・暗号・権限の関数のエラー。

use super::WinError;

impl WinError {
    /// ERROR_INTERNAL_ERROR (無い資源を消した後の EndUpdateResource、guest/upres.golden)
    pub const INTERNAL_ERROR: WinError = WinError(1359);
    /// ERROR_INVALID_SID
    pub const INVALID_SID: WinError = WinError(1337);
    /// ERROR_PRIVILEGE_NOT_HELD
    pub const PRIVILEGE_NOT_HELD: WinError = WinError(1314);
    /// NTE_BAD_UID (他の種類の提供者のハッシュの CryptDeriveKey、guest/cryptaes.golden)
    pub const BAD_UID: WinError = WinError(0x8009_0001);
    /// NTE_BAD_LEN (大きさ 0 の最後の塊の CryptDecrypt、guest/cryptrc4.golden)
    pub const BAD_LEN: WinError = WinError(0x8009_0004);
    /// NTE_BAD_ALGID (鍵のアルゴリズムでない番号、guest/cryptrc4.golden)
    pub const BAD_ALGID: WinError = WinError(0x8009_0008);
    /// NTE_BAD_TYPE (知らない鍵の項目、guest/cryptrc4.golden)
    pub const BAD_TYPE: WinError = WinError(0x8009_000A);
    /// NTE_BAD_KEY (AT_KEYEXCHANGE と AT_SIGNATURE でない鍵の番号の CryptGetUserKey、guest/cryptgen.golden)
    pub const BAD_KEY: WinError = WinError(0x8009_0003);
    /// NTE_NO_KEY (鍵の無い CryptGetUserKey、guest/cryptgen.golden)
    pub const NO_KEY: WinError = WinError(0x8009_000D);
    /// NTE_BAD_KEYSET (鍵の無い CryptSignHash、guest/cryptgen.golden)
    pub const BAD_KEYSET: WinError = WinError(0x8009_0016);
    /// NTE_SILENT_CONTEXT (確認の画面の無い提供者の CRYPT_USER_PROTECTED、guest/cryptgen.golden)
    pub const SILENT_CONTEXT: WinError = WinError(0x8009_0022);
    /// NTE_BAD_DATA (知らない ALG_ID の鍵の並び、guest/cryptrsa.golden)
    pub const BAD_DATA: WinError = WinError(0x8009_0005);
    /// NTE_BAD_SIGNATURE (合わない署名、guest/cryptrsa.golden)
    pub const BAD_SIGNATURE: WinError = WinError(0x8009_0006);
    /// CRYPT_E_NO_MATCH (guest/sigquery.golden)
    pub const CRYPT_NO_MATCH: WinError = WinError(0x8009_2009);
    /// CRYPT_E_INVALID_INDEX (guest/sigmsg.golden)
    /// CRYPT_E_NOT_FOUND (guest/sigcert.golden)
    pub const CRYPT_NOT_FOUND: WinError = WinError(0x8009_2004);
    /// CRYPT_E_FILE_ERROR (guest/wintrust.golden)
    pub const CRYPT_FILE_ERROR: WinError = WinError(0x8009_2003);
    /// TRUST_E_NOSIGNATURE (guest/wintrust.golden)
    pub const TRUST_NOSIGNATURE: WinError = WinError(0x800B_0100);
    /// TRUST_E_SUBJECT_FORM_UNKNOWN (guest/wintrust.golden)
    pub const TRUST_SUBJECT_FORM_UNKNOWN: WinError = WinError(0x800B_0003);
    /// TRUST_E_BAD_DIGEST (guest/wintrust.golden)
    pub const TRUST_BAD_DIGEST: WinError = WinError(0x8009_6010);
    /// TRUST_E_CERT_SIGNATURE (guest/wintrust.golden)
    pub const TRUST_CERT_SIGNATURE: WinError = WinError(0x8009_6004);
    /// CERT_E_UNTRUSTEDROOT (guest/wintrust.golden)
    pub const CERT_UNTRUSTEDROOT: WinError = WinError(0x800B_0109);
    /// CRYPT_E_INVALID_INDEX (guest/sigmsg.golden)
    pub const CRYPT_INVALID_INDEX: WinError = WinError(0x8009_1008);
    /// CRYPT_E_INVALID_MSG_TYPE (guest/sigmsg.golden)
    pub const CRYPT_INVALID_MSG_TYPE: WinError = WinError(0x8009_1004);
    /// NTE_BAD_VER (知らない版の鍵の並び、guest/cryptrsa.golden)
    pub const BAD_VER: WinError = WinError(0x8009_0007);
    /// NTE_BAD_KEY_STATE (公開鍵の秘密の並びの書き出し、guest/cryptrsa.golden)
    pub const BAD_KEY_STATE: WinError = WinError(0x8009_000B);
    /// NTE_NOT_FOUND (公開鍵の塩、guest/cryptrsa.golden)
    pub const NTE_NOT_FOUND: WinError = WinError(0x8009_0011);
    /// NTE_BAD_HASH_STATE (値を取り出したハッシュにデータを足す)
    pub const BAD_HASH_STATE: WinError = WinError(0x8009_000C);
    /// NTE_BAD_FLAGS (提供者を取る・解放する知らない旗、guest/cryptw.golden)
    pub const BAD_FLAGS: WinError = WinError(0x8009_0009);
    /// NTE_BAD_PROV_TYPE (範囲の外の提供者の種類、guest/cryptw.golden)
    pub const BAD_PROV_TYPE: WinError = WinError(0x8009_0014);
    /// NTE_PROV_TYPE_NO_MATCH (名前と種類の食い違う提供者、guest/cryptsha2.golden)
    pub const PROV_TYPE_NO_MATCH: WinError = WinError(0x8009_001B);
    /// NTE_PROV_TYPE_NOT_DEF (既定の提供者の無い種類、guest/cryptw.golden)
    pub const PROV_TYPE_NOT_DEF: WinError = WinError(0x8009_0017);
    /// NTE_KEYSET_NOT_DEF (機械に無い提供者の名前、guest/cryptw.golden)
    pub const KEYSET_NOT_DEF: WinError = WinError(0x8009_0019);
    /// ERROR_NO_IMPERSONATION_TOKEN
    pub const NO_IMPERSONATION_TOKEN: WinError = WinError(1309);
    /// ERROR_GENERIC_NOT_MAPPED
    pub const GENERIC_NOT_MAPPED: WinError = WinError(1360);
    /// ERROR_NONE_MAPPED
    pub const NONE_MAPPED: WinError = WinError(1332);
    /// ERROR_INVALID_DATATYPE
    pub const INVALID_DATATYPE: WinError = WinError(1804);
    /// ERROR_UNKNOWN_REVISION
    pub const UNKNOWN_REVISION: WinError = WinError(1305);
    /// ERROR_REVISION_MISMATCH
    pub const REVISION_MISMATCH: WinError = WinError(1306);
    /// ERROR_INVALID_ACL
    pub const INVALID_ACL: WinError = WinError(1336);
    /// ERROR_INVALID_SECURITY_DESCR
    pub const INVALID_SECURITY_DESCR: WinError = WinError(1338);
    /// ERROR_ALLOTTED_SPACE_EXCEEDED
    pub const ALLOTTED_SPACE_EXCEEDED: WinError = WinError(1344);
    /// ERROR_BAD_IMPERSONATION_LEVEL。
    pub const BAD_IMPERSONATION_LEVEL: WinError = WinError(1346);
}
