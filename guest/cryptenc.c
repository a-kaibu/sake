/*
 * crypt32 の CryptBinaryToStringA・CryptBinaryToStringW。
 *
 * - f<書式><旗>.<長さ>=<答え> <求めた長さ>/<書いた長さ> <文字列>: 書式 0 から f と、旗 (なし、`c` NOCR、`n` NOCRLF、`b` 両方) と、
 *   データの長さの組。先に NULL の入れ物で長さを聞き、足りる入れ物へ書く。W の答え・長さ・最後のエラー・文字列が A と
 *   違えば行の終わりに ` W` と W の答えを足す。
 * - r<書式><A か W>.<長さ>.<入れ物の大きさ>: `#` で埋めた入れ物の大きさを変えた答えと長さと、入れ物の中身。
 * - p・h の付いた旗: CRYPT_STRING_PERCENTESCAPE・CRYPT_STRING_HASHDATA。データは `////` と `++++` になるバイトの繰り返し。
 * - x.*: 引数の NULL と 0。u*: 知らない書式と旗。
 *
 * 文字列の書き方は cryptrow.h の add_unit。各呼び出しの前に最後のエラーを 1234 にし、変わっていれば `!<16 進>` を足す。
 */
#include "cryptrow.h"

#define ROOM 320u
#define PERCENT 0x08000000u
#define HASHED 0x10000000u

static const unsigned char ESCAPED[3] = {0xFB, 0xEF, 0xBE};

static char narrow[ROOM];
static WCHAR wide[ROOM];

typedef struct {
    BOOL answer;
    DWORD count;
    DWORD error;
} RESULT;

static RESULT call_a(const unsigned char *bytes, DWORD size, DWORD flags, char *text, DWORD count) {
    RESULT got;
    got.count = count;
    SetLastError(MARK);
    got.answer = CryptBinaryToStringA(bytes, size, flags, text, &got.count);
    got.error = GetLastError();
    return got;
}

static RESULT call_w(const unsigned char *bytes, DWORD size, DWORD flags, WCHAR *text, DWORD count) {
    RESULT got;
    got.count = count;
    SetLastError(MARK);
    got.answer = CryptBinaryToStringW(bytes, size, flags, text, &got.count);
    got.error = GetLastError();
    return got;
}

static int same(RESULT left, RESULT right) {
    return left.answer == right.answer && left.count == right.count && left.error == right.error;
}

static void clear(void) {
    DWORD *bytes = (DWORD *)(void *)narrow;
    DWORD *units = (DWORD *)(void *)wide;
    DWORD i;
    for (i = 0; i < ROOM / 4; i++) {
        bytes[i] = 0x23232323u;
    }
    for (i = 0; i < ROOM / 2; i++) {
        units[i] = 0x00230023u;
    }
}

static void add_result(RESULT got) {
    add((char)('0' + got.answer));
    add_text(" ");
    add_number(got.count);
    add_error(got.error);
}

static void form(DWORD format, DWORD flags, const char *mark, DWORD size) {
    RESULT ask = call_a(data, size, format | flags, NULL, 0x5555u);
    RESULT ask_w = call_w(data, size, format | flags, NULL, 0x5555u);
    RESULT made, made_w;
    DWORD i;
    int alike;
    clear();
    made = call_a(data, size, format | flags, narrow, ROOM);
    made_w = call_w(data, size, format | flags, wide, ROOM);
    add_text("f");
    add_number(format);
    add_text(mark);
    add_text(".");
    add_number(size);
    add_text("=");
    add_result(ask);
    add_text("/");
    add_result(made);
    add_text(" ");
    for (i = 0; i < ROOM && i <= made.count && narrow[i] != '#'; i++) {
        add_unit((unsigned char)narrow[i]);
    }
    alike = same(ask, ask_w) && same(made, made_w);
    for (i = 0; i < ROOM; i++) {
        /* 生のバイト (2) の終わりの後ろの一つは、書かれるが決まった字でない。 */
        alike = alike && (wide[i] == (unsigned char)narrow[i] || (format == 2 && i == made_w.count));
    }
    if (!alike) {
        add_text(" W ");
        add_result(ask_w);
        add_text("/");
        add_result(made_w);
        add_text(" ");
        for (i = 0; i < ROOM && i < made_w.count + (format != 2) && wide[i] != '#'; i++) {
            if (wide[i] > 0xFF) {
                add_text("%u");
                add_hex(wide[i], 4);
            } else {
                add_unit((unsigned char)wide[i]);
            }
        }
    }
    finish();
}

static void room(DWORD format, DWORD size, DWORD capacity) {
    RESULT got;
    DWORD i;
    int which;
    for (which = 0; which < 2; which++) {
        DWORD last = 0;
        clear();
        got = which == 0 ? call_a(data, size, format, narrow, capacity) : call_w(data, size, format, wide, capacity);
        add_text("r");
        add_number(format);
        add_text(which == 0 ? "A." : "W.");
        add_number(size);
        add_text(".");
        add_number(capacity);
        add_text("=");
        add_result(got);
        add_text(" ");
        for (i = 0; i < ROOM; i++) {
            if ((which == 0 ? (WCHAR)(unsigned char)narrow[i] : wide[i]) != '#') {
                last = i + 1;
            }
        }
        for (i = 0; i < last; i++) {
            WCHAR unit = which == 0 ? (WCHAR)(unsigned char)narrow[i] : wide[i];
            if (unit == '#') {
                add_text("#");
            } else {
                add_unit((unsigned char)unit);
            }
        }
        finish();
    }
}

static void rooms(DWORD format, DWORD size) {
    DWORD length = call_a(data, size, format, NULL, 0).count;
    /* 見出しと字の列は、途中のどの大きさでも書く分が変わりうる。 */
    int all = size == 3 && (format == 0 || format == 5 || format == 9 || format == 0xB);
    DWORD capacity;
    for (capacity = 0; capacity <= length + 1; capacity++) {
        if (all || capacity < 14 || capacity + 5 > length) {
            room(format, size, capacity);
        }
    }
}

static void odd(const char *label, const unsigned char *bytes, DWORD size, DWORD flags, int with_text) {
    RESULT got;
    clear();
    got = call_a(bytes, size, flags, with_text ? narrow : NULL, ROOM);
    add_text("x.");
    add_text(label);
    add_text(with_text ? ".text=" : ".ask=");
    add_result(got);
    add_text(narrow[0] == '#' ? " kept" : " written");
    clear();
    got = call_w(bytes, size, flags, with_text ? wide : NULL, ROOM);
    add_text(" W ");
    add_result(got);
    add_text(wide[0] == '#' ? " kept" : " written");
    finish();
}

void entry(void) {
    static const DWORD SIZES[] = {1, 2, 3, 8, 9, 15, 16, 17, 33, 48, 49};
    static const DWORD FLAGS[] = {0, NOCR, NOCRLF, NOCR | NOCRLF};
    static const char *const MARKS[] = {"", "c", "n", "b"};
    static const DWORD UNKNOWN[] = {0x10, 0x14, 0xE, 0xF, 0x104, 0x10001, 0x01000001, 0x02000001, 0x04000001, 0x08000001, 0x10000001, 0x20000001, 0x20000004};
    DWORD format, flag, size, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptenc: start\r\n");
    fill_data();
    for (format = 0; format < 16; format++) {
        for (flag = 0; flag < 4; flag++) {
            for (size = 0; size < sizeof(SIZES) / sizeof(SIZES[0]); size++) {
                form(format, FLAGS[flag], MARKS[flag], SIZES[size]);
            }
        }
    }
    for (format = 0; format < 14; format++) {
        rooms(format, 3);
    }
    rooms(4, 9);
    rooms(5, 17);
    rooms(0xC, 9);
    for (i = 0; i < 2; i++) {
        odd("data.null", NULL, 3, 1, (int)i);
        odd("data.null0", NULL, 0, 1, (int)i);
        for (format = 0; format < 14; format++) {
            static char label[] = "size0.0";
            label[6] = (char)(format < 10 ? '0' + format : 'a' + (format - 10));
            odd(label, data, 0, format, (int)i);
        }
    }
    for (i = 0; i < sizeof(UNKNOWN) / sizeof(UNKNOWN[0]); i++) {
        add_text("u");
        add_number(UNKNOWN[i]);
        add_text(" ");
        form(UNKNOWN[i], 0, "", 5);
    }
    for (i = 0; i < sizeof(data); i++) {
        data[i] = i % 6 < 3 ? 0xFFu : ESCAPED[i % 6 - 3];
    }
    for (format = 0; format < 14; format++) {
        form(format, PERCENT, "p", 4);
        form(format, PERCENT, "p", 7);
        form(format, PERCENT | NOCRLF, "pn", 13);
        form(format, HASHED, "h", 3);
        form(format, HASHED | NOCRLF, "hn", 64);
        form(format, HASHED | PERCENT, "hp", 7);
    }
    form(1, 0x01000000u | 0x40000000u, "y", 3);
    put("cryptenc: end\r\n");
    ExitProcess(42);
}
