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

/* 大きさの境と、domain の種類の名前と、順序と、全件の列挙。 */
static void limits(void) {
    CREDENTIAL c;
    static WCHAR longname[33000];
    static const DWORD lengths[] = {254, 255, 256, 512, 513, 32766, 32767};
    static const char *const names[] = {"254", "255", "256", "512", "513", "32766", "32767"};
    DWORD i, j;
    for (i = 0; i < sizeof(lengths) / sizeof(lengths[0]); i++) {
        for (j = 0; j < 32999; j++) {
            ((volatile WCHAR *)longname)[j] = 'b';
        }
        longname[lengths[i]] = 0;
        clear(&c);
        c.comment = longname;
        put(names[i]);
        write(".comment", &c, 0);
        clear(&c);
        c.alias = longname;
        put(names[i]);
        write(".alias", &c, 0);
        clear(&c);
        c.user = longname;
        put(names[i]);
        write(".user", &c, 0);
        clear(&c);
        c.target = longname;
        put(names[i]);
        write(".target", &c, 0);
        put(names[i]);
        remove(".target.delete", longname, 1, 0);
    }
}

static void domain_credential(const char *name, const WCHAR *target, DWORD type, const WCHAR *user) {
    CREDENTIAL c;
    clear(&c);
    c.target = target;
    c.type = type;
    c.user = user;
    write(name, &c, 0);
}

static void asked(const char *name, const WCHAR *target, const WCHAR *netbios_server, const WCHAR *dns_server, const WCHAR *netbios_domain, const WCHAR *dns_domain, DWORD flags) {
    TARGET info;
    DWORD i;
    for (i = 0; i < sizeof(info) / 4; i++) {
        ((volatile DWORD *)&info)[i] = 0;
    }
    info.target = target;
    info.netbios_server = netbios_server;
    info.dns_server = dns_server;
    info.netbios_domain = netbios_domain;
    info.dns_domain = dns_domain;
    domain(name, &info, flags);
}

static void domains(void) {
    domain_credential("d.plain.server", L"sake-test-server2", 2, L"plain");
    domain_credential("d.colon.qualified", L"sake-test:d", 2, L"domain\\name");
    domain_credential("d.at", L"sake-test-at", 2, L"name@domain");
    domain_credential("d.certificate.marshaled", L"sake-test-cert", 3, L"@@BAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    domain_credential("d.extended.marshaled", L"sake-test-ext", 6, L"@@BAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    domain_credential("d.wild", L"*.sake-test.example", 2, L"domain\\wild");
    domain_credential("d.netbios", L"sake-test-nb\\*", 2, L"domain\\nb");
    domain_credential("d.host", L"host.sake-test.example", 4, L"domain\\host");
    read("d.read.missing2", L"sake-test-missing", 2, 0);
    read("d.read.missingcolon", L"sake-test:missing", 2, 0);
    read("d.read.missing3", L"sake-test-missing", 3, 0);
    read("d.read.missing4", L"sake-test-missing", 4, 0);
    read("d.read.missing5", L"sake-test-missing", 5, 0);
    read("d.read.missing6", L"sake-test-missing", 6, 0);
    remove("d.delete.missing2", L"sake-test:missing", 2, 0);
    asked("d.ask.host", L"host.sake-test.example", 0, 0, 0, 0, 0);
    asked("d.ask.wild", L"other.sake-test.example", 0, 0, 0, 0, 0);
    asked("d.ask.dns", L"sake-test-x", 0, L"host.sake-test.example", 0, 0, 0);
    asked("d.ask.nbserver", L"sake-test-x", L"sake-test-server", 0, 0, 0, 0);
    asked("d.ask.nbdomain", L"sake-test-x", 0, 0, L"sake-test-nb", 0, 0);
    asked("d.ask.dnsdomain", L"sake-test-x", 0, 0, 0, L"sake-test.example", 0);
    asked("d.ask.server.flags1", L"sake-test-server", 0, 0, 0, 0, 1);
    asked("d.ask.server.flags2", L"sake-test-server", 0, 0, 0, 0, 2);
    asked("d.ask.case", L"SAKE-TEST-SERVER", 0, 0, 0, 0, 0);
}

static void order(void) {
    CREDENTIAL c;
    CREDENTIAL **found;
    DWORD count, i, persist;
    for (persist = 2; persist <= 3; persist++) {
        clear(&c);
        c.target = persist == 2 ? L"sake-test-order:2" : L"sake-test-order:3";
        c.persist = persist;
        write("o.write", &c, 0);
    }
    clear(&c);
    c.target = L"sake-test-order:1";
    write("o.write", &c, 0);
    domain_credential("o.generic.certificate", L"sake-test-order-gc", 5, 0);
    list("o.list", L"sake-test-order*", 0);
    clear(&c);
    c.target = L"sake-test-order:2";
    c.persist = 2;
    write("o.rewrite", &c, 0);
    list("o.list.rewritten", L"sake-test-order*", 0);
    read("o.read.local", L"sake-test-order:2", 1, 0);
    read("o.read.flags2", L"sake-test-order:2", 1, 2);
    read("o.read.flags80000000", L"sake-test-order:2", 1, 0x80000000u);
    remove("o.delete.flags2", L"sake-test-order:2", 1, 2);
    SetLastError(MARK);
    count = 0;
    if (CredEnumerateW(0, 1, &count, &found)) {
        answer("o.all", 1);
        for (i = 0; i < count; i++) {
            const WCHAR *name = found[i]->target;
            DWORD at;
            for (at = 0; name[at] != 0; at++) {
                if (name[at] == 's' && name[at + 1] == 'a' && name[at + 2] == 'k' && name[at + 3] == 'e' && name[at + 4] == '-' && name[at + 5] == 't') {
                    number("o.all", ".type", found[i]->type);
                    field("o.all", ".target", name);
                    break;
                }
            }
        }
        CredFree(found);
    } else {
        answer("o.all", 0);
    }
    remove("o.delete.1", L"sake-test-order:1", 1, 0);
    remove("o.delete.2", L"sake-test-order:2", 1, 0);
    remove("o.delete.3", L"sake-test-order:3", 1, 0);
    remove("o.delete.gc", L"sake-test-order-gc", 5, 0);
}

static void ansi(void) {
    static char target[] = "sake-test-ansi:\xe9";
    static char user[] = "na\xefve";
    CREDENTIAL raw;
    CREDENTIAL *found = (CREDENTIAL *)(SIZE_T)1;
    DWORD i;
    BOOL returned;
    for (i = 0; i < sizeof(raw); i++) {
        ((volatile BYTE *)&raw)[i] = 0;
    }
    raw.type = 1;
    raw.target = (const WCHAR *)(const void *)target;
    raw.persist = 1;
    raw.user = (const WCHAR *)(const void *)user;
    SetLastError(MARK);
    answer("a.write", CredWriteA(&raw, 0));
    read("a.read.wide", L"SAKE-TEST-ANSI:\x00c9", 1, 0);
    SetLastError(MARK);
    returned = CredReadA(target, 1, 0, (void **)&found);
    answer("a.read", returned);
    if (returned) {
        bytes("a.read", ".target", (const BYTE *)found->target, 16);
        bytes("a.read", ".user", (const BYTE *)found->user, 5);
        CredFree(found);
    }
    SetLastError(MARK);
    answer("a.delete", CredDeleteA(target, 1, 0));
}

/* domain の種類の拒む名前と、名前の合わせ方と、順序と、旗。 */
static void rules(void) {
    DWORD type;
    CREDENTIAL c;
    static const char *const types[] = {"0", "1", "2", "3", "4", "5", "6"};
    domain_credential("r.plain", L"sake-test-plain", 2, L"plain");
    domain_credential("r.nouser", L"sake-test-nouser", 2, 0);
    domain_credential("r.emptyuser", L"sake-test-emptyuser", 2, L"");
    domain_credential("r.colon", L"sake-test:r", 2, L"plain");
    domain_credential("r.backslash", L"sake-test\\r", 2, L"plain");
    domain_credential("r.star", L"sake-test-*", 2, L"plain");
    domain_credential("r.visible.nouser", L"sake-test-visible", 4, 0);
    domain_credential("r.cert.nouser", L"sake-test-cert2", 3, 0);
    domain_credential("r.cert.colon", L"sake-test:cert", 3, L"@@BAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    domain_credential("r.generic.certificate.user", L"sake-test-gc", 5, L"domain\\name");
    domain_credential("r.generic.certificate.marshaled", L"sake-test-gc2", 5, L"@@BAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    for (type = 1; type <= 6; type++) {
        put(types[type]);
        read("r.read.colon", L"sake-test:zz", type, 0);
        put(types[type]);
        read("r.read.backslash", L"sake-test\\zz", type, 0);
    }
    list("r.list", L"sake-test*", 0);
    domain_credential("r.exact", L"deep.host.sake-test.example", 2, L"domain\\exact");
    domain_credential("r.outer", L"*.sake-test.example", 2, L"domain\\outer");
    domain_credential("r.inner", L"*.host.sake-test.example", 2, L"domain\\inner");
    asked("r.ask.deep", L"deep.host.sake-test.example", 0, 0, 0, 0, 0);
    asked("r.ask.other", L"other.host.sake-test.example", 0, 0, 0, 0, 0);
    asked("r.ask.twolevels", L"a.b.sake-test.example", 0, 0, 0, 0, 0);
    asked("r.ask.bare", L"sake-test.example", 0, 0, 0, 0, 0);
    asked("r.ask.suffix", L"xsake-test.example", 0, 0, 0, 0, 0);
    asked("r.ask.upper", L"DEEP.HOST.SAKE-TEST.EXAMPLE", 0, 0, 0, 0, 0);
    asked("r.ask.dnsonly", L"sake-test-plain", 0, L"deep.host.sake-test.example", 0, 0, 0);
    asked("r.ask.netbiosonly", L"sake-test-x", L"sake-test-plain", 0, 0, 0, 0);
    asked("r.ask.notarget", 0, L"sake-test-plain", L"sake-test-plain", 0, 0, 0);
    remove("r.x.exact", L"deep.host.sake-test.example", 2, 0);
    remove("r.x.outer", L"*.sake-test.example", 2, 0);
    remove("r.x.inner", L"*.host.sake-test.example", 2, 0);
    remove("r.x.plain", L"sake-test-plain", 2, 0);
    remove("r.x.nouser", L"sake-test-nouser", 2, 0);
    remove("r.x.emptyuser", L"sake-test-emptyuser", 2, 0);
    remove("r.x.visible", L"sake-test-visible", 4, 0);
    remove("r.x.cert2", L"sake-test-cert2", 3, 0);
    remove("r.x.certcolon", L"sake-test:cert", 3, 0);
    remove("r.x.gc", L"sake-test-gc", 5, 0);
    remove("r.x.gc2", L"sake-test-gc2", 5, 0);
    remove("r.x.a", L"sake-test:a", 1, 0);

    for (type = 0; type < 3; type++) {
        clear(&c);
        c.target = type == 0 ? L"sake-test-seq:b" : type == 1 ? L"sake-test-seq:c" : L"sake-test-seq:a";
        write("s.write", &c, 0);
    }
    list("s.list", L"sake-test-seq*", 0);
    clear(&c);
    c.target = L"SAKE-TEST-SEQ:B";
    write("s.rewrite", &c, 0);
    list("s.list.rewritten", L"sake-test-seq*", 0);
    read("s.read.flags4", L"sake-test-seq:a", 1, 4);
    remove("s.delete.flags80000000", L"sake-test-seq:a", 1, 0x80000000u);
    remove("s.delete.flags4", L"sake-test-seq:a", 1, 4);
    remove("s.delete.a", L"sake-test-seq:a", 1, 0);
    remove("s.delete.b", L"sake-test-seq:b", 1, 0);
    remove("s.delete.c", L"sake-test-seq:c", 1, 0);
}

/* domain の種類の「分野\名前」の形と、`*Session`・`*` と、残る種類の順序。 */
static void matching(void) {
    CREDENTIAL c;
    DWORD i;
    domain_credential("m.bs.a", L"sake-test-bs\\a", 2, L"domain\\a");
    read("m.read.other", L"sake-test-bs\\zz", 2, 0);
    read("m.read.bare", L"sake-test-bs", 2, 0);
    read("m.read.exact", L"SAKE-TEST-BS\\A", 2, 0);
    domain_credential("m.bs.b", L"sake-test-bs\\b", 2, L"domain\\b");
    read("m.read.two", L"sake-test-bs\\zz", 2, 0);
    read("m.read.two.a", L"sake-test-bs\\a", 2, 0);
    asked("m.ask.bs", L"sake-test-bs\\zz", 0, 0, 0, 0, 0);
    asked("m.ask.bs.bare", L"sake-test-bs", 0, 0, 0, 0, 0);
    asked("m.ask.bs.domain", L"sake-test-x", 0, 0, L"sake-test-bs", 0, 0);
    asked("m.ask.bs.server", L"sake-test-x", L"sake-test-bs", 0, 0, 0, 0);
    remove("m.delete.other", L"sake-test-bs\\zz", 2, 0);
    remove("m.x.bs.a", L"sake-test-bs\\a", 2, 0);
    remove("m.x.bs.b", L"sake-test-bs\\b", 2, 0);
    domain_credential("m.gbs", L"sake-test-gbs\\a", 1, 0);
    read("m.read.generic", L"sake-test-gbs\\zz", 1, 0);
    remove("m.x.gbs", L"sake-test-gbs\\a", 1, 0);

    domain_credential("m.dom", L"sake-test-dom.example", 2, L"domain\\dom");
    domain_credential("m.wild", L"*.sake-test-dom.example", 2, L"domain\\wild");
    domain_credential("m.short", L"sake-test-short", 2, L"domain\\short");
    asked("m.ask.dnsdomain", L"sake-test-x", 0, 0, 0, L"sake-test-dom.example", 0);
    asked("m.ask.nbdomain.short", L"sake-test-x", 0, 0, L"sake-test-short", 0, 0);
    asked("m.ask.both", L"sake-test-short", 0, L"sake-test-dom.example", 0, 0, 0);
    asked("m.ask.fqdn", L"sake-test-short.other.example", 0, 0, 0, 0, 0);
    asked("m.ask.under", L"h.sake-test-dom.example", 0, 0, 0, L"sake-test-dom.example", 0);
    domain_credential("m.session", L"*Session", 2, L"domain\\session");
    domain_credential("m.star", L"*", 2, L"domain\\star");
    domain_credential("m.dotstar", L"*.", 2, L"domain\\dotstar");
    domain_credential("m.midstar", L"sake-test*.example", 2, L"domain\\mid");
    asked("m.ask.session", L"sake-test-nothing", 0, 0, 0, 0, 0);
    read("m.read.nothing", L"sake-test-nothing", 2, 0);
    read("m.read.star", L"*", 2, 0);
    read("m.read.session", L"*Session", 2, 0);
    remove("m.x.session", L"*Session", 2, 0);
    asked("m.ask.star", L"sake-test-nothing", 0, 0, 0, 0, 0);
    remove("m.x.star", L"*", 2, 0);
    remove("m.x.dom", L"sake-test-dom.example", 2, 0);
    remove("m.x.wild", L"*.sake-test-dom.example", 2, 0);
    remove("m.x.short", L"sake-test-short", 2, 0);

    for (i = 0; i < 4; i++) {
        clear(&c);
        c.target = i == 0 ? L"sake-test-po:z" : i == 1 ? L"sake-test-po:x" : i == 2 ? L"sake-test-po:y" : L"sake-test-po:s";
        c.persist = i == 0 ? 3 : i == 3 ? 1 : 2;
        write("p.write", &c, 0);
    }
    list("p.list", L"sake-test-po*", 0);
    clear(&c);
    c.target = L"sake-test-po:z";
    c.persist = 3;
    write("p.rewrite", &c, 0);
    list("p.list.rewritten", L"sake-test-po*", 0);
    c.persist = 1;
    write("p.to.session", &c, 0);
    list("p.list.session", L"sake-test-po*", 0);
    c.persist = 2;
    write("p.to.local", &c, 0);
    list("p.list.local", L"sake-test-po*", 0);
    remove("p.x.x", L"sake-test-po:x", 1, 0);
    remove("p.x.y", L"sake-test-po:y", 1, 0);
    remove("p.x.z", L"sake-test-po:z", 1, 0);
    remove("p.x.s", L"sake-test-po:s", 1, 0);
}

/* 末尾の点と、domain の種類の一致の優先順。 */
static void precedence(void) {
    domain_credential("n.dot", L"sake-test-dot.example.", 2, L"domain\\dot");
    read("n.read.nodot", L"sake-test-dot.example", 2, 0);
    read("n.read.dot", L"sake-test-dot.example.", 2, 0);
    read("n.read.dots", L"sake-test-dot.example..", 2, 0);
    asked("n.ask.nodot", L"sake-test-dot.example", 0, 0, 0, 0, 0);
    asked("n.ask.dot", L"sake-test-dot.example.", 0, 0, 0, 0, 0);
    remove("n.x.dot", L"sake-test-dot.example", 2, 0);
    domain_credential("n.generic.dot", L"sake-test-gdot.", 1, 0);
    read("n.read.generic.nodot", L"sake-test-gdot", 1, 0);
    read("n.read.generic.dot", L"sake-test-gdot.", 1, 0);
    remove("n.x.gdot", L"sake-test-gdot.", 1, 0);
    domain_credential("n.short", L"sake-test-h", 2, L"domain\\short");
    domain_credential("n.wild", L"*.sake-test-p.example", 2, L"domain\\wild");
    domain_credential("n.session", L"*Session", 2, L"domain\\session");
    asked("n.ask.short.wild", L"sake-test-h.sake-test-p.example", 0, 0, 0, 0, 0);
    asked("n.ask.short.session", L"sake-test-h.other", 0, 0, 0, 0, 0);
    asked("n.ask.wild.session", L"z.sake-test-p.example", 0, 0, 0, 0, 0);
    asked("n.ask.slash.session", L"sake-test-h\\zz", 0, 0, 0, 0, 0);
    asked("n.ask.session.nobody", 0, L"sake-test-h", 0, 0, 0, 0);
    read("n.read.short.fqdn", L"sake-test-h.other", 2, 0);
    read("n.read.wild.fqdn", L"z.sake-test-p.example", 2, 0);
    read("n.read.wild.name", L"*.sake-test-p.example", 2, 0);
    domain_credential("n.full", L"sake-test-h.sake-test-p.example", 2, L"domain\\full");
    asked("n.ask.full", L"sake-test-h.sake-test-p.example", 0, 0, 0, 0, 0);
    asked("n.ask.short.only", L"sake-test-h", 0, 0, 0, 0, 0);
    remove("n.x.short", L"sake-test-h", 2, 0);
    asked("n.ask.short.gone", L"sake-test-h", 0, 0, 0, 0, 0);
    remove("n.x.full", L"sake-test-h.sake-test-p.example", 2, 0);
    remove("n.x.wild", L"*.sake-test-p.example", 2, 0);
    remove("n.x.session", L"*Session", 2, 0);
    domain_credential("n.visible.slash", L"sake-test-v\\a", 4, L"domain\\v");
    read("n.read.visible.slash", L"sake-test-v\\zz", 4, 0);
    remove("n.x.visible", L"sake-test-v\\a", 4, 0);
    domain_credential("n.gc.slash", L"sake-test-g5\\a", 5, 0);
    read("n.read.gc.slash", L"sake-test-g5\\zz", 5, 0);
    remove("n.x.gc", L"sake-test-g5\\a", 5, 0);
    domain_credential("n.slash.empty", L"\\sake-test", 2, L"domain\\e");
    domain_credential("n.slash.end", L"sake-test-e\\", 2, L"domain\\e");
    read("n.read.slash.end", L"sake-test-e", 2, 0);
    remove("n.x.slash.end", L"sake-test-e", 2, 0);

}

/* 同じ名前の種類ごとの扱いと、種類ごとの名前と利用者名の検査。 */
static void kinds(void) {
    DWORD type;
    CREDENTIAL c;
    static const WCHAR *const users[] = {L"domain\\", L"\\name", L"@", L"@name", L"name@", L"a\\b\\c", L"@@CCAAAAA0BA", L"@@BAAAAAAAAAAAAAAAAAAAAAAAAAAA", L"@@Z", L" ", L"domain\\name", L"plain"};
    static const char *const labels[] = {"u.end", "u.start", "u.at", "u.atname", "u.nameat", "u.twice", "u.username", "u.certificate", "u.broken", "u.space", "u.qualified", "u.plain"};
    static const WCHAR *const names[] = {L"sake-test:k", L"sake-test-*", L"*.sake-test-k", L"sake-test\\k", L"*", L"sake-test-k."};
    static const char *const kindsOfName[] = {"w.colon", "w.star", "w.dotstar", "w.slash", "w.only", "w.dot"};
    static const char *const types[] = {"0", "1", "2", "3", "4", "5", "6"};
    DWORD i;
    for (i = 0; i < sizeof(users) / sizeof(users[0]); i++) {
        for (type = 2; type <= 3; type++) {
            clear(&c);
            c.target = L"sake-test-u";
            c.type = type;
            c.user = users[i];
            put(types[type]);
            write(labels[i], &c, 0);
            remove(labels[i], L"sake-test-u", type, 0);
        }
    }
    for (i = 0; i < sizeof(names) / sizeof(names[0]); i++) {
        for (type = 3; type <= 5; type++) {
            clear(&c);
            c.target = names[i];
            c.type = type;
            c.user = type == 3 ? L"@@BAAAAAAAAAAAAAAAAAAAAAAAAAAA" : L"domain\\name";
            put(types[type]);
            write(kindsOfName[i], &c, 0);
            put(types[type]);
            read(kindsOfName[i], names[i], type, 0);
            put(types[type]);
            remove(kindsOfName[i], names[i], type, 0);
        }
    }
    clear(&c);
    c.target = L"sake-test-k3\\a";
    c.type = 3;
    c.user = L"@@BAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    c.size = 3;
    c.blob = (const BYTE *)"abc";
    write("k3.write", &c, 0);
    read("k3.read", L"sake-test-k3\\zz", 3, 0);
    read("k3.read.bare", L"sake-test-k3", 3, 0);
    asked("k3.ask", L"sake-test-k3", 0, 0, 0, 0, 0);
    remove("k3.delete", L"sake-test-k3", 3, 0);
    c.type = 2;
    c.user = L"plain";
    write("k2.odd", &c, 0);
    remove("k2.delete", L"sake-test-k3", 2, 0);

    for (type = 1; type <= 5; type++) {
        clear(&c);
        c.target = L"sake-test-all";
        c.type = type;
        c.user = type == 3 ? L"@@BAAAAAAAAAAAAAAAAAAAAAAAAAAA" : L"domain\\name";
        put(types[type]);
        write("all.write", &c, 0);
    }
    asked("all.ask", L"sake-test-all", 0, 0, 0, 0, 0);
    asked("all.ask.flags1", L"sake-test-all", 0, 0, 0, 0, 1);
    remove("all.delete2", L"sake-test-all", 2, 0);
    asked("all.ask.no2", L"sake-test-all", 0, 0, 0, 0, 0);
    remove("all.delete3", L"sake-test-all", 3, 0);
    asked("all.ask.no3", L"sake-test-all", 0, 0, 0, 0, 0);
    remove("all.delete1", L"sake-test-all", 1, 0);
    remove("all.delete4", L"sake-test-all", 4, 0);
    remove("all.delete5", L"sake-test-all", 5, 0);

    clear(&c);
    c.type = 2;
    c.user = L"plain";
    c.target = L"sake-test-mix.sake-test-m.example";
    write("mix.full", &c, 0);
    c.type = 3;
    c.user = L"@@BAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    c.target = L"*.sake-test-m.example";
    write("mix.wild", &c, 0);
    asked("mix.ask", L"sake-test-mix.sake-test-m.example", 0, 0, 0, 0, 0);
    remove("mix.x.full", L"sake-test-mix.sake-test-m.example", 2, 0);
    remove("mix.x.wild", L"*.sake-test-m.example", 3, 0);
}

/* 種類の違う同じ名前が同じ置き場を使うかと、domain の種類の blob と、利用者名の残りの形。 */
static void shared(void) {
    CREDENTIAL c;
    DWORD type, other, i;
    static const char *const types[] = {"0", "1", "2", "3", "4", "5"};
    static const WCHAR *const users[] = {L"a\\b@c", L"a@b@c", L" name ", L"a b\\c d", L"name@ ", L"x\\ ", L"a b\\c", L"a\\c d", L"a \\c", L"a\\ c", L" a\\b", L"a\\b ", L"a@b c", L"a b@c", L"a.b\\c", L"a_b\\c", L"a*b\\c", L"a:b\\c", L"a/b\\c", L"a\\c*", L"a\\c:", L"a@b.c.", L"a@b\\c"};
    static const char *const labels[] = {"v.slashat", "v.twoat", "v.padded", "v.spaces", "v.atspace", "v.slashspace", "v.domspace", "v.namespace", "v.domtrail", "v.namelead", "v.domlead", "v.nametrail", "v.atdomspace", "v.atuserspace", "v.domdot", "v.domunder", "v.domstar", "v.domcolon", "v.domfslash", "v.namestar", "v.namecolon", "v.atdot", "v.atslash"};
    for (type = 1; type <= 5; type++) {
        for (other = 1; other <= 5; other++) {
            if (type == other) {
                continue;
            }
            for (i = 0; i < 2; i++) {
                clear(&c);
                c.target = L"sake-test-pair";
                c.type = i == 0 ? type : other;
                c.user = c.type == 3 ? L"@@BAAAAAAAAAAAAAAAAAAAAAAAAAAA" : L"domain\\name";
                put(types[type]);
                put(types[other]);
                write(".pair.write", &c, 0);
            }
            put(types[type]);
            put(types[other]);
            list(".pair.list", L"sake-test-pair", 0);
            remove("pair.x", L"sake-test-pair", type, 0);
            remove("pair.x", L"sake-test-pair", other, 0);
        }
    }
    for (type = 2; type <= 3; type++) {
        clear(&c);
        c.target = L"sake-test-blob";
        c.type = type;
        c.user = L"@@BAAAAAAAAAAAAAAAAAAAAAAAAAAA";
        c.size = 4;
        c.blob = (const BYTE *)"a\0b\0";
        put(types[type]);
        write(".blob.write", &c, 0);
        put(types[type]);
        read(".blob.read", L"sake-test-blob", type, 0);
        asked("blob.ask", L"sake-test-blob", 0, 0, 0, 0, 0);
        list("blob.list", L"sake-test-blob", 0);
        remove("blob.x", L"sake-test-blob", type, 0);
    }
    for (i = 0; i < sizeof(users) / sizeof(users[0]); i++) {
        clear(&c);
        c.target = L"sake-test-u";
        c.type = 2;
        c.user = users[i];
        write(labels[i], &c, 0);
        read(labels[i], L"sake-test-u", 2, 0);
        remove(labels[i], L"sake-test-u", 2, 0);
    }
}

/* 属性のキーワードと domain の対象の長さ、末尾そのものと `*.` の形、残りの種類の利用者の名前。 */
static void rest(void) {
    static WCHAR longname[400];
    static const DWORD lengths[] = {255, 256, 257, 337, 338};
    static const char *const names[] = {"255", "256", "257", "337", "338"};
    static const WCHAR *const users[] = {0, L"", L" ", L"domain\\", L"@name", L"@@Z"};
    static const char *const labels[] = {"y.null", "y.empty", "y.space", "y.end", "y.atname", "y.broken"};
    static const DWORD kinds[] = {1, 4, 5};
    static const char *const kind_names[] = {"1", "4", "5"};
    CREDENTIAL c;
    ATTRIBUTE attribute;
    DWORD i, j;
    for (i = 0; i < 3; i++) {
        for (j = 0; j < 399; j++) {
            ((volatile WCHAR *)longname)[j] = 'k';
        }
        longname[lengths[i]] = 0;
        clear(&c);
        attribute.keyword = longname;
        attribute.flags = 0;
        attribute.size = 0;
        attribute.value = 0;
        c.count = 1;
        c.attributes = &attribute;
        put(names[i]);
        write("y.keyword", &c, 0);
    }
    remove("y.keyword.delete", L"sake-test:a", 1, 0);
    for (i = 3; i < 5; i++) {
        for (j = 0; j < 399; j++) {
            ((volatile WCHAR *)longname)[j] = 'k';
        }
        longname[0] = 's';
        longname[lengths[i]] = 0;
        put(names[i]);
        domain_credential("y.domain", longname, 2, L"plain");
        put(names[i]);
        remove("y.domain.delete", longname, 2, 0);
    }
    domain_credential("y.wild", L"*.sake-test-w.example", 2, L"plain");
    asked("y.ask.suffix", L"sake-test-w.example", 0, 0, 0, 0, 0);
    asked("y.ask.dotsuffix", L".sake-test-w.example", 0, 0, 0, 0, 0);
    remove("y.x.wild", L"*.sake-test-w.example", 2, 0);
    for (i = 0; i < 3; i++) {
        for (j = 0; j < sizeof(users) / sizeof(users[0]); j++) {
            clear(&c);
            c.target = L"sake-test-y";
            c.type = kinds[i];
            c.user = users[j];
            put(kind_names[i]);
            write(labels[j], &c, 0);
            put(kind_names[i]);
            remove(labels[j], L"sake-test-y", kinds[i], 0);
        }
    }
}

/* 利用者の名前の使えない字と、domain の対象の長さと形、問いの名前の形。 */
static void characters(void) {
    static const char marks[] = " !\"#$%&'()*+,-./:;<=>?@[\\]^`{|}~";
    static const DWORD lengths[] = {80, 81, 255, 256, 257, 258, 336};
    static const char *const names[] = {"80", "81", "255", "256", "257", "258", "336"};
    static const WCHAR *const targets[] = {L".a", L"a..b", L"a b", L"a/b", L"a?b", L"a\"b", L"a<b", L"a|b", L"a%b", L"a,b", L"a;b", L"a=b", L"a+b", L"a[b", L"a@b", L"a\\b\\c", L"a\\b:c", L"a\\b*", L"a\\*"};
    static const char *const target_labels[] = {"t.dotlead", "t.dotdot", "t.space", "t.fslash", "t.question", "t.quote", "t.less", "t.bar", "t.percent", "t.comma", "t.semicolon", "t.equals", "t.plus", "t.bracket", "t.at", "t.twoslash", "t.usercolon", "t.userstar", "t.useronlystar"};
    static const WCHAR *const forms[] = {L"?X\\c", L"a\\?X", L"?X@c", L"a@?X", L"p?Xq"};
    static WCHAR text[16];
    static WCHAR longname[600];
    static WCHAR user[600];
    DWORD i, j, k;
    for (i = 0; marks[i] != 0; i++) {
        put("c.");
        unit((DWORD)marks[i]);
        for (j = 0; j < 5; j++) {
            DWORD at = 0;
            for (k = 0; forms[j][k] != 0; k++) {
                if (forms[j][k] == '?') {
                    text[at++] = (WCHAR)marks[i];
                    k++;
                } else {
                    text[at++] = forms[j][k];
                }
            }
            text[at] = 0;
            {
                CREDENTIAL c;
                BOOL returned;
                clear(&c);
                c.target = L"sake-test-c";
                c.type = 2;
                c.user = text;
                returned = CredWriteW(&c, 0);
                put(returned ? " 1" : " 0");
            }
        }
        put("\r\n");
    }
    remove("c.x", L"sake-test-c", 2, 0);
    for (i = 0; i < sizeof(targets) / sizeof(targets[0]); i++) {
        domain_credential(target_labels[i], targets[i], 2, L"plain");
        remove(target_labels[i], targets[i], 2, 0);
    }
    for (i = 0; i < sizeof(lengths) / sizeof(lengths[0]); i++) {
        for (j = 0; j < 599; j++) {
            ((volatile WCHAR *)longname)[j] = 'h';
        }
        longname[0] = 's';
        longname[lengths[i]] = 0;
        put(names[i]);
        domain_credential("l.domain", longname, 2, L"plain");
        put(names[i]);
        remove("l.domain.delete", longname, 2, 0);
        for (j = 0; j < 599; j++) {
            ((volatile WCHAR *)user)[j] = 'u';
        }
        user[1] = '\\';
        user[2 + lengths[i]] = 0;
        put(names[i]);
        domain_credential("l.name", L"sake-test-l", 2, user);
        for (j = 0; j < 599; j++) {
            ((volatile WCHAR *)user)[j] = 'u';
        }
        user[lengths[i]] = '\\';
        user[lengths[i] + 1] = 'n';
        user[lengths[i] + 2] = 0;
        put(names[i]);
        domain_credential("l.dom", L"sake-test-l", 2, user);
    }
    remove("l.x", L"sake-test-l", 2, 0);
    asked("q.colon", L"sake-test:q", 0, 0, 0, 0, 0);
    asked("q.star", L"sake-test*", 0, 0, 0, 0, 0);
    asked("q.onlystar", L"*", 0, 0, 0, 0, 0);
    asked("q.dotstar", L"*.sake-test.example", 0, 0, 0, 0, 0);
    asked("q.backlead", L"\\sake-test", 0, 0, 0, 0, 0);
    asked("q.backtrail", L"sake-test\\", 0, 0, 0, 0, 0);
    asked("q.space", L"sake test", 0, 0, 0, 0, 0);
    asked("q.dotdot", L"sake..test", 0, 0, 0, 0, 0);
    asked("q.empty", L"", 0, 0, 0, 0, 0);
    read("q.read.dotlead", L".sake-test", 2, 0);
}

/* 利用者の名前の部分ごとの長さと形、domain の対象の区切りの長さ。 */
static void parts(void) {
    static const WCHAR *const users[] = {L"c.d\\e", L"a\\c.d", L"a\\.c", L"a\\c.", L"a\\..", L"a\\. .", L"p_q", L"a@b_c", L"a@_", L"a@b!c", L"a@1", L"a@b..c", L"a@.b", L"a@b.", L"a@-b", L"a.b@c", L"\x00e9", L"a\\\x00e9", L"\x00e9\\a", L"a@\x00e9", L"p\tq", L"a\\c\td", L".p", L"p.", L"a\\c@d", L"a@b@c.d"};
    static const DWORD lengths[] = {15, 16, 63, 64, 255, 256, 257};
    static const char *const names[] = {"15", "16", "63", "64", "255", "256", "257"};
    static WCHAR text[600];
    CREDENTIAL c;
    DWORD i, j;
    for (i = 0; i < sizeof(users) / sizeof(users[0]); i++) {
        clear(&c);
        c.target = L"sake-test-c";
        c.type = 2;
        c.user = users[i];
        line("m.user.index", i);
        write("m.user", &c, 0);
    }
    remove("m.x", L"sake-test-c", 2, 0);
    for (i = 0; i < sizeof(lengths) / sizeof(lengths[0]); i++) {
        DWORD form;
        for (form = 0; form < 6; form++) {
            static const char *const forms[] = {".plain", ".domain", ".atuser", ".atlabel", ".label", ".dotted"};
            DWORD n = lengths[i];
            for (j = 0; j < 599; j++) {
                ((volatile WCHAR *)text)[j] = 'h';
            }
            text[n] = 0;
            if (form == 1) {
                text[n] = '\\';
                text[n + 1] = 'n';
                text[n + 2] = 0;
            } else if (form == 2) {
                text[n] = '@';
                text[n + 1] = 'd';
                text[n + 2] = 0;
            } else if (form == 3) {
                text[0] = 'u';
                text[1] = '@';
                text[n + 2] = 0;
                ((volatile WCHAR *)text)[n] = 'h';
                ((volatile WCHAR *)text)[n + 1] = 'h';
            } else if (form == 5) {
                for (j = 40; j < n; j += 41) {
                    text[j] = '.';
                }
            }
            put(names[i]);
            if (form < 4) {
                clear(&c);
                c.target = L"sake-test-c";
                c.type = 2;
                c.user = text;
                write(forms[form], &c, 0);
            } else {
                text[0] = 's';
                domain_credential(forms[form], text, 2, L"plain");
                put(names[i]);
                remove(forms[form], text, 2, 0);
            }
        }
    }
    remove("m.x2", L"sake-test-c", 2, 0);
    asked("m.ask.starx", L"*x", 0, 0, 0, 0, 0);
    asked("m.ask.dot", L".", 0, 0, 0, 0, 0);
    asked("m.ask.star2", L"**.a", 0, 0, 0, 0, 0);
}

/* 点で区切った名前全体の長さの境 (domain の対象と、利用者の `@` の後と `\` の前)。 */
static void totals(void) {
    static const DWORD lengths[] = {128, 252, 253, 254};
    static const char *const names[] = {"128", "252", "253", "254"};
    static WCHAR text[600];
    CREDENTIAL c;
    DWORD i, j, form;
    for (i = 0; i < sizeof(lengths) / sizeof(lengths[0]); i++) {
        for (form = 0; form < 3; form++) {
            static const char *const forms[] = {".target", ".atdomain", ".domain"};
            DWORD n = lengths[i];
            DWORD from = form == 1 ? 2 : 0;
            for (j = 0; j < 599; j++) {
                ((volatile WCHAR *)text)[j] = 'h';
            }
            for (j = 40; j < n; j += 41) {
                text[from + j] = '.';
            }
            text[from + n] = 0;
            put(names[i]);
            if (form == 0) {
                text[0] = 's';
                domain_credential(forms[form], text, 2, L"plain");
                put(names[i]);
                remove(forms[form], text, 2, 0);
                continue;
            }
            if (form == 1) {
                text[0] = 'u';
                text[1] = '@';
            } else {
                text[n] = '\\';
                text[n + 1] = 'n';
                text[n + 2] = 0;
            }
            clear(&c);
            c.target = L"sake-test-c";
            c.type = 2;
            c.user = text;
            write(forms[form], &c, 0);
        }
    }
    remove("o.x", L"sake-test-c", 2, 0);
}

/* 利用者の名前の末尾の点の扱い。 */
static void stored_users(void) {
    static const WCHAR *const users[] = {L"a.\\c", L"a\\c.", L"p.", L"a@b@c.d.", L"x.y.@z"};
    static const char *const labels[] = {"z.domaindot", "z.namedot", "z.plaindot", "z.maildot", "z.localdot"};
    DWORD i, type;
    for (i = 0; i < sizeof(users) / sizeof(users[0]); i++) {
        for (type = 2; type <= 4; type += 2) {
            CREDENTIAL c;
            clear(&c);
            c.target = L"sake-test-z";
            c.type = type;
            c.user = users[i];
            write(labels[i], &c, 0);
            read(labels[i], L"sake-test-z", type, 0);
            remove(labels[i], L"sake-test-z", type, 0);
        }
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

    remove("delete.a", L"SAKE-TEST:a", 1, 0);
    remove("delete.a.again", L"sake-test:a", 1, 0);
    remove("delete.b", L"sake-test:b", 2, 0);
    remove("delete.server", L"sake-test-server", 2, 0);
    for (i = 3; i <= 6; i++) {
        remove("delete.c", L"sake-test:c", i, 0);
    }
    list("list.after", L"sake-test*", 0);
    domains();
    list("list.domains", L"sake-test*", 0);
    order();
    ansi();
    limits();
    rules();
    matching();
    precedence();
    kinds();
    shared();
    rest();
    characters();
    parts();
    totals();
    stored_users();
    remove("x.backslash", L"sake-test\\r", 2, 0);
    remove("x.server", L"sake-test-server", 2, 0);
    remove("x.server2", L"sake-test-server2", 2, 0);
    remove("x.colon", L"sake-test:d", 2, 0);
    remove("x.at", L"sake-test-at", 2, 0);
    remove("x.cert", L"sake-test-cert", 3, 0);
    remove("x.ext", L"sake-test-ext", 6, 0);
    remove("x.wild", L"*.sake-test.example", 2, 0);
    remove("x.netbios", L"sake-test-nb\\*", 2, 0);
    remove("x.host", L"host.sake-test.example", 4, 0);
    list("x.after", L"sake-test*", 0);

    ExitProcess(42);
}
