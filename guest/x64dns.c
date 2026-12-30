/* x64 の dnsapi: DNS_RECORD の番地の欄は 8 バイトで、見出しは 32 バイト。型ごとのデータの番地の欄は 8 バイトに揃う。
 * 複写した wDataLength と中身、比較、組の分け方と比較、電文からのレコードを書く。 */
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
    union {
        DWORD words[24];
        void *pointers[12];
        BYTE bytes[96];
    } data;
} RECORD;

IMPORT int WINAPI DnsRecordCompare(RECORD *first, RECORD *second);
IMPORT RECORD *WINAPI DnsRecordCopyEx(RECORD *record, int in, int out_set);
IMPORT int WINAPI DnsRecordSetCompare(RECORD *first, RECORD *second, RECORD **only_first, RECORD **only_second);
IMPORT RECORD *WINAPI DnsRecordSetCopyEx(RECORD *set, int in, int out_set);
IMPORT RECORD *WINAPI DnsRecordSetDetach(RECORD *set);
IMPORT void WINAPI DnsRecordListFree(RECORD *list, int kind);
IMPORT void WINAPI DnsFree(void *data, int kind);
IMPORT long WINAPI DnsExtractRecordsFromMessage_W(const BYTE *message, WORD length, RECORD **records);
IMPORT long WINAPI DnsExtractRecordsFromMessage_UTF8(const BYTE *message, WORD length, RECORD **records);
IMPORT BOOL WINAPI DnsNameCompare_A(const char *left, const char *right);
IMPORT BOOL WINAPI DnsNameCompare_W(const WCHAR *left, const WCHAR *right);
IMPORT long WINAPI DnsValidateName_A(const char *name, int format);
IMPORT long WINAPI DnsValidateName_UTF8(const char *name, int format);
IMPORT long WINAPI DnsValidateName_W(const WCHAR *name, int format);

static WCHAR owner[] = L"Host.example.com";
static WCHAR target[] = L"target.example.com";
static WCHAR second[] = L"second.example.com";
static BYTE blob[64];

static RECORD made[8];
static int used;

static RECORD *make(int type, DWORD length) {
    RECORD *record = &made[used++ % 8];
    for (unsigned i = 0; i < sizeof(*record) / 4; i++) {
        ((DWORD *)record)[i] = 0;
    }
    record->name = owner;
    record->type = (WORD)type;
    record->length = (WORD)length;
    record->flags = 1 << 3;
    record->ttl = 600;
    return record;
}

static void number(const char *label, DWORD value) {
    add_text(label);
    add(' ');
    add_number(value);
}

/* 型 `type` のデータの位置 `at` が番地の欄なら、指すものの種類 (1: 名前、2: バイト)。 */
static int pointing(int type, DWORD at) {
    switch (type) {
    case 5: case 39: case 15: case 33: case 47: return at == 0;
    case 6: case 14: return at == 0 || at == 8;
    case 16: return at == 8 || at == 16;
    case 35: return at >= 8 && at <= 32;
    case 46: return at == 24;
    case 249: case 250: return at == 0 ? 1 : at <= 24 ? 2 : 0;
    default: return 0;
    }
}

/* 番地は値を書かず、指すものの中身を書く。wDataLength の内だけを読む。 */
static void dump(const char *label, const RECORD *record) {
    add_text(label);
    if (record == 0) {
        add_text(" null");
        finish();
        return;
    }
    number(" t", record->type);
    number(" n", record->length);
    number(" f", record->flags);
    add(' ');
    int wide = (record->flags >> 3 & 3) == 1;
    DWORD i = 0;
    while (i < record->length && i < 64) {
        int kind = i % 8 == 0 ? pointing(record->type, i) : 0;
        if (kind == 0) {
            add_hex(record->data.bytes[i], 2);
            i++;
            continue;
        }
        const BYTE *to = *(const BYTE *const *)(record->data.bytes + i);
        add('[');
        if (to == 0) {
            add_text("null");
        } else if (kind == 2) {
            for (int j = 0; j < 4; j++) add_hex(to[j], 2);
        } else {
            for (int j = 0; j < 40; j++) {
                DWORD unit = wide ? ((const WCHAR *)to)[j] : to[j];
                if (unit == 0) break;
                add((char)unit);
            }
        }
        add(']');
        i += 8;
    }
    finish();
}

/* 型ごとのデータを作る。番地の欄は x64 の並び。 */
static RECORD *typed(int type) {
    RECORD *r = make(type, 0);
    switch (type) {
    case 1: r->length = 4; r->data.words[0] = 0x04030201; break;
    case 28: r->length = 16; r->data.words[0] = 1; r->data.words[3] = 2; break;
    case 5: case 39: r->length = 8; r->data.pointers[0] = target; break;
    case 6: r->length = 40; r->data.pointers[0] = target; r->data.pointers[1] = second; for (int i = 4; i < 9; i++) r->data.words[i] = (DWORD)i; break;
    case 14: r->length = 16; r->data.pointers[0] = target; r->data.pointers[1] = second; break;
    case 15: r->length = 16; r->data.pointers[0] = target; r->data.words[2] = 10; break;
    case 16: r->length = 24; r->data.words[0] = 2; r->data.pointers[1] = target; r->data.pointers[2] = second; break;
    case 33: r->length = 16; r->data.pointers[0] = target; r->data.words[2] = 0x00020001; r->data.words[3] = 80; break;
    case 35: r->length = 40; r->data.words[0] = 0x00020001; for (int i = 1; i < 5; i++) r->data.pointers[i] = i == 4 ? second : target; break;
    case 46: r->length = 48; r->data.words[0] = 1; r->data.words[4] = 6 << 16; r->data.pointers[3] = target; r->data.words[8] = 0x61616161; break;
    case 47: r->length = 24; r->data.pointers[0] = target; r->data.words[2] = 6; r->data.words[3] = 0x41414141; break;
    case 249: r->length = 64; r->data.pointers[0] = target; r->data.pointers[1] = blob; r->data.pointers[2] = blob; r->data.pointers[3] = blob; r->data.words[11] = 6 | 6 << 16; r->data.words[12] = 6; break;
    case 250: r->length = 64; r->data.pointers[0] = target; r->data.pointers[1] = blob; r->data.pointers[2] = blob; r->data.pointers[3] = blob; r->data.words[11] = 6 << 16; r->data.words[12] = 6; break;
    default: r->length = 5; r->data.words[0] = 0x44434241; break;
    }
    return r;
}

static void copies(void) {
    static const WORD types[] = {1, 28, 5, 39, 6, 14, 15, 16, 33, 35, 46, 47, 249, 250, 99};
    for (unsigned i = 0; i < sizeof(types) / sizeof(types[0]); i++) {
        used = 0;
        RECORD *source = typed(types[i]);
        RECORD *again = typed(types[i]);
        add_text("same");
        number("", types[i]);
        add(' ');
        add_number((DWORD)DnsRecordCompare(source, again));
        finish();
        for (int to = 1; to <= 2; to++) {
            RECORD *copy = DnsRecordCopyEx(source, 1, to);
            dump(to == 1 ? "copyW" : "copyU", copy);
            if (copy != 0) {
                number("equal", to == 1 ? (DWORD)DnsRecordCompare(source, copy) : 2u);
                finish();
                DnsRecordListFree(copy, 1);
            }
        }
    }
}

/* TKEY と TSIG の複写の wDataLength。 */
static void keyed_lengths(void) {
    for (int type = 249; type <= 250; type++) {
        for (DWORD length = 56; length <= 80; length += 8) {
            used = 0;
            RECORD *source = typed(type);
            source->length = (WORD)length;
            RECORD *copy = DnsRecordCopyEx(source, 1, 1);
            number("keyed", (DWORD)type);
            number("", length);
            number("", copy == 0 ? 0 : copy->length);
            finish();
        }
    }
}

static void sets(void) {
    used = 0;
    RECORD *a = typed(1);
    RECORD *b = typed(1);
    b->data.words[0] = 9;
    RECORD *c = typed(5);
    a->next = b;
    b->next = c;
    RECORD *copy = DnsRecordSetCopyEx(a, 1, 1);
    for (RECORD *r = copy; r != 0; r = r->next) {
        dump("set", r);
    }
    RECORD *rest = DnsRecordSetDetach(a);
    number("detach", rest == c);
    number(" cut", b->next == 0);
    finish();
    used = 0;
    a = typed(1);
    b = typed(1);
    b->data.words[0] = 9;
    RECORD *only_a = 0, *only_b = 0;
    number("compare", (DWORD)DnsRecordSetCompare(a, b, &only_a, &only_b));
    finish();
    dump("onlyA", only_a);
    dump("onlyB", only_b);
}

static const BYTE message[] = {1, 0, 0x80, 0x00, 0, 0, 4, 0, 0, 0, 0, 0,
    4, 'h', 'o', 's', 't', 0, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 1, 2, 3, 4,
    4, 'h', 'o', 's', 't', 0, 0, 15, 0, 1, 0, 0, 0, 60, 0, 6, 0, 10, 2, 'm', 'x', 0,
    4, 'h', 'o', 's', 't', 0, 0, 16, 0, 1, 0, 0, 0, 60, 0, 6, 2, 'a', 'b', 2, 'c', 'd',
    4, 'h', 'o', 's', 't', 0, 0, 6, 0, 1, 0, 0, 0, 60, 0, 26, 1, 'a', 0, 1, 'b', 0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0, 5};

static void extracted(const char *label, long status, RECORD *records) {
    number(label, (DWORD)status);
    finish();
    for (RECORD *r = records; r != 0; r = r->next) {
        dump(label, r);
    }
}

static void extracts(void) {
    RECORD *records = 0;
    long status = DnsExtractRecordsFromMessage_W(message, sizeof(message), &records);
    extracted("extractW", status, records);
    DnsRecordListFree(records, 1);
    records = 0;
    status = DnsExtractRecordsFromMessage_UTF8(message, sizeof(message), &records);
    extracted("extractU", status, records);
    while (records != 0) {
        RECORD *next = records->next;
        DnsFree(records, 0);
        records = next;
    }
}

static void names(void) {
    number("nameA", DnsNameCompare_A("Host.Example.com", "host.example.com."));
    number(" nameW", DnsNameCompare_W(owner, target));
    number(" validA", (DWORD)DnsValidateName_A("host.example.com", 1));
    number(" validU", (DWORD)DnsValidateName_UTF8("ho st.com", 1));
    number(" validW", (DWORD)DnsValidateName_W(owner, 0));
    finish();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    names();
    copies();
    keyed_lengths();
    sets();
    extracts();
    ExitProcess(42);
}
