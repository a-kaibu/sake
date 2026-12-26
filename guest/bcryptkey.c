/*
 * bcrypt の公開鍵: BCryptImportKeyPair・BCryptVerifySignature・BCryptExportKey・BCryptDestroyKey (RSA と ECDSA)。
 *
 * 各行の終わりに `=NTSTATUS` と、変わったときの最後のエラー (`!値`) を書く。
 */
#include "row.h"
#include "bcryptkey_data.h"

typedef long NTSTATUS;
typedef unsigned short WORD;
typedef void *HMODULE;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT DWORD WINAPI GetLastError(void);

typedef NTSTATUS(WINAPI *Open)(void **algorithm, const WORD *name, const WORD *implementation, DWORD flags);
typedef NTSTATUS(WINAPI *Close)(void *algorithm, DWORD flags);
typedef NTSTATUS(WINAPI *Import)(void *algorithm, void *wrap, const WORD *type, void **key, const unsigned char *blob, DWORD length, DWORD flags);
typedef NTSTATUS(WINAPI *Verify)(void *key, void *padding, const unsigned char *hash, DWORD hash_length, const unsigned char *signature, DWORD signature_length, DWORD flags);
typedef NTSTATUS(WINAPI *Export)(void *key, void *wrap, const WORD *type, unsigned char *out, DWORD length, DWORD *result, DWORD flags);
typedef NTSTATUS(WINAPI *Destroy)(void *key);

static Open open_algorithm;
static Close close_algorithm;
static Import import_key;
static Verify verify;
static Export export_key;
static Destroy destroy_key;

#define W(name, ...) static const WORD name[] = {__VA_ARGS__, 0}
W(RSA_NAME, 'R', 'S', 'A');
W(RSA_LOWER, 'r', 's', 'a');
W(P256_NAME, 'E', 'C', 'D', 'S', 'A', '_', 'P', '2', '5', '6');
W(P384_NAME, 'E', 'C', 'D', 'S', 'A', '_', 'P', '3', '8', '4');
W(P521_NAME, 'E', 'C', 'D', 'S', 'A', '_', 'P', '5', '2', '1');
W(RSAPUBLIC, 'R', 'S', 'A', 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(ECCPUBLIC, 'E', 'C', 'C', 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(PUBLIC, 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(PRIVATE, 'R', 'S', 'A', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');
W(NONSENSE, 'N', 'O', 'P', 'E');
W(SHA1_NAME, 'S', 'H', 'A', '1');
W(SHA256_NAME, 'S', 'H', 'A', '2', '5', '6');
W(SHA512_NAME, 'S', 'H', 'A', '5', '1', '2');
W(MD5_NAME, 'M', 'D', '5');

typedef struct {
    const WORD *algorithm;
} PKCS1;
typedef struct {
    const WORD *algorithm;
    DWORD salt;
} PSS;

static unsigned char scratch[1024];
static unsigned char copy[1024];
static void *rsa, *p256, *p384, *p521;

static void answer(NTSTATUS status) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)status);
    add_error(error);
}

static void *opened(const char *name, const WORD *algorithm) {
    void *handle = (void *)0x7777;
    add_text(name);
    SetLastError(MARK);
    answer(open_algorithm(&handle, algorithm, NULL, 0));
    add(' ');
    add(handle == NULL ? '0' : handle == (void *)0x7777 ? 'u' : 'h');
    finish();
    return handle;
}

static void *imported(const char *name, void *algorithm, const WORD *type, const unsigned char *blob, DWORD length, DWORD flags) {
    void *key = (void *)0x7777;
    add_text(name);
    SetLastError(MARK);
    answer(import_key(algorithm, NULL, type, &key, blob, length, flags));
    add(' ');
    add(key == NULL ? '0' : key == (void *)0x7777 ? 'u' : 'h');
    finish();
    return key;
}

static void verified(const char *name, void *key, void *padding, const unsigned char *hash, DWORD hash_length, const unsigned char *signature, DWORD signature_length, DWORD flags) {
    add_text(name);
    SetLastError(MARK);
    answer(verify(key, padding, hash, hash_length, signature, signature_length, flags));
    finish();
}

/* `from` の `at` 番目のバイトを反転した写し。 */
static const unsigned char *flipped(const unsigned char *from, DWORD length, DWORD at) {
    for (DWORD i = 0; i < length; i++) {
        copy[i] = from[i];
    }
    copy[at] ^= 1;
    return copy;
}

static void exported(const char *name, void *key, const WORD *type, DWORD length, const unsigned char *expected, DWORD expected_length, int no_out) {
    DWORD result = 0x5555;
    for (DWORD at = 0; at < sizeof(scratch); at++) {
        scratch[at] = 0x5A;
    }
    add_text(name);
    SetLastError(MARK);
    answer(export_key(key, NULL, type, no_out ? NULL : scratch, length, &result, 0));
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
    add_text(written == 0 ? "untouched" : same ? "same" : "other");
    finish();
}

static void destroyed(const char *name, void *key) {
    add_text(name);
    SetLastError(MARK);
    answer(destroy_key(key));
    finish();
}

#define LENGTH(array) ((DWORD)sizeof(array))

static void rsa_cases(void) {
    PKCS1 sha1 = {SHA1_NAME}, sha256 = {SHA256_NAME}, sha512 = {SHA512_NAME}, md5 = {MD5_NAME}, none = {NULL};
    PSS pss = {SHA256_NAME, 32}, pss0 = {SHA256_NAME, 0}, pss31 = {SHA256_NAME, 31}, pss_sha1 = {SHA1_NAME, 32};
    void *algorithm = opened("open rsa", RSA_NAME);
    opened("open lower", RSA_LOWER);
    rsa = imported("import", algorithm, RSAPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    imported("import public", algorithm, PUBLIC, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    imported("import short", algorithm, RSAPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB) - 1, 0);
    imported("import tiny", algorithm, RSAPUBLIC, RSA_BLOB, 8, 0);
    imported("import extra", algorithm, RSAPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB) + 1, 0);
    imported("import magic", algorithm, RSAPUBLIC, flipped(RSA_BLOB, LENGTH(RSA_BLOB), 0), LENGTH(RSA_BLOB), 0);
    imported("import as ecc", algorithm, ECCPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    imported("import private type", algorithm, PRIVATE, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    imported("import nonsense", algorithm, NONSENSE, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    imported("import no type", algorithm, NULL, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    imported("import no blob", algorithm, RSAPUBLIC, NULL, 0, 0);
    imported("import no algorithm", NULL, RSAPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    imported("import flags", algorithm, RSAPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB), 8);
    imported("import bad flags", algorithm, RSAPUBLIC, RSA_BLOB, LENGTH(RSA_BLOB), 1);

    verified("sha1", rsa, &sha1, HASH1, 20, RSA_PKCS1_SHA1, 256, 2);
    verified("sha256", rsa, &sha256, HASH256, 32, RSA_PKCS1_SHA256, 256, 2);
    verified("sha512", rsa, &sha512, HASH512, 64, RSA_PKCS1_SHA512, 256, 2);
    verified("bad signature", rsa, &sha256, HASH256, 32, flipped(RSA_PKCS1_SHA256, 256, 100), 256, 2);
    verified("bad hash", rsa, &sha256, flipped(HASH256, 32, 3), 32, RSA_PKCS1_SHA256, 256, 2);
    verified("other algorithm", rsa, &sha1, HASH256, 32, RSA_PKCS1_SHA256, 256, 2);
    verified("md5", rsa, &md5, HASH256, 16, RSA_PKCS1_SHA256, 256, 2);
    verified("no algorithm", rsa, &none, HASH256, 32, RSA_PKCS1_SHA256, 256, 2);
    verified("short signature", rsa, &sha256, HASH256, 32, RSA_PKCS1_SHA256, 255, 2);
    verified("long signature", rsa, &sha256, HASH256, 32, RSA_PKCS1_SHA256, 257, 2);
    verified("short hash", rsa, &sha256, HASH256, 31, RSA_PKCS1_SHA256, 256, 2);
    verified("no flags", rsa, &pss, HASH256, 32, RSA_PSS_SHA256, 256, 0);
    verified("no flags pkcs1 signature", rsa, &pss, HASH256, 32, RSA_PKCS1_SHA256, 256, 0);
    verified("no padding info", rsa, NULL, HASH256, 32, RSA_PKCS1_SHA256, 256, 2);
    verified("flags 1", rsa, &sha256, HASH256, 32, RSA_PKCS1_SHA256, 256, 1);
    verified("flags 4", rsa, &sha256, HASH256, 32, RSA_PKCS1_SHA256, 256, 4);
    verified("pss", rsa, &pss, HASH256, 32, RSA_PSS_SHA256, 256, 8);
    verified("pss salt 0", rsa, &pss0, HASH256, 32, RSA_PSS_SHA256_SALT0, 256, 8);
    verified("pss wrong salt", rsa, &pss31, HASH256, 32, RSA_PSS_SHA256, 256, 8);
    verified("pss other hash", rsa, &pss_sha1, HASH256, 32, RSA_PSS_SHA256, 256, 8);
    verified("pss as pkcs1", rsa, &sha256, HASH256, 32, RSA_PSS_SHA256, 256, 2);

    exported("size", rsa, RSAPUBLIC, 0, RSA_BLOB, 0, 1);
    exported("full", rsa, RSAPUBLIC, sizeof(scratch), RSA_BLOB, LENGTH(RSA_BLOB), 0);
    exported("exact", rsa, PUBLIC, LENGTH(RSA_BLOB), RSA_BLOB, LENGTH(RSA_BLOB), 0);
    exported("small", rsa, RSAPUBLIC, LENGTH(RSA_BLOB) - 1, RSA_BLOB, LENGTH(RSA_BLOB), 0);
    exported("private", rsa, PRIVATE, sizeof(scratch), RSA_BLOB, 0, 0);
    exported("as ecc", rsa, ECCPUBLIC, sizeof(scratch), RSA_BLOB, 0, 0);
    exported("nonsense", rsa, NONSENSE, sizeof(scratch), RSA_BLOB, 0, 0);
}

static void curve(const char *name, const WORD *algorithm_name, void **key, const unsigned char *blob, DWORD length, const unsigned char *signature, DWORD size, const unsigned char *hash, DWORD hash_length) {
    PKCS1 sha256 = {SHA256_NAME};
    add_text(name);
    finish();
    void *algorithm = opened("open", algorithm_name);
    *key = imported("import", algorithm, ECCPUBLIC, blob, length, 0);
    imported("import public", algorithm, PUBLIC, blob, length, 0);
    imported("import short", algorithm, ECCPUBLIC, blob, length - 1, 0);
    imported("import extra", algorithm, ECCPUBLIC, blob, length + 1, 0);
    imported("import magic", algorithm, ECCPUBLIC, flipped(blob, length, 2), length, 0);
    imported("import off curve", algorithm, ECCPUBLIC, flipped(blob, length, length - 1), length, 0);
    imported("import as rsa", algorithm, RSAPUBLIC, blob, length, 0);
    verified("good", *key, NULL, hash, hash_length, signature, size, 0);
    verified("bad signature", *key, NULL, hash, hash_length, flipped(signature, size, 5), size, 0);
    verified("bad hash", *key, NULL, flipped(hash, hash_length, 0), hash_length, signature, size, 0);
    verified("short signature", *key, NULL, hash, hash_length, signature, size - 1, 0);
    verified("long signature", *key, NULL, hash, hash_length, signature, size + 1, 0);
    verified("padding info", *key, &sha256, hash, hash_length, signature, size, 0);
    verified("flags 2", *key, &sha256, hash, hash_length, signature, size, 2);
    exported("size", *key, ECCPUBLIC, 0, blob, 0, 1);
    exported("full", *key, ECCPUBLIC, sizeof(scratch), blob, length, 0);
    exported("public", *key, PUBLIC, sizeof(scratch), blob, length, 0);
    exported("as rsa", *key, RSAPUBLIC, sizeof(scratch), blob, 0, 0);
    close_algorithm(algorithm, 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HMODULE bcrypt = LoadLibraryA("bcrypt.dll");
    open_algorithm = (Open)GetProcAddress(bcrypt, "BCryptOpenAlgorithmProvider");
    close_algorithm = (Close)GetProcAddress(bcrypt, "BCryptCloseAlgorithmProvider");
    import_key = (Import)GetProcAddress(bcrypt, "BCryptImportKeyPair");
    verify = (Verify)GetProcAddress(bcrypt, "BCryptVerifySignature");
    export_key = (Export)GetProcAddress(bcrypt, "BCryptExportKey");
    destroy_key = (Destroy)GetProcAddress(bcrypt, "BCryptDestroyKey");

    rsa_cases();
    curve("== p256", P256_NAME, &p256, EC_BLOB_P256, LENGTH(EC_BLOB_P256), EC_SIG_P256, 64, HASH256, 32);
    verified("sha1 hash", p256, NULL, HASH1, 20, EC_SIG_P256_SHA1, 64, 0);
    verified("sha512 hash", p256, NULL, HASH512, 64, EC_SIG_P256_SHA512, 64, 0);
    curve("== p384", P384_NAME, &p384, EC_BLOB_P384, LENGTH(EC_BLOB_P384), EC_SIG_P384, 96, HASH384, 48);
    curve("== p521", P521_NAME, &p521, EC_BLOB_P521, LENGTH(EC_BLOB_P521), EC_SIG_P521, 132, HASH512, 64);
    verified("other key", p384, NULL, HASH256, 32, EC_SIG_P256, 64, 0);
    destroyed("destroy rsa", rsa);
    destroyed("destroy p256", p256);
    destroyed("destroy null", NULL);
    ExitProcess(42);
}
