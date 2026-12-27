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
W(PROVIDER, 'M', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', ' ', 'S', 'o', 'f', 't', 'w', 'a', 'r', 'e', ' ', 'K', 'e', 'y', ' ', 'S', 't', 'o', 'r', 'a', 'g', 'e', ' ', 'P', 'r', 'o', 'v', 'i', 'd', 'e', 'r');
W(P256, 'E', 'C', 'D', 'H', '_', 'P', '2', '5', '6');
W(P384, 'E', 'C', 'D', 'H', '_', 'P', '3', '8', '4');
W(P521, 'E', 'C', 'D', 'H', '_', 'P', '5', '2', '1');
W(ECCPUBLIC, 'E', 'C', 'C', 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(ECCPRIVATE, 'E', 'C', 'C', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');

typedef SECURITY_STATUS(WINAPI *Property)(void *object, const WORD *name, unsigned char *out, DWORD length, DWORD *result, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Set)(void *object, const WORD *name, const unsigned char *in, DWORD length, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Verify)(void *key, void *padding, const unsigned char *hash, DWORD hash_length, const unsigned char *signature, DWORD length, DWORD flags);
W(N_ALG, 'A', 'l', 'g', 'o', 'r', 'i', 't', 'h', 'm', ' ', 'N', 'a', 'm', 'e');
W(N_GROUP, 'A', 'l', 'g', 'o', 'r', 'i', 't', 'h', 'm', ' ', 'G', 'r', 'o', 'u', 'p');
W(N_LENGTH, 'L', 'e', 'n', 'g', 't', 'h');
W(N_LENGTHS, 'L', 'e', 'n', 'g', 't', 'h', 's');
W(N_USAGE, 'K', 'e', 'y', ' ', 'U', 's', 'a', 'g', 'e');
W(N_POLICY, 'E', 'x', 'p', 'o', 'r', 't', ' ', 'P', 'o', 'l', 'i', 'c', 'y');
W(N_SIGLEN, 'S', 'i', 'g', 'n', 'a', 't', 'u', 'r', 'e', 'L', 'e', 'n', 'g', 't', 'h');
W(N_BLOCK, 'B', 'l', 'o', 'c', 'k', ' ', 'L', 'e', 'n', 'g', 't', 'h');
W(N_NAME, 'N', 'a', 'm', 'e');
W(N_UNIQUE, 'U', 'n', 'i', 'q', 'u', 'e', ' ', 'N', 'a', 'm', 'e');
W(N_CURVE, 'E', 'C', 'C', 'C', 'u', 'r', 'v', 'e', 'N', 'a', 'm', 'e');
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

static void *take(const char *label, void *private_key, void *public_key, DWORD flags) {
    void *secret = (void *)0x5555;
    begin(label);
    SECURITY_STATUS status = agree(private_key, public_key, &secret, flags);
    status_of(status);
    add_text(secret == (void *)0x5555 ? " untouched" : secret == NULL ? " null" : " secret");
    finish();
    return status == 0 ? secret : NULL;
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
    Property get_property = (Property)GetProcAddress(ncrypt, "NCryptGetProperty");
    Set set_property = (Set)GetProcAddress(ncrypt, "NCryptSetProperty");
    Verify verify = (Verify)GetProcAddress(ncrypt, "NCryptVerifySignature");
    void *provider = NULL, *a = NULL, *apub = NULL, *b = NULL, *created = NULL, *made = NULL, *unfinished = NULL;
    open_provider(&provider, PROVIDER, 0);
    import_key(provider, NULL, ECCPRIVATE, NULL, &a, A256_PRIVATE, sizeof(A256_PRIVATE), 0);
    import_key(provider, NULL, ECCPUBLIC, NULL, &apub, A256_PUBLIC, sizeof(A256_PUBLIC), 0);
    import_key(provider, NULL, ECCPUBLIC, NULL, &b, B256_PUBLIC, sizeof(B256_PUBLIC), 0);
    create_key(provider, &created, P384, NULL, 0, 0);
    finalize_key(created, 0);
    create_key(provider, &made, P521, NULL, 0, 0);
    finalize_key(made, 0);
    create_key(provider, &unfinished, P256, NULL, 0, 0);
    void *keys[5] = {a, apub, created, made, unfinished};
    static const char *const names[5] = {"a", "apub", "created", "made", "unfinished"};
    static const WORD *const properties[] = {N_ALG, N_GROUP, N_LENGTH, N_LENGTHS, N_USAGE, N_POLICY, N_SIGLEN, N_BLOCK, N_NAME, N_UNIQUE, N_CURVE};
    for (DWORD which = 0; which < 5; which++) {
        add_text(names[which]);
        finish();
        for (DWORD at = 0; at < 11; at++) {
            DWORD result = 0x5555;
            clear();
            add_number(at);
            SetLastError(MARK);
            SECURITY_STATUS status = get_property(keys[which], properties[at], output, 512, &result, 0);
            status_of(status);
            add(' ');
            add_number(result);
            add(' ');
            shown(result < 48 ? result : 0);
            finish();
        }
    }
    static unsigned char hash[32];
    static unsigned char signature[200];
    DWORD length = 0x5555;
    begin("sign a");
    status_of(sign_hash(a, NULL, hash, 32, signature, 200, &length, 0));
    add(' ');
    add_number(length);
    finish();
    begin("verify a");
    status_of(verify(a, NULL, hash, 32, signature, length, 0));
    finish();
    begin("verify apub");
    status_of(verify(apub, NULL, hash, 32, signature, length, 0));
    finish();
    begin("verify b");
    status_of(verify(b, NULL, hash, 32, signature, length, 0));
    finish();
    begin("sign apub");
    status_of(sign_hash(apub, NULL, hash, 32, signature, 200, &length, 0));
    finish();
    static const DWORD usages[] = {0, 1, 2, 4, 6, 7};
    for (DWORD at = 0; at < 6; at++) {
        void *key = NULL;
        create_key(provider, &key, P256, NULL, 0, 0);
        begin("usage ");
        add_number(usages[at]);
        status_of(set_property(key, N_USAGE, (const unsigned char *)&usages[at], 4, 0));
        finish();
        finalize_key(key, 0);
        DWORD got = 0x5555, result = 0;
        get_property(key, N_USAGE, (unsigned char *)&got, 4, &result, 0);
        add_text("usage now ");
        add_number(got);
        finish();
        take("agree", key, b, 0);
        begin("sign");
        status_of(sign_hash(key, NULL, hash, 32, signature, 200, &length, 0));
        finish();
    }
    ExitProcess(42);
}
