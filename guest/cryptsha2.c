/*
 * 暗号のサービスの SHA-256・SHA-384・SHA-512 (CryptAcquireContextA・W の PROV_RSA_AES と名前のある提供者、CryptCreateHash・
 * CryptHashData・CryptGetHashParam・CryptDestroyHash)。ファイルのハッシュを取るアプリは PROV_RSA_AES を使う。
 *
 * 答えと最後のエラー (前に 1234 にする) と、ハッシュの値・大きさ・種類を書く。鍵の入れ物を作る使い方 (CRYPT_VERIFYCONTEXT の
 * 無い提供者) は機械の状態を変えるので使わない。
 */
#include "out.h"

typedef unsigned int HCRYPT;
typedef const unsigned short *LPCWSTR;
typedef const char *LPCSTR_;
IMPORT BOOL WINAPI CryptAcquireContextW(HCRYPT *prov, LPCWSTR container, LPCWSTR provider, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CryptAcquireContextA(HCRYPT *prov, LPCSTR_ container, LPCSTR_ provider, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CryptReleaseContext(HCRYPT prov, DWORD flags);
IMPORT BOOL WINAPI CryptCreateHash(HCRYPT prov, DWORD alg, HCRYPT key, DWORD flags, HCRYPT *hash);
IMPORT BOOL WINAPI CryptHashData(HCRYPT hash, const unsigned char *data, DWORD size, DWORD flags);
IMPORT BOOL WINAPI CryptGetHashParam(HCRYPT hash, DWORD param, unsigned char *data, DWORD *size, DWORD flags);
IMPORT BOOL WINAPI CryptDestroyHash(HCRYPT hash);
IMPORT BOOL WINAPI CryptGenRandom(HCRYPT prov, DWORD length, unsigned char *buffer);

#define MARK 1234u
#define VERIFY 0xF0000000u
#define SILENT 0x40u
#define HP_ALGID 1u
#define HP_HASHVAL 2u
#define HP_HASHSIZE 4u

static unsigned char block[1024];

static void answer(const char *name, BOOL got) {
    DWORD error = GetLastError();
    put(name);
    put(" answer=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
}

static void param(const char *name, HCRYPT hash, DWORD which, DWORD room, int null) {
    unsigned char data[68];
    DWORD size = room;
    BOOL got;
    DWORD i;
    for (i = 0; i < 68; i++) {
        data[i] = 0xEE;
    }
    SetLastError(MARK);
    got = CryptGetHashParam(hash, which, null ? NULL : data, &size, 0);
    answer(name, got);
    put(" size=");
    put_hex(size);
    put(" data=");
    for (i = 0; i < 68; i += 4) {
        put_hex((DWORD)data[i] | (DWORD)data[i + 1] << 8 | (DWORD)data[i + 2] << 16 | (DWORD)data[i + 3] << 24);
        put(".");
    }
    put("\r\n");
}

static void acquired(const char *name, BOOL got, HCRYPT prov) {
    answer(name, got);
    put(" prov=");
    put_hex(prov == 0 ? 0u : (prov == 0xEEEEEEEEu ? 2u : 1u));
    put("\r\n");
}

static void released(const char *name, HCRYPT prov) {
    SetLastError(MARK);
    answer(name, CryptReleaseContext(prov, 0));
    put("\r\n");
}

/* 一つのハッシュの全ての項目と、データを足した後の値。 */
static void hashed(const char *name, HCRYPT prov, DWORD alg) {
    HCRYPT hash = 0xEEEEEEEEu;
    DWORD i;
    SetLastError(MARK);
    answer(name, CryptCreateHash(prov, alg, 0, 0, &hash));
    put(" hash=");
    put_hex(hash == 0 ? 0u : (hash == 0xEEEEEEEEu ? 2u : 1u));
    put("\r\n");
    if (hash == 0 || hash == 0xEEEEEEEEu) {
        return;
    }
    param("  algid", hash, HP_ALGID, 68, 0);
    param("  hashsize", hash, HP_HASHSIZE, 68, 0);
    param("  hashval.null", hash, HP_HASHVAL, 0, 1);
    param("  hashval.15", hash, HP_HASHVAL, 15, 0);
    SetLastError(MARK);
    answer("  data.abc", CryptHashData(hash, (const unsigned char *)"abc", 3, 0));
    put("\r\n");
    for (i = 0; i < 3; i++) {
        SetLastError(MARK);
        answer("  data.long", CryptHashData(hash, block + i, 1000 + i, 0));
        put("\r\n");
    }
    param("  hashval", hash, HP_HASHVAL, 68, 0);
    SetLastError(MARK);
    answer("  data.after", CryptHashData(hash, block, 1, 0));
    put("\r\n");
    SetLastError(MARK);
    answer("  destroy", CryptDestroyHash(hash));
    put("\r\n");
    hash = 0;
    if (CryptCreateHash(prov, alg, 0, 0, &hash)) {
        param("  hashval.empty", hash, HP_HASHVAL, 68, 0);
        CryptDestroyHash(hash);
    }
}

static const DWORD ALGORITHMS[] = {0x8003u, 0x8004u, 0x800cu, 0x800du, 0x800eu, 0x800bu, 0x800fu};

static void provider(const char *name, LPCWSTR provider_name, DWORD type, DWORD flags, int hashes) {
    HCRYPT prov = 0xEEEEEEEEu;
    DWORD i;
    BOOL got;
    SetLastError(MARK);
    got = CryptAcquireContextW(&prov, NULL, provider_name, type, flags);
    acquired(name, got, prov);
    if (!got) {
        return;
    }
    if (hashes) {
        for (i = 0; i < sizeof(ALGORITHMS) / sizeof(ALGORITHMS[0]); i++) {
            hashed(" create", prov, ALGORITHMS[i]);
        }
    }
    {
        unsigned char random[8];
        SetLastError(MARK);
        answer(" random", CryptGenRandom(prov, 8, random));
        put("\r\n");
    }
    released(" release", prov);
}

static void narrow(const char *name, LPCSTR_ provider_name, DWORD type, DWORD flags) {
    HCRYPT prov = 0xEEEEEEEEu;
    BOOL got;
    SetLastError(MARK);
    got = CryptAcquireContextA(&prov, NULL, provider_name, type, flags);
    acquired(name, got, prov);
    if (got) {
        released(" release", prov);
    }
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptsha2: start\r\n");
    for (i = 0; i < 1024; i++) {
        block[i] = (unsigned char)(i * 7 + (i >> 8));
    }
    provider("aes.default", NULL, 24, VERIFY, 1);
    provider("full.default", NULL, 1, VERIFY, 1);
    provider("aes.silent", NULL, 24, VERIFY | SILENT, 0);
    provider("full.silent", NULL, 1, VERIFY | SILENT, 0);
    provider("aes.enhanced", u"Microsoft Enhanced RSA and AES Cryptographic Provider", 24, VERIFY, 1);
    provider("full.base", u"Microsoft Base Cryptographic Provider v1.0", 1, VERIFY, 1);
    provider("full.enhanced", u"Microsoft Enhanced Cryptographic Provider v1.0", 1, VERIFY, 1);
    provider("full.strong", u"Microsoft Strong Cryptographic Provider", 1, VERIFY, 1);
    provider("full.aesname", u"Microsoft Enhanced RSA and AES Cryptographic Provider", 1, VERIFY, 0);
    provider("aes.basename", u"Microsoft Base Cryptographic Provider v1.0", 24, VERIFY, 0);
    provider("full.lower", u"microsoft base cryptographic provider v1.0", 1, VERIFY, 0);
    narrow("a.aes.enhanced", "Microsoft Enhanced RSA and AES Cryptographic Provider", 24, VERIFY);
    narrow("a.full.base", "Microsoft Base Cryptographic Provider v1.0", 1, VERIFY);
    narrow("a.full.enhanced", "Microsoft Enhanced Cryptographic Provider v1.0", 1, VERIFY);
    narrow("a.full.strong", "Microsoft Strong Cryptographic Provider", 1, VERIFY);
    put("cryptsha2: end\r\n");
    ExitProcess(42);
}
