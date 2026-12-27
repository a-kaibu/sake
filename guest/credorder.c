/*
 * CredEnumerateW の並びと、対象の名前の形ごとにどれが同じ資格情報になるかを確かめる。使う名前は全て "sake-order" を含み、
 * 場面の終わりに消す。場面ごとに、列挙の順に (名前 種類 残り方) を一行で書く。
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
IMPORT BOOL WINAPI CredReadW(const WCHAR *target, DWORD type, DWORD flags, CREDENTIAL **credential);
IMPORT BOOL WINAPI CredDeleteW(const WCHAR *target, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CredEnumerateW(const WCHAR *filter, DWORD flags, DWORD *count, CREDENTIAL ***credentials);
IMPORT void WINAPI CredFree(void *buffer);

#define GENERIC 1
#define PASSWORD 2
#define VISIBLE 4
#define CERTIFICATE 5
#define SESSION 1
#define LOCAL 2
#define ENTERPRISE 3

static CREDENTIAL c;
static unsigned char blob[2] = { 1, 2 };

static void write_one(const WCHAR *target, DWORD type, DWORD persist) {
    c.type = type;
    c.target = target;
    c.persist = persist;
    c.user = L"u";
    c.blob = blob;
    c.size = type == CERTIFICATE ? 0 : 2;
    if (!CredWriteW(&c, 0)) {
        line("write.error", GetLastError());
    }
}

static BOOL holds_prefix(const WCHAR *text) {
    static const char word[] = "sake-order";
    DWORD i;
    for (i = 0; text[i] != 0; i++) {
        DWORD n = 0;
        while (word[n] != 0 && (text[i + n] | 0x20) == (word[n] | 0x20)) {
            n++;
        }
        if (word[n] == 0) {
            return 1;
        }
    }
    return 0;
}

static void entry_text(const CREDENTIAL *found) {
    char text[80];
    DWORD n = 0;
    while (found->target[n] != 0 && n < 70) {
        text[n] = (char)found->target[n];
        n++;
    }
    text[n++] = '/';
    text[n++] = (char)('0' + found->type);
    text[n++] = (char)('0' + found->persist);
    text[n] = 0;
    put(" [");
    put(text);
    put("]");
}

static void list(const char *name) {
    DWORD count = 0;
    CREDENTIAL **found = 0;
    DWORD i;
    put(name);
    put(":");
    if (CredEnumerateW(0, 0, &count, &found)) {
        for (i = 0; i < count; i++) {
            if (holds_prefix(found[i]->target)) {
                entry_text(found[i]);
            }
        }
        CredFree(found);
    }
    put("\r\n");
}

static void clear(void) {
    DWORD count = 0;
    CREDENTIAL **found = 0;
    DWORD i;
    if (!CredEnumerateW(0, 0, &count, &found)) {
        return;
    }
    for (i = 0; i < count; i++) {
        if (holds_prefix(found[i]->target)) {
            CredDeleteW(found[i]->target, found[i]->type, 0);
        }
    }
    CredFree(found);
}

static void read_one(const char *name, const WCHAR *target, DWORD type) {
    CREDENTIAL *found = 0;
    put(name);
    put(":");
    SetLastError(0);
    if (CredReadW(target, type, 0, &found)) {
        entry_text(found);
        put("\r\n");
        CredFree(found);
    } else {
        line(" error", GetLastError());
    }
}

static void delete_one(const char *name, const WCHAR *target, DWORD type) {
    SetLastError(0);
    put(name);
    line(".deleted", (DWORD)CredDeleteW(target, type, 0));
    put(name);
    line(".error", GetLastError());
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    clear();
    write_one(L"sake-order-a", GENERIC, LOCAL);
    write_one(L"sake-order-b", GENERIC, LOCAL);
    write_one(L"sake-order-c", GENERIC, LOCAL);
    write_one(L"sake-order-d", GENERIC, LOCAL);
    write_one(L"sake-order-e", GENERIC, LOCAL);
    write_one(L"sake-order-f", GENERIC, LOCAL);
    write_one(L"sake-order-g", GENERIC, LOCAL);
    write_one(L"sake-order-h", GENERIC, LOCAL);
    write_one(L"sake-order-i", GENERIC, LOCAL);
    write_one(L"sake-order-j", GENERIC, LOCAL);
    write_one(L"sake-order-k", GENERIC, LOCAL);
    write_one(L"sake-order-l", GENERIC, LOCAL);
    write_one(L"sake-order-m", GENERIC, LOCAL);
    write_one(L"sake-order-n", GENERIC, LOCAL);
    write_one(L"sake-order-o", GENERIC, LOCAL);
    write_one(L"sake-order-p", GENERIC, LOCAL);
    list("letters");
    write_one(L"SAKE-ORDER-A", GENERIC, ENTERPRISE);
    write_one(L"SAKE-ORDER-B", GENERIC, ENTERPRISE);
    write_one(L"SAKE-ORDER-C", GENERIC, ENTERPRISE);
    write_one(L"SAKE-ORDER-D", GENERIC, ENTERPRISE);
    write_one(L"SAKE-ORDER-E", GENERIC, ENTERPRISE);
    write_one(L"SAKE-ORDER-F", GENERIC, ENTERPRISE);
    write_one(L"SAKE-ORDER-G", GENERIC, ENTERPRISE);
    write_one(L"SAKE-ORDER-H", GENERIC, ENTERPRISE);
    list("letters.capitals");
    clear();
    write_one(L"sake-order-x:y", GENERIC, LOCAL);
    write_one(L"sake-order-Foo:target=Bar", GENERIC, LOCAL);
    write_one(L"sake-order-n:batch=z", GENERIC, LOCAL);
    write_one(L"sake-order-n:cachedinteractive=z", GENERIC, LOCAL);
    write_one(L"sake-order-n:Target=z", GENERIC, LOCAL);
    write_one(L"sake-order-n:foo=z", GENERIC, LOCAL);
    write_one(L"sake-order-n=z:w", GENERIC, LOCAL);
    write_one(L"sake-order-n:target=p:target=q", GENERIC, LOCAL);
    write_one(L"sake-order-tail.", GENERIC, LOCAL);
    write_one(L"sake-order-d\\v", GENERIC, LOCAL);
    write_one(L"WindowsLive:target=sake-order/w", GENERIC, LOCAL);
    write_one(L"sake-order-host.", PASSWORD, LOCAL);
    write_one(L"SAKE-ORDER-Host.Example", PASSWORD, LOCAL);
    write_one(L"sake-order-d\\u", PASSWORD, LOCAL);
    write_one(L"*.sake-order.test", PASSWORD, LOCAL);
    write_one(L"TERMSRV/sake-order-h", PASSWORD, LOCAL);
    write_one(L"Domain:target=sake-order-q", PASSWORD, LOCAL);
    write_one(L"Domain:batch=sake-order-r", PASSWORD, LOCAL);
    write_one(L"sake-order-v", VISIBLE, LOCAL);
    write_one(L"sake-order-w\\v", VISIBLE, LOCAL);
    write_one(L"sake-order-c", CERTIFICATE, LOCAL);
    list("forms");
    write_one(L"sake-order-s", VISIBLE, LOCAL);
    write_one(L"sake-order-y:target=z", PASSWORD, LOCAL);
    write_one(L"sake-order-t:target=", GENERIC, LOCAL);
    write_one(L"sake-order-n:name=z", GENERIC, LOCAL);
    write_one(L"Domain:name=sake-order-q", PASSWORD, LOCAL);
    write_one(L"Domain:target=sake-order-g", GENERIC, LOCAL);
    write_one(L"sake-order-n:NAME=z", PASSWORD, LOCAL);
    list("forms.more");
    clear();
    clear();
    write_one(L"sake-order-a", GENERIC, LOCAL);
    write_one(L"LegacyGeneric:target=sake-order-a", GENERIC, LOCAL);
    list("same.generic");
    read_one("same.generic.first", L"sake-order-a", GENERIC);
    read_one("same.generic.second", L"LegacyGeneric:target=sake-order-a", GENERIC);
    clear();
    write_one(L"sake-order-p", PASSWORD, LOCAL);
    write_one(L"Domain:target=sake-order-p", PASSWORD, LOCAL);
    list("same.password");
    read_one("same.password.first", L"sake-order-p", PASSWORD);
    read_one("same.password.second", L"Domain:target=sake-order-p", PASSWORD);
    clear();
    write_one(L"sake-order-d\\u", PASSWORD, LOCAL);
    write_one(L"sake-order-d\\w", PASSWORD, LOCAL);
    list("same.users");
    read_one("same.users.first", L"sake-order-d\\u", PASSWORD);
    read_one("same.users.second", L"sake-order-d\\w", PASSWORD);
    clear();
    write_one(L"sake-order-h", PASSWORD, LOCAL);
    write_one(L"sake-order-h.", PASSWORD, LOCAL);
    list("same.dot");
    read_one("same.dot.first", L"sake-order-h", PASSWORD);
    read_one("same.dot.second", L"sake-order-h.", PASSWORD);
    clear();
    write_one(L"sake-order-d\\v", GENERIC, LOCAL);
    write_one(L"sake-order-d\\v", VISIBLE, LOCAL);
    list("same.backslash");
    read_one("same.backslash.first", L"sake-order-d\\v", GENERIC);
    read_one("same.backslash.second", L"sake-order-d\\v", VISIBLE);
    clear();
    write_one(L"sake-order-v", VISIBLE, LOCAL);
    write_one(L"LegacyGeneric:target=sake-order-v", GENERIC, LOCAL);
    list("same.visible");
    read_one("same.visible.first", L"sake-order-v", VISIBLE);
    read_one("same.visible.second", L"LegacyGeneric:target=sake-order-v", GENERIC);
    clear();
    write_one(L"sake-order-y:target=z", GENERIC, LOCAL);
    write_one(L"SAKE-ORDER-Y:TARGET=Z", GENERIC, LOCAL);
    list("same.case");
    read_one("same.case.first", L"sake-order-y:target=z", GENERIC);
    read_one("same.case.second", L"SAKE-ORDER-Y:TARGET=Z", GENERIC);
    clear();
    write_one(L"sake-order-a", GENERIC, LOCAL);
    write_one(L"sake-order-h", PASSWORD, LOCAL);
    read_one("read.legacy", L"LegacyGeneric:target=sake-order-a", GENERIC);
    read_one("read.domain", L"Domain:target=sake-order-h", PASSWORD);
    read_one("read.user", L"sake-order-h\\x", PASSWORD);
    read_one("read.dot", L"sake-order-h.", PASSWORD);
    read_one("read.name", L"sake-order-n:name=z", GENERIC);
    read_one("read.generic.domain", L"Domain:target=sake-order-a", GENERIC);
    read_one("read.empty", L"sake-order-t:target=", GENERIC);
    delete_one("delete.name", L"sake-order-n:name=z", GENERIC);
    delete_one("delete.legacy", L"LegacyGeneric:target=sake-order-a", GENERIC);
    delete_one("delete.user", L"sake-order-h\\x", PASSWORD);
    list("after");
    clear();
    ExitProcess(42);
}
