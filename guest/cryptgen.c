/*
 * 暗号のサービスの RSA の鍵の生成と署名 (advapi32 の CryptGenKey・CryptGetUserKey・CryptSignHashA・CryptSignHashW)。
 * 鍵は乱数なので、答えと最後のエラー (前に 1234 にする)、大きさ、並びの見出し、署名を確かめた結果を書く。
 */
#include "out.h"

typedef __UINTPTR_TYPE__ HCRYPT;
typedef const unsigned short *LPCWSTR;
IMPORT BOOL WINAPI CryptAcquireContextW(HCRYPT *prov, LPCWSTR container, LPCWSTR provider, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CryptCreateHash(HCRYPT prov, DWORD alg, HCRYPT key, DWORD flags, HCRYPT *hash);
IMPORT BOOL WINAPI CryptHashData(HCRYPT hash, const unsigned char *data, DWORD size, DWORD flags);
IMPORT BOOL WINAPI CryptDestroyHash(HCRYPT hash);
IMPORT BOOL WINAPI CryptGenKey(HCRYPT prov, DWORD alg, DWORD flags, HCRYPT *key);
IMPORT BOOL WINAPI CryptGetUserKey(HCRYPT prov, DWORD spec, HCRYPT *key);
IMPORT BOOL WINAPI CryptExportKey(HCRYPT key, HCRYPT wrap, DWORD type, DWORD flags, unsigned char *data, DWORD *size);
IMPORT BOOL WINAPI CryptGetKeyParam(HCRYPT key, DWORD param, unsigned char *data, DWORD *size, DWORD flags);
IMPORT BOOL WINAPI CryptDestroyKey(HCRYPT key);
IMPORT BOOL WINAPI CryptSignHashA(HCRYPT hash, DWORD spec, const char *description, DWORD flags, unsigned char *signature, DWORD *size);
IMPORT BOOL WINAPI CryptSignHashW(HCRYPT hash, DWORD spec, LPCWSTR description, DWORD flags, unsigned char *signature, DWORD *size);
IMPORT BOOL WINAPI CryptVerifySignatureA(HCRYPT hash, const unsigned char *signature, DWORD size, HCRYPT key, const char *description, DWORD flags);

#define MARK 1234u
#define AT_KEYEXCHANGE 1u
#define AT_SIGNATURE 2u
#define CALG_SHA1 0x8004u
#define MESSAGE ((const unsigned char *)"sake capi signature")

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

static void bytes(const unsigned char *data, DWORD size) {
    DWORD i;
    put(" data=");
    for (i = 0; i < size; i++) {
        static const char digits[] = "0123456789abcdef";
        char text[3];
        text[0] = digits[data[i] >> 4];
        text[1] = digits[data[i] & 15];
        text[2] = 0;
        put(text);
    }
}

static HCRYPT gen(const char *name, HCRYPT prov, DWORD alg, DWORD flags) {
    HCRYPT key = 0xEEEEEEEEu;
    SetLastError(MARK);
    shown(name, CryptGenKey(prov, alg, flags, &key));
    put(" key=");
    put_hex(key == 0 ? 0u : (key == 0xEEEEEEEEu ? 2u : 1u));
    end();
    return key == 0xEEEEEEEEu ? 0 : key;
}

static HCRYPT user(const char *name, HCRYPT prov, DWORD spec) {
    HCRYPT key = 0xEEEEEEEEu;
    SetLastError(MARK);
    shown(name, CryptGetUserKey(prov, spec, &key));
    put(" key=");
    put_hex(key == 0 ? 0u : (key == 0xEEEEEEEEu ? 2u : 1u));
    end();
    return key == 0xEEEEEEEEu ? 0 : key;
}

static void param(const char *name, HCRYPT key, DWORD which) {
    unsigned char data[8] = {0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE};
    DWORD size = 8;
    SetLastError(MARK);
    shown(name, CryptGetKeyParam(key, which, data, &size, 0));
    put(" size=");
    put_hex(size);
    bytes(data, 8);
    end();
}

static unsigned char blob[1200];
static unsigned char other[1200];

static DWORD export(const char *name, HCRYPT key, DWORD type, unsigned char *into) {
    DWORD size = sizeof blob;
    DWORD i;
    for (i = 0; i < sizeof blob; i++) {
        into[i] = 0xEE;
    }
    SetLastError(MARK);
    shown(name, CryptExportKey(key, 0, type, 0, into, &size));
    put(" size=");
    put_hex(size);
    bytes(into, 20);
    end();
    return size;
}

static void same(const char *name, const unsigned char *a, const unsigned char *b, DWORD size) {
    DWORD i;
    for (i = 0; i < size && a[i] == b[i]; i++) {
    }
    put(name);
    put(" same=");
    put_hex(i);
    end();
}

static HCRYPT hashed(HCRYPT prov) {
    HCRYPT hash = 0;
    CryptCreateHash(prov, CALG_SHA1, 0, 0, &hash);
    CryptHashData(hash, MESSAGE, 19, 0);
    return hash;
}

static unsigned char signature[300];
static unsigned char second[300];

static DWORD sign(const char *name, HCRYPT hash, DWORD spec, DWORD flags, int null, DWORD room, unsigned char *into) {
    DWORD size = room;
    DWORD i;
    for (i = 0; i < 300; i++) {
        into[i] = 0xEE;
    }
    SetLastError(MARK);
    shown(name, CryptSignHashA(hash, spec, NULL, flags, null ? NULL : into, &size));
    put(" size=");
    put_hex(size);
    put(" written=");
    for (i = 300; i > 0 && into[i - 1] == 0xEE; i--) {
    }
    put_hex(i != 0);
    end();
    return size;
}

static void check(const char *name, HCRYPT prov, const unsigned char *sig, DWORD size, HCRYPT key, DWORD flags) {
    HCRYPT hash = hashed(prov);
    SetLastError(MARK);
    shown(name, CryptVerifySignatureA(hash, sig, size, key, NULL, flags));
    end();
    CryptDestroyHash(hash);
}

void entry(void) {
    HCRYPT prov = 0;
    HCRYPT empty = 0;
    HCRYPT key;
    HCRYPT exchange;
    HCRYPT found;
    HCRYPT hash;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptgen: start\r\n");
    CryptAcquireContextW(&prov, NULL, NULL, 1, 0xF0000000u);
    CryptAcquireContextW(&empty, NULL, NULL, 1, 0xF0000000u);
    user("user.none.sign", prov, AT_SIGNATURE);
    user("user.none.exchange", prov, AT_KEYEXCHANGE);
    key = gen("gen.sign", prov, AT_SIGNATURE, 0);
    param("algid", key, 7);
    param("keylen", key, 9);
    param("blocklen", key, 8);
    param("permissions", key, 6);
    param("salt", key, 2);
    exchange = gen("gen.exchange", prov, AT_KEYEXCHANGE, 1);
    param("exchange.algid", exchange, 7);
    param("exchange.permissions", exchange, 6);
    param("exchange.keylen", exchange, 9);
    export("export.sign.public", key, 6, blob);
    export("export.sign.private", key, 7, other);
    export("export.exchange.public", exchange, 6, blob);
    export("export.exchange.private", exchange, 7, other);
    same("public.in.private", blob + 20, other + 20, 128);
    found = user("user.sign", prov, AT_SIGNATURE);
    export("user.export", found, 6, other);
    export("sign.again", key, 6, blob);
    same("user.same", blob, other, 148);
    user("user.exchange", prov, AT_KEYEXCHANGE);
    user("user.other", prov, 3);
    user("user.zero", prov, 0);
    user("user.empty", empty, AT_SIGNATURE);
    user("user.noprov", 0, AT_SIGNATURE);
    SetLastError(MARK);
    shown("user.noout", CryptGetUserKey(prov, AT_SIGNATURE, NULL));
    end();

    hash = hashed(prov);
    sign("sign.size", hash, AT_SIGNATURE, 0, 1, 0, signature);
    sign("sign.short", hash, AT_SIGNATURE, 0, 0, 127, signature);
    sign("sign", hash, AT_SIGNATURE, 0, 0, 300, signature);
    sign("sign.same", hash, AT_SIGNATURE, 0, 0, 128, second);
    same("deterministic", signature, second, 128);
    SetLastError(MARK);
    shown("data.after", CryptHashData(hash, MESSAGE, 1, 0));
    end();
    CryptDestroyHash(hash);
    check("verify", prov, signature, 128, key, 0);
    check("verify.user", prov, signature, 128, found, 0);
    check("verify.nooid", prov, signature, 128, key, 1);
    hash = hashed(prov);
    sign("sign.nooid", hash, AT_SIGNATURE, 1, 0, 128, second);
    CryptDestroyHash(hash);
    check("verify.nooid.sig", prov, second, 128, key, 1);
    check("verify.nooid.plain", prov, second, 128, key, 0);
    hash = hashed(prov);
    sign("sign.exchange", hash, AT_KEYEXCHANGE, 0, 0, 300, second);
    CryptDestroyHash(hash);
    check("verify.exchange", prov, second, 128, exchange, 0);
    hash = hashed(prov);
    sign("sign.flags", hash, AT_SIGNATURE, 0x1234, 0, 300, second);
    sign("sign.spec3", hash, 3, 0, 0, 300, second);
    sign("sign.spec0", hash, 0, 0, 0, 300, second);
    SetLastError(MARK);
    shown("sign.nosize", CryptSignHashA(hash, AT_SIGNATURE, NULL, 0, second, NULL));
    end();
    sign("sign.nohash", 0, AT_SIGNATURE, 0, 0, 300, second);
    {
        DWORD room = 300;
        SetLastError(MARK);
        shown("sign.wide", CryptSignHashW(hash, AT_SIGNATURE, NULL, 0, second, &room));
        end();
    }
    CryptDestroyHash(hash);
    hash = hashed(empty);
    sign("sign.empty", hash, AT_SIGNATURE, 0, 0, 300, second);
    CryptDestroyHash(hash);

    SetLastError(MARK);
    shown("destroy", CryptDestroyKey(key));
    end();
    user("user.after.destroy", prov, AT_SIGNATURE);
    key = gen("gen.again", prov, AT_SIGNATURE, 0);
    export("again.export", key, 6, other);
    for (i = 0; i < 148 && blob[i] == other[i]; i++) {
    }
    put("replaced differs=");
    put_hex(i < 148);
    end();
    found = user("user.again", prov, AT_SIGNATURE);
    export("user.again.export", found, 6, blob);
    same("user.again.same", blob, other, 148);

    param("gen.512.keylen", gen("gen.512", prov, AT_SIGNATURE, 512u << 16), 9);
    param("gen.2048.keylen", gen("gen.2048", prov, AT_SIGNATURE, 2048u << 16), 9);
    gen("gen.384", prov, AT_SIGNATURE, 384u << 16);
    gen("gen.376", prov, AT_SIGNATURE, 376u << 16);
    gen("gen.388", prov, AT_SIGNATURE, 388u << 16);
    gen("gen.392", prov, AT_SIGNATURE, 392u << 16);
    gen("gen.flags", prov, AT_SIGNATURE, 0x100);
    gen("gen.userprotected", prov, AT_SIGNATURE, 2);
    param("gen.rsasign.algid", gen("gen.rsasign", prov, 0x2400, 0), 7);
    param("gen.rsakeyx.algid", gen("gen.rsakeyx", prov, 0xA400, 0), 7);
    gen("gen.alg0", prov, 0, 0);
    gen("gen.alg3", prov, 3, 0);
    gen("gen.md5", prov, 0x8003, 0);
    gen("gen.noprov", 0, AT_SIGNATURE, 0);
    SetLastError(MARK);
    shown("gen.noout", CryptGenKey(prov, AT_SIGNATURE, 0, NULL));
    end();
    /* 署名の鍵だけを持つ提供者。大きさの問い合わせはハッシュを終わらせるか。 */
    {
        HCRYPT single = 0;
        DWORD room = 0;
        CryptAcquireContextW(&single, NULL, NULL, 1, 0xF0000000u);
        gen("single.gen", single, AT_SIGNATURE, 0);
        user("single.user.exchange", single, AT_KEYEXCHANGE);
        hash = hashed(single);
        sign("single.sign.exchange", hash, AT_KEYEXCHANGE, 0, 0, 300, second);
        SetLastError(MARK);
        shown("single.size", CryptSignHashA(hash, AT_SIGNATURE, NULL, 0, NULL, &room));
        end();
        SetLastError(MARK);
        shown("single.data.after.size", CryptHashData(hash, MESSAGE, 1, 0));
        end();
        CryptDestroyHash(hash);
    }
    put("cryptgen: end\r\n");
    ExitProcess(42);
}
