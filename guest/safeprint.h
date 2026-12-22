/*
 * 長さを受け取る書式つきの関数 (`_snprintf` の仲間) のゲストの型紙。UNIT と関数の名前を決めた crtsnprintf.c・wcssnprintf.c が取り込む。
 *
 * 入れ物は呼ぶ前に `~` で埋める。行は `札=答え印:入れ物` の並び (印と入れ物の形は safecall.h)。`letters.*` は広い字と狭い字の変換。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"
#define ROOM 10
#define WHOLE 700
#include "safecall.h"

typedef unsigned short WCHAR;
int _fltused = 0;

IMPORT int SNPRINT(UNIT *text, size_t count, const UNIT *format, ...);
IMPORT int VSNPRINT(UNIT *text, size_t count, const UNIT *format, va_list list);
IMPORT int SPRINT_S(UNIT *text, size_t size, const UNIT *format, ...);
IMPORT int VSPRINT_S(UNIT *text, size_t size, const UNIT *format, va_list list);
IMPORT int SNPRINT_S(UNIT *text, size_t size, size_t count, const UNIT *format, ...);
IMPORT int VSNPRINT_S(UNIT *text, size_t size, size_t count, const UNIT *format, va_list list);
IMPORT int SCPRINT(const UNIT *format, ...);
IMPORT int VSCPRINT(const UNIT *format, va_list list);

static UNIT source[ROOM + 1];
static UNIT whole[WHOLE];
static UNIT format[40];
static UNIT held[40];

/* 狭い字の文を UNIT の文にする。 */
static const UNIT *widened(UNIT *to, const char *text) {
    DWORD at;
    for (at = 0; text[at] != 0; at++) {
        to[at] = (UNIT)(unsigned char)text[at];
    }
    to[at] = 0;
    return to;
}
static const UNIT *spelled(const char *text) { return widened(format, text); }

static UNIT *fresh(void) {
    DWORD at;
    for (at = 0; at < ROOM; at++) {
        buffer[at] = '~';
    }
    return buffer;
}

static int v_count(size_t count, const UNIT *layout, ...) {
    va_list list;
    int answer;
    va_start(list, layout);
    answer = VSNPRINT(buffer, count, layout, list);
    va_end(list);
    return answer;
}
static int v_size(size_t size, const UNIT *layout, ...) {
    va_list list;
    int answer;
    va_start(list, layout);
    answer = VSPRINT_S(buffer, size, layout, list);
    va_end(list);
    return answer;
}
static int v_both(size_t size, size_t count, const UNIT *layout, ...) {
    va_list list;
    int answer;
    va_start(list, layout);
    answer = VSNPRINT_S(buffer, size, count, layout, list);
    va_end(list);
    return answer;
}
static int v_long(const UNIT *layout, ...) {
    va_list list;
    int answer;
    va_start(list, layout);
    answer = VSCPRINT(layout, list);
    va_end(list);
    return answer;
}

#define CALL(what)              \
    do {                        \
        int answer;             \
        fresh();                \
        begin();                \
        answer = (what);        \
        add_answer(answer);     \
    } while (0)

/* 長さ `length` の文を `%s` で書く。 */
static void lengths(void) {
    static const DWORD COUNTS[7] = {0, 1, 2, 3, 4, 5, 0xFFFFFFFFu};
    DWORD length, size, at;
    for (length = 0; length < 7; length++) {
        for (at = 0; at < length; at++) {
            source[at] = (UNIT)('a' + at);
        }
        source[length] = 0;
        add_label("long", length, 0);
        CALL(SCPRINT(spelled("%s"), source));
        CALL(v_long(spelled("%s"), source));
        finish();
        for (size = 0; size < 8; size++) {
            add_label("size", length, size);
            CALL(SNPRINT(buffer, size, spelled("%s"), source));
            CALL(v_count(size, spelled("%s"), source));
            CALL(SPRINT_S(buffer, size, spelled("%s"), source));
            CALL(v_size(size, spelled("%s"), source));
            finish();
            add_label("both", length, size);
            for (at = 0; at < 7; at++) {
                CALL(SNPRINT_S(buffer, size, COUNTS[at], spelled("%s"), source));
            }
            finish();
            add_label("list", length, size);
            for (at = 0; at < 7; at++) {
                CALL(v_both(size, COUNTS[at], spelled("%s"), source));
            }
            finish();
        }
    }
}

/* 書いた文 (字でない単位は `{十六進}`)。 */
static void add_whole(int answer) {
    DWORD at;
    add_number((DWORD)answer);
    add_marks();
    add(':');
    for (at = 0; at < WHOLE && whole[at] != 0; at++) {
        if (whole[at] >= 0x20 && whole[at] < 0x7F && whole[at] != '{') {
            add((char)whole[at]);
        } else {
            add('{');
            add_number(whole[at] & (sizeof(UNIT) == 1 ? 0xFFu : 0xFFFFu));
            add('}');
        }
    }
}

static const WCHAR WIDE[5] = {'w', 'i', 0xE9, 'e', 0};
static const WCHAR FAR_WIDE[4] = {'x', 0x3042, 'y', 0};
static const char NARROW[6] = "na\xE9" "ow";

/* `letters.<書式>=<答え>`: 字と文の変換を、広い引数と狭い引数で。 */
static void letters(void) {
    static const char *const ONES[14] = {"%c", "%C", "%hc", "%lc", "%wc", "%hC", "%lC", "%4c|", "%-4C|", "%04C|", "%.0c", "%.0C", "%llc", "%4lc|"};
    static const DWORD UNITS[9] = {'a', 0xE9, 0x3042, 0, 0x141, 0x80, 0xFFFF, 0x152, 0xFFFFFFE9u};
    DWORD at, unit;
    for (at = 0; at < 14; at++) {
        for (unit = 0; unit < 9; unit++) {
            int answer;
            whole[0] = 0;
            begin();
            answer = SNPRINT(whole, WHOLE - 1, spelled(ONES[at]), UNITS[unit]);
            add_text("letter.");
            add_text(ONES[at] + 1);
            add('.');
            add_number(UNITS[unit]);
            add('=');
            add_whole(answer);
            finish();
        }
    }
}

/* 文の引数。`wide` なら広い文を渡す書式。 */
static void texts(void) {
    typedef struct {
        const char *format;
        int wide;
    } Text;
#define NATIVE (sizeof(UNIT) == 2)
    const Text TEXTS[22] = {
        {"%s", NATIVE}, {"%S", !NATIVE}, {"%hs", 0}, {"%ls", 1}, {"%ws", 1}, {"%hS", 0}, {"%lS", 1}, {"%.2s", NATIVE}, {"%.2S", !NATIVE},
        {"%.3S", !NATIVE}, {"%.0s", NATIVE}, {"%.0S", !NATIVE}, {"%7s|", NATIVE}, {"%-7S|", !NATIVE}, {"%07S|", !NATIVE}, {"%8.3ls|", 1},
        {"%8.3hs|", 0}, {"%#s", NATIVE}, {"% s", NATIVE}, {"%+S", !NATIVE}, {"%Ls", NATIVE}, {"%.9S", !NATIVE},
    };
    DWORD at, which;
    for (at = 0; at < 22; at++) {
        for (which = 0; which < 3; which++) {
            const void *text = which == 2 ? NULL : TEXTS[at].wide ? (which == 0 ? (const void *)WIDE : (const void *)FAR_WIDE) : (const void *)NARROW;
            int answer;
            if (which == 1 && !TEXTS[at].wide) {
                continue;
            }
            whole[0] = 0;
            begin();
            answer = SNPRINT(whole, WHOLE - 1, spelled(TEXTS[at].format), text);
            add_text("text.");
            add_text(TEXTS[at].format + 1);
            add('.');
            add_number(which);
            add('=');
            add_whole(answer);
            finish();
        }
    }
}

/* 数の変換は狭い字の sprintf と同じかを、書式と値の組で。 */
static void numbers(void) {
    static const char *const WHOLES[26] = {
        "%d", "%i", "%u", "%o", "%x", "%X", "%p", "%5d|", "%-5d|", "%05d|", "%+d", "% d", "%#x", "%#X", "%#o", "%.3d", "%.0d", "%8.4x|", "%hd", "%hu",
        "%ld", "%Id", "%I32d", "%zd", "%*d|", "%.*d",
    };
    static const char *const REALS[16] = {
        "%f", "%e", "%E", "%g", "%G", "%.0f", "%.2f", "%10.3f|", "%-10.3f|", "%010.3f|", "%+f", "% f", "%#.0f", "%#g", "%Lf", "%a",
    };
    static const int VALUES[4] = {0, 7, -45, (int)0x80000000};
    static const double DOUBLES[5] = {0.0, 1.5, -2.25, 1e300, 123456789.0};
    DWORD at, value;
    for (at = 0; at < 26; at++) {
        for (value = 0; value < 4; value++) {
            int answer;
            whole[0] = 0;
            begin();
            answer = at < 24 ? SNPRINT(whole, WHOLE - 1, spelled(WHOLES[at]), VALUES[value]) : SNPRINT(whole, WHOLE - 1, spelled(WHOLES[at]), 6, VALUES[value]);
            add_text("whole.");
            add_text(WHOLES[at] + 1);
            add('.');
            add_number(value);
            add('=');
            add_whole(answer);
            finish();
        }
    }
    for (at = 0; at < 16; at++) {
        for (value = 0; value < 5; value++) {
            int answer;
            whole[0] = 0;
            begin();
            answer = SNPRINT(whole, WHOLE - 1, spelled(REALS[at]), DOUBLES[value]);
            add_text("real.");
            add_text(REALS[at] + 1);
            add('.');
            add_number(value);
            add('=');
            add_whole(answer);
            finish();
        }
    }
    for (value = 0; value < 4; value++) {
        static const char *const WIDES[5] = {"%I64d", "%I64x", "%lld", "%llu", "%20I64d|"};
        static const long long LONGS[4] = {0, -1, 0x123456789ABCDEFll, (long long)0x8000000000000000ull};
        for (at = 0; at < 5; at++) {
            int answer;
            whole[0] = 0;
            begin();
            answer = SNPRINT(whole, WHOLE - 1, spelled(WIDES[at]), LONGS[value]);
            add_text("wide.");
            add_text(WIDES[at] + 1);
            add('.');
            add_number(value);
            add('=');
            add_whole(answer);
            finish();
        }
    }
}

/* 閉じていない書式と知らない変換。 */
static void odds(void) {
    static const char *const FORMATS[16] = {"", "%", "%%", "a%", "%5", "%l", "%5%|", "%q", "%5q", "%k%d", "%-", "%.", "%.-3d", "%h", "%y%%", "%n"};
    DWORD at;
    for (at = 0; at < 16; at++) {
        int answer;
        whole[0] = 0;
        begin();
        answer = SNPRINT(whole, WHOLE - 1, spelled(FORMATS[at]), 7, 8);
        add_text("odd.");
        add_text(FORMATS[at]);
        add('=');
        add_whole(answer);
        begin();
        fresh();
        answer = SPRINT_S(buffer, ROOM, spelled(FORMATS[at]), 7, 8);
        add_answer(answer);
        begin();
        fresh();
        answer = SNPRINT_S(buffer, ROOM, 3, spelled(FORMATS[at]), 7, 8);
        add_answer(answer);
        finish();
    }
}

/* 書式の途中で入れ物が尽きる。 */
static void cuts(void) {
    DWORD size;
    for (size = 0; size < 10; size++) {
        add_label("cut", size, 0);
        CALL(SNPRINT(buffer, size, spelled("%d%s%4d"), -12, widened(held, "xy"), 5));
        CALL(SPRINT_S(buffer, size, spelled("%d%s%4d"), -12, widened(held, "xy"), 5));
        CALL(SNPRINT_S(buffer, size, 5, spelled("%d%s%4d"), -12, widened(held, "xy"), 5));
        CALL(SNPRINT_S(buffer, size, 0xFFFFFFFFu, spelled("%d%s%4d"), -12, widened(held, "xy"), 5));
        finish();
    }
}

#define S spelled("abc")
ROW(count_text, SNPRINT(NULL, 4, S))
ROW(count_text_zero, SNPRINT(NULL, 0, S))
ROW(count_format, answered(SNPRINT(fresh(), 4, NULL)))
ROW(count_huge, answered(SNPRINT(fresh(), 0x80000000u, S)))
ROW(count_minus, answered(SNPRINT(fresh(), 0xFFFFFFFFu, S)))
ROW(count_most, answered(SNPRINT(fresh(), 0x7FFFFFFFu, S)))
ROW(size_text, SPRINT_S(NULL, 4, S))
ROW(size_text_zero, SPRINT_S(NULL, 0, S))
ROW(size_format, answered(SPRINT_S(fresh(), 4, NULL)))
ROW(size_huge, answered(SPRINT_S(fresh(), 0x80000000u, S)))
ROW(size_minus, answered(SPRINT_S(fresh(), 0xFFFFFFFFu, S)))
ROW(both_text, SNPRINT_S(NULL, 4, 2, S))
ROW(both_text_zero, SNPRINT_S(NULL, 0, 0, S))
ROW(both_text_count, SNPRINT_S(NULL, 0, 2, S))
ROW(both_text_size, SNPRINT_S(NULL, 4, 0, S))
ROW(both_format, answered(SNPRINT_S(fresh(), 4, 2, NULL)))
ROW(both_huge, answered(SNPRINT_S(fresh(), 0xFFFFFFFFu, 2, S)))
ROW(both_minus, answered(SNPRINT_S(fresh(), 8, 0x80000000u, S)))
ROW(long_format, SCPRINT(NULL))

static const Case CASES[] = {
    NAMED(count_text), NAMED(count_text_zero), NAMED(count_format), NAMED(count_huge), NAMED(count_minus), NAMED(count_most),
    NAMED(size_text), NAMED(size_text_zero), NAMED(size_format), NAMED(size_huge), NAMED(size_minus), NAMED(both_text),
    NAMED(both_text_zero), NAMED(both_text_count), NAMED(both_text_size), NAMED(both_format), NAMED(both_huge), NAMED(both_minus),
    NAMED(long_format),
};

void entry(void) {
    void *watch;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(NAME ": start\r\n");
    watch = AddVectoredExceptionHandler(1, noticed);
    lengths();
    letters();
    texts();
    numbers();
    odds();
    cuts();
    RemoveVectoredExceptionHandler(watch);
    run_cases(CASES, sizeof(CASES) / sizeof(CASES[0]));
    put(NAME ": end\r\n");
    ExitProcess(42);
}
