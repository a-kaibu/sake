/*
 * dnsapi の DnsValidateName_A・_UTF8 と、DnsRecordCompare・CopyEx・SetCompare・SetCopyEx・SetDetach。
 *
 * 行は `<場面> =<返り値>` で、複写は続く行にレコードごとの `型 長さ 旗 寿命 予約 名前 データ`。
 */
#include "row.h"

typedef unsigned short WORD;
typedef unsigned char BYTE;
typedef unsigned short WCHAR;

typedef struct record {
    struct record *next;
    void *name;
    WORD type;
    WORD length;
    DWORD flags;
    DWORD ttl;
    DWORD reserved;
    unsigned char data[1];
} RECORD;

typedef struct {
    struct record *next;
    void *name;
    WORD type;
    WORD length;
    DWORD flags;
    DWORD ttl;
    DWORD reserved;
    DWORD data[12];
} BUILT;

IMPORT long WINAPI DnsValidateName_A(const char *name, int format);
IMPORT long WINAPI DnsValidateName_UTF8(const char *name, int format);
IMPORT int WINAPI DnsRecordCompare(RECORD *first, RECORD *second);
IMPORT RECORD *WINAPI DnsRecordCopyEx(RECORD *record, int in, int out_set);
IMPORT int WINAPI DnsRecordSetCompare(RECORD *first, RECORD *second, RECORD **only_first, RECORD **only_second);
IMPORT RECORD *WINAPI DnsRecordSetCopyEx(RECORD *set, int in, int out_set);
IMPORT RECORD *WINAPI DnsRecordSetDetach(RECORD *set);
IMPORT void WINAPI DnsRecordListFree(RECORD *list, int kind);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT DWORD WINAPI GetLastError(void);

/* 文字列の番地の値を書く。版が W なら UTF-16、他はバイト。 */
static void text(const void *at, int wide) {
    if (at == 0) {
        add('-');
        return;
    }
    add('"');
    for (DWORD i = 0; i < 64; i++) {
        DWORD unit = wide ? ((const WCHAR *)at)[i] : ((const unsigned char *)at)[i];
        if (unit == 0) {
            break;
        }
        if (unit >= 0x20 && unit < 0x7f) {
            add((char)unit);
        } else {
            add('<');
            add_number(unit);
            add('>');
        }
    }
    add('"');
}

static void dump(const char *label, const RECORD *record, int wide) {
    for (int index = 0; record != 0 && index < 8; record = record->next, index++) {
        add_text(label);
        add(' ');
        add_number(record->type);
        add(' ');
        add_number(record->length);
        add(' ');
        add_number(record->flags);
        add(' ');
        add_number(record->ttl);
        add(' ');
        add_number(record->reserved);
        add(' ');
        text(record->name, wide);
        const unsigned char *data = record->data;
        DWORD first = *(const DWORD *)data;
        switch (record->type) {
        case 5: case 12: case 15:
            add(' ');
            text((const void *)first, wide);
            if (record->type == 15) {
                add(' ');
                add_number(*(const WORD *)(data + 4));
            }
            break;
        case 14:
            add(' ');
            text((const void *)first, wide);
            add(' ');
            text((const void *)((const DWORD *)data)[1], wide);
            break;
        case 33:
            add(' ');
            text((const void *)first, wide);
            for (int i = 0; i < 3; i++) {
                add(' ');
                add_number(((const WORD *)(data + 4))[i]);
            }
            break;
        case 6:
            add(' ');
            text((const void *)first, wide);
            add(' ');
            text((const void *)((const DWORD *)data)[1], wide);
            for (int i = 0; i < 5; i++) {
                add(' ');
                add_number(((const DWORD *)data)[2 + i]);
            }
            break;
        case 16:
            add(' ');
            add_number(first);
            for (DWORD i = 0; i < first && i < 4; i++) {
                add(' ');
                text((const void *)((const DWORD *)data)[1 + i], wide);
            }
            break;
        default:
            add(' ');
            for (DWORD i = 0; i < record->length && i < 24; i++) {
                add_hex(data[i], 2);
            }
        }
        finish();
    }
}

static BUILT made[16];
static int used;

static BUILT *make(int type, int charset, void *name, DWORD length, const DWORD *data) {
    BUILT *record = &made[used++ % 16];
    record->next = 0;
    record->name = name;
    record->type = (WORD)type;
    record->length = (WORD)length;
    record->flags = (DWORD)charset << 3;
    record->ttl = 600;
    record->reserved = 0;
    for (int i = 0; i < 12; i++) {
        record->data[i] = data != 0 && (DWORD)i * 4 < ((length + 3) & ~3u) ? data[i] : 0;
    }
    return record;
}

#define R(x) ((RECORD *)(x))

static WCHAR name_w[] = L"Host.example.com";
static WCHAR name_wdot[] = L"host.example.com.";
static WCHAR other_w[] = L"other.example.com";
static WCHAR buf_w[] = L"host.example.com";
static WCHAR buf_t[] = L"target.example.com";
static WCHAR buf_t2[] = L"target.example.com";
static WCHAR up_t[] = L"TARGET.example.com";
static WCHAR dot_t[] = L"target.example.com.";
static WCHAR accent_a[] = L"h\x00e9.com";
static WCHAR accent_b[] = L"h\x00c9.com";
static WCHAR lone[] = L"a\xd800\x4e00.com";
static char name_a[] = "Host.example.com";
static char name_au[] = "h\xc3\xa9.com";
static char name_au_upper[] = "h\xc3\x89.com";
static char name_ansi[] = "h\xe9.com";
static BYTE blob[8] = {1, 2, 3, 4, 5, 6, 7, 8};
static const DWORD address[1] = {0x01020304};
static const DWORD address2[1] = {0x01020305};

static void result(const char *label, DWORD value) {
    add_text(label);
    add_text(" =");
    add_number(value);
    finish();
}

static BUILT *chain(int count, BUILT **records) {
    for (int i = 0; i + 1 < count; i++) {
        records[i]->next = R(records[i + 1]);
    }
    return records[0];
}

static void set_case(const char *label, BUILT *a, BUILT *b) {
    RECORD *first = 0, *second = 0;
    add_text(label);
    add_text(" =");
    add_number((DWORD)DnsRecordSetCompare(R(a), R(b), &first, &second));
    finish();
    const BUILT *named = a != 0 ? a : b;
    int wide = named != 0 && (named->flags >> 3 & 3) == 1;
    dump(label, first, wide);
    dump(label, second, wide);
}

static void pair(const char *label, BUILT *a, BUILT *b) {
    add_text(label);
    add_text(" =");
    add_number((DWORD)DnsRecordCompare(R(a), R(b)));
    finish();
}

static void detach_pair(const char *label, BUILT *a, BUILT *b) {
    a->next = R(b);
    add_text(label);
    add_text(" =");
    add_number(DnsRecordSetDetach(R(a)) == R(b));
    finish();
}

static void detach_case(const char *label, int count, const WORD *types, void *const *names, const DWORD *sections) {
    used = 0;
    BUILT *records[6];
    for (int i = 0; i < count; i++) {
        records[i] = make(types[i], 1, names[i], 4, address);
        records[i]->flags |= sections[i];
        if (i > 0) {
            records[i - 1]->next = R(records[i]);
        }
    }
    RECORD *got = DnsRecordSetDetach(R(records[0]));
    add_text(label);
    add_text(" =");
    int which = 0xff;
    for (int i = 0; i < count; i++) {
        if (got == R(records[i])) {
            which = i;
        }
    }
    add_number((DWORD)which);
    add(' ');
    for (int i = 0; i < count; i++) {
        add(records[i]->next == 0 ? '0' : '1');
    }
    finish();
}

static void validate(const char *label, const char *name) {
    for (int format = 0; format < 8; format++) {
        SetLastError(MARK);
        long a = DnsValidateName_A(name, format);
        DWORD error_a = GetLastError();
        SetLastError(MARK);
        long u = DnsValidateName_UTF8(name, format);
        DWORD error_u = GetLastError();
        add_text(label);
        add(' ');
        add_number((DWORD)format);
        add_text(" =");
        add_number((DWORD)a);
        add_error(error_a);
        add(' ');
        add_number((DWORD)u);
        add_error(error_u);
        finish();
    }
}

static void validations(void) {
    validate("plain", "host.example.com");
    validate("bad", "ho st.com");
    validate("under", "_srv.example.com");
    validate("ansi", "h\xe9.com");
    validate("utf8", "h\xc3\xa9.com");
    validate("label", "h\xc3\xa9");
    validate("mixed", "h\xc3\xa9 _");
    validate("starred", "*.h\xc3\xa9");
    validate("service", "_\xc3\xa9._tcp");
    validate("empty", "");
    validate("number", "a.123");
    validate("star", "*.a");
    add_text("null a=");
    add_number((DWORD)DnsValidateName_A(0, 1));
    add_text(" u=");
    add_number((DWORD)DnsValidateName_UTF8(0, 1));
    finish();
}

static void comparisons(void) {
    used = 0;
    pair("same", make(1, 1, name_w, 4, address), make(1, 1, name_w, 4, address));
    pair("dot", make(1, 1, name_w, 4, address), make(1, 1, name_wdot, 4, address));
    pair("accent", make(1, 1, accent_a, 4, address), make(1, 1, accent_b, 4, address));
    pair("data", make(1, 1, name_w, 4, address), make(1, 1, name_w, 4, address2));
    pair("length", make(1, 1, name_w, 4, address), make(1, 1, name_w, 8, address));
    pair("type", make(1, 1, name_w, 4, address), make(2, 1, name_w, 4, address));
    for (int bit = 0; bit < 32; bit++) {
        used = 0;
        BUILT *a = make(1, 1, name_w, 4, address);
        BUILT *b = make(1, 1, name_w, 4, address);
        b->flags ^= 1u << bit;
        b->ttl = 1;
        b->reserved = 7;
        add_text("bit");
        add_number((DWORD)bit);
        add_text(" =");
        add_number((DWORD)DnsRecordCompare(R(a), R(b)));
        finish();
    }
    used = 0;
    pair("first-wide", make(1, 1, L"Ha", 4, address), make(1, 3, L"Ha", 4, address));
    pair("first-wide-differ", make(1, 1, L"Ha", 4, address), make(1, 3, L"Hb", 4, address));
    pair("first-ansi", make(1, 3, L"Ha", 4, address), make(1, 1, L"Hb", 4, address));
    pair("first-narrow", make(1, 3, name_a, 4, address), make(1, 2, name_a, 4, address));
    pair("zero-utf8", make(1, 0, name_au, 4, address), make(1, 0, name_au_upper, 4, address));
    pair("ansi-accent", make(1, 3, name_ansi, 4, address), make(1, 3, "h\xc9.com", 4, address));
    pair("bad-utf8", make(1, 2, name_ansi, 4, address), make(1, 2, name_ansi, 4, address));
    pair("bad-utf8-differ", make(1, 2, name_ansi, 4, address), make(1, 2, "h\xe8.com", 4, address));
    pair("noname", make(1, 1, 0, 4, address), make(1, 1, 0, 4, address));
    pair("onename", make(1, 1, 0, 4, address), make(1, 1, L"", 4, address));

    static const WORD types[] = {2, 5, 12, 14, 15, 17, 18, 21, 33, 6, 39, 36, 30, 10, 11, 99};
    for (int i = 0; i < 16; i++) {
        used = 0;
        DWORD a[7] = {(DWORD)buf_t, 0, 1, 2, 3, 4, 5}, b[7] = {(DWORD)up_t, 0, 1, 2, 3, 4, 5}, c[7] = {(DWORD)dot_t, 0, 1, 2, 3, 4, 5};
        if (types[i] == 14 || types[i] == 17 || types[i] == 6) {
            a[1] = b[1] = c[1] = (DWORD)buf_t;
        }
        add_text("n");
        add_number(types[i]);
        add_text(" =");
        add_number((DWORD)DnsRecordCompare(R(make(types[i], 1, name_w, 28, a)), R(make(types[i], 1, name_w, 28, b))));
        add_number((DWORD)DnsRecordCompare(R(make(types[i], 1, name_w, 28, a)), R(make(types[i], 1, name_w, 28, c))));
        DWORD d[7] = {(DWORD)buf_t2, a[1], 1, 2, 3, 4, 5};
        add_number((DWORD)DnsRecordCompare(R(make(types[i], 1, name_w, 28, a)), R(make(types[i], 1, name_w, 28, d))));
        finish();
    }
    static const WORD texts[] = {13, 16, 19, 20};
    for (int i = 0; i < 4; i++) {
        used = 0;
        DWORD a[2] = {1, (DWORD)buf_t}, b[2] = {1, (DWORD)buf_t2}, c[2] = {1, (DWORD)up_t}, d[3] = {2, (DWORD)buf_t, (DWORD)buf_t};
        add_text("s");
        add_number(texts[i]);
        add_text(" =");
        add_number((DWORD)DnsRecordCompare(R(make(texts[i], 1, name_w, 8, a)), R(make(texts[i], 1, name_w, 8, b))));
        add_number((DWORD)DnsRecordCompare(R(make(texts[i], 1, name_w, 8, a)), R(make(texts[i], 1, name_w, 8, c))));
        add_number((DWORD)DnsRecordCompare(R(make(texts[i], 1, name_w, 8, a)), R(make(texts[i], 1, name_w, 12, d))));
        finish();
    }
    for (int slot = 1; slot <= 4; slot++) {
        used = 0;
        DWORD a[5] = {0}, b[5] = {0}, c[5] = {0};
        for (int j = 1; j <= 4; j++) {
            a[j] = b[j] = c[j] = (DWORD)buf_t;
        }
        b[slot] = (DWORD)up_t;
        c[slot] = (DWORD)dot_t;
        add_text("naptr");
        add_number((DWORD)slot);
        add_text(" =");
        add_number((DWORD)DnsRecordCompare(R(make(35, 1, name_w, 20, a)), R(make(35, 1, name_w, 20, b))));
        add_number((DWORD)DnsRecordCompare(R(make(35, 1, name_w, 20, a)), R(make(35, 1, name_w, 20, c))));
        finish();
    }
}

/* 中の長さの欄を持つ型。長さ 40 の二つで、データのバイトを一つずつ変えて比べる。 */
static void layout(WORD type, DWORD a[12]) {
    for (int j = 0; j < 12; j++) {
        a[j] = 0x01010101 * (DWORD)(j + 1);
    }
    if (type == 10 || type == 49 || type == 41) {
        a[0] = 6;
    } else if (type == 25 || type == 43 || type == 48 || type == 52 || type == 47 || type == 51) {
        a[1] = 6;
    } else if (type == 50) {
        a[1] = 2 | 3 << 8 | 4 << 16;
    } else if (type == 24 || type == 46) {
        a[4] = 6 << 16;
        a[5] = (DWORD)buf_t;
    } else if (type == 65281) {
        a[3] = 2;
    }
    if (type == 47) {
        a[0] = (DWORD)buf_t;
    }
    if (type == 249 || type == 250) {
        a[0] = (DWORD)buf_t;
        a[1] = a[2] = a[3] = (DWORD)blob;
        a[7] = 6 | 6 << 16;
        a[8] = 6;
        a[9] = 1;
    }
}

static void variable(void) {
    static const WORD types[] = {1, 28, 10, 24, 25, 41, 43, 46, 47, 48, 49, 50, 51, 52, 249, 250, 65281};
    for (int i = 0; i < 17; i++) {
        WORD type = types[i];
        DWORD a[12];
        layout(type, a);
        used = 0;
        BUILT *source = make(type, 1, name_w, 40, a);
        RECORD *copy = DnsRecordCopyEx(R(source), 1, 1);
        add_text("v");
        add_number(type);
        add_text(" =");
        if (copy != 0) {
            add_number(copy->length);
            add(' ');
            add_number(copy->flags);
            add(' ');
            const DWORD *words = (const DWORD *)copy->data;
            for (int j = 0; j < 10 && (DWORD)j * 4 < copy->length; j++) {
                add(words[j] == a[j] ? 's' : 'c');
            }
            add(' ');
            add_number((DWORD)DnsRecordCompare(R(source), copy));
            DnsRecordListFree(copy, 1);
        }
        add(' ');
        for (int byte = 0; byte < 40; byte++) {
            used = 2;
            BUILT *first = make(type, 1, name_w, 40, a);
            BUILT *second = make(type, 1, name_w, 40, a);
            DWORD value = a[byte / 4];
            if (value == (DWORD)buf_t || value == (DWORD)blob) {
                add('p');
                continue;
            }
            ((unsigned char *)second->data)[byte] ^= 1;
            add(DnsRecordCompare(R(first), R(second)) ? '-' : 'x');
        }
        add(' ');
        add_number((DWORD)DnsRecordCompare(R(make(type, 1, name_w, 40, a)), R(make(type, 1, name_w, 36, a))));
        finish();
    }
}

static void copied(const char *label, int type, int charset, void *name, DWORD length, const DWORD *data, int in, int to) {
    used = 0;
    RECORD *copy = DnsRecordCopyEx(R(make(type, charset, name, length, data)), in, to);
    add_text(label);
    add_text(" =");
    if (copy == 0) {
        add('0');
        finish();
        return;
    }
    add('1');
    finish();
    dump(label, copy, to == 1);
    DnsRecordListFree(copy, 1);
}

static void copies(void) {
    DWORD one[12] = {(DWORD)buf_t, 10, 7, 8, 9, 10, 11};
    DWORD two[12] = {(DWORD)accent_a, (DWORD)buf_t, 1, 2, 3, 4, 5};
    DWORD txt[12] = {0, (DWORD)buf_t, (DWORD)accent_a, (DWORD)buf_t};
    DWORD empty[12] = {0};
    static const DWORD two_bytes[2] = {0x44434241, 0x48474645};
    DWORD sur[1] = {(DWORD)lone};
    for (int to = 0; to < 5; to++) {
        char tag[4] = {'m', (char)('0' + to), 0, 0};
        copied(tag, 15, 1, accent_a, 8, one, 1, to);
    }
    copied("a0", 1, 1, name_w, 0, address, 1, 1);
    copied("a2", 1, 1, name_w, 2, address, 1, 1);
    copied("aaaa4", 28, 1, name_w, 4, address, 1, 1);
    copied("cname", 5, 1, name_w, 40, one, 1, 2);
    copied("srv", 33, 1, name_w, 40, one, 1, 1);
    copied("soa", 6, 1, name_w, 40, two, 1, 2);
    copied("minfo", 14, 1, name_w, 40, two, 1, 1);
    for (DWORD count = 0; count < 4; count++) {
        txt[0] = count;
        char tag[5] = {'t', 'x', 't', (char)('0' + count), 0};
        copied(tag, 16, 1, name_w, 40, txt, 1, 2);
    }
    copied("raw", 99, 1, name_w, 5, two_bytes, 1, 1);
    copied("cname-null", 5, 1, name_w, 4, empty, 1, 1);
    copied("minfo-null", 14, 1, name_w, 8, empty, 1, 1);
    copied("noname", 1, 1, 0, 4, address, 1, 1);
    copied("charset0-in0", 1, 0, name_w, 4, address, 0, 1);
    copied("charset0-in1", 1, 0, name_w, 4, address, 1, 1);
    copied("charset0-utf8", 1, 0, name_au, 4, address, 2, 1);
    copied("bad-utf8", 1, 0, name_ansi, 4, address, 2, 1);
    copied("own-charset", 1, 2, name_au, 4, address, 3, 1);
    copied("lone-utf8", 5, 1, name_w, 4, sur, 1, 2);
    copied("lone-ansi", 5, 1, name_w, 4, sur, 1, 3);
    used = 0;
    BUILT *marked = make(1, 1, name_w, 4, address);
    marked->flags = 0xffffffef;
    marked->reserved = 0x1234;
    marked->next = R(marked);
    RECORD *copy = DnsRecordCopyEx(R(marked), 1, 2);
    dump("flags", copy, 0);
}

static void pointers(const char *label, const RECORD *record) {
    const void *previous = 0;
    add_text(label);
    for (int i = 0; record != 0 && i < 8; record = record->next, i++) {
        add(' ');
        add(record->name == previous ? '=' : '+');
        add_number(record->flags);
        previous = record->name;
    }
    finish();
}

static void share_case(const char *label, void *a, void *b, void *c, int to) {
    used = 0;
    BUILT *r[3];
    r[0] = make(1, 1, a, 4, address);
    r[1] = make(5, 1, b, 4, 0);
    r[2] = make(1, 1, c, 4, address);
    r[1]->data[0] = (DWORD)buf_t;
    RECORD *copy = DnsRecordSetCopyEx(R(chain(3, r)), 1, to);
    pointers(label, copy);
    dump(label, copy, to == 1);
}

static void set_copies(void) {
    share_case("samebuf", name_w, name_w, name_w, 1);
    share_case("sametext", name_w, buf_w, name_w, 2);
    share_case("nulls", 0, 0, name_w, 1);
    share_case("mid", name_w, 0, name_w, 3);
    result("setcopy-null", (DWORD)DnsRecordSetCopyEx(0, 1, 1));
    result("setcopy-bad", (DWORD)DnsRecordSetCopyEx(R(made), 1, 0));
}

static void sets(void) {
    used = 0;
    BUILT *p = make(1, 1, name_w, 4, address);
    BUILT *q = make(1, 1, name_w, 4, address2);
    BUILT *s = make(1, 1, name_w, 4, address2);
    BUILT *t = make(1, 1, name_wdot, 4, address);
    t->ttl = 5;
    p->next = R(q);
    s->next = R(t);
    set_case("order", p, s);
    result("noout", (DWORD)DnsRecordSetCompare(R(p), R(q), 0, 0));
    set_case("empty-first", 0, s);
    set_case("empty-second", p, 0);
    set_case("empty-both", 0, 0);
    used = 0;
    BUILT *r[3];
    r[0] = make(1, 1, name_w, 4, address);
    r[1] = make(1, 1, name_w, 4, address);
    set_case("twice", chain(2, r), make(1, 1, name_w, 4, address));
    set_case("once", make(1, 1, name_w, 4, address), chain(2, r));
    used = 0;
    r[0] = make(1, 1, name_w, 4, address);
    r[1] = make(1, 1, name_w, 4, address2);
    r[2] = make(1, 1, other_w, 4, address);
    set_case("part", chain(3, r), make(1, 1, name_w, 4, address2));
    used = 0;
    BUILT *zero = make(1, 0, name_a, 4, address);
    set_case("charset0", zero, make(1, 0, name_a, 4, address2));
    used = 0;
    set_case("utf8", make(1, 2, name_au, 4, address), make(1, 2, name_au_upper, 4, address2));
}

static void detaches(void) {
    static const WORD a[] = {1, 1, 1, 1}, aab[] = {1, 1, 28, 28}, abb[] = {1, 28, 28, 28}, aba[] = {1, 28, 1, 1};
    static void *const same[] = {name_w, name_w, name_w, name_w};
    static void *const two[] = {name_w, name_w, other_w, other_w};
    static void *const middle[] = {name_w, 0, name_w, other_w};
    static const DWORD none[] = {0, 0, 0, 0}, split[] = {1, 1, 3, 3};
    for (int count = 1; count <= 4; count++) {
        char tag[3] = {'d', (char)('0' + count), 0};
        detach_case(tag, count, a, same, none);
    }
    detach_case("aab", 4, aab, same, none);
    detach_case("abb", 4, abb, same, none);
    detach_case("aba", 4, aba, same, none);
    detach_case("names", 4, a, two, none);
    detach_case("middle", 4, a, middle, none);
    detach_case("section", 4, a, same, split);
    result("detach-null", (DWORD)DnsRecordSetDetach(0));
    used = 0;
    BUILT *b = make(1, 1, name_w, 4, address);
    b->flags |= 4;
    detach_pair("delete", make(1, 1, name_w, 4, address), b);
    detach_pair("charset", make(1, 1, L"Ha", 4, address), make(1, 3, L"Ha", 4, address));
    detach_pair("charset-differ", make(1, 1, L"Ha", 4, address), make(1, 3, L"Hb", 4, address));
    detach_pair("dot", make(1, 1, name_w, 4, address), make(1, 1, name_wdot, 4, address));
    detach_pair("onename", make(1, 1, 0, 4, address), make(1, 1, name_w, 4, address));
    detach_pair("thenno", make(1, 1, name_w, 4, address), make(1, 1, 0, 4, address));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    validations();
    comparisons();
    variable();
    copies();
    set_copies();
    sets();
    detaches();
    ExitProcess(42);
}
