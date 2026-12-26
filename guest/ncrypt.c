/*
 * ncrypt の提供者: NCryptOpenStorageProvider・NCryptFreeObject・NCryptIsKeyHandle・NCryptIsAlgSupported・
 * NCryptEnumAlgorithms・NCryptFreeBuffer。
 *
 * 各行の終わりに `=SECURITY_STATUS` と、変わったときの最後のエラー (`!値`) を書く。
 */
#include "row.h"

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
typedef SECURITY_STATUS(WINAPI *Supported)(void *provider, const WORD *algorithm, DWORD flags);
typedef struct {
    const WORD *name;
    DWORD class, operations, flags;
} Algorithm;
typedef SECURITY_STATUS(WINAPI *Algorithms)(void *provider, DWORD operations, DWORD *count, Algorithm **list, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Release)(void *buffer);

static Open open_provider;
static Free free_object;
static IsKey is_key;
static Supported supported;
static Algorithms algorithms;
static Release release;

#define W(name, ...) static const WORD name[] = {__VA_ARGS__, 0}
W(SOFTWARE, 'M', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', ' ', 'S', 'o', 'f', 't', 'w', 'a', 'r', 'e', ' ', 'K', 'e', 'y', ' ', 'S', 't', 'o', 'r', 'a', 'g', 'e', ' ', 'P', 'r', 'o', 'v', 'i', 'd', 'e', 'r');
W(LOWER, 'm', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', ' ', 's', 'o', 'f', 't', 'w', 'a', 'r', 'e', ' ', 'k', 'e', 'y', ' ', 's', 't', 'o', 'r', 'a', 'g', 'e', ' ', 'p', 'r', 'o', 'v', 'i', 'd', 'e', 'r');
W(UNKNOWN, 'n', 'o', 'n', 'e');
W(EMPTY, 0);

static void answer(SECURITY_STATUS status) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)status);
    add_error(error);
}

static void wide(const WORD *text) {
    for (; *text != 0; text++) {
        add((char)*text);
    }
}

static void *opened(const char *label, const WORD *name, DWORD flags) {
    void *provider = (void *)0x7777;
    add_text(label);
    SetLastError(MARK);
    answer(open_provider(&provider, name, flags));
    add(' ');
    add(provider == NULL ? '0' : provider == (void *)0x7777 ? 'u' : 'h');
    finish();
    return provider == (void *)0x7777 ? NULL : provider;
}

static void freed(const char *label, void *object) {
    add_text(label);
    SetLastError(MARK);
    answer(free_object(object));
    finish();
}

static void asked(const char *label, void *provider, const char *name, DWORD flags) {
    static WORD text[32];
    DWORD at = 0;
    for (; name != NULL && name[at] != 0; at++) {
        text[at] = (WORD)name[at];
    }
    text[at] = 0;
    add_text(label);
    add_text(name == NULL ? "(null)" : name);
    SetLastError(MARK);
    answer(supported(provider, name == NULL ? NULL : text, flags));
    finish();
}

static void listed(const char *label, void *provider, DWORD operations, DWORD flags) {
    DWORD count = 0x5555;
    Algorithm *list = (Algorithm *)0x7777;
    add_text(label);
    add_number(operations);
    SetLastError(MARK);
    answer(algorithms(provider, operations, &count, &list, flags));
    add(' ');
    add_number(count);
    add(' ');
    add(list == NULL ? '0' : list == (Algorithm *)0x7777 ? 'u' : 'h');
    finish();
    if (list == NULL || list == (Algorithm *)0x7777 || count == 0x5555) {
        return;
    }
    for (DWORD at = 0; at < count; at++) {
        add_text("  ");
        wide(list[at].name);
        add(' ');
        add_number(list[at].class);
        add(' ');
        add_number(list[at].operations);
        add(' ');
        add_number(list[at].flags);
        finish();
    }
    release(list);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HMODULE ncrypt = LoadLibraryA("ncrypt.dll");
    open_provider = (Open)GetProcAddress(ncrypt, "NCryptOpenStorageProvider");
    free_object = (Free)GetProcAddress(ncrypt, "NCryptFreeObject");
    is_key = (IsKey)GetProcAddress(ncrypt, "NCryptIsKeyHandle");
    supported = (Supported)GetProcAddress(ncrypt, "NCryptIsAlgSupported");
    algorithms = (Algorithms)GetProcAddress(ncrypt, "NCryptEnumAlgorithms");
    release = (Release)GetProcAddress(ncrypt, "NCryptFreeBuffer");

    add_text("== open");
    finish();
    add_text("no out");
    SetLastError(MARK);
    answer(open_provider(NULL, NULL, 0));
    finish();
    void *provider = opened("default", NULL, 0);
    opened("software", SOFTWARE, 0);
    opened("lower case", LOWER, 0);
    opened("unknown", UNKNOWN, 0);
    opened("empty", EMPTY, 0);
    opened("silent", NULL, 0x40);
    opened("flags 1", NULL, 1);
    opened("flags high", NULL, 0x80000000);
    opened("unknown flags", UNKNOWN, 1);

    add_text("== key handle");
    finish();
    add_text("provider is key ");
    add_number((DWORD)is_key(provider));
    finish();
    add_text("null is key ");
    add_number((DWORD)is_key(NULL));
    finish();

    add_text("== supported");
    finish();
    asked("null provider ", NULL, "RSA", 0);
    asked("", provider, NULL, 0);
    static const char *const names[] = {"RSA", "rsa", "DH", "DSA", "ECDSA_P256", "ECDSA_P384", "ECDSA_P521", "ECDH_P256", "ECDH_P384", "ECDH_P521", "ECDSA", "ECDH", "AES", "3DES", "DES", "3DES_112", "RC2", "SHA1", "SHA256", "RSA_SIGN", "XYZ", "", "DESX", "des", "SP800_108_CTR_HMAC", "SP800_56A_CONCAT", "PBKDF2", "CAPI_KDF", "HKDF", "ML-DSA", "Composite-ML-DSA", "ML-KEM", "Composite-ML-KEM", "RNG", "SHA384", "MD5", "CHACHA20_POLY1305"};
    for (DWORD at = 0; at < sizeof(names) / sizeof(names[0]); at++) {
        asked("", provider, names[at], 0);
    }
    asked("silent ", provider, "RSA", 0x40);
    asked("flags 1 ", provider, "RSA", 1);
    asked("flags 1 unknown ", provider, "XYZ", 1);

    asked("flags 1 null ", provider, NULL, 1);
    asked("null provider flags 1 ", NULL, "RSA", 1);

    add_text("== algorithms");
    finish();
    listed("operations ", provider, 0, 0);
    static const DWORD operations[] = {1, 2, 3, 4, 8, 0x10, 0x20, 0x14, 0x40, 0x41, 0x60, 0x80, 0x100, 0x84, 0x80000000};
    for (DWORD at = 0; at < sizeof(operations) / sizeof(operations[0]); at++) {
        listed("operations ", provider, operations[at], 0);
    }
    listed("silent ", provider, 4, 0x40);
    listed("flags 1 ", provider, 4, 1);
    listed("flags 1 hash ", provider, 2, 1);
    listed("null provider ", NULL, 0, 0);
    DWORD count = 0x5555;
    Algorithm *list = (Algorithm *)0x7777;
    add_text("no count");
    SetLastError(MARK);
    answer(algorithms(provider, 0, NULL, &list, 0));
    finish();
    add_text("no list");
    SetLastError(MARK);
    answer(algorithms(provider, 0, &count, NULL, 0));
    add(' ');
    add_number(count);
    finish();

    add_text("== free");
    finish();
    add_text("free buffer null");
    SetLastError(MARK);
    answer(release(NULL));
    finish();
    freed("free null", NULL);
    freed("free provider", provider);
    add_text("freed is key ");
    add_number((DWORD)is_key(provider));
    finish();
    ExitProcess(42);
}
