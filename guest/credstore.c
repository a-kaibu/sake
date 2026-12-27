/*
 * 資格情報の書き込み・読み出し・列挙・削除 (advapi32 の CredWriteA/W・CredReadA/W・CredDeleteA/W・CredEnumerateA/W・
 * CredReadDomainCredentialsA/W) の縦断シナリオ。使う名前は全て "sake-test" で始め、終わりに消す。各呼び出しの前に最後の
 * エラーを 1234 にする。
 */
#include "out.h"

typedef unsigned char BYTE;
typedef unsigned short WCHAR;

typedef struct {
    const WCHAR *keyword;
    DWORD flags;
    DWORD size;
    const BYTE *value;
} ATTRIBUTE;

typedef struct {
    DWORD flags;
    DWORD type;
    const WCHAR *target;
    const WCHAR *comment;
    DWORD written[2];
    DWORD size;
    const BYTE *blob;
    DWORD persist;
    DWORD count;
    const ATTRIBUTE *attributes;
    const WCHAR *alias;
    const WCHAR *user;
} CREDENTIAL;

typedef struct {
    const WCHAR *target;
    const WCHAR *netbios_server;
    const WCHAR *dns_server;
    const WCHAR *netbios_domain;
    const WCHAR *dns_domain;
    const WCHAR *tree;
    const WCHAR *package;
    DWORD flags;
    DWORD type_count;
    DWORD *types;
} TARGET;

IMPORT BOOL WINAPI CredWriteW(const CREDENTIAL *credential, DWORD flags);
IMPORT BOOL WINAPI CredWriteA(const void *credential, DWORD flags);
IMPORT BOOL WINAPI CredReadW(const WCHAR *target, DWORD type, DWORD flags, CREDENTIAL **credential);
IMPORT BOOL WINAPI CredReadA(const char *target, DWORD type, DWORD flags, void **credential);
IMPORT BOOL WINAPI CredDeleteW(const WCHAR *target, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CredDeleteA(const char *target, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CredEnumerateW(const WCHAR *filter, DWORD flags, DWORD *count, CREDENTIAL ***credentials);
IMPORT BOOL WINAPI CredEnumerateA(const char *filter, DWORD flags, DWORD *count, void ***credentials);
IMPORT BOOL WINAPI CredReadDomainCredentialsW(const TARGET *target, DWORD flags, DWORD *count, CREDENTIAL ***credentials);
IMPORT void WINAPI CredFree(void *buffer);

#define MARK 1234u

static void answer(const char *name, BOOL returned) {
    DWORD error = GetLastError();
    put(name);
    line(".returned", (DWORD)returned);
    put(name);
    line(".error", error);
}

static void unit(DWORD value) {
    static const char digits[] = "0123456789abcdef";
    char text[7];
    if (value >= 0x20 && value < 0x7f) {
        text[0] = (char)value;
        text[1] = 0;
    } else {
        text[0] = '<';
        text[1] = digits[(value >> 12) & 15];
        text[2] = digits[(value >> 8) & 15];
        text[3] = digits[(value >> 4) & 15];
        text[4] = digits[value & 15];
        text[5] = '>';
        text[6] = 0;
    }
    put(text);
}

static void field(const char *name, const char *key, const WCHAR *text) {
    DWORD i;
    put(name);
    put(key);
    if (text == 0) {
        put("=(null)\r\n");
        return;
    }
    put("=");
    for (i = 0; text[i] != 0 && i < 64; i++) {
        unit(text[i]);
    }
    put("\r\n");
}

static void bytes(const char *name, const char *key, const BYTE *data, DWORD count) {
    DWORD i;
    put(name);
    put(key);
    put("=");
    if (data == 0) {
        put("(null)");
    }
    for (i = 0; data != 0 && i < count && i < 16; i++) {
        static const char digits[] = "0123456789abcdef";
        char pair[3];
        pair[0] = digits[data[i] >> 4];
        pair[1] = digits[data[i] & 15];
        pair[2] = 0;
        put(pair);
    }
    put("\r\n");
}

static void number(const char *name, const char *key, DWORD value) {
    put(name);
    line(key, value);
}

/* 読んだ資格情報の全ての欄。番地は、構造体の先頭より後ろにあるかだけを書く。 */
static void show(const char *name, const CREDENTIAL *c) {
    DWORD i;
    number(name, ".flags", c->flags);
    number(name, ".type", c->type);
    field(name, ".target", c->target);
    field(name, ".comment", c->comment);
    number(name, ".written", (c->written[0] | c->written[1]) != 0);
    number(name, ".size", c->size);
    bytes(name, ".blob", c->blob, c->size);
    number(name, ".persist", c->persist);
    number(name, ".count", c->count);
    number(name, ".attributes.null", c->attributes == 0);
    for (i = 0; i < c->count && i < 3; i++) {
        field(name, ".keyword", c->attributes[i].keyword);
        number(name, ".keyword.flags", c->attributes[i].flags);
        number(name, ".keyword.size", c->attributes[i].size);
        bytes(name, ".keyword.value", c->attributes[i].value, c->attributes[i].size);
    }
    field(name, ".alias", c->alias);
    field(name, ".user", c->user);
}

static void clear(CREDENTIAL *c) {
    DWORD i;
    BYTE *raw = (BYTE *)c;
    for (i = 0; i < sizeof(*c); i++) {
        ((volatile BYTE *)raw)[i] = 0;
    }
    c->type = 1;
    c->target = L"sake-test:a";
    c->persist = 1;
}

static void write(const char *name, const CREDENTIAL *c, DWORD flags) {
    SetLastError(MARK);
    answer(name, CredWriteW(c, flags));
}

static void read(const char *name, const WCHAR *target, DWORD type, DWORD flags) {
    CREDENTIAL *found = (CREDENTIAL *)(SIZE_T)1;
    BOOL returned;
    SetLastError(MARK);
    returned = CredReadW(target, type, flags, &found);
    answer(name, returned);
    if (returned) {
        show(name, found);
        CredFree(found);
    } else {
        number(name, ".out", (DWORD)(SIZE_T)found);
    }
}

static void remove(const char *name, const WCHAR *target, DWORD type, DWORD flags) {
    SetLastError(MARK);
    answer(name, CredDeleteW(target, type, flags));
}

static void list(const char *name, const WCHAR *filter, DWORD flags) {
    CREDENTIAL **found = (CREDENTIAL **)(SIZE_T)1;
    DWORD count = 0x55, i;
    BOOL returned;
    SetLastError(MARK);
    returned = CredEnumerateW(filter, flags, &count, &found);
    answer(name, returned);
    number(name, ".count", count);
    if (returned) {
        for (i = 0; i < count && i < 8; i++) {
            number(name, ".item.type", found[i]->type);
            field(name, ".item.target", found[i]->target);
            number(name, ".item.size", found[i]->size);
        }
        CredFree(found);
    } else {
        number(name, ".out", (DWORD)(SIZE_T)found);
    }
}

static void domain(const char *name, const TARGET *target, DWORD flags) {
    CREDENTIAL **found = (CREDENTIAL **)(SIZE_T)1;
    DWORD count = 0x55, i;
    BOOL returned;
    SetLastError(MARK);
    returned = CredReadDomainCredentialsW(target, flags, &count, &found);
    answer(name, returned);
    number(name, ".count", count);
    if (returned) {
        for (i = 0; i < count && i < 8; i++) {
            show(name, found[i]);
        }
        CredFree(found);
    } else {
        number(name, ".out", (DWORD)(SIZE_T)found);
    }
}

void entry(void) {
    CREDENTIAL c;
    ATTRIBUTE attributes[2];
    TARGET info;
    static BYTE big[2561];
    static WCHAR longname[34000];
    DWORD i;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof(big); i++) {
        big[i] = (BYTE)i;
    }

    read("read.missing", L"sake-test:a", 1, 0);
    remove("delete.missing", L"sake-test:a", 1, 0);
    list("list.none", L"sake-test*", 0);

    clear(&c);
    write("write.min", &c, 0);
    read("read.min", L"sake-test:a", 1, 0);
    read("read.case", L"SAKE-TEST:A", 1, 0);
    read("read.othertype", L"sake-test:a", 2, 0);

    c.target = L"Sake-Test:A";
    c.comment = L"note";
    c.size = 4;
    c.blob = big + 1;
    c.user = L"someone";
    c.alias = L"alias";
    c.flags = 0;
    attributes[0].keyword = L"key1";
    attributes[0].flags = 0;
    attributes[0].size = 3;
    attributes[0].value = big + 7;
    attributes[1].keyword = L"key2";
    attributes[1].flags = 0;
    attributes[1].size = 0;
    attributes[1].value = 0;
    c.count = 2;
    c.attributes = attributes;
    write("write.full", &c, 0);
    read("read.full", L"sake-test:a", 1, 0);

    clear(&c);
    c.comment = L"";
    c.user = L"";
    write("write.preserve", &c, 1);
    read("read.preserve", L"sake-test:a", 1, 0);
    write("write.replace", &c, 0);
    read("read.replace", L"sake-test:a", 1, 0);
    c.target = L"sake-test:absent";
    write("write.preserve.absent", &c, 1);
    read("read.preserve.absent", L"sake-test:absent", 1, 0);
    remove("delete.preserve.absent", L"sake-test:absent", 1, 0);
    c.size = 2;
    c.blob = big;
    write("write.preserve.blob", &c, 1);

    clear(&c);
    write("write.flags2", &c, 2);
    write("write.flags80000000", &c, 0x80000000u);
    c.flags = 1;
    write("write.cflags1", &c, 0);
    c.flags = 2;
    write("write.cflags2", &c, 0);
    read("read.cflags", L"sake-test:a", 1, 0);
    c.flags = 4;
    write("write.cflags4", &c, 0);
    clear(&c);
    c.type = 0;
    write("write.type0", &c, 0);
    c.type = 7;
    write("write.type7", &c, 0);
    c.type = 8;
    write("write.type8", &c, 0);
    clear(&c);
    c.persist = 0;
    write("write.persist0", &c, 0);
    c.persist = 4;
    write("write.persist4", &c, 0);
    clear(&c);
    c.target = 0;
    write("write.target.null", &c, 0);
    c.target = L"";
    write("write.target.empty", &c, 0);
    clear(&c);
    c.size = 2560;
    c.blob = big;
    write("write.blob2560", &c, 0);
    c.size = 2561;
    write("write.blob2561", &c, 0);
    clear(&c);
    c.size = 0;
    c.blob = big;
    write("write.blob0", &c, 0);
    read("read.blob0", L"sake-test:a", 1, 0);
    clear(&c);
    c.count = 65;
    c.attributes = attributes;
    write("write.count65", &c, 0);
    clear(&c);
    attributes[0].size = 257;
    attributes[0].value = big;
    c.count = 1;
    c.attributes = attributes;
    write("write.value257", &c, 0);
    attributes[0].size = 256;
    write("write.value256", &c, 0);
    attributes[0].size = 1;
    attributes[0].flags = 1;
    write("write.attribute.flags", &c, 0);
    attributes[0].flags = 0;
    attributes[0].keyword = 0;
    write("write.keyword.null", &c, 0);
    attributes[0].keyword = L"";
    write("write.keyword.empty", &c, 0);
    for (i = 0; i < 33999; i++) {
        longname[i] = 'a';
    }
    longname[0] = 's';
    clear(&c);
    longname[337] = 0;
    c.target = longname;
    write("write.target337", &c, 0);
    remove("delete.target337", longname, 1, 0);
    longname[337] = 'a';
    longname[338] = 0;
    write("write.target338", &c, 0);
    remove("delete.target338", longname, 1, 0);
    SetLastError(MARK);
    answer("write.null", CredWriteW(0, 0));

    clear(&c);
    c.target = L"sake-test:b";
    c.type = 2;
    write("write.domain.nouser", &c, 0);
    c.user = L"";
    write("write.domain.emptyuser", &c, 0);
    c.user = L"plain";
    c.size = 4;
    c.blob = big;
    write("write.domain", &c, 0);
    read("read.domain", L"sake-test:b", 2, 0);
    c.target = L"sake-test-server";
    c.user = L"domain\\name";
    write("write.domain.server", &c, 0);
    c.type = 3;
    c.target = L"sake-test:c";
    write("write.certificate", &c, 0);
    c.type = 4;
    write("write.visible", &c, 0);
    read("read.visible", L"sake-test:c", 4, 0);
    c.type = 5;
    c.user = 0;
    write("write.generic.certificate", &c, 0);
    c.type = 6;
    c.user = L"domain\\name";
    write("write.extended", &c, 0);

    list("list.prefix", L"sake-test*", 0);
    list("list.prefix.upper", L"SAKE-TEST:*", 0);
    list("list.exact", L"sake-test:a", 0);
    list("list.middle", L"sake*a", 0);
    list("list.nothing", L"sake-test:zzz", 0);
    list("list.all.filter", L"sake-test*", 1);
    list("list.flags2", L"sake-test*", 2);
    read("read.type0", L"sake-test:a", 0, 0);
    read("read.type7", L"sake-test:a", 7, 0);
    read("read.type8", L"sake-test:a", 8, 0);
    read("read.flags1", L"sake-test:a", 1, 1);
    read("read.null", 0, 1, 0);
    read("read.empty", L"", 1, 0);
    remove("delete.type0", L"sake-test:a", 0, 0);
    remove("delete.type8", L"sake-test:a", 8, 0);
    remove("delete.flags1", L"sake-test:a", 1, 1);
    remove("delete.null", 0, 1, 0);

    for (i = 0; i < sizeof(info) / 4; i++) {
        ((volatile DWORD *)&info)[i] = 0;
    }
    domain("domain.empty", &info, 0);
    info.target = L"sake-test-server";
    domain("domain.target", &info, 0);
    info.target = 0;
    info.dns_server = L"SAKE-TEST-SERVER";
    domain("domain.dns", &info, 0);
    info.dns_server = L"sake-test-nowhere";
    domain("domain.nowhere", &info, 0);
    domain("domain.flags2", &info, 2);
    SetLastError(MARK);
    answer("domain.null", CredReadDomainCredentialsW(0, 0, &i, 0));

    remove("delete.a", L"SAKE-TEST:a", 1, 0);
    remove("delete.a.again", L"sake-test:a", 1, 0);
    remove("delete.b", L"sake-test:b", 2, 0);
    remove("delete.server", L"sake-test-server", 2, 0);
    for (i = 3; i <= 6; i++) {
        remove("delete.c", L"sake-test:c", i, 0);
    }
    list("list.after", L"sake-test*", 0);

    ExitProcess(42);
}
