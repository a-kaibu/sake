/*
 * CredEnumerateW が残り方の違う資格情報を並べる順を確かめる。残る二つ (CRED_PERSIST_LOCAL_MACHINE・ENTERPRISE) は
 * 一つずつだけ置くので、置き場の中の順に左右されない。使う名前は全て "sake-order" で始め、終わりに消す。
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
#define SESSION 1
#define LOCAL 2
#define ENTERPRISE 3
#define PREFIX L"sake-order-"

static CREDENTIAL c;
static unsigned char blob[2] = { 1, 2 };

static void write_one(const WCHAR *target, DWORD persist) {
    c.type = GENERIC;
    c.target = target;
    c.persist = persist;
    c.user = L"u";
    c.blob = blob;
    c.size = 2;
    if (!CredWriteW(&c, 0)) {
        line("write.error", GetLastError());
    }
}

/* 対象の名前の "sake-order-" の後と残り方を、列挙の順に一行で書く。 */
static void list(const char *name) {
    DWORD count = 0;
    CREDENTIAL **found = 0;
    DWORD i;
    if (!CredEnumerateW(L"sake-order-*", 0, &count, &found)) {
        put(name);
        line(".error", GetLastError());
        return;
    }
    put(name);
    put(":");
    for (i = 0; i < count; i++) {
        char text[32];
        const WCHAR *target = found[i]->target;
        DWORD n = 0;
        while (target[n + 11] != 0 && n < 30) {
            text[n] = (char)target[n + 11];
            n++;
        }
        text[n++] = (char)('0' + found[i]->persist);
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

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    clear();
    write_one(PREFIX L"a", ENTERPRISE);
    write_one(PREFIX L"b", LOCAL);
    write_one(PREFIX L"c", SESSION);
    write_one(PREFIX L"d", SESSION);
    list("persists");
    write_one(PREFIX L"a", LOCAL);
    write_one(PREFIX L"b", ENTERPRISE);
    list("persists.swapped");
    write_one(PREFIX L"c", ENTERPRISE);
    CredDeleteW(PREFIX L"b", GENERIC, 0);
    list("persists.moved");
    clear();
    list("cleared");
    ExitProcess(42);
}
