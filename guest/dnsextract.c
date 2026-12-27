/*
 * dnsapi の DnsExtractRecordsFromMessage_W・_UTF8 が、電文から作るレコードの並び。
 *
 * 一行目は `<電文>.<版> =<返り値> <出力先>` で、続く行はレコードごとの `名前 型 長さ 旗 寿命 予約 データ`。
 * 出力先は、触れていなければ untouched、NULL なら null、他は records。
 */
#include "row.h"

typedef unsigned short WORD;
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

IMPORT long WINAPI DnsExtractRecordsFromMessage_W(const unsigned char *message, WORD length, RECORD **records);
IMPORT long WINAPI DnsExtractRecordsFromMessage_UTF8(const unsigned char *message, WORD length, RECORD **records);
IMPORT void WINAPI DnsRecordListFree(RECORD *list, int kind);
IMPORT void WINAPI DnsFree(void *data, int kind);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT DWORD WINAPI GetLastError(void);

#include "dnsextract_data.h"

static unsigned char input[1200];

static DWORD word(const unsigned char *at) {
    return at[0] | ((DWORD)at[1] << 8);
}

static DWORD dword(const unsigned char *at) {
    return word(at) | (word(at + 2) << 16);
}

/* 文字列の番地の値を書く。版が W なら UTF-16、他はバイト。 */
static void text(const void *at, int wide) {
    if (at == 0) {
        add('-');
        return;
    }
    add('"');
    if (wide) {
        const WCHAR *unit = at;
        for (; *unit != 0; unit++) {
            if (*unit >= 0x20 && *unit < 0x7f) {
                add((char)*unit);
            } else {
                add('<');
                add_number(*unit);
                add('>');
            }
        }
    } else {
        const unsigned char *byte = at;
        for (; *byte != 0; byte++) {
            if (*byte >= 0x20 && *byte < 0x7f) {
                add((char)*byte);
            } else {
                add('<');
                add_number(*byte);
                add('>');
            }
        }
    }
    add('"');
}

static void *pointer(const unsigned char *at) {
    return (void *)dword(at);
}

static void hex_data(const unsigned char *at, DWORD length) {
    for (DWORD index = 0; index < length && index < 64; index++) {
        add_hex(at[index], 2);
    }
}

static void names(const unsigned char *data, int count, int wide) {
    for (int index = 0; index < count; index++) {
        add(' ');
        text(pointer(data + 4 * index), wide);
    }
}

static void data_of(const RECORD *record, int wide) {
    const unsigned char *data = record->data;
    switch (record->type) {
    case 2: case 3: case 4: case 5: case 7: case 8: case 9: case 12:
        names(data, 1, wide);
        break;
    case 14: case 17:
        names(data, 2, wide);
        break;
    case 15: case 18: case 21:
        names(data, 1, wide);
        add(' ');
        add_number(word(data + 4));
        break;
    case 33:
        names(data, 1, wide);
        add(' ');
        add_number(word(data + 4));
        add(' ');
        add_number(word(data + 6));
        add(' ');
        add_number(word(data + 8));
        break;
    case 6:
        names(data, 2, wide);
        for (int index = 0; index < 5; index++) {
            add(' ');
            add_number(dword(data + 8 + 4 * index));
        }
        break;
    case 13: case 16: case 19: case 20: {
        DWORD count = dword(data);
        add(' ');
        add_number(count);
        for (DWORD index = 0; index < count && index < 16; index++) {
            add(' ');
            text(pointer(data + 4 + 4 * index), wide);
        }
        break;
    }
    case 35:
        add(' ');
        add_number(word(data));
        add(' ');
        add_number(word(data + 2));
        names(data + 4, 4, wide);
        break;
    case 46:
        add(' ');
        hex_data(data, 20);
        names(data + 20, 1, wide);
        add(' ');
        hex_data(data + 24, record->length - 24);
        break;
    case 249: case 250: {
        DWORD packet = record->type == 249 ? data[32] : data[34];
        DWORD first = record->type == 249 ? word(data + 28) : word(data + 30);
        DWORD second = record->type == 249 ? word(data + 30) : word(data + 32);
        for (int at = 0; at < 4; at++) {
            add(' ');
            add_number(dword(data + 4 * at) != 0);
        }
        add(' ');
        if (dword(data + 4) != 0) {
            hex_data(pointer(data + 4), packet);
        }
        add(' ');
        if (dword(data + 8) != 0) {
            hex_data(pointer(data + 8), record->type == 249 ? word(data + 28) : word(data + 30));
        }
        add(' ');
        if (dword(data + 12) != 0) {
            hex_data(pointer(data + 12), record->type == 249 ? word(data + 30) : word(data + 32));
        }
        add(' ');
        add_number(first);
        add_number(second);
        add(' ');
        hex_data(data + 16, record->length - 16);
        break;
    }
    case 39:
        names(data, 1, wide);
        break;

    case 65282:
        add(' ');
        hex_data(data, 12);
        names(data + 12, 1, wide);
        break;
    case 47:
        names(data, 1, wide);
        add(' ');
        hex_data(data + 4, record->length - 4);
        break;
    default:
        add(' ');
        hex_data(data, record->length);
        break;
    }
}

static void extract(const struct message *message, int wide) {
    RECORD *records = (RECORD *)0x5555;
    for (DWORD at = 0; at < message->length; at++) {
        input[at] = message->bytes[at];
    }
    add_text(message->label);
    add_text(wide ? ".w" : ".u");
    SetLastError(MARK);
    long status = wide ? DnsExtractRecordsFromMessage_W(input, message->length, &records)
                       : DnsExtractRecordsFromMessage_UTF8(input, message->length, &records);
    DWORD error = GetLastError();
    add('=');
    add_number((DWORD)status);
    add_error(error);
    add_text(records == (RECORD *)0x5555 ? " untouched" : records == 0 ? " null" : " records");
    finish();
    if (records == (RECORD *)0x5555) {
        return;
    }
    for (RECORD *record = records; record != 0; record = record->next) {
        add(' ');
        text(record->name, wide);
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
        data_of(record, wide);
        finish();
    }
    if (message->length & 1) {
        DnsRecordListFree(records, 1);
    } else {
        DnsFree(records, 1);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (DWORD at = 0; at < sizeof(MESSAGES) / sizeof(MESSAGES[0]); at++) {
        extract(&MESSAGES[at], 1);
        extract(&MESSAGES[at], 0);
    }
    DnsFree(0, 0);
    DnsRecordListFree(0, 1);
    add_text("freed");
    finish();
    ExitProcess(42);
}
