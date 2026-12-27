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
static const WCHAR *user_name = L"u";
static unsigned char blob[2] = { 1, 2 };

static void write_one(const WCHAR *target, DWORD type, DWORD persist) {
    c.type = type;
    c.target = target;
    c.persist = persist;
    c.user = user_name;
    c.blob = blob;
    c.size = (type == 3 || type == 5) ? 0 : 2;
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


IMPORT HANDLE WINAPI FindFirstFileW(const WCHAR *pattern, void *data);
IMPORT BOOL WINAPI FindNextFileW(HANDLE find, void *data);
IMPORT BOOL WINAPI FindClose(HANDLE find);
IMPORT DWORD WINAPI GetEnvironmentVariableW(const WCHAR *name, WCHAR *value, DWORD size);

/* 資格情報の置き場のファイル名を調べる。 */
static char seen[200][80];
static DWORD seen_count;
static BOOL quiet;
static union {
    DWORD align;
    unsigned char bytes[592];
} data;

static BOOL same(const char *a, const char *b) {
    while (*a != 0 && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

/* `variable` の下の Microsoft\\Credentials に、まだ見ていない名前があれば書く。 */
static void fresh(const WCHAR *variable) {
    static WCHAR path[400];
    const WCHAR *tail = L"\\Microsoft\\Credentials\\*";
    DWORD n = GetEnvironmentVariableW(variable, path, 300);
    DWORD i = 0;
    HANDLE find;
    while (tail[i] != 0) {
        path[n + i] = tail[i];
        i++;
    }
    path[n + i] = 0;
    find = FindFirstFileW(path, data.bytes);
    if (find == (HANDLE)-1) {
        line(" find.error", GetLastError());
        return;
    }
    do {
        const WCHAR *file = (const WCHAR *)(data.bytes + 44);
        char text[80];
        DWORD k = 0;
        DWORD j;
        BOOL known = 0;
        while (file[k] != 0 && k < 79) {
            text[k] = (char)file[k];
            k++;
        }
        text[k] = 0;
        if (text[0] == '.') {
            continue;
        }
        for (j = 0; j < seen_count; j++) {
            if (same(seen[j], text)) {
                known = 1;
            }
        }
        if (!known && seen_count < 200) {
            for (j = 0; j <= k; j++) {
                seen[seen_count][j] = text[j];
            }
            seen_count++;
            if (!quiet) {
                put(" ");
                put(text);
            }
        }
    } while (FindNextFileW(find, data.bytes));
    FindClose(find);
}

/* 一つだけ書いたときのファイル名。 */
static void only(const char *name, const WCHAR *target, DWORD type) {
    clear();
    CredDeleteW(target, type, 0);
    seen_count = 0;
    quiet = 1;
    fresh(L"LOCALAPPDATA");
    quiet = 0;
    put(name);
    put(":");
    write_one(target, type, LOCAL);
    fresh(L"LOCALAPPDATA");
    put("\r\n");
    CredDeleteW(target, type, 0);
}

static void forms(void) {
    only("g.colon", L"sake-order-x:y", 1);
    only("g.ns", L"sake-order-Foo:target=Bar", 1);
    only("g.name", L"sake-order-n:name=z", 1);
    only("g.NAME", L"sake-order-n:NAME=z", 1);
    only("g.batch", L"sake-order-n:batch=z", 1);
    only("g.cached", L"sake-order-n:cachedinteractive=z", 1);
    only("g.Target", L"sake-order-n:Target=z", 1);
    only("g.other", L"sake-order-n:foo=z", 1);
    only("g.eq", L"sake-order-n=z:w", 1);
    only("g.two", L"sake-order-n:target=p:target=q", 1);
    only("g.empty", L"sake-order-n:target=", 1);
    only("g.dot", L"sake-order-tail.", 1);
    only("g.slash", L"sake-order-d\\v", 1);
    only("g.domain", L"Domain:target=sake-order-g", 1);
    only("g.windowslive", L"WindowsLive:target=sake-order/w", 1);
    only("p.dot", L"sake-order-host.", 2);
    only("p.upper", L"SAKE-ORDER-Host.Example", 2);
    only("p.slash", L"sake-order-d\\u", 2);
    only("p.star", L"sake-order-d\\*", 2);
    only("p.wild", L"*.sake-order.test", 2);
    only("p.session", L"*Session", 2);
    only("p.termsrv", L"TERMSRV/sake-order-h", 2);
    only("p.domain", L"Domain:target=sake-order-q", 2);
    only("p.name", L"Domain:name=sake-order-q", 2);
    only("p.batch", L"Domain:batch=sake-order-q", 2);
    only("v.plain", L"sake-order-v", 4);
    only("v.slash", L"sake-order-d\\v", 4);
    only("v.domain", L"Domain:target=sake-order-v", 4);
    only("c.plain", L"sake-order-c", 3);
    only("gc.plain", L"sake-order-c", 5);
    clear();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    c.size = 2;
    forms();
    ExitProcess(42);
}
