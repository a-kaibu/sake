/*
 * 暗号のサービスのハッシュの縦断シナリオ (advapi32 の CryptAcquireContextW・CryptCreateHash・CryptHashData・CryptGetHashParam・
 * CryptDestroyHash・CryptReleaseContext)。体験版 9e38 (BISHOP) は PROV_RSA_FULL と CRYPT_VERIFYCONTEXT の提供者で、ファイルの MD5 を
 * 1024 バイトずつ取る。
 *
 * 答えと最後のエラー (前に 1234 にする) と、ハッシュの値・大きさ・種類を書く。鍵の入れ物を作る使い方 (CRYPT_VERIFYCONTEXT の
 * 無い提供者) は機械の状態を変えるので使わない。閉じた後のハンドルは Windows では解放したメモリのポインタなので使わない。
 */
#include "out.h"

typedef unsigned int HCRYPT;
typedef const unsigned short *LPCWSTR;
IMPORT BOOL WINAPI CryptAcquireContextW(HCRYPT *prov, LPCWSTR container, LPCWSTR provider, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CryptReleaseContext(HCRYPT prov, DWORD flags);
IMPORT BOOL WINAPI CryptCreateHash(HCRYPT prov, DWORD alg, HCRYPT key, DWORD flags, HCRYPT *hash);
IMPORT BOOL WINAPI CryptHashData(HCRYPT hash, const unsigned char *data, DWORD size, DWORD flags);
IMPORT BOOL WINAPI CryptGetHashParam(HCRYPT hash, DWORD param, unsigned char *data, DWORD *size, DWORD flags);
IMPORT BOOL WINAPI CryptDestroyHash(HCRYPT hash);

#define MARK 1234u
#define PROV_RSA_FULL 1u
#define CRYPT_VERIFYCONTEXT 0xF0000000u
#define CALG_MD5 0x8003u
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

static void param(const char *name, HCRYPT hash, DWORD which, DWORD room, int null, DWORD flags) {
    unsigned char data[24];
    DWORD size = room;
    BOOL got;
    DWORD i;
    for (i = 0; i < 24; i++) {
        data[i] = 0xEE;
    }
    SetLastError(MARK);
    got = CryptGetHashParam(hash, which, null ? NULL : data, &size, flags);
    answer(name, got);
    put(" size=");
    put_hex(size);
    put(" data=");
    for (i = 0; i < 24; i += 4) {
        put_hex((DWORD)data[i] | (DWORD)data[i + 1] << 8 | (DWORD)data[i + 2] << 16 | (DWORD)data[i + 3] << 24);
        put(".");
    }
    put("\r\n");
}

static HCRYPT create(const char *name, HCRYPT prov, DWORD alg, DWORD flags) {
    HCRYPT hash = 0xEEEEEEEEu;
    SetLastError(MARK);
    answer(name, CryptCreateHash(prov, alg, 0, flags, &hash));
    put(" hash=");
    put_hex(hash == 0 ? 0u : (hash == 0xEEEEEEEEu ? 2u : 1u));
    put("\r\n");
    return hash;
}

static void feed(const char *name, HCRYPT hash, const unsigned char *data, DWORD size, DWORD flags) {
    SetLastError(MARK);
    answer(name, CryptHashData(hash, data, size, flags));
    put("\r\n");
}

static void destroy(const char *name, HCRYPT hash) {
    SetLastError(MARK);
    answer(name, CryptDestroyHash(hash));
    put("\r\n");
}

static HCRYPT acquire(const char *name) {
    HCRYPT prov = 0xEEEEEEEEu;
    SetLastError(MARK);
    answer(name, CryptAcquireContextW(&prov, NULL, NULL, PROV_RSA_FULL, CRYPT_VERIFYCONTEXT));
    put(" prov=");
    put_hex(prov != 0 && prov != 0xEEEEEEEEu);
    put("\r\n");
    return prov;
}

void entry(void) {
    HCRYPT prov;
    HCRYPT hash;
    HCRYPT other;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptmd5: start\r\n");
    for (i = 0; i < 1024; i++) {
        block[i] = (unsigned char)(i * 7 + (i >> 8));
    }
    prov = acquire("acquire");
    acquire("acquire.again");
    hash = create("create", prov, CALG_MD5, 0);
    param("algid", hash, HP_ALGID, 24, 0, 0);
    param("hashsize", hash, HP_HASHSIZE, 24, 0, 0);
    param("hashsize.3", hash, HP_HASHSIZE, 3, 0, 0);
    param("hashval.null", hash, HP_HASHVAL, 0, 1, 0);
    param("hashval.15", hash, HP_HASHVAL, 15, 0, 0);
    param("hashval.flags", hash, HP_HASHVAL, 24, 0, 1);
    param("other", hash, 99, 24, 0, 0);
    feed("data.abc", hash, (const unsigned char *)"abc", 3, 0);
    feed("data.zero", hash, (const unsigned char *)"abc", 0, 0);
    feed("data.null", hash, NULL, 0, 0);
    feed("data.flags", hash, (const unsigned char *)"abc", 3, 2);
    param("hashval.abc", hash, HP_HASHVAL, 16, 0, 0);
    param("hashval.again", hash, HP_HASHVAL, 24, 0, 0);
    param("hashsize.after", hash, HP_HASHSIZE, 4, 0, 0);
    feed("data.after", hash, (const unsigned char *)"abc", 3, 0);
    feed("data.after.zero", hash, (const unsigned char *)"abc", 0, 0);
    param("hashval.kept", hash, HP_HASHVAL, 16, 0, 0);
    destroy("destroy", hash);
    hash = create("create.empty", prov, CALG_MD5, 0);
    param("hashval.empty", hash, HP_HASHVAL, 16, 0, 0);
    destroy("destroy.empty", hash);
    hash = create("create.long", prov, CALG_MD5, 0);
    other = create("create.other", prov, CALG_MD5, 0);
    for (i = 0; i < 3; i++) {
        feed("data.long", hash, block, 1024, 0);
        feed("data.other", other, block + i, 63 + i, 0);
    }
    feed("data.long.tail", hash, block + 5, 517, 0);
    param("hashval.long", hash, HP_HASHVAL, 16, 0, 0);
    param("hashval.other", other, HP_HASHVAL, 16, 0, 0);
    destroy("destroy.long", hash);
    destroy("destroy.other", other);
    create("create.flags", prov, CALG_MD5, 0x100);
    create("create.badalg", prov, 0x1234, 0);
    create("create.null", 0, CALG_MD5, 0);
    feed("data.nohash", 0, block, 1, 0);
    param("param.nohash", 0, HP_HASHVAL, 16, 0, 0);
    destroy("destroy.nohash", 0);
    SetLastError(MARK);
    answer("release.null", CryptReleaseContext(0, 0));
    put("\r\n");
    SetLastError(MARK);
    answer("release", CryptReleaseContext(prov, 0));
    put("\r\n");
    prov = acquire("acquire.third");
    SetLastError(MARK);
    answer("release.flags", CryptReleaseContext(prov, 1));
    put("\r\n");
    put("cryptmd5: end\r\n");
    ExitProcess(42);
}
