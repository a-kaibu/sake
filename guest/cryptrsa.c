/*
 * 暗号のサービスの RSA の公開鍵 (advapi32 の CryptImportKey・CryptExportKey・CryptGetKeyParam・CryptVerifySignatureA・
 * CryptVerifySignatureW・CryptDestroyKey)。答えと最後のエラー (前に 1234 にする) を書く。
 */
#include "out.h"
#include "cryptrsa_data.h"

typedef __UINTPTR_TYPE__ HCRYPT;
typedef const unsigned short *LPCWSTR;
IMPORT BOOL WINAPI CryptAcquireContextW(HCRYPT *prov, LPCWSTR container, LPCWSTR provider, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CryptCreateHash(HCRYPT prov, DWORD alg, HCRYPT key, DWORD flags, HCRYPT *hash);
IMPORT BOOL WINAPI CryptHashData(HCRYPT hash, const unsigned char *data, DWORD size, DWORD flags);
IMPORT BOOL WINAPI CryptDestroyHash(HCRYPT hash);
IMPORT BOOL WINAPI CryptImportKey(HCRYPT prov, const unsigned char *data, DWORD size, HCRYPT unwrap, DWORD flags, HCRYPT *key);
IMPORT BOOL WINAPI CryptExportKey(HCRYPT key, HCRYPT wrap, DWORD type, DWORD flags, unsigned char *data, DWORD *size);
IMPORT BOOL WINAPI CryptGetKeyParam(HCRYPT key, DWORD param, unsigned char *data, DWORD *size, DWORD flags);
IMPORT BOOL WINAPI CryptDestroyKey(HCRYPT key);
IMPORT BOOL WINAPI CryptVerifySignatureA(HCRYPT hash, const unsigned char *signature, DWORD size, HCRYPT key, const char *description, DWORD flags);
IMPORT BOOL WINAPI CryptVerifySignatureW(HCRYPT hash, const unsigned char *signature, DWORD size, HCRYPT key, LPCWSTR description, DWORD flags);

#define MARK 1234u
#define PROV_RSA_FULL 1u
#define CRYPT_VERIFYCONTEXT 0xF0000000u
#define CALG_MD5 0x8003u
#define CALG_SHA1 0x8004u
#define MESSAGE ((const unsigned char *)"sake capi public key")

static HCRYPT prov;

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

static unsigned char changed[sizeof PUBLIC + 8];

/* PUBLIC の `at` バイト目を `value` にした、長さ `size` の並びを読む。 */
static HCRYPT import(const char *name, DWORD at, unsigned char value, DWORD size, DWORD flags) {
    HCRYPT key = 0xEEEEEEEEu;
    DWORD i;
    for (i = 0; i < sizeof changed; i++) {
        changed[i] = i < sizeof PUBLIC ? PUBLIC[i] : 0;
    }
    changed[at] = value;
    SetLastError(MARK);
    shown(name, CryptImportKey(prov, changed, size, 0, flags, &key));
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

static void export(const char *name, HCRYPT key, DWORD type, DWORD flags, int null, DWORD room) {
    static unsigned char data[200];
    DWORD size = room;
    DWORD i;
    for (i = 0; i < sizeof data; i++) {
        data[i] = 0xEE;
    }
    SetLastError(MARK);
    shown(name, CryptExportKey(key, 0, type, flags, null ? NULL : data, &size));
    put(" size=");
    put_hex(size);
    bytes(data, 28);
    put(" same=");
    for (i = 0; i < sizeof PUBLIC && data[i] == PUBLIC[i]; i++) {
    }
    put_hex(i);
    end();
}

static HCRYPT hashed(DWORD alg) {
    HCRYPT hash = 0;
    CryptCreateHash(prov, alg, 0, 0, &hash);
    CryptHashData(hash, MESSAGE, 20, 0);
    return hash;
}

static void verify(const char *name, HCRYPT hash, const unsigned char *signature, DWORD size, HCRYPT key, DWORD flags) {
    SetLastError(MARK);
    shown(name, CryptVerifySignatureA(hash, signature, size, key, NULL, flags));
    end();
}

static void once(const char *name, DWORD alg, const unsigned char *signature, DWORD size, HCRYPT key, DWORD flags) {
    HCRYPT hash = hashed(alg);
    verify(name, hash, signature, size, key, flags);
    CryptDestroyHash(hash);
}

static unsigned char bad[129];

void entry(void) {
    HCRYPT key;
    HCRYPT keyx;
    HCRYPT hash;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptrsa: start\r\n");
    CryptAcquireContextW(&prov, NULL, NULL, PROV_RSA_FULL, CRYPT_VERIFYCONTEXT);
    key = import("import", 0, 6, sizeof PUBLIC, 0);
    keyx = import("import.keyx", 5, 0xa4, sizeof PUBLIC, 0);
    hash = 0;
    SetLastError(MARK);
    shown("create.after.import", CryptCreateHash(prov, CALG_SHA1, 0, 0, &hash));
    end();
    CryptDestroyHash(hash);
    import("import.exportable", 0, 6, sizeof PUBLIC, 1);
    import("import.flags", 0, 6, sizeof PUBLIC, 0x1234);
    import("import.type", 0, 99, sizeof PUBLIC, 0);
    import("import.version", 1, 1, sizeof PUBLIC, 0);
    import("import.version3", 1, 3, sizeof PUBLIC, 0);
    import("import.reserved", 2, 1, sizeof PUBLIC, 0);
    import("import.alg.rc4", 4, 0x01, sizeof PUBLIC, 0);
    import("import.bits.zero", 13, 0, sizeof PUBLIC, 0);
    import("import.bits.less", 13, 2, sizeof PUBLIC, 0);
    import("import.bits.more", 13, 8, sizeof PUBLIC, 0);
    import("import.len19", 0, 6, 19, 0);
    import("import.len.short", 0, 6, sizeof PUBLIC - 1, 0);
    import("import.len.long", 0, 6, sizeof PUBLIC + 4, 0);
    import("import.len0", 0, 6, 0, 0);
    {
        HCRYPT none = 0xEEEEEEEEu;
        SetLastError(MARK);
        shown("import.null", CryptImportKey(prov, NULL, sizeof PUBLIC, 0, 0, &none));
        put_hex(none);
        end();
        SetLastError(MARK);
        shown("import.noprov", CryptImportKey(0, PUBLIC, sizeof PUBLIC, 0, 0, &none));
        put_hex(none);
        end();
        SetLastError(MARK);
        shown("import.noout", CryptImportKey(prov, PUBLIC, sizeof PUBLIC, 0, 0, NULL));
        end();
    }
    param("algid", key, 7);
    param("algid.keyx", keyx, 7);
    param("keylen", key, 9);
    param("blocklen", key, 8);
    param("permissions", key, 6);
    param("permissions.keyx", keyx, 6);
    param("salt", key, 2);
    param("permissions.exportable", import("import.exportable.again", 0, 6, sizeof PUBLIC, 1), 6);

    export("export.size", key, 6, 0, 1, 0);
    export("export", key, 6, 0, 0, 200);
    export("export.keyx", keyx, 6, 0, 0, 200);
    export("export.short", key, 6, 0, 0, 147);
    export("export.reserved", import("import.reserved.again", 2, 1, sizeof PUBLIC, 0), 6, 0, 0, 200);
    {
        HCRYPT small = import("import.bits.512", 13, 2, sizeof PUBLIC, 0);
        export("export.512", small, 6, 0, 0, 200);
        param("keylen.512", small, 9);
        once("sha1.512", CALG_SHA1, SIG_SHA1, 64, small, 0);
    }
    export("export.private", key, 7, 0, 0, 200);
    export("export.type99", key, 99, 0, 0, 200);
    export("export.flags", key, 6, 0x1234, 0, 200);
    export("export.nokey", 0, 6, 0, 0, 200);
    SetLastError(MARK);
    shown("export.nosize", CryptExportKey(key, 0, 6, 0, NULL, NULL));
    end();

    hash = hashed(CALG_MD5);
    verify("md5", hash, SIG_MD5, 128, key, 0);
    verify("md5.again", hash, SIG_MD5, 128, key, 0);
    SetLastError(MARK);
    shown("md5.data.after", CryptHashData(hash, MESSAGE, 1, 0));
    end();
    CryptDestroyHash(hash);
    once("md5.keyx", CALG_MD5, SIG_MD5, 128, keyx, 0);
    once("sha1", CALG_SHA1, SIG_SHA1, 128, key, 0);
    once("sha1.md5sig", CALG_SHA1, SIG_MD5, 128, key, 0);
    for (i = 0; i < 128; i++) {
        bad[i] = SIG_SHA1[i];
    }
    bad[3] ^= 1;
    once("sha1.changed", CALG_SHA1, bad, 128, key, 0);
    once("sha1.short", CALG_SHA1, SIG_SHA1, 127, key, 0);
    once("sha1.long", CALG_SHA1, bad, 129, key, 0);
    once("sha1.zero", CALG_SHA1, SIG_SHA1, 0, key, 0);
    for (i = 0; i < 129; i++) {
        bad[i] = i < 128 ? SIG_SHA1[i] : 0;
    }
    once("sha1.extra", CALG_SHA1, bad, 129, key, 0);
    /* 法以上の値の署名。 */
    for (i = 0; i < 128; i++) {
        bad[i] = PUBLIC[20 + i];
    }
    once("sha1.modulus", CALG_SHA1, bad, 128, key, 0);
    bad[0] = (unsigned char)(bad[0] - 1);
    once("sha1.below.modulus", CALG_SHA1, bad, 128, key, 0);
    bad[0] = (unsigned char)(bad[0] + 2);
    once("sha1.above.modulus", CALG_SHA1, bad, 128, key, 0);
    for (i = 0; i < 128; i++) {
        bad[i] = 0xFF;
    }
    once("sha1.ff", CALG_SHA1, bad, 128, key, 0);
    once("sha1.ff.nooid", CALG_SHA1, bad, 128, key, 1);
    once("sha1.ff.short", CALG_SHA1, bad, 127, key, 0);
    for (i = 0; i < 129; i++) {
        bad[i] = 0xFF;
    }
    once("sha1.ff.long", CALG_SHA1, bad, 129, key, 0);
    once("sha1.nooid.sig", CALG_SHA1, SIG_NOOID, 128, key, 0);
    once("sha1.nooid", CALG_SHA1, SIG_NOOID, 128, key, 1);
    once("sha1.nooid.oidsig", CALG_SHA1, SIG_SHA1, 128, key, 1);
    once("sha1.flags", CALG_SHA1, SIG_SHA1, 128, key, 0x1234);
    once("sha1.null", CALG_SHA1, NULL, 128, key, 0);
    once("sha1.nokey", CALG_SHA1, SIG_SHA1, 128, 0, 0);
    verify("nohash", 0, SIG_SHA1, 128, key, 0);
    hash = hashed(CALG_SHA1);
    SetLastError(MARK);
    shown("wide", CryptVerifySignatureW(hash, SIG_SHA1, 128, key, NULL, 0));
    end();
    CryptDestroyHash(hash);
    SetLastError(MARK);
    shown("destroy", CryptDestroyKey(key));
    end();
    once("destroyed.other", CALG_SHA1, SIG_SHA1, 128, keyx, 0);
    put("cryptrsa: end\r\n");
    ExitProcess(42);
}
