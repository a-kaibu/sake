/*
 * 日本語 (日本) の地域で 932 のバイトの並べ方の主の重みを問うゲスト。LCMapStringA の LCMAP_SORTKEY (NORM_IGNORECASE)
 * で、ASCII でない 1 バイトの文字 (0x80 から 0xFF の先頭バイトでないもの) と 2 バイトの文字 (先頭 0x81-0x9F・0xE0-0xFC、
 * 後 0x40-0x7E・0x80-0xFC の全ての組) の一文字ずつのキーを作り、最初の区切り 01 の前 (主の重み) を書く。
 *
 * 書き方は詰めた並び: 文字の順に続く文字の主の重みが同じ長さ (1 から 4 バイト) で、大きい方が先の整数として一定の
 * 差で増えるあいだを一行 "run code=最初の文字 count=数 prim=最初の主の重み step=差" にまとめる。主の重みが無いか
 * 4 バイトより長い文字は count=1 の一行 (step=0)。LCMapStringA が 0 を返した文字は "fail code=" の行。
 *
 * 主の重みが前後の文字で変わらないかを、"a" + 文字、文字 + "a"、"ア" + 文字 の主の重みが一文字ずつの主の重みを
 * 並べたものと同じかで確かめ、違う文字だけを "ctx" の行に書く。大文字と小文字を区別するときの主の重みが違う文字は
 * "case" の行に書く。最後に lstrcmpiA の答えの符号をいくつかの組で書く (キーの順と同じであることの確かめ)。
 *
 * 808 の日本語の Windows で動かした標準出力が guest/sortkey932.txt で、sake の build.rs が主の重みの表を作る (sake は
 * ASCII でない文字のキー全体を作らないので同じ出力は作らない)。
 */
#include "out.h"

IMPORT int WINAPI LCMapStringA(DWORD locale, DWORD flags, LPCSTR source, int source_length, char *target, int target_length);
IMPORT int WINAPI lstrcmpiA(LPCSTR a, LPCSTR b);

#define LOCALE_USER_DEFAULT 0x0400u
#define LCMAP_SORTKEY 0x00000400u
#define NORM_IGNORECASE 0x00000001u
#define ROOM 256

/* 主の重み (最初の 01 の前)。LCMapStringA が 0 なら -1。 */
static int primary(const char *text, int count, DWORD flags, unsigned char *got) {
    unsigned char key[ROOM];
    int n, i;
    n = LCMapStringA(LOCALE_USER_DEFAULT, LCMAP_SORTKEY | flags, text, count, (char *)key, ROOM);
    if (n == 0) {
        return -1;
    }
    for (i = 0; i < n && key[i] != 1; i++) {
        got[i] = key[i];
    }
    return i;
}

static void put_bytes(const unsigned char *bytes, int count) {
    static const char digits[] = "0123456789abcdef";
    char pair[3];
    int i;
    pair[2] = 0;
    for (i = 0; i < count; i++) {
        pair[0] = digits[bytes[i] >> 4];
        pair[1] = digits[bytes[i] & 15];
        put(pair);
    }
}

static int same(const unsigned char *a, int a_count, const unsigned char *b, int b_count) {
    int i;
    if (a_count != b_count) {
        return 0;
    }
    for (i = 0; i < a_count; i++) {
        if (a[i] != b[i]) {
            return 0;
        }
    }
    return 1;
}

static DWORD value_of(const unsigned char *bytes, int count) {
    DWORD value = 0;
    int i;
    for (i = 0; i < count; i++) {
        value = (value << 8) | bytes[i];
    }
    return value;
}

/* 詰めている並び。 */
static DWORD run_code;
static DWORD run_count;
static int run_length;
static unsigned char run_first[4];
static DWORD run_last;
static DWORD run_step;

static void flush(void) {
    if (run_count == 0) {
        return;
    }
    put("run code=");
    put_hex(run_code);
    put(" count=");
    put_hex(run_count);
    put(" prim=");
    put_bytes(run_first, run_length);
    put(" step=");
    put_hex(run_step);
    put("\r\n");
    run_count = 0;
}

static void single(DWORD code, const unsigned char *prim, int count) {
    put("run code=");
    put_hex(code);
    put(" count=00000001 prim=");
    put_bytes(prim, count);
    put(" step=00000000\r\n");
}

static void add(DWORD code, const unsigned char *prim, int count) {
    DWORD value;
    int i;
    if (count < 1 || count > 4) {
        flush();
        single(code, prim, count);
        return;
    }
    value = value_of(prim, count);
    if (run_count == 1 && count == run_length && value > run_last) {
        run_step = value - run_last;
        run_last = value;
        run_count = 2;
        return;
    }
    if (run_count >= 2 && count == run_length && value == run_last + run_step) {
        run_last = value;
        run_count++;
        return;
    }
    flush();
    run_code = code;
    run_count = 1;
    run_length = count;
    for (i = 0; i < count; i++) {
        run_first[i] = prim[i];
    }
    run_last = value;
    run_step = 0;
}

static void context(DWORD code, const char *text, int count, const unsigned char *prim, int prim_count) {
    static const char *const before[] = {"a", "\x83\x41"};
    static const char *const before_name[] = {"a+", "a_kana+"};
    unsigned char joined[ROOM];
    unsigned char alone[ROOM];
    unsigned char got[ROOM];
    char buffer[8];
    int i, j, k, n, alone_count, got_count;
    for (i = 0; i < 3; i++) {
        n = 0;
        if (i < 2) {
            for (j = 0; before[i][j] != 0; j++) {
                buffer[n++] = before[i][j];
            }
        }
        for (j = 0; j < count; j++) {
            buffer[n++] = text[j];
        }
        if (i == 2) {
            buffer[n++] = 'a';
        }
        alone_count = primary(i < 2 ? before[i] : "a", -1, NORM_IGNORECASE, alone);
        k = 0;
        if (i < 2) {
            for (j = 0; j < alone_count; j++) {
                joined[k++] = alone[j];
            }
        }
        for (j = 0; j < prim_count; j++) {
            joined[k++] = prim[j];
        }
        if (i == 2) {
            for (j = 0; j < alone_count; j++) {
                joined[k++] = alone[j];
            }
        }
        got_count = primary(buffer, n, NORM_IGNORECASE, got);
        if (!same(got, got_count, joined, k)) {
            put("ctx code=");
            put_hex(code);
            put(i < 2 ? " with=" : " with=+a");
            if (i < 2) {
                put(before_name[i]);
            }
            put(" prim=");
            put_bytes(got, got_count < 0 ? 0 : got_count);
            put("\r\n");
        }
    }
}

static void measure(DWORD code, const char *text, int count) {
    unsigned char prim[ROOM];
    unsigned char cased[ROOM];
    int prim_count, cased_count;
    prim_count = primary(text, count, NORM_IGNORECASE, prim);
    if (prim_count < 0) {
        flush();
        put("fail code=");
        put_hex(code);
        put("\r\n");
        return;
    }
    add(code, prim, prim_count);
    cased_count = primary(text, count, 0, cased);
    if (!same(prim, prim_count, cased, cased_count)) {
        flush();
        put("case code=");
        put_hex(code);
        put(" prim=");
        put_bytes(cased, cased_count < 0 ? 0 : cased_count);
        put("\r\n");
    }
    context(code, text, count, prim, prim_count);
}

static int lead(DWORD byte) {
    return (byte >= 0x81u && byte <= 0x9Fu) || (byte >= 0xE0u && byte <= 0xFCu);
}

static const char *const pairs[][2] = {
    {"Symbol", "\x82\x6c\x82\x72 \x83\x53\x83\x56\x83\x62\x83\x4e"},
    {"Symbol", "\x83\x81\x83\x43\x83\x8a\x83\x49"},
    {"Symbol", "\x9f\x52\x83\x53\x83\x56\x83\x62\x83\x4e"},
    {"Symbol", "\x82\x72\x82\x78\x82\x6c\x82\x61\x82\x6e\x82\x6b"},
    {"\x83\x41", "\xb1"},
    {"Arial", "\x82\x60rial"},
};

void entry(void) {
    char text[2];
    DWORD first, second, i;
    int order;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sortkey932: start\r\n");
    for (first = 0x80; first < 0x100; first++) {
        if (lead(first)) {
            continue;
        }
        text[0] = (char)first;
        measure(first, text, 1);
    }
    for (first = 0x81; first < 0xFD; first++) {
        if (!lead(first)) {
            continue;
        }
        for (second = 0x40; second < 0xFD; second++) {
            if (second == 0x7F) {
                continue;
            }
            text[0] = (char)first;
            text[1] = (char)second;
            measure((first << 8) | second, text, 2);
        }
    }
    flush();
    for (i = 0; i < sizeof pairs / sizeof pairs[0]; i++) {
        order = lstrcmpiA(pairs[i][0], pairs[i][1]);
        put("pair.");
        put_hex(i);
        put(" order=");
        put(order < 0 ? "less" : (order > 0 ? "greater" : "equal"));
        put("\r\n");
    }
    put("sortkey932: end\r\n");
    ExitProcess(42);
}
