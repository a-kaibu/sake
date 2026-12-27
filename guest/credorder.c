/*
 * 再起動後も残る資格情報 (CRED_PERSIST_LOCAL_MACHINE・ENTERPRISE) を CredEnumerateW が並べる順を確かめる。
 * 使う名前は全て "sake-order" で始め、場面の終わりに消す。場面ごとに、書いた順と列挙の順を書く。
 */
#include "out.h"

typedef unsigned short WCHAR;

typedef struct {
    DWORD flags;
    DWORD type;
    const WCHAR *target;
    const WCHAR *comment;
    DWORD written[2];
    DWORD size;
    const unsigned char *blob;
    DWORD persist;
    DWORD count;
    const void *attributes;
    const WCHAR *alias;
    const WCHAR *user;
} CREDENTIAL;

IMPORT BOOL WINAPI CredWriteW(const CREDENTIAL *credential, DWORD flags);
IMPORT BOOL WINAPI CredDeleteW(const WCHAR *target, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CredEnumerateW(const WCHAR *filter, DWORD flags, DWORD *count, CREDENTIAL ***credentials);
IMPORT void WINAPI CredFree(void *buffer);

#define GENERIC 1
#define PASSWORD 2
#define LOCAL 2
#define ENTERPRISE 3
#define PREFIX L"sake-order-"

static CREDENTIAL c;
static unsigned char blob[2] = { 1, 2 };

static void write_one(const WCHAR *target, DWORD type, DWORD persist) {
    c.type = type;
    c.target = target;
    c.persist = persist;
    c.user = L"u";
    c.blob = blob;
    c.size = 2;
    if (!CredWriteW(&c, 0)) {
        line("write.error", GetLastError());
    }
}

/* 対象の名前の "sake-order-" の後と種類を、列挙の順に一行で書く。 */
static void list(const char *name) {
    DWORD count = 0;
    CREDENTIAL **found = 0;
    DWORD i;
    put(name);
    put(":");
    if (!CredEnumerateW(L"sake-order-*", 0, &count, &found)) {
        put("\r\n");
        line("list.error", GetLastError());
        return;
    }
    for (i = 0; i < count; i++) {
        char text[64];
        const WCHAR *target = found[i]->target;
        DWORD n = 0;
        DWORD at = 11;
        while (target[at] != 0 && n < 60) {
            text[n++] = (char)target[at++];
        }
        if (found[i]->type != GENERIC) {
            text[n++] = '#';
            text[n++] = (char)('0' + found[i]->type);
        }
        text[n] = 0;
        put(" ");
        put(text);
    }
    put("\r\n");
    CredFree(found);
}

static void clear(void) {
    DWORD count = 0;
    CREDENTIAL **found = 0;
    DWORD i;
    if (!CredEnumerateW(L"sake-order-*", 0, &count, &found)) {
        return;
    }
    for (i = 0; i < count; i++) {
        CredDeleteW(found[i]->target, found[i]->type, 0);
    }
    CredFree(found);
}

static void series(const char *name, const WCHAR *const *targets, DWORD count, DWORD persist, BOOL reverse) {
    DWORD i;
    clear();
    for (i = 0; i < count; i++) {
        write_one(targets[reverse ? count - 1 - i : i], GENERIC, persist);
    }
    list(name);
}

static const WCHAR *const letters[] = {
    PREFIX L"a", PREFIX L"b", PREFIX L"c", PREFIX L"d", PREFIX L"e", PREFIX L"f", PREFIX L"g", PREFIX L"h",
    PREFIX L"i", PREFIX L"j", PREFIX L"k", PREFIX L"l", PREFIX L"m", PREFIX L"n", PREFIX L"o", PREFIX L"p",
};
static const WCHAR *const capitals[] = {
    PREFIX L"A", PREFIX L"B", PREFIX L"C", PREFIX L"D", PREFIX L"E", PREFIX L"F", PREFIX L"G", PREFIX L"H",
};
static const WCHAR *const numbers[] = {
    PREFIX L"1", PREFIX L"2", PREFIX L"10", PREFIX L"20", PREFIX L"100", PREFIX L"9", PREFIX L"_", PREFIX L"-",
    PREFIX L"aa", PREFIX L"ab", PREFIX L"ba", PREFIX L"a b", PREFIX L"z", PREFIX L"A1", PREFIX L"a2", PREFIX L"~",
};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    series("letters", letters, 16, LOCAL, 0);
    series("letters.again", letters, 16, LOCAL, 0);
    series("letters.reverse", letters, 16, LOCAL, 1);
    series("letters.enterprise", letters, 16, ENTERPRISE, 0);
    series("four", letters, 4, LOCAL, 0);
    series("capitals", capitals, 8, LOCAL, 0);
    series("numbers", numbers, 16, LOCAL, 0);
    series("numbers.reverse", numbers, 16, LOCAL, 1);

    /* 上書き、消して書き直し、後から足した一つで、並びの位置が動くか。 */
    series("base", letters, 8, LOCAL, 0);
    write_one(letters[0], GENERIC, LOCAL);
    list("base.overwrite-a");
    CredDeleteW(letters[3], GENERIC, 0);
    list("base.delete-d");
    write_one(letters[3], GENERIC, LOCAL);
    list("base.rewrite-d");
    write_one(letters[8], GENERIC, LOCAL);
    list("base.add-i");
    write_one(letters[9], GENERIC, ENTERPRISE);
    list("base.add-j-enterprise");
    write_one(letters[0], PASSWORD, LOCAL);
    write_one(letters[5], PASSWORD, LOCAL);
    list("base.add-passwords");
    write_one(letters[10], GENERIC, 1);
    write_one(letters[11], GENERIC, 1);
    list("base.add-sessions");
    clear();
    ExitProcess(42);
}
