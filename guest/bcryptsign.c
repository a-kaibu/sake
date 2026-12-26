/*
 * bcrypt の鍵の生成と署名: BCryptGenerateKeyPair・BCryptFinalizeKeyPair・BCryptSignHash と、秘密鍵の読み込みと書き出し。
 *
 * 各行の終わりに `=NTSTATUS` と、変わったときの最後のエラー (`!値`) を書く。乱数で変わる並びと署名は、大きさと形と、
 * 同じ鍵で確かめられるかだけを書く。
 */
#include "row.h"
#include "bcryptsign_data.h"

typedef long NTSTATUS;
typedef unsigned short WORD;
typedef void *HMODULE;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT DWORD WINAPI GetLastError(void);

typedef NTSTATUS(WINAPI *Open)(void **algorithm, const WORD *name, const WORD *implementation, DWORD flags);
typedef NTSTATUS(WINAPI *Generate)(void *algorithm, void **key, DWORD bits, DWORD flags);
typedef NTSTATUS(WINAPI *Finalize)(void *key, DWORD flags);
typedef NTSTATUS(WINAPI *Import)(void *algorithm, void *wrap, const WORD *type, void **key, const unsigned char *blob, DWORD length, DWORD flags);
typedef NTSTATUS(WINAPI *Sign)(void *key, void *padding, const unsigned char *hash, DWORD hash_length, unsigned char *signature, DWORD length, DWORD *result, DWORD flags);
typedef NTSTATUS(WINAPI *Verify)(void *key, void *padding, const unsigned char *hash, DWORD hash_length, const unsigned char *signature, DWORD signature_length, DWORD flags);
typedef NTSTATUS(WINAPI *Export)(void *key, void *wrap, const WORD *type, unsigned char *out, DWORD length, DWORD *result, DWORD flags);
typedef NTSTATUS(WINAPI *Destroy)(void *key);

static Open open_algorithm;
static Generate generate;
static Finalize finalize;
static Import import_key;
static Sign sign;
static Verify verify;
static Export export_key;
static Destroy destroy_key;

#define W(name, ...) static const WORD name[] = {__VA_ARGS__, 0}
W(RSA_NAME, 'R', 'S', 'A');
W(P256_NAME, 'E', 'C', 'D', 'S', 'A', '_', 'P', '2', '5', '6');
W(RSAPUBLIC, 'R', 'S', 'A', 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(RSAPRIVATE, 'R', 'S', 'A', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');
W(RSAFULL, 'R', 'S', 'A', 'F', 'U', 'L', 'L', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');
W(PRIVATE, 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');
W(PUBLIC, 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(ECCPUBLIC, 'E', 'C', 'C', 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(ECCPRIVATE, 'E', 'C', 'C', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');
W(SHA1_NAME, 'S', 'H', 'A', '1');
W(SHA256_NAME, 'S', 'H', 'A', '2', '5', '6');

typedef struct {
    const WORD *algorithm;
} PKCS1;
typedef struct {
    const WORD *algorithm;
    DWORD salt;
} PSS;

static unsigned char scratch[1024], signature[512], other[512], blob[1024];

static void answer(NTSTATUS status) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)status);
    add_error(error);
}

static void mark(const void *handle) {
    add(' ');
    add(handle == NULL ? '0' : handle == (void *)0x7777 ? 'u' : 'h');
}

static void *generated(const char *name, void *algorithm, DWORD bits, DWORD flags) {
    void *key = (void *)0x7777;
    add_text(name);
    SetLastError(MARK);
    answer(generate(algorithm, &key, bits, flags));
    mark(key);
    finish();
    return key;
}

static void finalized(const char *name, void *key, DWORD flags) {
    add_text(name);
    SetLastError(MARK);
    answer(finalize(key, flags));
    finish();
}

static void *imported(const char *name, void *algorithm, const WORD *type, const unsigned char *from, DWORD length) {
    void *key = (void *)0x7777;
    add_text(name);
    SetLastError(MARK);
    answer(import_key(algorithm, NULL, type, &key, from, length, 0));
    mark(key);
    finish();
    return key;
}

/* 署名して、状態、要る大きさ、書いたバイトの有無を書く。大きさを返す。 */
static DWORD signed_with(const char *name, void *key, void *padding, const unsigned char *hash, DWORD hash_length, unsigned char *out_signature, DWORD length, DWORD flags) {
    DWORD result = 0x5555;
    for (DWORD at = 0; at < sizeof(signature); at++) {
        signature[at] = 0x5A;
    }
    add_text(name);
    SetLastError(MARK);
    answer(sign(key, padding, hash, hash_length, out_signature, length, &result, flags));
    add(' ');
    add_number(result);
    DWORD written = 0;
    for (DWORD at = 0; at < sizeof(signature); at++) {
        written += signature[at] != 0x5A;
    }
    add(' ');
    add_text(written == 0 ? "untouched" : "written");
    finish();
    return result;
}

static void verified(const char *name, void *key, void *padding, const unsigned char *hash, DWORD hash_length, const unsigned char *from, DWORD length, DWORD flags) {
    add_text(name);
    SetLastError(MARK);
    answer(verify(key, padding, hash, hash_length, from, length, flags));
    finish();
}

/* 書き出して、状態と大きさと、`expected` と同じかを書く。大きさを返す。 */
static DWORD exported(const char *name, void *key, const WORD *type, DWORD length, const unsigned char *expected, DWORD expected_length, int no_out) {
    DWORD result = 0x5555;
    for (DWORD at = 0; at < sizeof(blob); at++) {
        blob[at] = 0x5A;
    }
    add_text(name);
    SetLastError(MARK);
    answer(export_key(key, NULL, type, no_out ? NULL : blob, length, &result, 0));
    add(' ');
    add_number(result);
    DWORD same = result == expected_length;
    for (DWORD at = 0; at < expected_length; at++) {
        same &= blob[at] == expected[at];
    }
    if (expected_length != 0) {
        add(' ');
        add_text(same ? "same" : "other");
    }
    finish();
    return result;
}

static void head(const char *name, const unsigned char *from, DWORD words) {
    add_text(name);
    for (DWORD at = 0; at < words; at++) {
        add(' ');
        add_number(from[4 * at] | from[4 * at + 1] << 8 | from[4 * at + 2] << 16 | (DWORD)from[4 * at + 3] << 24);
    }
    finish();
}

static void destroyed(const char *name, void *key) {
    add_text(name);
    SetLastError(MARK);
    answer(destroy_key(key));
    finish();
}

static void hex_row(const char *name, const unsigned char *from, DWORD length) {
    add_text(name);
    for (DWORD at = 0; at < length; at++) {
        add_hex(from[at], 2);
    }
    finish();
}

#define LENGTH(array) ((DWORD)sizeof(array))

static void rsa_import(void *algorithm) {
    PKCS1 sha1 = {SHA1_NAME}, sha256 = {SHA256_NAME}, none = {NULL};
    PSS pss0 = {SHA256_NAME, 0}, pss = {SHA256_NAME, 32}, pss_long = {SHA256_NAME, 94}, pss_too_long = {SHA256_NAME, 95};
    void *key = imported("import private", algorithm, RSAPRIVATE, RSA_PRIVATE, LENGTH(RSA_PRIVATE));
    imported("import full", algorithm, RSAFULL, RSA_FULL, LENGTH(RSA_FULL));
    imported("import generic private", algorithm, PRIVATE, RSA_PRIVATE, LENGTH(RSA_PRIVATE));
    imported("import generic full", algorithm, PRIVATE, RSA_FULL, LENGTH(RSA_FULL));
    imported("import private short", algorithm, RSAPRIVATE, RSA_PRIVATE, LENGTH(RSA_PRIVATE) - 1);
    imported("import private extra", algorithm, RSAPRIVATE, RSA_PRIVATE, LENGTH(RSA_PRIVATE) + 1);
    imported("import full as private", algorithm, RSAPRIVATE, RSA_FULL, LENGTH(RSA_FULL));
    imported("import private as public", algorithm, RSAPUBLIC, RSA_PRIVATE, LENGTH(RSA_PRIVATE));
    imported("import public as full", algorithm, RSAFULL, RSA_PUBLIC, LENGTH(RSA_PUBLIC));

    signed_with("size", key, &sha256, HASH256, 32, NULL, 0, 2);
    signed_with("pkcs1", key, &sha256, HASH256, 32, signature, sizeof(signature), 2);
    hex_row("pkcs1 bytes ", signature, 128);
    verified("pkcs1 check", key, &sha256, HASH256, 32, signature, 128, 2);
    signed_with("pkcs1 sha1", key, &sha1, HASH1, 20, signature, 128, 2);
    hex_row("pkcs1 sha1 bytes ", signature, 128);
    signed_with("pkcs1 none", key, &none, HASH256, 32, signature, 128, 2);
    hex_row("pkcs1 none bytes ", signature, 128);
    signed_with("small", key, &sha256, HASH256, 32, signature, 127, 2);
    signed_with("wrong length", key, &sha256, HASH256, 31, signature, 128, 2);
    /* flags 0 は BCRYPT_PAD_PSS と同じで、padding info は PSS の形で読む。PKCS1 の形を渡すと塩が後ろの値になるので置かない。 */
    signed_with("no flags salt 0", key, &pss0, HASH256, 32, signature, 128, 0);
    hex_row("no flags salt 0 bytes ", signature, 128);
    verified("no flags check", key, &pss0, HASH256, 32, signature, 128, 0);
    verified("too long salt check", key, &pss_too_long, HASH256, 32, signature, 128, 8);
    verified("no flags too long salt check", key, &pss_too_long, HASH256, 32, signature, 128, 0);
    signed_with("no flags too long salt", key, &pss_too_long, HASH256, 32, signature, 128, 0);
    signed_with("no flags no info", key, NULL, HASH256, 32, signature, 128, 0);
    verified("no flags no info check", key, NULL, HASH256, 32, signature, 128, 0);
    signed_with("no info", key, NULL, HASH256, 32, signature, 128, 2);
    signed_with("pss salt 0", key, &pss0, HASH256, 32, signature, 128, 8);
    hex_row("pss salt 0 bytes ", signature, 128);
    signed_with("pss", key, &pss, HASH256, 32, signature, 128, 8);
    verified("pss check", key, &pss, HASH256, 32, signature, 128, 8);
    signed_with("pss longest salt", key, &pss_long, HASH256, 32, signature, 128, 8);
    signed_with("pss too long salt", key, &pss_too_long, HASH256, 32, signature, 128, 8);

    exported("export public", key, RSAPUBLIC, sizeof(blob), RSA_PUBLIC, LENGTH(RSA_PUBLIC), 0);
    exported("export private", key, RSAPRIVATE, sizeof(blob), RSA_PRIVATE, LENGTH(RSA_PRIVATE), 0);
    exported("export full", key, RSAFULL, sizeof(blob), RSA_FULL, LENGTH(RSA_FULL), 0);
    exported("export private size", key, RSAPRIVATE, 0, RSA_PRIVATE, 0, 1);
    exported("export generic private", key, PRIVATE, sizeof(blob), RSA_PRIVATE, LENGTH(RSA_PRIVATE), 0);
    exported("export generic public", key, PUBLIC, sizeof(blob), RSA_PUBLIC, LENGTH(RSA_PUBLIC), 0);

    void *public_key = imported("import public", algorithm, RSAPUBLIC, RSA_PUBLIC, LENGTH(RSA_PUBLIC));
    /* 法以上の値の署名。法は公開 BLOB の末尾にある。 */
    const unsigned char *modulus = RSA_PUBLIC + LENGTH(RSA_PUBLIC) - 128;
    for (DWORD at = 0; at < 129; at++) {
        other[at] = at < 128 ? modulus[at] : 0;
    }
    verified("verify modulus", public_key, &sha256, HASH256, 32, other, 128, 2);
    verified("verify modulus pss", public_key, &pss, HASH256, 32, other, 128, 8);
    verified("verify modulus short", public_key, &sha256, HASH256, 32, other, 127, 2);
    verified("verify modulus long", public_key, &sha256, HASH256, 32, other, 129, 2);
    verified("verify short pss", public_key, &pss, HASH256, 32, other, 127, 8);
    verified("verify long pss", public_key, &pss, HASH256, 32, other, 129, 8);
    other[127] -= 1;
    verified("verify below pss", public_key, &pss, HASH256, 32, other, 128, 8);
    verified("verify below", public_key, &sha256, HASH256, 32, other, 128, 2);
    other[127] += 2;
    verified("verify above", public_key, &sha256, HASH256, 32, other, 128, 2);
    for (DWORD at = 0; at < 128; at++) {
        other[at] = 0xFF;
    }
    verified("verify ff", public_key, &sha256, HASH256, 32, other, 128, 2);
    verified("verify ff pss", public_key, &pss, HASH256, 32, other, 128, 8);
    verified("verify ff none", public_key, &none, HASH256, 32, other, 128, 2);
    signed_with("sign with public", public_key, &sha256, HASH256, 32, signature, 128, 2);
    exported("export private of public", public_key, RSAPRIVATE, sizeof(blob), RSA_PRIVATE, 0, 0);
}

static void rsa_generate(void *algorithm) {
    PKCS1 sha256 = {SHA256_NAME};
    generated("generate 0", algorithm, 0, 0);
    generated("generate 256", algorithm, 256, 0);
    generated("generate 511", algorithm, 511, 0);
    generated("generate 512", algorithm, 512, 0);
    generated("generate 520", algorithm, 520, 0);
    generated("generate 1000", algorithm, 1000, 0);
    generated("generate 16385", algorithm, 16385, 0);
    generated("generate flags", algorithm, 1024, 1);
    generated("generate no algorithm", NULL, 1024, 0);
    void *key = generated("generate", algorithm, 1024, 0);
    signed_with("sign unfinished", key, &sha256, HASH256, 32, signature, 128, 2);
    exported("export unfinished", key, RSAPUBLIC, sizeof(blob), RSA_PUBLIC, 0, 0);
    verified("verify unfinished", key, &sha256, HASH256, 32, signature, 128, 2);
    finalized("finalize flags", key, 1);
    finalized("finalize", key, 0);
    finalized("finalize again", key, 0);
    signed_with("sign", key, &sha256, HASH256, 32, signature, 128, 2);
    verified("check", key, &sha256, HASH256, 32, signature, 128, 2);
    DWORD length = exported("export public", key, RSAPUBLIC, sizeof(blob), RSA_PUBLIC, 0, 0);
    head("public head", blob, 6);
    hex_row("public exponent ", blob + 24, 3);
    for (DWORD at = 0; at < length && at < sizeof(scratch); at++) {
        scratch[at] = blob[at];
    }
    void *public_key = imported("reimport", algorithm, RSAPUBLIC, scratch, length);
    verified("check reimport", public_key, &sha256, HASH256, 32, signature, 128, 2);
    exported("export private", key, RSAPRIVATE, sizeof(blob), RSA_PRIVATE, 0, 0);
    head("private head", blob, 6);
    exported("export full", key, RSAFULL, sizeof(blob), RSA_FULL, 0, 0);
    head("full head", blob, 6);
    destroyed("destroy", key);
    void *unfinished = generated("generate other", algorithm, 1024, 0);
    destroyed("destroy unfinished", unfinished);
}

static void ecdsa(void *algorithm) {
    void *key = imported("import private", algorithm, ECCPRIVATE, EC_PRIVATE, LENGTH(EC_PRIVATE));
    imported("import generic", algorithm, PRIVATE, EC_PRIVATE, LENGTH(EC_PRIVATE));
    imported("import short", algorithm, ECCPRIVATE, EC_PRIVATE, LENGTH(EC_PRIVATE) - 1);
    imported("import extra", algorithm, ECCPRIVATE, EC_PRIVATE, LENGTH(EC_PRIVATE) + 1);
    imported("import public as private", algorithm, ECCPRIVATE, EC_PUBLIC, LENGTH(EC_PUBLIC));
    imported("import private as public", algorithm, ECCPUBLIC, EC_PRIVATE, LENGTH(EC_PRIVATE));
    signed_with("size", key, NULL, HASH256, 32, NULL, 0, 0);
    signed_with("sign", key, NULL, HASH256, 32, signature, sizeof(signature), 0);
    for (DWORD at = 0; at < 64; at++) {
        other[at] = signature[at];
    }
    verified("check", key, NULL, HASH256, 32, other, 64, 0);
    verified("check flags 2", key, NULL, HASH256, 32, other, 64, 2);
    signed_with("sign again", key, NULL, HASH256, 32, signature, 64, 0);
    DWORD same = 1;
    for (DWORD at = 0; at < 64; at++) {
        same &= signature[at] == other[at];
    }
    add_text(same ? "deterministic" : "random");
    finish();
    signed_with("small", key, NULL, HASH256, 32, signature, 63, 0);
    signed_with("sha1", key, NULL, HASH1, 20, signature, 64, 0);
    verified("check sha1", key, NULL, HASH1, 20, signature, 64, 0);
    PKCS1 sha256 = {SHA256_NAME};
    signed_with("info", key, &sha256, HASH256, 32, signature, 64, 0);
    signed_with("flags 2", key, NULL, HASH256, 32, signature, 64, 2);
    exported("export public", key, ECCPUBLIC, sizeof(blob), EC_PUBLIC, LENGTH(EC_PUBLIC), 0);
    exported("export private", key, ECCPRIVATE, sizeof(blob), EC_PRIVATE, LENGTH(EC_PRIVATE), 0);
    exported("export generic private", key, PRIVATE, sizeof(blob), EC_PRIVATE, LENGTH(EC_PRIVATE), 0);
    void *public_key = imported("import public", algorithm, ECCPUBLIC, EC_PUBLIC, LENGTH(EC_PUBLIC));
    signed_with("sign with public", public_key, NULL, HASH256, 32, signature, 64, 0);
    exported("export private of public", public_key, ECCPRIVATE, sizeof(blob), EC_PRIVATE, 0, 0);

    generated("generate 0", algorithm, 0, 0);
    generated("generate 384", algorithm, 384, 0);
    void *made = generated("generate", algorithm, 256, 0);
    signed_with("sign unfinished", made, NULL, HASH256, 32, signature, 64, 0);
    finalized("finalize", made, 0);
    signed_with("sign made", made, NULL, HASH256, 32, signature, 64, 0);
    verified("check made", made, NULL, HASH256, 32, signature, 64, 0);
    exported("export made", made, ECCPUBLIC, sizeof(blob), EC_PUBLIC, 0, 0);
    head("public head", blob, 2);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HMODULE bcrypt = LoadLibraryA("bcrypt.dll");
    open_algorithm = (Open)GetProcAddress(bcrypt, "BCryptOpenAlgorithmProvider");
    generate = (Generate)GetProcAddress(bcrypt, "BCryptGenerateKeyPair");
    finalize = (Finalize)GetProcAddress(bcrypt, "BCryptFinalizeKeyPair");
    import_key = (Import)GetProcAddress(bcrypt, "BCryptImportKeyPair");
    sign = (Sign)GetProcAddress(bcrypt, "BCryptSignHash");
    verify = (Verify)GetProcAddress(bcrypt, "BCryptVerifySignature");
    export_key = (Export)GetProcAddress(bcrypt, "BCryptExportKey");
    destroy_key = (Destroy)GetProcAddress(bcrypt, "BCryptDestroyKey");

    void *rsa = NULL, *p256 = NULL;
    open_algorithm(&rsa, RSA_NAME, NULL, 0);
    open_algorithm(&p256, P256_NAME, NULL, 0);
    add_text("== rsa import");
    finish();
    rsa_import(rsa);
    add_text("== rsa generate");
    finish();
    rsa_generate(rsa);
    add_text("== p256");
    finish();
    ecdsa(p256);
    ExitProcess(42);
}
