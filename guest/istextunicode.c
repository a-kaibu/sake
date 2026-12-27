/*
 * IsTextUnicode (advapi32) の判定。文字の列を変えながら、戻り値・通った試験の印・最後のエラーを見る。実行ファイルの資源で
 * ANSI コードページを日本語にした版は guest/istextunicodeja.c。
 */
#ifdef _WIN64
#include "out.h"
#else
#include "sehseen.h"
#endif

typedef unsigned short WCHAR;
typedef unsigned int UINT;

IMPORT BOOL WINAPI IsTextUnicode(const void *buffer, int size, int *tests);
IMPORT UINT WINAPI GetACP(void);

static WCHAR text[700];
static unsigned char bytes[64];

/* 全部の試験を頼んだときの戻り値 (一番上のビット) と印。 */
static DWORD ask(const void *buffer, int size) {
    int tests = -1;
    BOOL said = IsTextUnicode(buffer, size, &tests);
    return (said ? 0x80000000u : 0) | ((DWORD)said << 30) | ((DWORD)tests & 0x3FFFFFFF);
}

static DWORD previous;

/* 答えが前と変わったところだけを書く。 */
static void change(DWORD at, DWORD answer) {
    if (at == 0 || answer != previous) {
        put_hex(at);
        put(" ");
        put_hex(answer);
        put("\r\n");
        previous = answer;
    }
}

/* 一文字だけの列。全ての文字。 */
static void singles(void) {
    DWORD c;
    put("singles:\r\n");
    for (c = 0; c < 0x10000; c++) {
        text[0] = (WCHAR)c;
        change(c, ask(text, 2));
    }
    put("singles-null:\r\n");
    for (c = 0; c < 0x10000; c++) {
        text[0] = (WCHAR)c;
        change(c, (DWORD)IsTextUnicode(text, 2, NULL));
    }
}

static const unsigned char HIGHS[] = {0x00, 0x01, 0x09, 0x0A, 0x0D, 0x20, 0x30, 0x4E, 0x61, 0xD8, 0xDC, 0xFD, 0xFE, 0xFF};

/* 二文字の列。片方を `fixed` にして、もう片方の上下のバイトを変える。 */
static void pairs(WCHAR fixed, int first) {
    DWORD i, low;
    put("pairs ");
    put_hex(fixed);
    line(" first", (DWORD)first);
    for (i = 0; i < sizeof(HIGHS); i++) {
        for (low = 0; low < 0x100; low++) {
            WCHAR c = (WCHAR)((HIGHS[i] << 8) | low);
            text[0] = first ? fixed : c;
            text[1] = first ? c : fixed;
            change(i * 0x100 + low, ask(text, 4));
        }
    }
}

static void fill(WCHAR value) {
    DWORD i;
    for (i = 0; i < 700; i++) {
        text[i] = value;
    }
}

/* 長い列の一か所だけを変えて、どこまで調べるかを見る。 */
static void reach(const char *name, WCHAR mark, int size) {
    DWORD at;
    put("reach ");
    put(name);
    line(" size", (DWORD)size);
    fill(L'a');
    for (at = 0; at < 600; at++) {
        text[at] = mark;
        change(at, ask(text, size));
        text[at] = L'a';
    }
}

static void sizes(const char *name, const WCHAR *from, int length) {
    int i, size;
    put("sizes ");
    put(name);
    put("\r\n");
    fill(0);
    for (i = 0; i < length; i++) {
        text[i] = from[i];
    }
    for (size = 0; size <= length * 2 + 3; size++) {
        int tests = -1;
        BOOL said;
        SetLastError(0x1234);
        said = IsTextUnicode(text, size, &tests);
        line("size", (DWORD)size);
        line(" said", (DWORD)said);
        line(" tests", (DWORD)tests);
        line(" error", GetLastError());
    }
}

static const int MASKS[] = {0, 0x1, 0x2, 0x4, 0x8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x400, 0x800, 0x1000,
                            0x2000, 0x4000, 0x8000, 0x10000, 0xF, 0xF0, 0xF00, 0xF000, 0x3, 0x9, 0x11, 0x101,
                            0x201, 0x401, 0x1001, 0xFFFF};

/* 頼む試験の印を変える。 */
static void masked(const char *name, const void *buffer, int size) {
    DWORD i;
    put("masks ");
    put(name);
    put("\r\n");
    for (i = 0; i < sizeof(MASKS) / sizeof(MASKS[0]); i++) {
        int tests = MASKS[i];
        BOOL said;
        SetLastError(0x1234);
        said = IsTextUnicode(buffer, size, &tests);
        line("mask", (DWORD)MASKS[i]);
        line(" said", (DWORD)said);
        line(" tests", (DWORD)tests);
        line(" error", GetLastError());
    }
}

static const unsigned char ALPHABET[] = {0, 0, 1, 9, 10, 13, 0x20, 0x20, 0x30, 0x41, 0x61, 0x62, 0x63, 0x7F,
                                         0x81, 0x82, 0xA0, 0xE0, 0xFD, 0xFE, 0xFF};

/* 決まった種の乱数で作った列。 */
static void random_cases(void) {
    DWORD state = 1, n, i;
    put("random:\r\n");
    for (n = 0; n < 600; n++) {
        int size;
        state = state * 1103515245u + 12345u;
        size = (int)((state >> 16) % 33);
        for (i = 0; i < 64; i++) {
            state = state * 1103515245u + 12345u;
            bytes[i] = ALPHABET[(state >> 16) % sizeof(ALPHABET)];
        }
        line("case", n);
        line(" answer", ask(bytes, size));
        line(" null", (DWORD)IsTextUnicode(bytes, size, NULL));
    }
}

/* 932 の先頭のバイトがあるときの統計の重み。先頭のバイトを持つ文字を `k` 個、他を `n - k` 個並べ、上下のバイトの差の和の
 * 比が約 1.5・2.5・3.5 の三つの列の答えを一桁ずつに詰める。 */
static DWORD weighed(DWORD n, DWORD k, int at_end, int odd) {
    static const unsigned char RATIO[] = {87, 52, 37};
    DWORD r, i, code = 0;
    for (r = 0; r < 3; r++) {
        for (i = 0; i < n; i++) {
            int leads = at_end ? i >= n - k : i < k;
            unsigned char fixed = leads ? 0x81 : 0x7F;
            text[i] = (WCHAR)(odd ? (fixed << 8) | RATIO[r] : (RATIO[r] << 8) | fixed);
        }
        code |= ((ask(text, (int)(n * 2)) >> (odd ? 5 : 1)) & 1) << (r * 4);
    }
    return code;
}

static void weights(void) {
    static const DWORD LENGTHS[] = {48, 64, 96, 128, 160, 200, 255, 256, 300, 600};
    DWORD index, n, k;
    put("weights:\r\n");
    for (index = 0; index < 40 + sizeof(LENGTHS) / sizeof(LENGTHS[0]); index++) {
        n = index < 40 ? index + 1 : LENGTHS[index - 40];
        for (k = 1; k <= n; k = k < 12 ? k + 1 : k + n / 8 + 1) {
            put_hex(n);
            put(" ");
            put_hex(k);
            put(" ");
            put_hex(weighed(n, k, 0, 0));
            put(" ");
            put_hex(weighed(n, k, 1, 0));
            put(" ");
            put_hex(weighed(n, k, 0, 1));
            put("\r\n");
        }
    }
}

/* 頼む印が無い列と、文字の位置で変わる印。 */
static void edges(void) {
    static const WCHAR WORDS[] = {0x0D0A, 0x0A0D, 0x1A41, 0x411A, 0xFFFE, 0xFEFF, 0x0000, 0xFFFF};
    DWORD i, at, j;
    put("edges:\r\n");
    for (i = 0; i < sizeof(WORDS) / sizeof(WORDS[0]); i++) {
        for (at = 0; at < 3; at++) {
            for (j = 0; j < 3; j++) {
                text[j] = 0x4E41;
            }
            text[at] = WORDS[i];
            line("edge", (DWORD)WORDS[i] | (at << 16));
            line(" answer", ask(text, 6));
        }
    }
    for (i = 0; i < 4; i++) {
        int tests = 0x8;
        BOOL said;
        text[0] = L'A';
        SetLastError(0x1234);
        said = IsTextUnicode(text, (int)i, &tests);
        line("short", i);
        line(" said", (DWORD)said);
        line(" tests", (DWORD)tests);
    }
}

#ifndef _WIN64
/* 触れない番地や NULL の引数。 */
static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    seen = *record;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

#define BAD ((void *)0x1000)

static DWORD which;
static DWORD got;
static int asked;

static void call(void) {
    asked = -1;
    SetLastError(0x1234);
    switch (which) {
    case 0: got = IsTextUnicode(NULL, 0, &asked); break;
    case 1: got = IsTextUnicode(NULL, 1, &asked); break;
    case 2: got = IsTextUnicode(NULL, 4, &asked); break;
    case 3: got = IsTextUnicode(BAD, 0, &asked); break;
    case 4: got = IsTextUnicode(BAD, 1, &asked); break;
    case 5: got = IsTextUnicode(BAD, 4, &asked); break;
    case 6: got = IsTextUnicode(L"ab", 4, BAD); break;
    case 7: got = IsTextUnicode(L"ab", 0, BAD); break;
    case 8: got = IsTextUnicode(NULL, 4, BAD); break;
    case 9: got = IsTextUnicode(L"ab", -1, &asked); break;
    default: got = 0; break;
    }
}

static void faults(void) {
    for (which = 0; which < 10; which++) {
        Registration frame;
        line("fault-case", which);
        if (attempt(&frame, on_fault, call) == 0) {
            line(" said", got);
            line(" tests", (DWORD)asked);
            line(" error", GetLastError());
        } else {
            line(" raised", seen.code);
            line(" write", seen.info[0]);
            line(" at", seen.info[1] == 0x1000 || seen.info[1] < 0x1000 ? seen.info[1] : 0xFFFFFFFF);
        }
    }
}
#endif

void entry(void) {
    static const WCHAR PLAIN[] = {'H', 'e', 'l', 'l', 'o', ' ', 'w', 'o', 'r', 'l', 'd', '\r', '\n'};
    static const WCHAR MARKED[] = {0xFEFF, 'a', ' ', 'b', 0, 0xFFFF};
    static const WCHAR SWAPPED[] = {0xFFFE, 0x6100, 0x2000, 0x6200, 0x0D00, 0x0A00};
    static const WCHAR JAPANESE[] = {0x3053, 0x3093, 0x306B, 0x3061, 0x306F, 0x3000, 0x4E16, 0x754C};
    static const char NARROW[] = "The quick brown fox jumps over the lazy dog.\r\n";
    static const char SJIS[] = "\x82\xb1\x82\xf1\x82\xc9\x82\xbf\x82\xcd\x90\xa2\x8a\x45";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("acp", GetACP());
    singles();
    pairs(L'a', 1);
    pairs(L'a', 0);
    pairs(0x3042, 1);
    pairs(0x0000, 0);
    reach("illegal", 0xFFFF, 1200);
    reach("control", L'\n', 1200);
    reach("wide", 0x4E00, 1200);
    reach("null", 0, 1200);
    reach("lead", 0x0081, 1200);
    reach("illegal", 0xFFFF, 1201);
    sizes("plain", PLAIN, 13);
    sizes("marked", MARKED, 6);
    sizes("japanese", JAPANESE, 8);
    masked("plain", PLAIN, 26);
    masked("marked", MARKED, 12);
    masked("marked-odd", MARKED, 11);
    masked("swapped", SWAPPED, 12);
    masked("japanese", JAPANESE, 16);
    masked("narrow", NARROW, (int)sizeof(NARROW) - 1);
    masked("sjis", SJIS, (int)sizeof(SJIS) - 1);
    random_cases();
    weights();
    edges();
#ifndef _WIN64
    faults();
#endif
    put("finished\r\n");
    ExitProcess(42);
}
