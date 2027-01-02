/*
 * ハッシュや鍵を閉じないままの CryptReleaseContext と、その後でハッシュと鍵を使う・閉じる呼び方の答え。最後のエラーは前に 1234 にする。
 */
#include "out.h"

typedef __UINTPTR_TYPE__ HCRYPT;
typedef const unsigned short *LPCWSTR;
IMPORT BOOL WINAPI CryptAcquireContextW(HCRYPT *prov, LPCWSTR container, LPCWSTR provider, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CryptReleaseContext(HCRYPT prov, DWORD flags);
IMPORT BOOL WINAPI CryptCreateHash(HCRYPT prov, DWORD alg, HCRYPT key, DWORD flags, HCRYPT *hash);
IMPORT BOOL WINAPI CryptHashData(HCRYPT hash, const unsigned char *data, DWORD size, DWORD flags);
IMPORT BOOL WINAPI CryptGetHashParam(HCRYPT hash, DWORD param, unsigned char *data, DWORD *size, DWORD flags);
IMPORT BOOL WINAPI CryptDestroyHash(HCRYPT hash);
IMPORT BOOL WINAPI CryptDeriveKey(HCRYPT prov, DWORD alg, HCRYPT hash, DWORD flags, HCRYPT *key);
IMPORT BOOL WINAPI CryptEncrypt(HCRYPT key, HCRYPT hash, BOOL final, DWORD flags, unsigned char *data, DWORD *size, DWORD room);
IMPORT BOOL WINAPI CryptGetKeyParam(HCRYPT key, DWORD param, unsigned char *data, DWORD *size, DWORD flags);
IMPORT BOOL WINAPI CryptDestroyKey(HCRYPT key);

#define MARK 1234u
#define PROV_RSA_FULL 1u
#define PROV_RSA_AES 24u
#define CRYPT_VERIFYCONTEXT 0xF0000000u
#define CALG_SHA1 0x8004u
#define CALG_RC4 0x6801u

static void shown(const char *name, BOOL got) {
    DWORD error = GetLastError();
    put(name);
    put(" answer=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void used(HCRYPT hash, HCRYPT key) {
    unsigned char data[32] = {1, 2, 3, 4};
    DWORD size = 32;
    SetLastError(MARK);
    shown(" hash.add", CryptHashData(hash, data, 4, 0));
    SetLastError(MARK);
    shown(" hash.value", CryptGetHashParam(hash, 2, data, &size, 0));
    size = 4;
    SetLastError(MARK);
    shown(" key.encrypt", CryptEncrypt(key, 0, 1, 0, data, &size, 32));
    size = 32;
    SetLastError(MARK);
    shown(" key.param", CryptGetKeyParam(key, 9, data, &size, 0));
}

static void closed(HCRYPT hash, HCRYPT key) {
    SetLastError(MARK);
    shown(" hash.destroy", CryptDestroyHash(hash));
    SetLastError(MARK);
    shown(" hash.destroy.again", CryptDestroyHash(hash));
    SetLastError(MARK);
    shown(" key.destroy", CryptDestroyKey(key));
    SetLastError(MARK);
    shown(" key.destroy.again", CryptDestroyKey(key));
}

static void leaked(const char *name, DWORD type, DWORD flags) {
    HCRYPT prov = 0, hash = 0, spare = 0, key = 0, other = 0;
    put(name);
    put("\r\n");
    CryptAcquireContextW(&prov, 0, 0, type, CRYPT_VERIFYCONTEXT);
    CryptCreateHash(prov, CALG_SHA1, 0, 0, &hash);
    CryptCreateHash(prov, CALG_SHA1, 0, 0, &spare);
    CryptDeriveKey(prov, CALG_RC4, spare, 0, &key);
    SetLastError(MARK);
    shown(" release", CryptReleaseContext(prov, flags));
    SetLastError(MARK);
    shown(" release.again", CryptReleaseContext(prov, 0));
    SetLastError(MARK);
    shown(" hash.after", CryptCreateHash(prov, CALG_SHA1, 0, 0, &other));
    used(hash, key);
    closed(hash, key);
    SetLastError(MARK);
    shown(" spare.destroy", CryptDestroyHash(spare));
}

void entry(void) {
    out = GetStdHandle((DWORD)-11);
    leaked("full", PROV_RSA_FULL, 0);
    leaked("aes", PROV_RSA_AES, 0);
    leaked("flagged", PROV_RSA_FULL, 1);
    put("cryptleak: end\r\n");
    ExitProcess(42);
}
