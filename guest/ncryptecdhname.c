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
static Free free_object;
static Sign sign_hash;

#define W(name, ...) static const WORD name[] = {__VA_ARGS__, 0}
W(PROVIDER, 'M', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', ' ', 'S', 'o', 'f', 't', 'w', 'a', 'r', 'e', ' ', 'K', 'e', 'y', ' ', 'S', 't', 'o', 'r', 'a', 'g', 'e', ' ', 'P', 'r', 'o', 'v', 'i', 'd', 'e', 'r');
W(P256, 'E', 'C', 'D', 'H', '_', 'P', '2', '5', '6');
W(ECCPUBLIC, 'E', 'C', 'C', 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(ECCPRIVATE, 'E', 'C', 'C', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');

typedef SECURITY_STATUS(WINAPI *Property)(void *object, const WORD *name, unsigned char *out, DWORD length, DWORD *result, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Set)(void *object, const WORD *name, const unsigned char *in, DWORD length, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Verify)(void *key, void *padding, const unsigned char *hash, DWORD hash_length, const unsigned char *signature, DWORD length, DWORD flags);
W(N_ALG, 'A', 'l', 'g', 'o', 'r', 'i', 't', 'h', 'm', ' ', 'N', 'a', 'm', 'e');
W(N_GROUP, 'A', 'l', 'g', 'o', 'r', 'i', 't', 'h', 'm', ' ', 'G', 'r', 'o', 'u', 'p');
W(N_NAME, 'N', 'a', 'm', 'e');
typedef struct {
    WORD *name;
    WORD *algorithm;
    DWORD spec;
    DWORD flags;
} KeyName;
typedef SECURITY_STATUS(WINAPI *OpenKey)(void *provider, void **key, const WORD *name, DWORD spec, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Delete)(void *key, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Enum)(void *provider, const WORD *scope, KeyName **name, void **state, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Crypt)(void *key, const unsigned char *in, DWORD in_length, void *padding, unsigned char *out, DWORD length, DWORD *result, DWORD flags);
W(KNAME, 's', 'a', 'k', 'e', 'p', 'r', 'o', 'b', 'e', '-', 'e', 'c', 'd', 'h');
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
    LOAD(sign_hash, Sign, "NCryptSignHash");
    LOAD(free_object, Free, "NCryptFreeObject");
    OpenKey open_key = (OpenKey)GetProcAddress(ncrypt, "NCryptOpenKey");
    Delete delete_key = (Delete)GetProcAddress(ncrypt, "NCryptDeleteKey");
    Enum enum_keys = (Enum)GetProcAddress(ncrypt, "NCryptEnumKeys");
    Verify verify = (Verify)GetProcAddress(ncrypt, "NCryptVerifySignature");
    Crypt encrypt = (Crypt)GetProcAddress(ncrypt, "NCryptEncrypt");
    Crypt decrypt = (Crypt)GetProcAddress(ncrypt, "NCryptDecrypt");
    Property get_property = (Property)GetProcAddress(ncrypt, "NCryptGetProperty");
    void *provider = NULL, *a = NULL, *b = NULL, *unfinished = NULL, *named = NULL;
    open_provider(&provider, PROVIDER, 0);
    import_key(provider, NULL, ECCPRIVATE, NULL, &a, A256_PRIVATE, sizeof(A256_PRIVATE), 0);
    import_key(provider, NULL, ECCPUBLIC, NULL, &b, B256_PUBLIC, sizeof(B256_PUBLIC), 0);
    create_key(provider, &unfinished, P256, NULL, 0, 0);
    static unsigned char hash[32];
    static unsigned char signature[200];
    DWORD length = 0x5555;
    begin("sign unfinished");
    status_of(sign_hash(unfinished, NULL, hash, 32, signature, 200, &length, 0));
    add(' ');
    add_number(length);
    finish();
    begin("verify unfinished");
    status_of(verify(unfinished, NULL, hash, 32, signature, 64, 0));
    finish();
    static const DWORD flags[] = {0, 1, 2, 4};
    for (DWORD at = 0; at < 4; at++) {
        DWORD result = 0x5555;
        begin("enc ");
        add_number(flags[at]);
        status_of(encrypt(a, hash, 16, NULL, signature, 200, &result, flags[at]));
        add(' ');
        add_number(result);
        finish();
        begin("dec ");
        add_number(flags[at]);
        status_of(decrypt(a, hash, 32, NULL, signature, 200, &result, flags[at]));
        add(' ');
        add_number(result);
        finish();
    }
    begin("open before");
    status_of(open_key(provider, &named, KNAME, 0, 0));
    finish();
    if (named != NULL) {
        delete_key(named, 0);
    }
    named = NULL;
    static const DWORD specs[] = {0, 1, 2};
    for (DWORD at = 0; at < 3; at++) {
        begin("create named ");
        add_number(specs[at]);
        status_of(create_key(provider, &named, P256, KNAME, specs[at], 0));
        finish();
        if (named == NULL) {
            continue;
        }
        begin("finalize named");
        status_of(finalize_key(named, 0));
        finish();
        KeyName *found = NULL;
        void *state = NULL;
        SECURITY_STATUS status = 0;
        while ((status = enum_keys(provider, NULL, &found, &state, 0)) == 0) {
            if (found->name[0] == 's' && found->name[4] == 'p') {
                add_text("enum ");
                for (DWORD i = 0; found->algorithm[i] != 0; i++) {
                    add((char)found->algorithm[i]);
                }
                add(' ');
                add_number(found->spec);
                add(' ');
                add_number(found->flags);
                finish();
            }
        }
        add_text("enum end=");
        add_number((DWORD)status);
        finish();
        for (DWORD spec = 0; spec < 3; spec++) {
            void *again = NULL;
            begin("open ");
            add_number(spec);
            status_of(open_key(provider, &again, KNAME, spec, 0));
            finish();
        }
        for (DWORD which = 0; which < 3; which++) {
            static const WORD *const properties[] = {N_ALG, N_GROUP, N_NAME};
            DWORD result = 0x5555;
            clear();
            begin("property");
            status_of(get_property(named, properties[which], output, 512, &result, 0));
            add(' ');
            shown(result < 48 ? result : 0);
            finish();
        }
        begin("delete");
        status_of(delete_key(named, 0));
        finish();
        named = NULL;
    }
    ExitProcess(42);
}
