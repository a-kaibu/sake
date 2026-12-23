/*
 * msvcrt.dll の書式つきの書き出しの、16 進の浮動小数点数 (`%a` `%A`)・書きかけの入れ物・`swprintf` の仲間。
 *
 * 行は `札=答え印:文` (印は safecall.h)。長い文は `長さ/先頭の 20 字..末尾の 20 字`。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"
#define UNIT char
#define ROOM 80
#include "safecall.h"
#include "printcut.h"
int _fltused = 0;

typedef unsigned short WCHAR;

IMPORT int _snprintf(char *text, size_t count, const char *format, ...);
IMPORT int sprintf_s(char *text, size_t size, const char *format, ...);
IMPORT int _snprintf_s(char *text, size_t size, size_t count, const char *format, ...);
IMPORT int _snwprintf(WCHAR *text, size_t count, const WCHAR *format, ...);
IMPORT int swprintf_s(WCHAR *text, size_t size, const WCHAR *format, ...);
IMPORT int _snwprintf_s(WCHAR *text, size_t size, size_t count, const WCHAR *format, ...);
IMPORT int swprintf(WCHAR *text, const WCHAR *format, ...);
IMPORT int _swprintf(WCHAR *text, const WCHAR *format, ...);
IMPORT int vswprintf(WCHAR *text, const WCHAR *format, va_list list);

static WCHAR wide[ROOM + 1];
static WCHAR layout[40];
static WCHAR given_text[10];

static const WCHAR *widened(WCHAR *to, const char *text) {
    DWORD at;
    for (at = 0; text[at] != 0; at++) {
        to[at] = (unsigned char)text[at];
    }
    to[at] = 0;
    return to;
}

static void fresh(DWORD count) {
    DWORD at;
    for (at = 0; at < count; at++) {
        buffer[at] = '~';
        wide[at] = '~';
    }
    begin();
}

/* `%a` の仲間と、値ごとの答え。 */
static void hexes(void) {
    static const char *const FORMATS[20] = {
        "%a", "%A", "%.0a", "%.1a", "%.2a", "%.5a", "%.12a", "%.13a", "%.14a", "%.20a", "%#.0a", "%#a", "%20a|", "%-20a|", "%020a|", "%+a", "% a", "%+A", "%020.3a|", "%La",
    };
    static const unsigned long long VALUES[20] = {
        0x0000000000000000ull, 0x8000000000000000ull, 0x3FF0000000000000ull, 0xBFF8000000000000ull, 0x3FFFFFFFFFFFFFFFull, 0x3FF0800000000000ull,
        0x3FF1800000000000ull, 0x3FF8800000000000ull, 0x0000000000000001ull, 0x000FFFFFFFFFFFFFull, 0x0010000000000000ull, 0x7FEFFFFFFFFFFFFFull,
        0x7FF0000000000000ull, 0xFFF0000000000000ull, 0x7FF8000000000000ull, 0x400921FB54442D18ull, 0x3FF08FFFFFFFFFFFull, 0x3FF0800000000001ull,
        0x3FFF800000000000ull, 0x3FF9000000000000ull,
    };
    DWORD at, value;
    for (at = 0; at < 20; at++) {
        for (value = 0; value < 20; value++) {
            Real real;
            int answer;
            real.bits = VALUES[value];
            fresh(80);
            answer = _snprintf(buffer, ROOM, FORMATS[at], real.value);
            add_case("hex", FORMATS[at], value);
            add_written(answer);
        }
    }
}

/* 入れ物の大きさ 1 から 4 に、長さ 1 から 6 の答えを、書式の形ごとに。 */
static void rooms(void) {
    static const char *const FORMATS[8] = {"%s", "ab", "abc", "%c%c", "%d", "%3d", "%-3d", "a%s"};
    DWORD at, size, wides;
    for (wides = 0; wides < 2; wides++) {
        for (at = 0; at < 8; at++) {
            for (size = 1; size < 5; size++) {
                DWORD way;
                add_text(wides ? "wroom." : "room.");
                add_text(FORMATS[at]);
                add('.');
                add_number(size);
                add('=');
                for (way = 0; way < 4; way++) {
                    const WCHAR *format = widened(layout, FORMATS[at]);
                    DWORD first = at == 3 ? 'x' : at > 3 && at < 7 ? 12 : wides ? (DWORD)widened(given_text, "xy") : (DWORD) "xy";
                    int answer;
                    DWORD unit;
                    fresh(16);
                    if (wides) {
                        answer = way == 0   ? _snwprintf(wide, size, format, first, 'y')
                                 : way == 1 ? swprintf_s(wide, size, format, first, 'y')
                                 : way == 2 ? _snwprintf_s(wide, ROOM, size - 1, format, first, 'y')
                                            : _snwprintf_s(wide, size, 0xFFFFFFFFu, format, first, 'y');
                        for (unit = 0; unit < 6; unit++) {
                            buffer[unit] = (char)wide[unit];
                        }
                    } else {
                        answer = way == 0   ? _snprintf(buffer, size, FORMATS[at], first, 'y')
                                 : way == 1 ? sprintf_s(buffer, size, FORMATS[at], first, 'y')
                                 : way == 2 ? _snprintf_s(buffer, ROOM, size - 1, FORMATS[at], first, 'y')
                                            : _snprintf_s(buffer, size, 0xFFFFFFFFu, FORMATS[at], first, 'y');
                    }
                    add(' ');
                    add_number((DWORD)answer);
                    add_marks();
                    add(':');
                    add_units(buffer, 6);
                }
                finish();
            }
        }
    }
}

/* 書いた後の誤り。 */
static void broken(void) {
    static const char *const FORMATS[6] = {"ab%q", "ab%", "%dcd%5%", "ab%n", "ab%S", "ab%Cd"};
    static const WCHAR FAR_WIDE[3] = {'x', 0x3042, 0};
    DWORD at;
    for (at = 0; at < 6; at++) {
        DWORD first = at == 4 ? (DWORD)FAR_WIDE : at == 5 ? 0x3042u : 12;
        int answer;
        add_text("broken.");
        add_text(FORMATS[at]);
        add('=');
        fresh(16);
        answer = _snprintf(buffer, 12, FORMATS[at], first);
        add_number((DWORD)answer);
        add_marks();
        add(':');
        add_units(buffer, 12);
        fresh(16);
        answer = sprintf_s(buffer, 12, FORMATS[at], first);
        add(' ');
        add_number((DWORD)answer);
        add_marks();
        add(':');
        add_units(buffer, 12);
        fresh(16);
        answer = _snprintf_s(buffer, 12, 8, FORMATS[at], first);
        add(' ');
        add_number((DWORD)answer);
        add_marks();
        add(':');
        add_units(buffer, 12);
        fresh(16);
        answer = sprintf(buffer, FORMATS[at], first);
        add(' ');
        add_number((DWORD)answer);
        add_marks();
        add(':');
        add_units(buffer, 12);
        finish();
    }
}

static int listed(const WCHAR *format, ...) {
    va_list list;
    int answer;
    va_start(list, format);
    answer = vswprintf(wide, format, list);
    va_end(list);
    return answer;
}

/* 長さを受け取らない広い字の関数。 */
static void unbounded(void) {
    static const char *const FORMATS[5] = {"", "abc", "%s-%d", "%5s|", "ab%q"};
    DWORD at, way, unit;
    for (at = 0; at < 5; at++) {
        for (way = 0; way < 3; way++) {
            const WCHAR *format = widened(layout, FORMATS[at]);
            int answer;
            widened(given_text, "xy");
            fresh(16);
            answer = way == 0 ? swprintf(wide, format, given_text, 12) : way == 1 ? _swprintf(wide, format, given_text, 12) : listed(format, given_text, 12);
            for (unit = 0; unit < 12; unit++) {
                buffer[unit] = (char)wide[unit];
            }
            add_text(way == 0 ? "swprintf." : way == 1 ? "_swprintf." : "vswprintf.");
            add_text(FORMATS[at]);
            add('=');
            add_number((DWORD)answer);
            add_marks();
            add(':');
            add_units(buffer, 12);
            finish();
        }
    }
}

ROW(swprintf_text, swprintf(NULL, layout))
ROW(swprintf_format, swprintf(wide, NULL))
ROW(plain_text, _swprintf(NULL, layout))
ROW(plain_format, _swprintf(wide, NULL))
ROW(vswprintf_text, vswprintf(NULL, layout, NULL))
ROW(vswprintf_format, vswprintf(wide, NULL, NULL))

static const Case CASES[] = {
    NAMED(swprintf_text), NAMED(swprintf_format), NAMED(plain_text), NAMED(plain_format), NAMED(vswprintf_text), NAMED(vswprintf_format),
};

void entry(void) {
    void *watch;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtprintmore: start\r\n");
    watch = AddVectoredExceptionHandler(1, noticed);
    hexes();
    rooms();
    broken();
    unbounded();
    RemoveVectoredExceptionHandler(watch);
    run_cases(CASES, sizeof(CASES) / sizeof(CASES[0]));
    put("crtprintmore: end\r\n");
    ExitProcess(42);
}
