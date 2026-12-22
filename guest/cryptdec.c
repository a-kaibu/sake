/*
 * crypt32 の CryptStringToBinaryA・CryptStringToBinaryW。
 *
 * 答えの書き方: `<答え> <長さ>,<飛ばした字の数>,<使った書式> <バイトの十六進>`。長さは 0x5555 (入れ物の大きさ 256 を渡す呼び出しは 256)、
 * 飛ばした数と書式は 0x7777・0x6666 を先に入れておく。各呼び出しの前に最後のエラーを 1234 にし、変わっていれば `!<16 進>` を足す。
 *
 * - s<番号>.<書式>=: 手で選んだ文字列を書式 0 から e で読む。`S` は CRYPT_STRING_STRICT を足した答え。W の答えが A と違えば ` W` と
 *   W の答えを足す。
 * - e<書いた書式>.<長さ>.<読む書式>=: CryptBinaryToStringA の文字列を読み戻す。
 * - b・h<番号>=: 7 つの字を長さ 1 から 4 まで並べた全ての文字列を、BASE64 と HEX で読む格子。
 * - c.*: 字の一覧 (0x01 から 0xFF を一つ挟んで、読めた字とその答え)。
 * - r<書式>.<入れ物の大きさ>: `##` で埋めた入れ物の大きさを変えた答えと、入れ物の中身。
 * - x.*: 引数の NULL と長さ。
 */
#include "cryptrow.h"

IMPORT BOOL WINAPI CryptStringToBinaryA(const char *text, DWORD count, DWORD flags, unsigned char *bytes, DWORD *size, DWORD *skip, DWORD *used);
IMPORT BOOL WINAPI CryptStringToBinaryW(const WCHAR *text, DWORD count, DWORD flags, unsigned char *bytes, DWORD *size, DWORD *skip, DWORD *used);

#define ROOM 256u
#define LONG_TEXT 1024u
#define STRICT 0x20000000u

typedef struct {
    BOOL answer;
    DWORD size;
    DWORD skip;
    DWORD used;
    DWORD error;
    unsigned char bytes[ROOM];
} RESULT;

static RESULT narrow, wide;
static WCHAR units[LONG_TEXT];

static void read_a(const char *text, DWORD count, DWORD flags, DWORD capacity, int ask) {
    DWORD i;
    for (i = 0; i < ROOM; i++) {
        narrow.bytes[i] = '#';
    }
    narrow.size = capacity;
    narrow.skip = 0x7777;
    narrow.used = 0x6666;
    SetLastError(MARK);
    narrow.answer = CryptStringToBinaryA(text, count, flags, ask ? NULL : narrow.bytes, &narrow.size, &narrow.skip, &narrow.used);
    narrow.error = GetLastError();
}

static void read_w(const WCHAR *text, DWORD count, DWORD flags, DWORD capacity, int ask) {
    DWORD i;
    for (i = 0; i < ROOM; i++) {
        wide.bytes[i] = '#';
    }
    wide.size = capacity;
    wide.skip = 0x7777;
    wide.used = 0x6666;
    SetLastError(MARK);
    wide.answer = CryptStringToBinaryW(text, count, flags, ask ? NULL : wide.bytes, &wide.size, &wide.skip, &wide.used);
    wide.error = GetLastError();
}

static void add_answer(const RESULT *got) {
    DWORD last = 0;
    DWORD i;
    add((char)('0' + got->answer));
    add_text(" ");
    add_number(got->size);
    add_text(",");
    add_number(got->skip);
    add_text(",");
    add_number(got->used);
    add_error(got->error);
    for (i = 0; i < ROOM; i++) {
        if (got->bytes[i] != '#') {
            last = i + 1;
        }
    }
    if (last != 0) {
        add_text(" ");
    }
    for (i = 0; i < last; i++) {
        add_hex(got->bytes[i], 2);
    }
}

static int alike(void) {
    DWORD i;
    if (narrow.answer != wide.answer || narrow.size != wide.size || narrow.skip != wide.skip || narrow.used != wide.used || narrow.error != wide.error) {
        return 0;
    }
    for (i = 0; i < ROOM; i++) {
        if (narrow.bytes[i] != wide.bytes[i]) {
            return 0;
        }
    }
    return 1;
}

static void widen(const char *text) {
    DWORD i = 0;
    do {
        units[i] = (unsigned char)text[i];
    } while (text[i++] != 0);
}

/* 入れ物の無い呼び出しと在る呼び出しの答え。 */
static void both(const char *text, DWORD count, DWORD flags) {
    int ask;
    widen(text);
    for (ask = 1; ask >= 0; ask--) {
        read_a(text, count, flags, ask ? 0x5555u : ROOM, ask);
        read_w(units, count, flags, ask ? 0x5555u : ROOM, ask);
        add_answer(&narrow);
        if (!alike()) {
            add_text(" W ");
            add_answer(&wide);
        }
        if (ask) {
            add_text(" / ");
        }
    }
    finish();
}

static const char *const TEXTS[] = {
    "AQgP",
    "AQgPFh0=",
    "AQgPFg==",
    "AQgPFg=",
    "AQgPFg",
    "AQgPF",
    "AQgP====",
    "AQgPFg==AQgP",
    "AQgPFg==\r\n",
    "AQgPFg==\r\n x",
    " \t\r\nAQ gP\r\n",
    "AQ\vgP",
    "AQ\fgP",
    "AQ-_",
    "AQ-_FQ",
    "AQ+_",
    "AQ-_FQ==",
    "AQ!P",
    "=",
    "====",
    " ",
    "\r\n",
    "01 08 0f",
    "01080f",
    "01080F16",
    "0108 0f",
    "0 1",
    "01-08,0f",
    "01:08",
    "0x01",
    "01 08 0",
    "01 08 xx",
    " 01",
    "01 ",
    "0000\t01 08 0f",
    "0000    01 08 0f 16                                        ....",
    "0000\t01 08 0f 16   ....\r\n0010\t17\r\n",
    "0000    01 08\r\n",
    "01 08 0f 16   ....\r\n",
    "-----BEGIN CERTIFICATE-----\r\nAQgP\r\n-----END CERTIFICATE-----\r\n",
    "junk\r\n-----BEGIN CERTIFICATE-----\r\nAQgP\r\n-----END CERTIFICATE-----\r\ntail",
    "junk-----BEGIN CERTIFICATE-----AQgP-----END CERTIFICATE-----",
    "-----BEGIN X-----\nAQgP\n-----END Y-----",
    "-----BEGIN NEW CERTIFICATE REQUEST-----\nAQgP\n-----END NEW CERTIFICATE REQUEST-----\n",
    "-----BEGIN X509 CRL-----\nAQgP\n-----END X509 CRL-----\n",
    "-----BEGIN-----\nAQgP\n-----END-----",
    "-----BEGIN -----\nAQgP\n-----END -----",
    "-----BEGIN X-----\nAQgP\n",
    "-----BEGIN X-----\nAQgP\n-----END X",
    "-----BEGIN X-----\nAQgP\n-----END",
    "-----BEGIN X----\nAQgP\n-----END X-----",
    "----BEGIN X-----\nAQgP\n-----END X-----",
    "-----BEGIN X-----\n\n-----END X-----",
    "-----BEGIN X-----\nA!gP\n-----END X-----",
    "-----BEGIN X-----\nAQ-_\n-----END X-----",
    "-----BEGIN X-----\n01 08\n-----END X-----",
    "-----BEGIN X-----\nK: v\n\nAQgP\n-----END X-----",
    "-----begin X-----\nAQgP\n-----end X-----",
    "-----BEGIN X-----\nAQgP\n-----END X-----\n-----BEGIN X-----\nFh0k\n-----END X-----\n",
    "xyz",
    "\x82\xa0",
};
#define TEXT_COUNT (sizeof(TEXTS) / sizeof(TEXTS[0]))

static void grid(char mark, const char *alphabet, DWORD format) {
    DWORD size, total = 7, number = 0, i, j;
    for (size = 1; size <= 4; size++) {
        for (i = 0; i < total; i++) {
            char text[5];
            DWORD rest = i;
            for (j = size; j-- > 0;) {
                text[j] = alphabet[rest % 7u];
                rest /= 7u;
            }
            text[size] = 0;
            read_a(text, 0, format, ROOM, 0);
            add(mark);
            add_number(number++);
            add_text("=");
            for (j = 0; j < size; j++) {
                add_unit((unsigned char)text[j]);
            }
            add_text(" ");
            add_answer(&narrow);
            finish();
        }
        total *= 7u;
    }
}

/* 字 0x01 から 0xFF を `head` と `tail` の間に置き、読めた字と、その答え。続く同じ答えは一つにまとめる。 */
static void every(const char *label, const char *head, const char *tail, DWORD format) {
    DWORD unit, i;
    char text[16];
    DWORD at = length(head);
    for (i = 0; i < at; i++) {
        text[i] = head[i];
    }
    for (i = 0; i <= length(tail); i++) {
        text[at + 1 + i] = tail[i];
    }
    add_text("c.");
    add_text(label);
    add_text("=");
    for (unit = 1; unit < 256; unit++) {
        text[at] = (char)unit;
        read_a(text, 0, format, ROOM, 0);
        if (narrow.answer) {
            add_text(" ");
            add_hex(unit, 2);
            add_text(":");
            for (i = 0; i < narrow.size; i++) {
                add_hex(narrow.bytes[i], 2);
            }
            add_text(",");
            add_number(narrow.used);
        }
    }
    finish();
}

static void rooms(const char *text, DWORD format, DWORD most) {
    DWORD capacity;
    widen(text);
    for (capacity = 0; capacity <= most; capacity++) {
        read_a(text, 0, format, capacity, 0);
        read_w(units, 0, format, capacity, 0);
        add_text("r");
        add_number(format);
        add_text(".");
        add_number(capacity);
        add_text("=");
        add_answer(&narrow);
        if (!alike()) {
            add_text(" W ");
            add_answer(&wide);
        }
        finish();
    }
}

static void counted(const char *label, const char *text, DWORD count, DWORD format) {
    add_text("x.");
    add_text(label);
    add_text(".");
    add_number(format);
    add_text("=");
    both(text, count, format);
}

static void wide_units(void) {
    static const WCHAR FULL[] = {0xFF21, 'Q', 'g', 'P', 0};
    static const WCHAR HIGH[] = {0x141, 'Q', 'g', 'P', 0};
    static const WCHAR HEXED[] = {0x130, '1', 0};
    static const WCHAR SPACED[] = {'A', 'Q', 0x3000, 'g', 'P', 0};
    static const WCHAR *const ALL[] = {FULL, HIGH, HEXED, SPACED};
    DWORD i, format;
    for (i = 0; i < 4; i++) {
        for (format = 1; format < 14; format++) {
            read_w(ALL[i], 0, format, ROOM, 0);
            add_text("w");
            add_number(i);
            add_text(".");
            add_number(format);
            add_text("=");
            add_answer(&wide);
            finish();
        }
    }
}

static void nulls(void) {
    DWORD size = 0x5555, skip = 0x7777, used = 0x6666;
    DWORD answer;
    SetLastError(MARK);
    answer = (DWORD)CryptStringToBinaryA(NULL, 0, 1, NULL, &size, &skip, &used);
    line("n.text", answer);
    line("n.text.error", GetLastError());
    line("n.text.size", size);
    line("n.text.skip", skip);
    line("n.text.used", used);
    SetLastError(MARK);
    line("n.text.w", (DWORD)CryptStringToBinaryW(NULL, 0, 1, NULL, &size, &skip, &used));
    line("n.text.w.error", GetLastError());
    line("n.text.w.size", size);
    SetLastError(MARK);
    line("n.text4", (DWORD)CryptStringToBinaryA(NULL, 4, 1, NULL, &size, NULL, NULL));
    line("n.text4.error", GetLastError());
    SetLastError(MARK);
    line("n.size", (DWORD)CryptStringToBinaryA("AQgP", 0, 1, NULL, NULL, &skip, &used));
    line("n.size.error", GetLastError());
    line("n.size.skip", skip);
    line("n.size.used", used);
    SetLastError(MARK);
    line("n.rest", (DWORD)CryptStringToBinaryA("AQgP", 0, 1, NULL, &size, NULL, NULL));
    line("n.rest.error", GetLastError());
    line("n.rest.size", size);
}

void entry(void) {
    static const DWORD FORMATS[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0xA, 0xB, 0xC, 0xD, 0xE};
    static const DWORD MADE[] = {0, 1, 4, 5, 0xA, 0xB, 0xC, 0xD};
    static const DWORD STRICTED[] = {0, 1, 4, 6, 7, 0xC};
    static const DWORD FLAGGED[] = {NOCR | 1u, NOCRLF | 1u, 0x10001u, 0x101u, 0x08000001u, 0x10000001u, NOCR | 4u};
    static char text[LONG_TEXT];
    DWORD i, j, size;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptdec: start\r\n");
    fill_data();
    for (i = 0; i < TEXT_COUNT; i++) {
        for (j = 0; j < sizeof(FORMATS) / sizeof(FORMATS[0]); j++) {
            add_text("s");
            add_number(i);
            add_text(".");
            add_number(FORMATS[j]);
            add_text("=");
            both(TEXTS[i], 0, FORMATS[j]);
        }
        for (j = 0; j < sizeof(STRICTED) / sizeof(STRICTED[0]); j++) {
            add_text("s");
            add_number(i);
            add_text(".");
            add_number(STRICTED[j]);
            add_text("S=");
            both(TEXTS[i], 0, STRICTED[j] | STRICT);
        }
    }
    for (size = 3; size <= 17; size += 14) {
        for (i = 0; i < sizeof(MADE) / sizeof(MADE[0]); i++) {
            for (j = 0; j < sizeof(FORMATS) / sizeof(FORMATS[0]); j++) {
                DWORD count = LONG_TEXT;
                CryptBinaryToStringA(data, size, MADE[i], text, &count);
                add_text("e");
                add_number(MADE[i]);
                add_text(".");
                add_number(size);
                add_text(".");
                add_number(FORMATS[j]);
                add_text("=");
                both(text, 0, FORMATS[j]);
            }
        }
    }
    grid('b', "A/=-\n!g", 1);
    grid('h', "0a g-,\r", 4);
    every("base64", "AA", "A", 1);
    every("base64.last", "AAA", "", 1);
    every("hex", "01", "02", 4);
    every("hex.high", "", "1", 4);
    every("hexraw", "01", "02", 0xC);
    rooms("AQgPFh0k", 1, 7);
    rooms("AQgPFh0k", 2, 9);
    rooms("01 08 0f", 4, 4);
    rooms("01 08 0f", 8, 4);
    rooms("01080f", 0xC, 4);
    rooms("-----BEGIN X-----\nAQgP\n-----END X-----", 0, 4);
    rooms("junk", 7, 5);
    for (i = 0; i < sizeof(FORMATS) / sizeof(FORMATS[0]); i++) {
        counted("cut", "AQgPFh0k", 4, FORMATS[i]);
        counted("cut.hex", "01080f16", 4, FORMATS[i]);
        counted("empty", "", 0, FORMATS[i]);
        counted("nul", "AQgP", 5, FORMATS[i]);
        counted("nul.hex", "0108", 5, FORMATS[i]);
    }
    for (i = 0; i < sizeof(FLAGGED) / sizeof(FLAGGED[0]); i++) {
        counted("flag", "AQgP", 0, FLAGGED[i]);
        counted("flag.hex", "0108", 0, FLAGGED[i]);
    }
    wide_units();
    nulls();
    put("cryptdec: end\r\n");
    ExitProcess(42);
}
