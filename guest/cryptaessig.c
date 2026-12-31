/*
 * PROV_RSA_AES などの提供者で RSA の公開鍵を読み、SHA-2 の署名を確かめる (CryptImportKey・CryptVerifySignatureA・
 * CryptExportKey・CryptGetKeyParam・CryptDestroyKey)。答えと最後のエラー (前に 1234 にする) を書く。
 */
#include "out.h"
#include "cryptaessig_data.h"

typedef unsigned int HCRYPT;
typedef const unsigned short *LPCWSTR;
IMPORT BOOL WINAPI CryptAcquireContextW(HCRYPT *prov, LPCWSTR container, LPCWSTR provider, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CryptReleaseContext(HCRYPT prov, DWORD flags);
IMPORT BOOL WINAPI CryptCreateHash(HCRYPT prov, DWORD alg, HCRYPT key, DWORD flags, HCRYPT *hash);
IMPORT BOOL WINAPI CryptHashData(HCRYPT hash, const unsigned char *data, DWORD size, DWORD flags);
IMPORT BOOL WINAPI CryptDestroyHash(HCRYPT hash);
IMPORT BOOL WINAPI CryptImportKey(HCRYPT prov, const unsigned char *data, DWORD size, HCRYPT unwrap, DWORD flags, HCRYPT *key);
IMPORT BOOL WINAPI CryptExportKey(HCRYPT key, HCRYPT wrap, DWORD type, DWORD flags, unsigned char *data, DWORD *size);
IMPORT BOOL WINAPI CryptGetKeyParam(HCRYPT key, DWORD param, unsigned char *data, DWORD *size, DWORD flags);
IMPORT BOOL WINAPI CryptDestroyKey(HCRYPT key);
IMPORT BOOL WINAPI CryptVerifySignatureA(HCRYPT hash, const unsigned char *signature, DWORD size, HCRYPT key, const char *description, DWORD flags);

#define MARK 1234u
#define VERIFY 0xF0000000u
#define MESSAGE ((const unsigned char *)"sake capi aes signature")

static void shown(const char *name, BOOL got) {
    DWORD error = GetLastError();
    put(name);
    put(" answer=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
}

static void end(void) {
    put("\r\n");
}

static HCRYPT import(HCRYPT prov, const char *name) {
    HCRYPT key = 0xEEEEEEEEu;
    SetLastError(MARK);
    shown(name, CryptImportKey(prov, PUBLIC, sizeof PUBLIC, 0, 0, &key));
    put(" key=");
    put_hex(key == 0 ? 0u : (key == 0xEEEEEEEEu ? 2u : 1u));
    end();
    return key == 0xEEEEEEEEu ? 0 : key;
}

static void once(const char *name, HCRYPT prov, DWORD alg, const unsigned char *signature, DWORD size, HCRYPT key, DWORD flags) {
    HCRYPT hash = 0;
    if (!CryptCreateHash(prov, alg, 0, 0, &hash)) {
        shown(name, 0);
        put(" nohash");
        end();
        return;
    }
    CryptHashData(hash, MESSAGE, 23, 0);
    SetLastError(MARK);
    shown(name, CryptVerifySignatureA(hash, signature, size, key, NULL, flags));
    end();
    CryptDestroyHash(hash);
}

static unsigned char bad[257];

static void signatures(HCRYPT prov, HCRYPT key) {
    DWORD i;
    once("  md5", prov, 0x8003u, SIG_MD5, 256, key, 0);
    once("  sha1", prov, 0x8004u, SIG_SHA1, 256, key, 0);
    once("  sha256", prov, 0x800cu, SIG_SHA256, 256, key, 0);
    once("  sha384", prov, 0x800du, SIG_SHA384, 256, key, 0);
    once("  sha512", prov, 0x800eu, SIG_SHA512, 256, key, 0);
    once("  sha256.wrong", prov, 0x800cu, SIG_SHA384, 256, key, 0);
    for (i = 0; i < 256; i++) {
        bad[i] = SIG_SHA256[i];
    }
    bad[0] ^= 1;
    once("  sha256.changed", prov, 0x800cu, bad, 256, key, 0);
    once("  sha256.short", prov, 0x800cu, SIG_SHA256, 255, key, 0);
    bad[0] ^= 1;
    bad[256] = 0;
    once("  sha256.long", prov, 0x800cu, bad, 257, key, 0);
    for (i = 0; i < 256; i++) {
        bad[i] = 0xFF;
    }
    once("  sha256.big", prov, 0x800cu, bad, 256, key, 0);
    once("  sha256.nooid", prov, 0x800cu, SIG_SHA256, 256, key, 1);
}

static void provider(const char *name, LPCWSTR provider_name, DWORD type) {
    HCRYPT prov = 0;
    HCRYPT key;
    static unsigned char data[300];
    unsigned char value[8];
    DWORD size;
    DWORD i;
    SetLastError(MARK);
    shown(name, CryptAcquireContextW(&prov, NULL, provider_name, type, VERIFY));
    end();
    key = import(prov, " import");
    if (key == 0) {
        CryptReleaseContext(prov, 0);
        return;
    }
    signatures(prov, key);
    size = sizeof data;
    SetLastError(MARK);
    shown(" export", CryptExportKey(key, 0, 6, 0, data, &size));
    put(" size=");
    put_hex(size);
    for (i = 0; i < sizeof PUBLIC && data[i] == PUBLIC[i]; i++) {
    }
    put(" same=");
    put_hex(i);
    end();
    for (i = 0; i < 2; i++) {
        value[0] = value[1] = value[2] = value[3] = 0xEE;
        size = 8;
        SetLastError(MARK);
        shown(i == 0 ? " algid" : " keylen", CryptGetKeyParam(key, i == 0 ? 7u : 9u, value, &size, 0));
        put(" size=");
        put_hex(size);
        put(" value=");
        put_hex((DWORD)value[0] | (DWORD)value[1] << 8 | (DWORD)value[2] << 16 | (DWORD)value[3] << 24);
        end();
    }
    SetLastError(MARK);
    shown(" destroy", CryptDestroyKey(key));
    end();
    SetLastError(MARK);
    shown(" release", CryptReleaseContext(prov, 0));
    end();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptaessig: start\r\n");
    provider("aes.default", NULL, 24);
    provider("aes.enhanced", u"Microsoft Enhanced RSA and AES Cryptographic Provider", 24);
    provider("full.default", NULL, 1);
    provider("full.base", u"Microsoft Base Cryptographic Provider v1.0", 1);
    provider("full.enhanced", u"Microsoft Enhanced Cryptographic Provider v1.0", 1);
    put("cryptaessig: end\r\n");
    ExitProcess(42);
}
