/*
 * ncrypt のプロパティ: NCryptGetProperty・NCryptSetProperty・NCryptEnumStorageProviders。
 *
 * 各行の終わりに `=SECURITY_STATUS` と、変わったときの最後のエラー (`!値`)、取り出した大きさ、バイトを書く。鍵の中身や時刻の
 * ように毎回違うものは大きさだけを書く。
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
typedef SECURITY_STATUS(WINAPI *Create)(void *provider, void **key, const WORD *algorithm, const WORD *name, DWORD spec, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Finalize)(void *key, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Export)(void *key, void *wrap, const WORD *type, void *parameters, unsigned char *out, DWORD length, DWORD *result, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Get)(void *object, const WORD *property, unsigned char *out, DWORD length, DWORD *result, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Set)(void *object, const WORD *property, const unsigned char *in, DWORD length, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Enumerate)(DWORD *count, void **list, DWORD flags);
typedef SECURITY_STATUS(WINAPI *FreeBuffer)(void *buffer);
typedef SECURITY_STATUS(WINAPI *Sign)(void *key, void *padding, const unsigned char *hash, DWORD hash_length, unsigned char *signature, DWORD length, DWORD *result, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Import)(void *provider, void *wrap, const WORD *type, void *parameters, void **key, const unsigned char *blob, DWORD length, DWORD flags);

static Open open_provider;
static Create create_key;
static Finalize finalize_key;
static Export export_key;
static Get get;
static Set set;
static Enumerate enumerate;
static FreeBuffer free_buffer;
static Sign sign_hash;
typedef SECURITY_STATUS(WINAPI *Verify)(void *key, void *padding, const unsigned char *hash, DWORD hash_length, const unsigned char *signature, DWORD length, DWORD flags);
static Verify verify;
static Import import_key;

#define W(name, ...) static const WORD name[] = {__VA_ARGS__, 0}
W(RSA, 'R', 'S', 'A');
W(P256, 'E', 'C', 'D', 'S', 'A', '_', 'P', '2', '5', '6');
W(P384, 'E', 'C', 'D', 'S', 'A', '_', 'P', '3', '8', '4');
W(P521, 'E', 'C', 'D', 'S', 'A', '_', 'P', '5', '2', '1');
W(RSAPRIVATE, 'R', 'S', 'A', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');
W(RSAPUBLIC, 'R', 'S', 'A', 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(ECCPUBLIC, 'E', 'C', 'C', 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(ECCPRIVATE, 'E', 'C', 'C', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');
W(RSAFULL, 'R', 'S', 'A', 'F', 'U', 'L', 'L', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');
W(LENGTH_P, 'L', 'e', 'n', 'g', 't', 'h');
W(LENGTHS, 'L', 'e', 'n', 'g', 't', 'h', 's');
W(ALGORITHM, 'A', 'l', 'g', 'o', 'r', 'i', 't', 'h', 'm', ' ', 'N', 'a', 'm', 'e');
W(GROUP, 'A', 'l', 'g', 'o', 'r', 'i', 't', 'h', 'm', ' ', 'G', 'r', 'o', 'u', 'p');
W(USAGE, 'K', 'e', 'y', ' ', 'U', 's', 'a', 'g', 'e');
W(POLICY, 'E', 'x', 'p', 'o', 'r', 't', ' ', 'P', 'o', 'l', 'i', 'c', 'y');
W(NAME_P, 'N', 'a', 'm', 'e');
W(UNIQUE, 'U', 'n', 'i', 'q', 'u', 'e', ' ', 'N', 'a', 'm', 'e');
W(BLOCK, 'B', 'l', 'o', 'c', 'k', ' ', 'L', 'e', 'n', 'g', 't', 'h');
W(SIGNATURE, 'S', 'i', 'g', 'n', 'a', 't', 'u', 'r', 'e', 'L', 'e', 'n', 'g', 't', 'h');
W(PROVIDER, 'P', 'r', 'o', 'v', 'i', 'd', 'e', 'r', ' ', 'H', 'a', 'n', 'd', 'l', 'e');
W(IMPL, 'I', 'm', 'p', 'l', ' ', 'T', 'y', 'p', 'e');
W(VERSION, 'V', 'e', 'r', 's', 'i', 'o', 'n');
W(TYPE, 'K', 'e', 'y', ' ', 'T', 'y', 'p', 'e');
W(HWND_P, 'H', 'W', 'N', 'D', ' ', 'H', 'a', 'n', 'd', 'l', 'e');
W(UI, 'U', 'I', ' ', 'P', 'o', 'l', 'i', 'c', 'y');
W(MODIFIED, 'M', 'o', 'd', 'i', 'f', 'i', 'e', 'd');
W(SECURITY, 'S', 'e', 'c', 'u', 'r', 'i', 't', 'y', ' ', 'D', 'e', 's', 'c', 'r');
W(MAXNAME, 'M', 'a', 'x', ' ', 'N', 'a', 'm', 'e', ' ', 'L', 'e', 'n', 'g', 't', 'h');
W(PADDING, 'P', 'a', 'd', 'd', 'i', 'n', 'g', ' ', 'S', 'c', 'h', 'e', 'm', 'e', 's');
W(CONTEXT, 'U', 's', 'e', ' ', 'C', 'o', 'n', 't', 'e', 'x', 't');
W(NONSENSE, 'N', 'o', 'p', 'e');
W(LOWER, 'l', 'e', 'n', 'g', 't', 'h');

static unsigned char bytes[4096];
static void *provider;

static void answer(SECURITY_STATUS status) {
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)status);
    add_error(error);
}

/* `shown` が真なら中身も書く。 */
static void got(const char *label, void *object, const WORD *property, DWORD length, int no_out, DWORD flags, int shown) {
    DWORD result = 0x5555;
    for (DWORD at = 0; at < sizeof(bytes); at++) {
        bytes[at] = 0x5A;
    }
    add_text(label);
    SetLastError(MARK);
    SECURITY_STATUS status = get(object, property, no_out ? NULL : bytes, length, &result, flags);
    answer(status);
    add(' ');
    add_number(result);
    DWORD written = 0;
    for (DWORD at = 0; at < sizeof(bytes); at++) {
        written = bytes[at] != 0x5A ? at + 1 : written;
    }
    add(' ');
    if (written == 0) {
        add_text("untouched");
    } else if (!shown) {
        add_text("written");
    } else if (property == PROVIDER) {
        add_text(*(void **)bytes == provider ? "provider" : "other");
    } else {
        for (DWORD at = 0; at < result && at < 100; at++) {
            add_hex(bytes[at], 2);
        }
    }
    finish();
}

static void full(const char *label, void *object, const WORD *property, int shown) {
    got(label, object, property, sizeof(bytes), 0, 0, shown);
}

static void put_value(const char *label, void *object, const WORD *property, const void *value, DWORD length, DWORD flags) {
    add_text(label);
    SetLastError(MARK);
    answer(set(object, property, value, length, flags));
    finish();
}

static void put_word(const char *label, void *object, const WORD *property, DWORD value) {
    put_value(label, object, property, &value, 4, 0);
}

static void *created(const WORD *algorithm) {
    void *key = NULL;
    create_key(provider, &key, algorithm, NULL, 0, 0);
    return key;
}

static void finalized(const char *label, void *key) {
    add_text(label);
    SetLastError(MARK);
    answer(finalize_key(key, 0));
    finish();
}

static void exported(const char *label, void *key, const WORD *type) {
    DWORD result = 0x5555;
    add_text(label);
    SetLastError(MARK);
    answer(export_key(key, NULL, type, NULL, bytes, sizeof(bytes), &result, 0));
    add(' ');
    add_number(result);
    finish();
}

static void section(const char *title) {
    add_text(title);
    finish();
}

static unsigned char blob[2048];

static void signed_by(const char *label, void *key, void *padding, DWORD flags) {
    static const unsigned char hash[32] = {1};
    DWORD result = 0x5555;
    add_text(label);
    SetLastError(MARK);
    answer(sign_hash(key, padding, hash, sizeof(hash), bytes, sizeof(bytes), &result, flags));
    add(' ');
    add_number(result);
    finish();
}

static const WORD *const ALL[] = {LENGTH_P, LENGTHS, ALGORITHM, GROUP, USAGE, POLICY, NAME_P, UNIQUE, BLOCK, SIGNATURE, PROVIDER, IMPL, VERSION, TYPE, HWND_P, UI, MODIFIED, SECURITY, MAXNAME, PADDING, CONTEXT, NONSENSE, LOWER};
static const char *const LABELS[] = {"length", "lengths", "algorithm", "group", "usage", "policy", "name", "unique", "block", "signature", "provider", "impl", "version", "type", "hwnd", "ui", "modified", "security", "max name", "padding", "context", "nonsense", "lower length"};

static void everything(void *object) {
    for (int i = 0; i < (int)(sizeof(ALL) / sizeof(ALL[0])); i++) {
        full(LABELS[i], object, ALL[i], ALL[i] != MODIFIED && ALL[i] != SECURITY && ALL[i] != UNIQUE);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HMODULE ncrypt = LoadLibraryA("ncrypt.dll");
    open_provider = (Open)GetProcAddress(ncrypt, "NCryptOpenStorageProvider");
    create_key = (Create)GetProcAddress(ncrypt, "NCryptCreatePersistedKey");
    finalize_key = (Finalize)GetProcAddress(ncrypt, "NCryptFinalizeKey");
    export_key = (Export)GetProcAddress(ncrypt, "NCryptExportKey");
    get = (Get)GetProcAddress(ncrypt, "NCryptGetProperty");
    set = (Set)GetProcAddress(ncrypt, "NCryptSetProperty");
    enumerate = (Enumerate)GetProcAddress(ncrypt, "NCryptEnumStorageProviders");
    free_buffer = (FreeBuffer)GetProcAddress(ncrypt, "NCryptFreeBuffer");
    sign_hash = (Sign)GetProcAddress(ncrypt, "NCryptSignHash");
    verify = (Verify)GetProcAddress(ncrypt, "NCryptVerifySignature");
    import_key = (Import)GetProcAddress(ncrypt, "NCryptImportKey");

    open_provider(&provider, NULL, 0);

    section("== providers");
    DWORD count = 0x5555;
    void *list = NULL;
    add_text("enum");
    SetLastError(MARK);
    answer(enumerate(&count, &list, 0));
    add(' ');
    add_number(count);
    finish();
    for (DWORD i = 0; list != NULL && i < count; i++) {
        const WORD *const *entry_ = (const WORD *const *)list + 2 * i;
        for (int field = 0; field < 2; field++) {
            add('[');
            if (entry_[field] == NULL) {
                add_text("null");
            }
            for (const WORD *unit = entry_[field]; unit != NULL && *unit != 0; unit++) {
                add((char)*unit);
            }
            add(']');
        }
        finish();
    }
    add_text("enum flags 1");
    SetLastError(MARK);
    void *other = (void *)0x7777;
    DWORD number = 0x5555;
    answer(enumerate(&number, &other, 1));
    add(' ');
    add_number(number);
    add_text(other == (void *)0x7777 ? " untouched" : other == NULL ? " null" : " list");
    finish();
    add_text("enum silent");
    SetLastError(MARK);
    answer(enumerate(&count, &other, 0x40));
    finish();
    add_text("enum no count");
    SetLastError(MARK);
    answer(enumerate(NULL, &other, 0));
    finish();
    add_text("enum no list");
    SetLastError(MARK);
    answer(enumerate(&count, NULL, 0));
    finish();

    section("== provider");
    everything(provider);

    section("== rsa unfinished");
    void *rsa = created(RSA);
    everything(rsa);
    finalized("finalize", rsa);
    section("== rsa");
    everything(rsa);

    section("== p256");
    void *curve = created(P256);
    everything(curve);
    finalized("finalize", curve);
    everything(curve);

    section("== p521");
    void *large = created(P521);
    finalized("finalize", large);
    full("length", large, LENGTH_P, 1);
    full("signature", large, SIGNATURE, 1);
    full("block", large, BLOCK, 1);

    section("== get arguments");
    got("null object", NULL, LENGTH_P, sizeof(bytes), 0, 0, 1);
    got("null property", rsa, NULL, sizeof(bytes), 0, 0, 1);
    got("size", rsa, LENGTH_P, 0, 1, 0, 1);
    got("size with length", rsa, LENGTH_P, 4, 1, 0, 1);
    got("small", rsa, LENGTH_P, 3, 0, 0, 1);
    got("zero", rsa, LENGTH_P, 0, 0, 0, 1);
    got("flags 1", rsa, LENGTH_P, sizeof(bytes), 0, 1, 1);
    got("silent", rsa, LENGTH_P, sizeof(bytes), 0, 0x40, 1);
    got("persist", rsa, LENGTH_P, sizeof(bytes), 0, 0x80000000u, 1);
    got("persist only", rsa, LENGTH_P, sizeof(bytes), 0, 0x40000000u, 1);
    add_text("no result");
    SetLastError(MARK);
    answer(get(rsa, LENGTH_P, bytes, sizeof(bytes), NULL, 0));
    finish();

    section("== set length");
    void *key = created(RSA);
    put_word("2048", key, LENGTH_P, 2048);
    full("length", key, LENGTH_P, 1);
    finalized("finalize", key);
    full("signature", key, SIGNATURE, 1);
    exported("public", key, RSAPUBLIC);
    put_word("after finalize", key, LENGTH_P, 1024);
    full("length", key, LENGTH_P, 1);
    static const DWORD sizes[] = {0, 1, 384, 511, 512, 520, 576, 1000, 1023, 1025, 1088, 16384, 16448, 32768};
    for (int i = 0; i < (int)(sizeof(sizes) / sizeof(sizes[0])); i++) {
        void *sized = created(RSA);
        add_text("bits ");
        add_number(sizes[i]);
        put_word("", sized, LENGTH_P, sizes[i]);
        full("length", sized, LENGTH_P, 1);
    }
    void *arguments = created(RSA);
    put_value("short", arguments, LENGTH_P, &count, 2, 0);
    put_value("long", arguments, LENGTH_P, bytes, 8, 0);
    put_value("no value", arguments, LENGTH_P, NULL, 4, 0);
    put_value("zero length", arguments, LENGTH_P, &count, 0, 0);
    DWORD bits = 2048;
    put_value("flags 1", arguments, LENGTH_P, &bits, 4, 1);
    put_value("silent", arguments, LENGTH_P, &bits, 4, 0x40);
    put_value("persist", arguments, LENGTH_P, &bits, 4, 0x80000000u);
    put_word("null object", NULL, LENGTH_P, 2048);
    put_word("null property", arguments, NULL, 2048);
    put_word("nonsense", arguments, NONSENSE, 2048);
    put_word("lower", arguments, LOWER, 2048);
    put_word("ecdsa length", created(P256), LENGTH_P, 256);
    put_word("ecdsa other length", created(P256), LENGTH_P, 384);

    section("== set read only");
    for (int i = 0; i < (int)(sizeof(ALL) / sizeof(ALL[0])); i++) {
        void *target = created(RSA);
        add_text(LABELS[i]);
        put_word("", target, ALL[i], 1);
    }
    put_word("provider length", provider, LENGTH_P, 2048);
    put_word("provider nonsense", provider, NONSENSE, 1);

    section("== export policy");
    static const DWORD policies[] = {0, 1, 2, 3, 4, 8, 0xF, 0x10};
    for (int i = 0; i < (int)(sizeof(policies) / sizeof(policies[0])); i++) {
        add_text("policy ");
        add_number(policies[i]);
        finish();
        void *allowed = created(RSA);
        put_word("set", allowed, POLICY, policies[i]);
        full("get", allowed, POLICY, 1);
        finalized("finalize", allowed);
        exported("private", allowed, RSAPRIVATE);
        exported("full", allowed, RSAFULL);
        exported("public", allowed, RSAPUBLIC);
        put_word("set after", allowed, POLICY, 3);
        full("get", allowed, POLICY, 1);
    }
    void *ec = created(P256);
    put_word("ecdsa set", ec, POLICY, 2);
    finalized("finalize", ec);
    exported("private", ec, ECCPRIVATE);

    section("== key usage");
    static const DWORD usages[] = {0, 1, 2, 4, 6, 8, 0xFFFFFF, 0x1000000};
    for (int i = 0; i < (int)(sizeof(usages) / sizeof(usages[0])); i++) {
        add_text("usage ");
        add_number(usages[i]);
        finish();
        void *used = created(RSA);
        put_word("set", used, USAGE, usages[i]);
        full("get", used, USAGE, 1);
        finalized("finalize", used);
        put_word("set after", used, USAGE, 2);
    }
    section("== more policy");
    static const DWORD more_policies[] = {5, 6, 7, 9, 0x11, 0x20, 0x100, 0x80000000u, 0xFFFFFFFFu};
    for (int i = 0; i < (int)(sizeof(more_policies) / sizeof(more_policies[0])); i++) {
        add_text("policy ");
        add_number(more_policies[i]);
        finish();
        void *allowed = created(RSA);
        put_word("set", allowed, POLICY, more_policies[i]);
        full("get", allowed, POLICY, 1);
        finalized("finalize", allowed);
        exported("private", allowed, RSAPRIVATE);
    }

    section("== property arguments");
    void *args = created(RSA);
    static const WORD *const WRITABLE[] = {USAGE, POLICY, HWND_P, CONTEXT};
    for (int i = 0; i < 4; i++) {
        add_number((DWORD)i);
        finish();
        put_value("short", args, WRITABLE[i], bytes, 2, 0);
        put_value("long", args, WRITABLE[i], bytes, 8, 0);
        put_value("no value", args, WRITABLE[i], NULL, 4, 0);
        put_value("zero", args, WRITABLE[i], bytes, 0, 0);
    }
    got("name small", args, ALGORITHM, 3, 0, 0, 1);
    got("name size", args, ALGORITHM, 0, 1, 0, 1);
    got("lengths small", args, LENGTHS, 15, 0, 0, 1);
    got("provider small", args, PROVIDER, 2, 0, 0, 1);
    got("provider name small", provider, NAME_P, 10, 0, 0, 1);
    put_word("rsa 2048", args, LENGTH_P, 2048);
    full("length", args, LENGTH_P, 1);
    full("signature", args, SIGNATURE, 1);
    full("block", args, BLOCK, 1);
    void *curve_args = created(P256);
    put_word("ecdsa 384", curve_args, LENGTH_P, 384);
    full("length", curve_args, LENGTH_P, 1);
    full("signature", curve_args, SIGNATURE, 1);
    finalized("finalize", curve_args);
    full("length", curve_args, LENGTH_P, 1);
    put_word("ecdsa finished 256", curve_args, LENGTH_P, 256);
    put_word("ecdsa finished 999", curve_args, LENGTH_P, 999);
    full("length", curve_args, LENGTH_P, 1);

    section("== more values");
    static const DWORD usage_values[] = {0x80000000u, 0xFFFFFFFFu, 0xFFFFFFFEu, 0x7FFFFFFFu, 0x80000002u, 0x01000001u, 0x7F000000u, 0xFF000000u, 0x00FFFFFEu, 0x02000000u, 0x01000002u, 0xFFFFu, 0x10u};
    for (int i = 0; i < 13; i++) {
        put_word("usage", args, USAGE, usage_values[i]);
        full("usage", args, USAGE, 1);
    }
    static const DWORD policy_values[] = {0x1F, 0x12, 0x21};
    for (int i = 0; i < 3; i++) {
        put_word("policy", args, POLICY, policy_values[i]);
        full("policy", args, POLICY, 1);
    }
    put_word("520", args, LENGTH_P, 520);
    full("length", args, LENGTH_P, 1);
    full("signature", args, SIGNATURE, 1);
    full("block", args, BLOCK, 1);
    full("lengths", args, LENGTHS, 1);
    finalized("finalize", args);
    full("signature", args, SIGNATURE, 1);
    put_word("finished 999", args, LENGTH_P, 999);
    full("length", args, LENGTH_P, 1);
    full("signature", args, SIGNATURE, 1);
    full("block", args, BLOCK, 1);

    section("== imported rsa");
    DWORD rsa_length = 0;
    export_key(args, NULL, RSAPUBLIC, NULL, blob, sizeof(blob), &rsa_length, 0);
    void *rsa_copy = NULL;
    import_key(provider, NULL, RSAPUBLIC, NULL, &rsa_copy, blob, rsa_length, 0);
    full("length", rsa_copy, LENGTH_P, 1);
    full("signature", rsa_copy, SIGNATURE, 1);
    full("block", rsa_copy, BLOCK, 1);
    full("lengths", rsa_copy, LENGTHS, 1);
    put_word("set length", rsa_copy, LENGTH_P, 520);
    full("block", rsa_copy, BLOCK, 1);

    section("== bits");
    void *bits_key = created(RSA);
    for (int bit = 0; bit < 32; bit++) {
        add_number((DWORD)bit);
        put_word(" usage", bits_key, USAGE, 1u << bit);
        add_number((DWORD)bit);
        put_word(" policy", bits_key, POLICY, 1u << bit);
    }
    put_word("usage 1f", bits_key, USAGE, 0x1F);
    put_word("usage 3f", bits_key, USAGE, 0x3F);
    put_word("usage 80000020", bits_key, USAGE, 0x80000020u);

    section("== combos");
    for (DWORD value = 0; value < 0x80; value++) {
        add(set(bits_key, USAGE, (const unsigned char *)&value, 4, 0) == 0 ? '1' : '0');
    }
    finish();
    static const DWORD combos[] = {0x300, 0x700, 0xF00, 0x1F00, 0x3F00, 0x30000, 0x70000, 0xF0000, 0x1F0000, 0x7F0000, 0xFF0000, 0x300000, 0xF00000, 0x10007, 0x1000F, 0x10001F, 0xFFFFF0, 0x7FFFFF, 0xFFFFFE, 0x1000006, 0x100001F, 0x1FFFFFF, 0x81000000u, 0xC0000003u};
    for (int i = 0; i < 24; i++) {
        add_number(combos[i]);
        put_word(" usage", bits_key, USAGE, combos[i]);
    }

    for (int bit = 0; bit < 32; bit++) {
        DWORD value = 0x10u | (1u << bit);
        add(set(bits_key, USAGE, (const unsigned char *)&value, 4, 0) == 0 ? '1' : '0');
    }
    finish();

    put_word("attestation with all partners", bits_key, USAGE, 0x400B0u);
    put_word("attestation with signing", bits_key, USAGE, 0x400B2u);
    put_word("all usages", bits_key, USAGE, 0xFFFFFFu);
    full("usage", bits_key, USAGE, 1);

    section("== stored values");
    void *kept = created(RSA);
    put_word("hwnd", kept, HWND_P, 0x1234);
    full("hwnd", kept, HWND_P, 1);
    put_value("context", kept, CONTEXT, L"abc", 8, 0);
    full("context", kept, CONTEXT, 1);
    finalized("finalize", kept);
    full("hwnd", kept, HWND_P, 1);
    full("context", kept, CONTEXT, 1);
    put_value("hwnd nothing", kept, HWND_P, bytes, 0, 0);
    full("hwnd", kept, HWND_P, 1);
    put_value("context nothing", kept, CONTEXT, bytes, 0, 0);
    full("context", kept, CONTEXT, 1);
    static const WORD *const CURVES[] = {P256, P384, P521};
    for (int i = 0; i < 3; i++) {
        void *each = created(CURVES[i]);
        full("length", each, LENGTH_P, 1);
        full("lengths", each, LENGTHS, 1);
        full("algorithm", each, ALGORITHM, 1);
        full("group", each, GROUP, 1);
        full("signature", each, SIGNATURE, 1);
    }

    section("== usage and others");
    static const WORD *sha2 = (const WORD *)L"SHA256";
    static const unsigned char hash2[32] = {1};
    void *limited = created(RSA);
    finalized("finalize", limited);
    DWORD signed_length = 0;
    sign_hash(limited, &sha2, hash2, 32, blob, sizeof(blob), &signed_length, 2);
    put_word("usage 1", limited, USAGE, 1);
    add_text("verify");
    SetLastError(MARK);
    answer(verify(limited, &sha2, hash2, 32, blob, signed_length, 2));
    finish();
    exported("public", limited, RSAPUBLIC);
    signed_by("sign size only", limited, &sha2, 2);
    signed_by("sign bad flags", limited, &sha2, 1);
    add_text("sign no out");
    DWORD result = 0x5555;
    SetLastError(MARK);
    answer(sign_hash(limited, &sha2, hash2, 32, NULL, 0, &result, 2));
    add(' ');
    add_number(result);
    finish();
    void *ec_limited = created(P256);
    put_word("usage 1", ec_limited, USAGE, 1);
    finalized("finalize", ec_limited);
    signed_by("sign", ec_limited, NULL, 0);
    void *ec_source = created(P256);
    put_word("policy 2", ec_source, POLICY, 2);
    finalized("finalize", ec_source);
    DWORD private_length = 0;
    export_key(ec_source, NULL, ECCPRIVATE, NULL, blob, sizeof(blob), &private_length, 0);
    void *ec_copy = NULL;
    add_text("import private");
    SetLastError(MARK);
    answer(import_key(provider, NULL, ECCPRIVATE, NULL, &ec_copy, blob, private_length, 0));
    finish();
    full("policy", ec_copy, POLICY, 1);
    full("usage", ec_copy, USAGE, 1);
    exported("private", ec_copy, ECCPRIVATE);
    put_word("policy 2", ec_copy, POLICY, 2);
    exported("private", ec_copy, ECCPRIVATE);
    put_word("usage 1", ec_copy, USAGE, 1);
    signed_by("sign", ec_copy, NULL, 0);

    section("== usage and signing");
    static const WORD *sha = (const WORD *)L"SHA256";
    const WORD **pkcs1 = &sha;
    static const DWORD signing[] = {0, 1, 2, 4, 3, 5};
    for (int i = 0; i < (int)(sizeof(signing) / sizeof(signing[0])); i++) {
        add_text("usage ");
        add_number(signing[i]);
        finish();
        void *used = created(RSA);
        put_word("set", used, USAGE, signing[i]);
        finalized("finalize", used);
        signed_by("sign", used, pkcs1, 2);
        put_word("set after", used, USAGE, 2);
        full("get", used, USAGE, 1);
        signed_by("sign", used, pkcs1, 2);
        put_word("set after 1", used, USAGE, 1);
        signed_by("sign", used, pkcs1, 2);
    }

    section("== policy after finalize");
    void *late = created(RSA);
    finalized("finalize", late);
    exported("private", late, RSAPRIVATE);
    put_word("set 2", late, POLICY, 2);
    full("get", late, POLICY, 1);
    exported("private", late, RSAPRIVATE);
    put_word("set 0", late, POLICY, 0);
    exported("private", late, RSAPRIVATE);
    put_word("set length", late, LENGTH_P, 2048);
    put_word("set nonsense", late, NONSENSE, 1);
    put_value("set short", late, POLICY, bytes, 2, 0);

    section("== refused length");
    static const DWORD refused_sizes[] = {0, 520, 1000, 32768};
    for (int i = 0; i < (int)(sizeof(refused_sizes) / sizeof(refused_sizes[0])); i++) {
        void *sized = created(RSA);
        add_text("bits ");
        add_number(refused_sizes[i]);
        finish();
        put_word("set", sized, LENGTH_P, refused_sizes[i]);
        finalized("finalize", sized);
        full("length", sized, LENGTH_P, 1);
        exported("public", sized, RSAPUBLIC);
    }
    void *twice = created(RSA);
    put_word("2048", twice, LENGTH_P, 2048);
    put_word("520", twice, LENGTH_P, 520);
    full("length", twice, LENGTH_P, 1);
    finalized("finalize", twice);
    full("length", twice, LENGTH_P, 1);
    exported("public", twice, RSAPUBLIC);

    section("== imported");
    DWORD got_length = 0;
    void *source = created(P256);
    finalized("finalize", source);
    export_key(source, NULL, ECCPUBLIC, NULL, blob, sizeof(blob), &got_length, 0);
    void *copy = NULL;
    add_text("import");
    SetLastError(MARK);
    answer(import_key(provider, NULL, ECCPUBLIC, NULL, &copy, blob, got_length, 0));
    finish();
    everything(copy);
    put_word("policy", copy, POLICY, 3);
    put_word("usage", copy, USAGE, 3);
    put_word("length", copy, LENGTH_P, 256);
    ExitProcess(42);
}
