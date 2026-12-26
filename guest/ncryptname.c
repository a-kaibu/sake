/*
 * ncrypt の名前の付いた鍵: NCryptCreatePersistedKey (名前あり)・NCryptFinalizeKey・NCryptOpenKey・NCryptDeleteKey・
 * NCryptEnumKeys・NCryptFreeBuffer。
 *
 * 各行の終わりに `=SECURITY_STATUS` と、変わったときの最後のエラー (`!値`) を書く。生成した鍵の中身は毎回違うので、
 * 同じかどうかと大きさだけを書く。名前は他の鍵と重ならない "sakeprobe-" で始め、初めに消しておく。
 */
#include "row.h"

typedef long SECURITY_STATUS;
typedef unsigned short WORD;
typedef void *HMODULE;

IMPORT HMODULE WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(HMODULE module, const char *name);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT DWORD WINAPI GetLastError(void);

typedef struct {
    WORD *name;
    WORD *algorithm;
    DWORD spec;
    DWORD flags;
} KeyName;

typedef SECURITY_STATUS(WINAPI *Open)(void **provider, const WORD *name, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Free)(void *object);
typedef SECURITY_STATUS(WINAPI *Create)(void *provider, void **key, const WORD *algorithm, const WORD *name, DWORD spec, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Finalize)(void *key, DWORD flags);
typedef SECURITY_STATUS(WINAPI *OpenKey)(void *provider, void **key, const WORD *name, DWORD spec, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Delete)(void *key, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Enum)(void *provider, const WORD *scope, KeyName **name, void **state, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Export)(void *key, void *wrap, const WORD *type, void *parameters, unsigned char *out, DWORD length, DWORD *result, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Get)(void *object, const WORD *property, unsigned char *out, DWORD length, DWORD *result, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Set)(void *object, const WORD *property, const unsigned char *value, DWORD length, DWORD flags);
typedef SECURITY_STATUS(WINAPI *Release)(void *buffer);
typedef int(WINAPI *IsKey)(void *key);

static Open open_provider;
static Free free_object;
static IsKey is_key;
static Create create_key;
static Finalize finalize_key;
static OpenKey open_key;
static Delete delete_key;
static Enum enum_keys;
static Export export_key;
static Get get_property;
static Set set_property;
static Release free_buffer;

#define W(name, ...) static const WORD name[] = {__VA_ARGS__, 0}
W(RSA_NAME, 'R', 'S', 'A');
W(P256_NAME, 'E', 'C', 'D', 'S', 'A', '_', 'P', '2', '5', '6');
W(PUBLIC, 'P', 'U', 'B', 'L', 'I', 'C', 'B', 'L', 'O', 'B');
W(LENGTH_NAME, 'L', 'e', 'n', 'g', 't', 'h');
W(NAME_PROPERTY, 'N', 'a', 'm', 'e');
W(FIRST, 's', 'a', 'k', 'e', 'p', 'r', 'o', 'b', 'e', '-', 'a');
W(FIRST_UPPER, 'S', 'A', 'K', 'E', 'P', 'R', 'O', 'B', 'E', '-', 'A');
W(SECOND, 's', 'a', 'k', 'e', 'p', 'r', 'o', 'b', 'e', '-', 'b');
W(THIRD, 's', 'a', 'k', 'e', 'p', 'r', 'o', 'b', 'e', '-', 'c');
W(MISSING, 's', 'a', 'k', 'e', 'p', 'r', 'o', 'b', 'e', '-', 'z');
W(EMPTY_PREFIX, 's', 'a', 'k', 'e', 'p', 'r', 'o', 'b', 'e', '-');
W(CASED_ACCENT, 's', 'a', 'k', 'e', 'p', 'r', 'o', 'b', 'e', '-', 0xE9);
W(ACCENT_UPPER, 's', 'a', 'k', 'e', 'p', 'r', 'o', 'b', 'e', '-', 0xC9);
W(SLASH, 's', 'a', 'k', 'e', 'p', 'r', 'o', 'b', 'e', '-', 'x', '\\', 'y');
W(RSA_LOWER, 'r', 's', 'a');
W(NONSENSE, 'N', 'O', 'P', 'E');
W(POLICY, 'E', 'x', 'p', 'o', 'r', 't', ' ', 'P', 'o', 'l', 'i', 'c', 'y');
W(USAGE, 'K', 'e', 'y', ' ', 'U', 's', 'a', 'g', 'e');
W(KEY_TYPE, 'K', 'e', 'y', ' ', 'T', 'y', 'p', 'e');
W(CONTEXT, 'U', 's', 'e', ' ', 'C', 'o', 'n', 't', 'e', 'x', 't');
W(RSAPRIVATE, 'R', 'S', 'A', 'P', 'R', 'I', 'V', 'A', 'T', 'E', 'B', 'L', 'O', 'B');
static const WORD EMPTY[] = {0};
static WORD long_name[512];
static unsigned char one[1024];
static unsigned char two[1024];

static unsigned char kept[1024];
static unsigned char again[1024];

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

static void *created(const char *label, void *provider, const WORD *algorithm, const WORD *name, DWORD spec, DWORD flags) {
    void *key = (void *)0x7777;
    add_text(label);
    SetLastError(MARK);
    answer(create_key(provider, &key, algorithm, name, spec, flags));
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

static void *opened(const char *label, void *provider, const WORD *name, DWORD spec, DWORD flags) {
    void *key = (void *)0x7777;
    add_text(label);
    SetLastError(MARK);
    answer(open_key(provider, &key, name, spec, flags));
    handle(key);
    finish();
    return key == (void *)0x7777 ? NULL : key;
}

static void deleted(const char *label, void *key, DWORD flags) {
    add_text(label);
    SetLastError(MARK);
    answer(delete_key(key, flags));
    finish();
}

static void freed(const char *label, void *object) {
    add_text(label);
    SetLastError(MARK);
    answer(free_object(object));
    finish();
}

static DWORD public_of(const char *label, void *key, unsigned char *into) {
    DWORD result = 0x5555;
    add_text(label);
    SetLastError(MARK);
    answer(export_key(key, NULL, PUBLIC, NULL, into, 1024, &result, 0));
    add(' ');
    add_number(result);
    finish();
    return result;
}

static void same_public(const char *label, void *key, DWORD length) {
    DWORD got = public_of(label, key, again);
    DWORD same = got == length;
    for (DWORD at = 0; same && at < length; at++) {
        same = again[at] == kept[at];
    }
    add_text(same ? "  same" : "  other");
    finish();
}

static void named(const char *label, void *key) {
    static unsigned char value[512];
    DWORD result = 0x5555;
    add_text(label);
    SetLastError(MARK);
    SECURITY_STATUS status = get_property(key, NAME_PROPERTY, value, sizeof(value), &result, 0);
    answer(status);
    add(' ');
    add_number(result);
    if (status == 0) {
        add(' ');
        const WORD *units = (const WORD *)value;
        for (DWORD at = 0; at < result / 2 && units[at] != 0; at++) {
            add((char)units[at]);
        }
    }
    finish();
}

static void length_of(const char *label, void *key) {
    DWORD value = 0x5555, result = 0x5555;
    add_text(label);
    SetLastError(MARK);
    answer(get_property(key, LENGTH_NAME, (unsigned char *)&value, 4, &result, 0));
    add(' ');
    add_number(value);
    finish();
}

/* 一覧の中の "sakeprobe-" の名前を、名前の順に書く (一覧の順は環境の他の鍵で決まる)。 */
static void listed(const char *label, void *provider, DWORD flags) {
    static const WORD *const names[] = {FIRST, SECOND, THIRD};
    add_text(label);
    finish();
    for (DWORD which = 0; which < 3; which++) {
        void *state = NULL;
        DWORD found = 0;
        for (DWORD step = 0; step < 10000; step++) {
            KeyName *entry = NULL;
            SECURITY_STATUS status = enum_keys(provider, NULL, &entry, &state, flags);
            if (status != 0) {
                break;
            }
            DWORD same = 1, at = 0;
            for (; names[which][at] != 0; at++) {
                same &= entry->name[at] == names[which][at];
                if (!same) {
                    break;
                }
            }
            if (same && entry->name[at] == 0) {
                found++;
                add_text("  ");
                for (const WORD *unit = entry->name; *unit != 0; unit++) {
                    add((char)*unit);
                }
                add(' ');
                for (const WORD *unit = entry->algorithm; *unit != 0; unit++) {
                    add((char)*unit);
                }
                add(' ');
                add_number(entry->spec);
                add(' ');
                add_number(entry->flags);
                finish();
            }
            free_buffer(entry);
        }
        if (state != NULL) {
            free_buffer(state);
        }
        add_text("  count ");
        add_number(found);
        finish();
    }
}

/* 一覧を終わりまで読み、終わりの答えと、終わりの後の答えを書く。 */
static void list_end(const char *label, void *provider) {
    void *state = NULL;
    KeyName *entry = NULL;
    add_text(label);
    SECURITY_STATUS status = 0;
    for (DWORD step = 0; step < 10000 && status == 0; step++) {
        entry = NULL;
        SetLastError(MARK);
        status = enum_keys(provider, NULL, &entry, &state, 0);
        if (status == 0) {
            free_buffer(entry);
        }
    }
    answer(status);
    handle(entry);
    add_text(state == NULL ? " no state" : " state");
    SetLastError(MARK);
    answer(enum_keys(provider, NULL, &entry, &state, 0));
    finish();
    if (state != NULL) {
        free_buffer(state);
    }
}

static void list_refused(const char *label, void *provider, const WORD *scope, int no_name, int no_state, DWORD flags) {
    void *state = NULL;
    KeyName *entry = (KeyName *)0x7777;
    add_text(label);
    SetLastError(MARK);
    answer(enum_keys(provider, scope, no_name ? NULL : &entry, no_state ? NULL : &state, flags));
    handle(entry);
    add_text(state == NULL ? " no state" : " state");
    finish();
    if (state != NULL) {
        free_buffer(state);
    }
}

static void removed(const WORD *name, void *provider) {
    void *key = NULL;
    if (open_key(provider, &key, name, 0, 0) == 0) {
        delete_key(key, 0);
    }
}

static void number_of(const char *label, void *key, const WORD *property) {
    DWORD value = 0x5555, result = 0x5555;
    add_text(label);
    SetLastError(MARK);
    answer(get_property(key, property, (unsigned char *)&value, 4, &result, 0));
    add(' ');
    add_number(value);
    finish();
}

static void set_number(const char *label, void *key, const WORD *property, DWORD value) {
    add_text(label);
    SetLastError(MARK);
    answer(set_property(key, property, (const unsigned char *)&value, 4, 0));
    finish();
}

static void compared(const char *label, void *key, DWORD length) {
    DWORD result = 0, is_one = 1, is_two = 1;
    add_text(label);
    SetLastError(MARK);
    answer(export_key(key, NULL, PUBLIC, NULL, again, 1024, &result, 0));
    for (DWORD at = 0; at < length; at++) {
        is_one &= again[at] == one[at];
        is_two &= again[at] == two[at];
    }
    add_text(result != length ? " other length" : is_one ? " first" : is_two ? " second" : " neither");
    finish();
}

static void is_handle(const char *label, void *key) {
    add_text(label);
    add(' ');
    add_number((DWORD)is_key(key));
    finish();
}

static void private_of(const char *label, void *key) {
    DWORD result = 0x5555;
    add_text(label);
    SetLastError(MARK);
    answer(export_key(key, NULL, RSAPRIVATE, NULL, again, 1024, &result, 0));
    finish();
}

/* 同じ新しい名前のハンドル二つ、仕上げていない鍵の削除、上書き。 */
static void replaced_keys(void *provider) {
    add_text("== two handles of one new name");
    finish();
    void *a = created("a", provider, RSA_NAME, FIRST, 0, 0);
    void *b = created("b", provider, RSA_NAME, FIRST, 0, 0);
    finalized("finalize a", a, 0);
    finalized("finalize b", b, 0);
    DWORD length = public_of("public a", a, one);
    public_of("public b", b, two);
    void *c = opened("open", provider, FIRST, 0, 0);
    compared("opened is", c, length);
    deleted("delete a", a, 0);
    opened("open after", provider, FIRST, 0, 0);
    is_handle("a handle", a);
    deleted("delete b", b, 0);
    is_handle("b handle", b);
    deleted("delete c", c, 0);
    is_handle("c handle", c);
    freed("free c", c);
    freed("free b", b);

    add_text("== delete an unfinalized key");
    finish();
    a = created("a", provider, RSA_NAME, FIRST, 0, 0);
    finalized("finalize a", a, 0);
    b = created("overwrite", provider, RSA_NAME, FIRST, 0, 0x80);
    deleted("delete unfinalized", b, 0);
    is_handle("b handle", b);
    length = public_of("public a", a, one);
    c = opened("open after", provider, FIRST, 0, 0);
    compared("opened is", c, length);
    freed("free c", c);

    add_text("== overwrite");
    finish();
    b = created("overwrite", provider, P256_NAME, FIRST, 0, 0x80);
    finalized("finalize", b, 0);
    deleted("delete old handle", a, 0);
    opened("open after", provider, FIRST, 0, 0);
    deleted("delete new handle", b, 0);
    freed("free new handle", b);
}

static void kept_properties(void *provider) {
    add_text("== properties are kept");
    finish();
    void *a = created("a", provider, RSA_NAME, FIRST, 0, 0);
    set_number("policy 3", a, POLICY, 3);
    set_number("usage 1", a, USAGE, 1);
    set_number("length 800", a, LENGTH_NAME, 0x800);
    finalized("finalize", a, 0);
    freed("free", a);
    void *c = opened("open", provider, FIRST, 0, 0);
    number_of("policy", c, POLICY);
    number_of("usage", c, USAGE);
    number_of("length", c, LENGTH_NAME);
    number_of("key type", c, KEY_TYPE);
    public_of("public", c, one);
    private_of("private", c);
    set_number("set policy after", c, POLICY, 0);
    set_number("set usage after", c, USAGE, 2);
    set_number("set length after", c, LENGTH_NAME, 0x400);
    add_text("set context after");
    SetLastError(MARK);
    answer(set_property(c, CONTEXT, (const unsigned char *)FIRST, 4, 0));
    finish();
    finalized("finalize opened", c, 0);
    void *b = opened("open again", provider, FIRST, 0, 0);
    number_of("policy", b, POLICY);
    number_of("usage", b, USAGE);
    freed("free", b);
    deleted("delete flags 80", c, 0x80);
    deleted("delete flags 20", c, 0x20);
    deleted("delete", c, 0);

    a = created("plain", provider, RSA_NAME, FIRST, 0, 0);
    finalized("finalize", a, 0);
    private_of("private refused", a);
    created("exists with flags 1", provider, RSA_NAME, FIRST, 0, 1);
    created("exists with spec 3", provider, RSA_NAME, FIRST, 3, 0);
    created("exists nonsense", provider, NONSENSE, FIRST, 0, 0);
    created("exists lower case algorithm", provider, RSA_LOWER, FIRST, 0, 0);
    deleted("delete", a, 0);
}

static void machine_keys(void *provider) {
    add_text("== machine");
    finish();
    void *a = created("machine key", provider, P256_NAME, SECOND, 0, 0x20);
    finalized("finalize", a, 0);
    opened("open as user", provider, SECOND, 0, 0);
    void *c = opened("open as machine", provider, SECOND, 0, 0x60);
    number_of("key type", c, KEY_TYPE);
    listed("user list", provider, 0);
    listed("machine list", provider, 0x20);
    void *b = created("user key of the same name", provider, RSA_NAME, SECOND, 0, 0);
    deleted("delete unfinalized user", b, 0);
    deleted("delete machine by opened", c, 0);
    opened("open deleted", provider, SECOND, 0, 0x20);
    freed("free first handle", a);
}

/* 作った旧い鍵の種類ごとに、一覧の種類と、開ける種類を書く。 */
static void specs(void *provider) {
    add_text("== legacy key spec");
    finish();
    for (DWORD spec = 0; spec < 4; spec++) {
        for (DWORD rsa = 0; rsa < 2; rsa++) {
            void *key = NULL;
            add_text(rsa ? "rsa " : "ecdsa ");
            add_number(spec);
            SetLastError(MARK);
            answer(create_key(provider, &key, rsa ? RSA_NAME : P256_NAME, FIRST, spec, 0));
            if (key == NULL) {
                finish();
                continue;
            }
            SetLastError(MARK);
            answer(finalize_key(key, 0));
            finish();
            listed("", provider, 0);
            for (DWORD ask = 0; ask < 4; ask++) {
                void *found = opened("  open", provider, FIRST, ask, 0);
                if (found != NULL) {
                    free_object(found);
                }
            }
            delete_key(key, 0);
        }
    }
    opened("missing spec 3", provider, MISSING, 3, 0);
}

static void name_shapes(void *provider) {
    add_text("== names");
    finish();
    static const WORD *const shapes[] = {CASED_ACCENT, SLASH, EMPTY};
    static const WORD *const asked[] = {ACCENT_UPPER, SLASH, EMPTY};
    for (DWORD which = 0; which < 3; which++) {
        void *key = created("shape", provider, P256_NAME, shapes[which], 0, 0);
        finalized("finalize", key, 0);
        void *found = opened("open", provider, asked[which], 0, 0);
        if (found != NULL) {
            freed("free", found);
        }
        deleted("delete", key, 0);
    }
    static const DWORD lengths[] = {100, 256, 258, 259, 260, 300};
    for (DWORD which = 0; which < 6; which++) {
        for (DWORD at = 0; at < lengths[which]; at++) {
            long_name[at] = 'n';
        }
        long_name[lengths[which]] = 0;
        void *key = NULL;
        add_text("length ");
        add_number(lengths[which]);
        SetLastError(MARK);
        answer(create_key(provider, &key, P256_NAME, long_name, 0, 0));
        if (key != NULL) {
            SetLastError(MARK);
            answer(finalize_key(key, 0));
            void *found = opened("", provider, long_name, 0, 0);
            if (found != NULL) {
                free_object(found);
            }
            delete_key(key, 0);
        } else {
            finish();
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HMODULE ncrypt = LoadLibraryA("ncrypt.dll");
    open_provider = (Open)GetProcAddress(ncrypt, "NCryptOpenStorageProvider");
    free_object = (Free)GetProcAddress(ncrypt, "NCryptFreeObject");
    create_key = (Create)GetProcAddress(ncrypt, "NCryptCreatePersistedKey");
    finalize_key = (Finalize)GetProcAddress(ncrypt, "NCryptFinalizeKey");
    open_key = (OpenKey)GetProcAddress(ncrypt, "NCryptOpenKey");
    delete_key = (Delete)GetProcAddress(ncrypt, "NCryptDeleteKey");
    enum_keys = (Enum)GetProcAddress(ncrypt, "NCryptEnumKeys");
    export_key = (Export)GetProcAddress(ncrypt, "NCryptExportKey");
    get_property = (Get)GetProcAddress(ncrypt, "NCryptGetProperty");
    set_property = (Set)GetProcAddress(ncrypt, "NCryptSetProperty");
    is_key = (IsKey)GetProcAddress(ncrypt, "NCryptIsKeyHandle");
    free_buffer = (Release)GetProcAddress(ncrypt, "NCryptFreeBuffer");

    void *provider = NULL, *other = NULL;
    open_provider(&provider, NULL, 0);
    open_provider(&other, NULL, 0);
    removed(FIRST, provider);
    removed(SECOND, provider);
    removed(THIRD, provider);

    add_text("== open before create");
    finish();
    opened("missing", provider, MISSING, 0, 0);
    opened("null name", provider, NULL, 0, 0);
    opened("empty name", provider, EMPTY, 0, 0);
    opened("null provider", NULL, MISSING, 0, 0);
    add_text("null out");
    SetLastError(MARK);
    answer(open_key(provider, NULL, MISSING, 0, 0));
    finish();
    opened("flags 1", provider, MISSING, 0, 1);
    opened("flags 80", provider, MISSING, 0, 0x80);
    opened("machine", provider, MISSING, 0, 0x20);
    opened("silent", provider, MISSING, 0, 0x40);
    opened("spec 1", provider, MISSING, 1, 0);
    opened("spec 2", provider, MISSING, 2, 0);

    add_text("== create");
    finish();
    void *first = created("first", provider, RSA_NAME, FIRST, 0, 0);
    opened("open before finalize", provider, FIRST, 0, 0);
    void *early = created("same before finalize", provider, RSA_NAME, FIRST, 0, 0);
    named("name before finalize", first);
    listed("list before finalize", provider, 0);
    finalized("finalize first", first, 0);
    finalized("finalize early", early, 0);
    if (early != NULL) {
        freed("free early", early);
    }
    DWORD length = public_of("public first", first, kept);
    void *reopened = opened("open", provider, FIRST, 0, 0);
    same_public("public reopened", reopened, length);
    named("name of reopened", reopened);
    length_of("length of reopened", reopened);
    void *upper = opened("open upper case", other, FIRST_UPPER, 0, 0);
    named("name of upper", upper);
    created("same name", provider, RSA_NAME, FIRST, 0, 0);
    created("same name upper", provider, RSA_NAME, FIRST_UPPER, 0, 0);
    created("same name other algorithm", provider, P256_NAME, FIRST, 0, 0);
    void *over = created("overwrite", provider, P256_NAME, FIRST, 0, 0x80);
    void *during = opened("open during overwrite", provider, FIRST, 0, 0);
    if (during != NULL) {
        same_public("public during", during, length);
        freed("free during", during);
    }
    finalized("finalize over", over, 0);
    void *replaced = opened("open replaced", provider, FIRST, 0, 0);
    public_of("public replaced", replaced, again);
    same_public("public old handle", reopened, length);
    freed("free over", over);
    freed("free replaced", replaced);
    freed("free upper", upper);

    void *second = created("second", provider, P256_NAME, SECOND, 0, 0);
    freed("free unfinalized", second);
    opened("open freed unfinalized", provider, SECOND, 0, 0);
    second = created("second again", provider, P256_NAME, SECOND, 0, 0);
    finalized("finalize second", second, 0);
    freed("free second", second);
    second = opened("open after free", provider, SECOND, 0, 0);
    void *third = created("third", provider, RSA_NAME, THIRD, 2, 0);
    finalized("finalize third", third, 0);

    add_text("== enum");
    finish();
    listed("list", provider, 0);
    listed("list silent", provider, 0x40);
    list_end("end", provider);
    list_refused("null provider", NULL, NULL, 0, 0, 0);
    list_refused("scope", provider, EMPTY_PREFIX, 0, 0, 0);
    list_refused("no name", provider, NULL, 1, 0, 0);
    list_refused("no state", provider, NULL, 0, 1, 0);
    list_refused("flags 1", provider, NULL, 0, 0, 1);

    add_text("== delete");
    finish();
    void *twin = opened("twin", provider, SECOND, 0, 0);
    deleted("delete flags 1", second, 1);
    deleted("delete second", second, 0);
    opened("open deleted", provider, SECOND, 0, 0);
    public_of("public twin", twin, again);
    deleted("delete twin", twin, 0);
    listed("list after delete", provider, 0);
    deleted("delete reopened", reopened, 0x40);
    deleted("delete first", first, 0);
    deleted("delete third", third, 0);
    opened("open all deleted", provider, FIRST, 0, 0);
    listed("list at end", provider, 0);

    replaced_keys(provider);
    kept_properties(provider);
    machine_keys(provider);
    specs(provider);
    name_shapes(provider);
    removed(FIRST, provider);
    removed(SECOND, provider);
    removed(THIRD, provider);
    ExitProcess(42);
}
