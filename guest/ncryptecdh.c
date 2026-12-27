/*
 * NCryptSecretAgreement と NCryptDeriveKey と ECDH の鍵の並び。鍵は決まった並びを取り込む。
 */
#include "row.h"
#include "ecdh_data.h"

typedef long SECURITY_STATUS;
typedef unsigned short WORD;
typedef void *HMODULE;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT DWORD WINAPI GetLastError(void);

typedef SECURITY_STATUS(WINAPI *Open)(void **provider, const WORD *name, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Create)(void *provider, void **key, const WORD *algorithm, const WORD *name, DWORD spec, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Finalize)(void *key, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Import)(void *provider, void *wrap, const WORD *type, void *parameters, void **key, const unsigned char *blob, DWORD length, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Export)(void *key, void *wrap, const WORD *type, void *parameters, unsigned char *out, DWORD length, DWORD *result, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Agree)(void *private_key, void *public_key, void **secret, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Derive)(void *secret, const WORD *kdf, void *parameters, unsigned char *out, DWORD length, DWORD *result, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Free)(void *object);
typedef SECURITY_STATUS(WINAPI *Sign)(void *key, void *padding, const unsigned char *hash, DWORD hash_length, unsigned char *out, DWORD length, DWORD *result, DWORD flags);
typedef SECURITY_STATUS(WINAPI *IsKey)(void *object);
typedef SECURITY_STATUS(WINAPI *Set)(void *object, const WORD *name, const unsigned char *in, DWORD length, DWORD flags);

static Open open_provider;
static Create create_key;
static Finalize finalize_key;
static Import import_key;
static Export export_key;
static Agree agree;
static Derive derive;
static Free free_object;
static Sign sign_hash;
static IsKey is_key;

#define W(name, ...) static const WORD name[] = {__VA_ARGS__, 0}
W(N_USAGE, 'K', 'e', 'y', ' ', 'U', 's', 'a', 'g', 'e');
W(PROVIDER, 'M', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', ' ', 'S', 'o', 'f', 't', 'w', 'a', 'r', 'e', ' ', 'K', 'e', 'y', ' ', 'S', 't', 'o', 'r', 'a', 'g', 'e', ' ', 'P', 'r', 'o', 'v', 'i', 'd', 'e', 'r');
W(P256, 'E', 'C', 'D', 'H', '_', 'P', '2', '5', '6');
W(P384, 'E', 'C', 'D', 'H', '_', 'P', '3', '8', '4');
W(P521, 'E', 'C', 'D', 'H', '_', 'P', '5', '2', '1');
W(DSA256, 'E', 'C', 'D', 'S', 'A', '_', 'P', '2', '5', '6');
W(RSA_NAME, 'R', 'S', 'A');
W(ECCPUBLIC, 'E', 'C', 'C', 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(ECCPRIVATE, 'E', 'C', 'C', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');
W(TRUNCATE, 'T', 'R', 'U', 'N', 'C', 'A', 'T', 'E');
W(HASH, 'H', 'A', 'S', 'H');
W(HMAC, 'H', 'M', 'A', 'C');
W(TLS, 'T', 'L', 'S', '_', 'P', 'R', 'F');
W(SP56A, 'S', 'P', '8', '0', '0', '_', '5', '6', 'A', '_', 'C', 'O', 'N', 'C', 'A', 'T');
W(LOWER, 't', 'r', 'u', 'n', 'c', 'a', 't', 'e');
W(NOPE, 'N', 'O', 'P', 'E');
W(SHA1_NAME, 'S', 'H', 'A', '1');
W(SHA256_NAME, 'S', 'H', 'A', '2', '5', '6');
W(SHA384_NAME, 'S', 'H', 'A', '3', '8', '4');
W(SHA512_NAME, 'S', 'H', 'A', '5', '1', '2');
W(MD5_NAME, 'M', 'D', '5');

typedef struct {
    DWORD length;
    DWORD type;
    const void *value;
} Buffer;

typedef struct {
    DWORD version;
    DWORD count;
    Buffer *buffers;
} Desc;

static unsigned char output[600];

static void begin(const char *label) {
    add_text(label);
    SetLastError(MARK);
}

static void status_of(SECURITY_STATUS status) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)status);
    add_error(error);
}

static void shown(DWORD length) {
    for (DWORD at = 0; at < length && at < 80; at++) {
        add_hex(output[at], 2);
    }
}

static void clear(void) {
    for (DWORD at = 0; at < sizeof(output); at++) {
        output[at] = 0x5A;
    }
}

static DWORD written(void) {
    DWORD end = 0;
    for (DWORD at = 0; at < sizeof(output); at++) {
        if (output[at] != 0x5A) {
            end = at + 1;
        }
    }
    return end;
}

static void *take(const char *label, void *private_key, void *public_key, DWORD flags) {
    void *secret = (void *)0x5555;
    begin(label);
    SECURITY_STATUS status = agree(private_key, public_key, &secret, flags);
    status_of(status);
    add_text(secret == (void *)0x5555 ? " untouched" : secret == NULL ? " null" : " secret");
    finish();
    return status == 0 ? secret : NULL;
}

/* room が 0x10000 なら出力先は NULL。 */
static void derived(const char *label, void *secret, const WORD *kdf, void *parameters, DWORD room, DWORD flags) {
    DWORD result = 0x5555;
    clear();
    begin(label);
    SECURITY_STATUS status = derive(secret, kdf, parameters, room == 0x10000 ? NULL : output, room == 0x10000 ? 0 : room, &result, flags);
    status_of(status);
    add(' ');
    add_number(result);
    add(' ');
    add_number(written());
    add(' ');
    shown(written() > 80 ? 80 : written());
    finish();
}

static void exported(const char *label, void *key, const WORD *type) {
    DWORD result = 0x5555;
    clear();
    begin(label);
    SECURITY_STATUS status = export_key(key, NULL, type, NULL, output, 512, &result, 0);
    status_of(status);
    add(' ');
    add_number(result);
    add(' ');
    shown(result < 8 ? 0 : 8);
    finish();
}

static void imported(const char *label, void *provider, const WORD *type, void **key, const unsigned char *blob, DWORD length) {
    *key = NULL;
    begin(label);
    SECURITY_STATUS status = import_key(provider, NULL, type, NULL, key, blob, length, 0);
    status_of(status);
    add_text(*key == NULL ? " null" : " key");
    finish();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HMODULE ncrypt = LoadLibraryA("ncrypt.dll");
#define LOAD(name, type, symbol) name = (type)GetProcAddress(ncrypt, symbol)
    LOAD(open_provider, Open, "NCryptOpenStorageProvider");
    LOAD(create_key, Create, "NCryptCreatePersistedKey");
    LOAD(finalize_key, Finalize, "NCryptFinalizeKey");
    LOAD(import_key, Import, "NCryptImportKey");
    LOAD(export_key, Export, "NCryptExportKey");
    LOAD(agree, Agree, "NCryptSecretAgreement");
    LOAD(derive, Derive, "NCryptDeriveKey");
    LOAD(free_object, Free, "NCryptFreeObject");
    LOAD(sign_hash, Sign, "NCryptSignHash");
    LOAD(is_key, IsKey, "NCryptIsKeyHandle");
    void *provider = NULL, *a = NULL, *a_public = NULL, *b = NULL, *b_public = NULL;
    void *a384 = NULL, *b384 = NULL, *a521 = NULL, *b521 = NULL, *dsa = NULL, *rsa = NULL;
    void *unfinished = NULL, *created = NULL, *made = NULL, *mixed = NULL;
    open_provider(&provider, PROVIDER, 0);

    imported("a", provider, ECCPRIVATE, &a, A256_PRIVATE, sizeof(A256_PRIVATE));
    imported("apub", provider, ECCPUBLIC, &a_public, A256_PUBLIC, sizeof(A256_PUBLIC));
    imported("b", provider, ECCPRIVATE, &b, B256_PRIVATE, sizeof(B256_PRIVATE));
    imported("bpub", provider, ECCPUBLIC, &b_public, B256_PUBLIC, sizeof(B256_PUBLIC));
    imported("a384", provider, ECCPRIVATE, &a384, A384_PRIVATE, sizeof(A384_PRIVATE));
    imported("b384", provider, ECCPUBLIC, &b384, B384_PUBLIC, sizeof(B384_PUBLIC));
    imported("a521", provider, ECCPRIVATE, &a521, A521_PRIVATE, sizeof(A521_PRIVATE));
    imported("b521", provider, ECCPUBLIC, &b521, B521_PUBLIC, sizeof(B521_PUBLIC));
    imported("publicasprivate", provider, ECCPRIVATE, &mixed, A256_PUBLIC, sizeof(A256_PUBLIC));
    imported("privateaspublic", provider, ECCPUBLIC, &mixed, A256_PRIVATE, sizeof(A256_PRIVATE));
    imported("short", provider, ECCPUBLIC, &mixed, A256_PUBLIC, sizeof(A256_PUBLIC) - 1);
    create_key(provider, &dsa, DSA256, NULL, 0, 0);
    finalize_key(dsa, 0);
    create_key(provider, &rsa, RSA_NAME, NULL, 0, 0);
    finalize_key(rsa, 0);
    create_key(provider, &unfinished, P256, NULL, 0, 0);
    begin("create");
    status_of(create_key(provider, &created, P384, NULL, 0, 0));
    finish();
    begin("finalize");
    status_of(finalize_key(created, 0));
    finish();
    begin("create521");
    status_of(create_key(provider, &made, P521, NULL, 0, 0));
    finalize_key(made, 0);
    finish();

    exported("pub a", a, ECCPUBLIC);
    exported("priv a", a, ECCPRIVATE);
    exported("pub apub", a_public, ECCPUBLIC);
    exported("priv apub", a_public, ECCPRIVATE);
    exported("pub created", created, ECCPUBLIC);
    exported("priv created", created, ECCPRIVATE);
    exported("pub made", made, ECCPUBLIC);
    exported("pub unfinished", unfinished, ECCPUBLIC);

    /* ECDH の鍵で署名、ECDSA の鍵で合意。 */
    DWORD signed_length = 0x5555;
    begin("signecdh");
    status_of(sign_hash(a, NULL, output, 32, output, 512, &signed_length, 0));
    add(' ');
    add_number(signed_length);
    finish();
    take("dsaprivate", dsa, b_public, 0);
    take("dsapublic", a, dsa, 0);
    take("rsaprivate", rsa, b_public, 0);
    take("rsapublic", a, rsa, 0);
    take("unfinishedprivate", unfinished, b_public, 0);
    take("unfinishedpublic", a, unfinished, 0);
    take("publicprivate", a_public, b_public, 0);
    take("samekey", a, a, 0);
    take("curves", a, b384, 0);
    take("curves384", a384, b_public, 0);
    take("privateaspeer", a, b, 0);
    take("silent", a, b_public, 0x40);
    take("flag1", a, b_public, 1);
    take("flag10", a, b_public, 0x10);
    take("nullprivate", NULL, b_public, 0);
    take("nullpublic", a, NULL, 0);
    take("provider", provider, b_public, 0);
    take("peerprovider", a, provider, 0);
    /* 失敗が重なるときの順。 */
    Set set_property = (Set)GetProcAddress(ncrypt, "NCryptSetProperty");
    void *signer = NULL;
    static const DWORD signing = 2;
    create_key(provider, &signer, P256, NULL, 0, 0);
    set_property(signer, N_USAGE, (const unsigned char *)&signing, 4, 0);
    finalize_key(signer, 0);
    take("flag rsa", rsa, b_public, 1);
    take("flag unfinished", unfinished, b_public, 1);
    take("flag public", a_public, b_public, 1);
    take("flag noprivate", NULL, b_public, 1);
    take("unfinished dsa", unfinished, dsa, 0);
    take("dsa dsa", dsa, dsa, 0);
    take("public rsa", a_public, rsa, 0);
    take("public curves", a_public, b384, 0);
    take("public unfinished", a_public, unfinished, 0);
    take("unfinished unfinished", unfinished, unfinished, 0);
    take("rsa unfinished", rsa, unfinished, 0);
    take("noagree", signer, b_public, 0);
    take("noagree curves", signer, b384, 0);
    take("noagree dsa", signer, dsa, 0);
    take("noagree unfinished", signer, unfinished, 0);

    void *ab = take("ab", a, b_public, 0);
    take("secret peer", a, ab, 0);
    take("secret private", ab, b_public, 0);
    void *ba = take("ba", b, a_public, 0);
    void *ab384 = take("ab384", a384, b384, 0);
    void *ab521 = take("ab521", a521, b521, 0);
    void *fresh = take("fresh", created, b384, 0);

    derived("raw ab", ab, TRUNCATE, NULL, 512, 0);
    derived("raw ba", ba, TRUNCATE, NULL, 512, 0);
    derived("raw ab384", ab384, TRUNCATE, NULL, 512, 0);
    derived("raw ab521", ab521, TRUNCATE, NULL, 512, 0);
    derived("raw size", ab, TRUNCATE, NULL, 0x10000, 0);
    derived("raw 0", ab, TRUNCATE, NULL, 0, 0);
    derived("raw 1", ab, TRUNCATE, NULL, 1, 0);
    derived("raw 31", ab, TRUNCATE, NULL, 31, 0);
    derived("raw 32", ab, TRUNCATE, NULL, 32, 0);
    derived("raw 33", ab, TRUNCATE, NULL, 33, 0);
    derived("hash", ab, HASH, NULL, 512, 0);
    derived("hash size", ab, HASH, NULL, 0x10000, 0);
    derived("hash 0", ab, HASH, NULL, 0, 0);
    derived("hash 5", ab, HASH, NULL, 5, 0);
    derived("hash384", ab384, HASH, NULL, 512, 0);
    derived("hash521", ab521, HASH, NULL, 512, 0);
    derived("hmac", ab, HMAC, NULL, 512, 0);
    derived("hmac secretflag", ab, HMAC, NULL, 512, 1);
    derived("tls", ab, TLS, NULL, 512, 0);
    derived("sp", ab, SP56A, NULL, 512, 0);
    derived("lower", ab, LOWER, NULL, 512, 0);
    derived("nope", ab, NOPE, NULL, 512, 0);
    derived("nullkdf", ab, NULL, NULL, 512, 0);
    derived("flag2", ab, TRUNCATE, NULL, 512, 2);
    derived("flag1", ab, TRUNCATE, NULL, 512, 1);
    derived("flag1hash", ab, HASH, NULL, 512, 1);
    derived("silent", ab, TRUNCATE, NULL, 512, 0x40);
    derived("flag10", ab, TRUNCATE, NULL, 512, 0x10);

    derived("silent nope", ab, NOPE, NULL, 512, 0x40);
    derived("flag2 nope", ab, NOPE, NULL, 512, 2);
    derived("flag2 nullkdf", ab, NULL, NULL, 512, 2);
    derived("hmac size", ab, HMAC, NULL, 0x10000, 0);
    derived("nope size", ab, NOPE, NULL, 0x10000, 0);
    derived("hmac 5", ab, HMAC, NULL, 5, 1);
    static const unsigned char pre[3] = {'a', 'b', 'c'};
    static const unsigned char post[2] = {'x', 'y'};
    static const unsigned char key_bytes[4] = {1, 2, 3, 4};
    static const unsigned char zero_key[1] = {0};
    Buffer buffers[8];
    Desc desc = {0, 0, buffers};
#define ONE(t, p, n) (buffers[desc.count].type = (t), buffers[desc.count].value = (p), buffers[desc.count].length = (n), desc.count++)
    static const WORD *const hashes[] = {SHA1_NAME, SHA256_NAME, SHA384_NAME, SHA512_NAME, MD5_NAME, NOPE, LOWER};
    static const DWORD sizes[] = {10, 14, 14, 14, 8, 10, 18};
    for (DWORD which = 0; which < 7; which++) {
        desc.count = 0;
        ONE(0, hashes[which], sizes[which]);
        add_text("alg ");
        add_number(which);
        finish();
        derived("hash", ab, HASH, &desc, 512, 0);
        derived("hmac", ab, HMAC, &desc, 512, 0);
        derived("hmacsecret", ab, HMAC, &desc, 512, 1);
    }
    desc.count = 0;
    ONE(1, pre, 3);
    ONE(2, post, 2);
    derived("prepost", ab, HASH, &desc, 512, 0);
    desc.count = 0;
    ONE(2, post, 2);
    ONE(1, pre, 3);
    derived("postpre", ab, HASH, &desc, 512, 0);
    desc.count = 0;
    ONE(1, pre, 3);
    ONE(1, post, 2);
    derived("twopre", ab, HASH, &desc, 512, 0);
    desc.count = 0;
    ONE(2, post, 2);
    ONE(2, pre, 3);
    derived("twopost", ab, HASH, &desc, 512, 0);
    desc.count = 0;
    ONE(3, key_bytes, 4);
    derived("hmackey", ab, HMAC, &desc, 512, 0);
    derived("hmackeyflag", ab, HMAC, &desc, 512, 1);
    derived("hashkey", ab, HASH, &desc, 512, 0);
    derived("rawkey", ab, TRUNCATE, &desc, 512, 0);
    ONE(1, pre, 3);
    ONE(2, post, 2);
    derived("hmacall", ab, HMAC, &desc, 512, 0);
    desc.count = 0;
    ONE(3, zero_key, 0);
    derived("hmacempty", ab, HMAC, &desc, 512, 0);
    desc.count = 0;
    ONE(1, pre, 3);
    derived("rawpre", ab, TRUNCATE, &desc, 512, 0);
    desc.count = 0;
    ONE(7, pre, 3);
    derived("unknowntype", ab, HASH, &desc, 512, 0);
    desc.count = 0;
    ONE(0, SHA256_NAME, 14);
    ONE(0, SHA384_NAME, 14);
    derived("twoalg", ab, HASH, &desc, 512, 0);
    desc.count = 0;
    derived("empty", ab, HASH, &desc, 512, 0);
    desc.version = 1;
    ONE(1, pre, 3);
    derived("version1", ab, HASH, &desc, 512, 0);
    desc.version = 0;
    desc.count = 0;
    ONE(0, NOPE, 10);
    derived("hmac nope nokey", ab, HMAC, &desc, 512, 0);

    derived("fresh", fresh, TRUNCATE, NULL, 0x10000, 0);
    derived("nullsecret", NULL, TRUNCATE, NULL, 512, 0);
    derived("keyassecret", a, TRUNCATE, NULL, 512, 0);
    derived("providerassecret", provider, TRUNCATE, NULL, 512, 0);
    begin("noresult");
    status_of(derive(ab, TRUNCATE, NULL, output, 512, NULL, 0));
    finish();
    begin("noresultnull");
    status_of(derive(NULL, TRUNCATE, NULL, output, 512, NULL, 0));
    finish();
    begin("iskey secret=");
    add_number((DWORD)is_key(ab));
    finish();
    begin("free secret");
    status_of(free_object(ab));
    finish();
    begin("free again");
    status_of(free_object(ab));
    finish();
    derived("freed", ab, TRUNCATE, NULL, 512, 0);
    ExitProcess(42);
}
