/*
 * ncrypt の名前の無い鍵: NCryptCreatePersistedKey・NCryptFinalizeKey・NCryptImportKey・NCryptExportKey・
 * NCryptSignHash・NCryptVerifySignature・NCryptIsKeyHandle・NCryptFreeObject・NCryptDeleteKey (RSA と ECDSA)。
 *
 * 各行の終わりに `=SECURITY_STATUS` と、変わったときの最後のエラー (`!値`) を書く。生成した鍵の中身は毎回違うので、
 * 大きさと状態だけを書く。
 */
#include "row.h"
#include "bcryptkey_data.h"

typedef long SECURITY_STATUS;
typedef unsigned short WORD;
typedef void *HMODULE;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT DWORD WINAPI GetLastError(void);

typedef SECURITY_STATUS(WINAPI *Open)(void **provider, const WORD *name, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Free)(void *object);
typedef int(WINAPI *IsKey)(void *key);
typedef SECURITY_STATUS(WINAPI *Create)(void *provider, void **key, const WORD *algorithm, const WORD *name, DWORD spec, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Finalize)(void *key, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Import)(void *provider, void *wrap, const WORD *type, void *parameters, void **key, const unsigned char *blob, DWORD length, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Export)(void *key, void *wrap, const WORD *type, void *parameters, unsigned char *out, DWORD length, DWORD *result, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Sign)(void *key, void *padding, const unsigned char *hash, DWORD hash_length, unsigned char *signature, DWORD length, DWORD *result, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Verify)(void *key, void *padding, const unsigned char *hash, DWORD hash_length, const unsigned char *signature, DWORD length, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Delete)(void *key, DWORD flags);
typedef long(WINAPI *Algorithm)(void **algorithm, const WORD *name, const WORD *implementation, DWORD flags);
typedef long(WINAPI *Generate)(void *algorithm, void **key, DWORD bits, DWORD flags);
typedef long(WINAPI *Complete)(void *key, DWORD flags);
typedef long(WINAPI *BExport)(void *key, void *wrap, const WORD *type, unsigned char *out, DWORD length, DWORD *result, DWORD flags);

static Open open_provider;
static Free free_object;
static IsKey is_key;
static Create create_key;
static Finalize finalize_key;
static Import import_key;
static Export export_key;
static Sign sign_hash;
static Verify verify;
static Delete delete_key;
static Algorithm open_algorithm;
static Generate generate_pair;
static Complete complete_pair;
static BExport bcrypt_export;

#define W(name, ...) static const WORD name[] = {__VA_ARGS__, 0}
W(RSA_NAME, 'R', 'S', 'A');
W(RSA_LOWER, 'r', 's', 'a');
W(P256_NAME, 'E', 'C', 'D', 'S', 'A', '_', 'P', '2', '5', '6');
W(P384_NAME, 'E', 'C', 'D', 'S', 'A', '_', 'P', '3', '8', '4');
W(P521_NAME, 'E', 'C', 'D', 'S', 'A', '_', 'P', '5', '2', '1');
W(NONSENSE, 'N', 'O', 'P', 'E');
W(RSAPUBLIC, 'R', 'S', 'A', 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(ECCPUBLIC, 'E', 'C', 'C', 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(PUBLIC, 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(RSAPRIVATE, 'R', 'S', 'A', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');
W(RSAFULL, 'R', 'S', 'A', 'F', 'U', 'L', 'L', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');
W(ECCPRIVATE, 'E', 'C', 'C', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');
W(SHA256_NAME, 'S', 'H', 'A', '2', '5', '6');
W(SHA1_NAME, 'S', 'H', 'A', '1');

typedef struct {
    const WORD *algorithm;
} PKCS1;
typedef struct {
    const WORD *algorithm;
    DWORD salt;
} PSS;

static unsigned char scratch[2048];
static unsigned char signature[512];

static void answer(SECURITY_STATUS status) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)status);
    add_error(error);
}

static void handle(const void *key) {
    add(' ');
    add(key == NULL ? '0' : key == (void *)0x7777 ? 'u' : 'h');
}

static void *created(const char *label, void *provider, const WORD *algorithm, DWORD spec, DWORD flags) {
    void *key = (void *)0x7777;
    add_text(label);
    SetLastError(MARK);
    answer(create_key(provider, &key, algorithm, NULL, spec, flags));
    handle(key);
    finish();
    return key == (void *)0x7777 ? NULL : key;
}

static void finalized(const char *label, void *key, DWORD flags) {
    add_text(label);
    SetLastError(MARK);
    answer(finalize_key(key, flags));
    finish();
}

static void *imported(const char *label, void *provider, const WORD *type, const unsigned char *blob, DWORD length, DWORD flags) {
    void *key = (void *)0x7777;
    add_text(label);
    SetLastError(MARK);
    answer(import_key(provider, NULL, type, NULL, &key, blob, length, flags));
    handle(key);
    finish();
    return key == (void *)0x7777 ? NULL : key;
}

static void keyed(const char *label, void *key) {
    add_text(label);
    SetLastError(MARK);
    int answer_is = is_key(key);
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)answer_is);
    add_error(error);
    finish();
}

/* `expected` が在れば中身を比べる。 */
static void exported(const char *label, void *key, const WORD *type, DWORD length, const unsigned char *expected, DWORD expected_length, int no_out, DWORD flags) {
    DWORD result = 0x5555;
    for (DWORD at = 0; at < sizeof(scratch); at++) {
        scratch[at] = 0x5A;
    }
    add_text(label);
    SetLastError(MARK);
    answer(export_key(key, NULL, type, NULL, no_out ? NULL : scratch, length, &result, flags));
    add(' ');
    add_number(result);
    DWORD written = 0, same = 1;
    for (DWORD at = 0; at < sizeof(scratch); at++) {
        written += scratch[at] != 0x5A;
    }
    for (DWORD at = 0; at < expected_length && at < sizeof(scratch); at++) {
        same &= scratch[at] == expected[at];
    }
    add(' ');
    add_text(written == 0 ? "untouched" : expected == NULL ? "written" : same ? "same" : "other");
    finish();
}

/* 署名して、同じ鍵で確かめる。 */
static void signed_by(const char *label, void *key, void *padding, const unsigned char *hash, DWORD hash_length, DWORD length, int no_out, DWORD flags) {
    DWORD result = 0x5555;
    for (DWORD at = 0; at < sizeof(signature); at++) {
        signature[at] = 0x5A;
    }
    add_text(label);
    SetLastError(MARK);
    SECURITY_STATUS status = sign_hash(key, padding, hash, hash_length, no_out ? NULL : signature, length, &result, flags);
    answer(status);
    add(' ');
    add_number(result);
    DWORD written = 0;
    for (DWORD at = 0; at < sizeof(signature); at++) {
        written += signature[at] != 0x5A;
    }
    add(' ');
    add_text(written == 0 ? "untouched" : "written");
    if (status == 0 && !no_out) {
        add_text(" verify");
        SetLastError(MARK);
        answer(verify(key, padding, hash, hash_length, signature, result, flags));
    }
    finish();
}

static void verified(const char *label, void *key, void *padding, const unsigned char *hash, DWORD hash_length, const unsigned char *given, DWORD length, DWORD flags) {
    add_text(label);
    SetLastError(MARK);
    answer(verify(key, padding, hash, hash_length, given, length, flags));
    finish();
}

static void freed(const char *label, void *object) {
    add_text(label);
    SetLastError(MARK);
    answer(free_object(object));
    finish();
}

static void deleted(const char *label, void *key, DWORD flags) {
    add_text(label);
    SetLastError(MARK);
    answer(delete_key(key, flags));
    finish();
}

#define LENGTH(array) ((DWORD)sizeof(array))

static unsigned char private_blob[2048];
static unsigned char public_blob[2048];

/* bcrypt で鍵を作り、秘密の並びと公開の並びを書き出す。秘密の並びの大きさを返す。 */
static DWORD made(const WORD *name, DWORD bits, const WORD *private_type, const WORD *public_type, DWORD *public_length) {
    void *algorithm = NULL, *key = NULL;
    DWORD length = 0;
    open_algorithm(&algorithm, name, NULL, 0);
    generate_pair(algorithm, &key, bits, 0);
    complete_pair(key, 0);
    bcrypt_export(key, NULL, private_type, private_blob, sizeof(private_blob), &length, 0);
    bcrypt_export(key, NULL, public_type, public_blob, sizeof(public_blob), public_length, 0);
    return length;
}

static void private_cases(void *provider, const char *title, const WORD *name, const WORD *private_type, const WORD *public_type, DWORD bits, void *padding) {
    DWORD public_length = 0;
    DWORD length = made(name, bits, private_type, public_type, &public_length);
    add_text(title);
    finish();
    void *key = imported("import", provider, private_type, private_blob, length, 0);
    keyed("is key", key);
    exported("public", key, public_type, sizeof(scratch), public_blob, public_length, 0, 0);
    exported("private", key, private_type, sizeof(scratch), NULL, 0, 0, 0);
    signed_by("sign", key, padding, HASH256, 32, sizeof(signature), 0, padding == NULL ? 0 : 2);
    finalized("finalize", key, 0);
    imported("short", provider, private_type, private_blob, length - 1, 0);
    imported("extra", provider, private_type, private_blob, length + 1, 0);
    freed("free", key);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HMODULE ncrypt = LoadLibraryA("ncrypt.dll");
    open_provider = (Open)GetProcAddress(ncrypt, "NCryptOpenStorageProvider");
    free_object = (Free)GetProcAddress(ncrypt, "NCryptFreeObject");
    is_key = (IsKey)GetProcAddress(ncrypt, "NCryptIsKeyHandle");
    create_key = (Create)GetProcAddress(ncrypt, "NCryptCreatePersistedKey");
    finalize_key = (Finalize)GetProcAddress(ncrypt, "NCryptFinalizeKey");
    import_key = (Import)GetProcAddress(ncrypt, "NCryptImportKey");
    export_key = (Export)GetProcAddress(ncrypt, "NCryptExportKey");
    sign_hash = (Sign)GetProcAddress(ncrypt, "NCryptSignHash");
    verify = (Verify)GetProcAddress(ncrypt, "NCryptVerifySignature");
    delete_key = (Delete)GetProcAddress(ncrypt, "NCryptDeleteKey");

    HMODULE bcrypt = LoadLibraryA("bcrypt.dll");
    open_algorithm = (Algorithm)GetProcAddress(bcrypt, "BCryptOpenAlgorithmProvider");
    generate_pair = (Generate)GetProcAddress(bcrypt, "BCryptGenerateKeyPair");
    complete_pair = (Complete)GetProcAddress(bcrypt, "BCryptFinalizeKeyPair");
    bcrypt_export = (BExport)GetProcAddress(bcrypt, "BCryptExportKey");

    PKCS1 sha256 = {SHA256_NAME};
    PSS pss = {SHA256_NAME, 32};
    void *provider = NULL;
    open_provider(&provider, NULL, 0);

    add_text("== create");
    finish();
    created("null provider", NULL, RSA_NAME, 0, 0);
    add_text("no out");
    SetLastError(MARK);
    answer(create_key(provider, NULL, RSA_NAME, NULL, 0, 0));
    finish();
    created("no algorithm", provider, NULL, 0, 0);
    created("nonsense", provider, NONSENSE, 0, 0);
    created("lower case", provider, RSA_LOWER, 0, 0);
    created("silent", provider, RSA_NAME, 0, 0x40);
    created("overwrite", provider, RSA_NAME, 0, 0x80);
    created("machine", provider, RSA_NAME, 0, 0x20);
    created("flags 1", provider, RSA_NAME, 0, 1);
    created("spec 1", provider, RSA_NAME, 1, 0);
    created("spec 2", provider, RSA_NAME, 2, 0);
    created("spec 5", provider, RSA_NAME, 5, 0);
    created("ecdsa spec 1", provider, P256_NAME, 1, 0);

    add_text("== rsa");
    finish();
    void *rsa = created("create", provider, RSA_NAME, 0, 0);
    keyed("unfinished is key", rsa);
    exported("unfinished export", rsa, RSAPUBLIC, sizeof(scratch), NULL, 0, 0, 0);
    signed_by("unfinished sign", rsa, &sha256, HASH256, 32, sizeof(signature), 0, 2);
    verified("unfinished verify", rsa, &sha256, HASH256, 32, RSA_PKCS1_SHA256, 256, 2);
    finalized("finalize flags 1", rsa, 1);
    finalized("finalize silent", rsa, 0x40);
    finalized("finalize twice", rsa, 0);
    keyed("finished is key", rsa);
    finalized("finalize null", NULL, 0);
    finalized("finalize provider", provider, 0);
    exported("public size", rsa, RSAPUBLIC, 0, NULL, 0, 1, 0);
    exported("public", rsa, RSAPUBLIC, sizeof(scratch), NULL, 0, 0, 0);
    exported("public small", rsa, RSAPUBLIC, 10, NULL, 0, 0, 0);
    exported("private", rsa, RSAPRIVATE, sizeof(scratch), NULL, 0, 0, 0);
    exported("full", rsa, RSAFULL, sizeof(scratch), NULL, 0, 0, 0);
    exported("as ecc", rsa, ECCPUBLIC, sizeof(scratch), NULL, 0, 0, 0);
    exported("nonsense", rsa, NONSENSE, sizeof(scratch), NULL, 0, 0, 0);
    exported("no type", rsa, NULL, sizeof(scratch), NULL, 0, 0, 0);
    exported("silent", rsa, RSAPUBLIC, sizeof(scratch), NULL, 0, 0, 0x40);
    exported("flags 1", rsa, RSAPUBLIC, sizeof(scratch), NULL, 0, 0, 1);
    signed_by("sign size", rsa, &sha256, HASH256, 32, 0, 1, 2);
    signed_by("sign pkcs1", rsa, &sha256, HASH256, 32, sizeof(signature), 0, 2);
    signed_by("sign pss", rsa, &pss, HASH256, 32, sizeof(signature), 0, 8);
    signed_by("sign small", rsa, &sha256, HASH256, 32, 10, 0, 2);
    signed_by("sign no flags", rsa, &pss, HASH256, 32, sizeof(signature), 0, 0);
    signed_by("sign no padding", rsa, NULL, HASH256, 32, sizeof(signature), 0, 2);
    signed_by("sign silent", rsa, &sha256, HASH256, 32, sizeof(signature), 0, 0x42);
    signed_by("sign flags 1", rsa, &sha256, HASH256, 32, sizeof(signature), 0, 1);
    verified("verify other", rsa, &sha256, HASH256, 32, RSA_PKCS1_SHA256, 256, 2);
    freed("free", rsa);

    add_text("== ecdsa");
    finish();
    const WORD *curves[] = {P256_NAME, P384_NAME, P521_NAME};
    for (int i = 0; i < 3; i++) {
        void *key = created("create", provider, curves[i], 0, 0);
        finalized("finalize", key, 0);
        exported("public", key, ECCPUBLIC, sizeof(scratch), NULL, 0, 0, 0);
        exported("private", key, ECCPRIVATE, sizeof(scratch), NULL, 0, 0, 0);
        exported("as rsa", key, RSAPUBLIC, sizeof(scratch), NULL, 0, 0, 0);
        signed_by("sign size", key, NULL, HASH256, 32, 0, 1, 0);
        signed_by("sign", key, NULL, HASH256, 32, sizeof(signature), 0, 0);
        signed_by("sign sha1", key, NULL, HASH1, 20, sizeof(signature), 0, 0);
        signed_by("sign sha512", key, NULL, HASH512, 64, sizeof(signature), 0, 0);
        signed_by("sign padding", key, &sha256, HASH256, 32, sizeof(signature), 0, 2);
        signed_by("sign small", key, NULL, HASH256, 32, 10, 0, 0);
        deleted("delete", key, 0);
        keyed("deleted is key", key);
    }

    add_text("== import");
    finish();
    void *public_rsa = imported("rsa", provider, RSAPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    keyed("imported is key", public_rsa);
    exported("imported export", public_rsa, RSAPUBLIC, sizeof(scratch), RSA_BLOB, LENGTH(RSA_BLOB), 0, 0);
    exported("imported private", public_rsa, RSAPRIVATE, sizeof(scratch), NULL, 0, 0, 0);
    verified("imported verify", public_rsa, &sha256, HASH256, 32, RSA_PKCS1_SHA256, 256, 2);
    verified("imported pss", public_rsa, &pss, HASH256, 32, RSA_PSS_SHA256, 256, 8);
    verified("imported bad", public_rsa, &sha256, HASH256, 32, RSA_PSS_SHA256, 256, 2);
    signed_by("imported sign", public_rsa, &sha256, HASH256, 32, sizeof(signature), 0, 2);
    finalized("imported finalize", public_rsa, 0);
    imported("public type", provider, PUBLIC, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    imported("null provider", NULL, RSAPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    imported("no type", provider, NULL, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    imported("nonsense", provider, NONSENSE, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    imported("no blob", provider, RSAPUBLIC, NULL, 0, 0);
    imported("short", provider, RSAPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB) - 1, 0);
    imported("extra", provider, RSAPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB) + 1, 0);
    imported("as ecc", provider, ECCPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    imported("silent", provider, RSAPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB), 0x40);
    imported("flags 1", provider, RSAPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB), 1);
    imported("flags 8", provider, RSAPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB), 8);
    void *public_ec = imported("p256", provider, ECCPUBLIC, EC_BLOB_P256, LENGTH(EC_BLOB_P256), 0);
    verified("p256 verify", public_ec, NULL, HASH256, 32, EC_SIG_P256, 64, 0);
    exported("p256 export", public_ec, ECCPUBLIC, sizeof(scratch), EC_BLOB_P256, LENGTH(EC_BLOB_P256), 0, 0);
    imported("p384", provider, ECCPUBLIC, EC_BLOB_P384, LENGTH(EC_BLOB_P384), 0);
    imported("p521", provider, ECCPUBLIC, EC_BLOB_P521, LENGTH(EC_BLOB_P521), 0);
    freed("free rsa", public_rsa);
    freed("free p256", public_ec);

    add_text("== import errors");
    finish();
    imported("p256 short", provider, ECCPUBLIC, EC_BLOB_P256, LENGTH(EC_BLOB_P256) - 1, 0);
    imported("p256 extra", provider, ECCPUBLIC, EC_BLOB_P256, LENGTH(EC_BLOB_P256) + 1, 0);
    imported("p256 as rsa", provider, RSAPUBLIC, EC_BLOB_P256, LENGTH(EC_BLOB_P256), 0);
    imported("p256 public type", provider, PUBLIC, EC_BLOB_P256, LENGTH(EC_BLOB_P256), 0);
    imported("tiny", provider, RSAPUBLIC, RSA_BLOB, 8, 0);
    imported("public tiny", provider, PUBLIC, RSA_BLOB, 2, 0);

    private_cases(provider, "== import rsa private", RSA_NAME, RSAPRIVATE, RSAPUBLIC, 1024, &sha256);
    private_cases(provider, "== import p256 private", P256_NAME, ECCPRIVATE, ECCPUBLIC, 0, NULL);

    add_text("== unfinished");
    finish();
    void *pending = created("create ecdsa", provider, P256_NAME, 0, 0);
    exported("export", pending, ECCPUBLIC, sizeof(scratch), NULL, 0, 0, 0);
    signed_by("sign", pending, NULL, HASH256, 32, sizeof(signature), 0, 0);
    verified("verify", pending, NULL, HASH256, 32, EC_SIG_P256, 64, 0);
    freed("free", pending);

    add_text("== more flags");
    finish();
    PKCS1 sha1 = {SHA1_NAME};
    void *more = imported("rsa", provider, RSAPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    exported("public type", more, PUBLIC, sizeof(scratch), RSA_BLOB, LENGTH(RSA_BLOB), 0, 0);
    exported("full", more, RSAFULL, sizeof(scratch), NULL, 0, 0, 0);
    verified("silent", more, &sha256, HASH256, 32, RSA_PKCS1_SHA256, 256, 0x42);
    verified("flags 0", more, &pss, HASH256, 32, RSA_PSS_SHA256, 256, 0);
    verified("flags 1", more, &sha256, HASH256, 32, RSA_PKCS1_SHA256, 256, 1);
    verified("no padding", more, NULL, HASH256, 32, RSA_PKCS1_SHA256, 256, 2);
    verified("other hash", more, &sha1, HASH256, 32, RSA_PKCS1_SHA256, 256, 2);
    verified("short", more, &sha256, HASH256, 32, RSA_PKCS1_SHA256, 255, 2);
    freed("free", more);
    void *curve_key = created("create", provider, P256_NAME, 0, 0);
    finalized("finalize", curve_key, 0);
    exported("public type", curve_key, PUBLIC, sizeof(scratch), NULL, 0, 0, 0);
    signed_by("sign silent", curve_key, NULL, HASH256, 32, sizeof(signature), 0, 0x40);
    signed_by("sign flags 1", curve_key, NULL, HASH256, 32, sizeof(signature), 0, 1);
    signed_by("sign flags 2", curve_key, NULL, HASH256, 32, sizeof(signature), 0, 2);
    signed_by("sign flags 8", curve_key, NULL, HASH256, 32, sizeof(signature), 0, 8);
    verified("verify bad", curve_key, NULL, HASH256, 32, EC_SIG_P256, 64, 0);
    verified("verify short", curve_key, NULL, HASH256, 32, EC_SIG_P256, 63, 0);
    verified("verify flags 1", curve_key, NULL, HASH256, 32, EC_SIG_P256, 64, 1);
    deleted("delete flags 1", curve_key, 1);
    keyed("still key", curve_key);
    deleted("delete silent", curve_key, 0x40);
    void *unfinished = created("create rsa", provider, RSA_NAME, 0, 0);
    freed("free unfinished", unfinished);

    add_text("== not keys");
    finish();
    finalized("finalize null", NULL, 0);
    exported("export null", NULL, RSAPUBLIC, sizeof(scratch), NULL, 0, 0, 0);
    signed_by("sign null", NULL, NULL, HASH256, 32, sizeof(signature), 0, 0);
    verified("verify null", NULL, NULL, HASH256, 32, EC_SIG_P256, 64, 0);
    deleted("delete null", NULL, 0);
    exported("export provider", provider, RSAPUBLIC, sizeof(scratch), NULL, 0, 0, 0);
    deleted("delete provider", provider, 0);
    void *last = created("create after", provider, RSA_NAME, 0, 0);
    deleted("delete unfinished", last, 0);
    ExitProcess(42);
}
