/*
 * msvcrt.dll の書式の `%Z` (計数つきの文字列: 長さ・最大の長さ・番地)。
 *
 * 行は `書式.引数=狭い書式の答え印:文|広い書式の答え印:文` (印は safecall.h)。引数は 0: NULL、1: 番地が NULL、2: 長さ 0、3: 5 バイト "abcde"、
 * 4: 広い字の "xyz" (6 バイト)、5: 広い字で 5 バイト、6: 途中に 0。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"
#define UNIT char
#define ROOM 40
#include "safecall.h"
int _fltused = 0;

typedef unsigned short WCHAR;
typedef struct {
    WCHAR length;
    WCHAR most;
    const void *text;
} Counted;

IMPORT int _snprintf(char *text, size_t count, const char *format, ...);
IMPORT int _snwprintf(WCHAR *text, size_t count, const WCHAR *format, ...);

static WCHAR wide[ROOM + 1];

static void fresh(void) {
    DWORD at;
    for (at = 0; at < ROOM; at++) {
        buffer[at] = 0;
        wide[at] = 0;
    }
    begin();
}

static void add_result(int answer) {
    DWORD at;
    add_number((DWORD)answer);
    add_marks();
    add(':');
    for (at = 0; at < ROOM && buffer[at] != 0; at++) {
        add(buffer[at]);
    }
}

void entry(void) {
    static const char *const FORMATS[20] = {
        "%Z", "%wZ", "%lZ", "%hZ", "%8Z|", "%-8Z|", "%08Z|", "%.2Z|", "%.0Z|", "%.9Z|", "%8wZ|", "%.2wZ|", "%.1wZ|", "%+Z", "%#Z", "%*Z|", "%.*Z|", "%I64Z", "%llZ", "%hwZ",
    };
    static const WCHAR XYZ[4] = {'x', 'y', 'z', 0};
    static const Counted GIVEN[7] = {
        {0, 0, NULL}, {4, 4, NULL}, {0, 8, "abcde"}, {5, 8, "abcde"}, {6, 8, XYZ}, {5, 8, XYZ}, {4, 8, "a\0bc"},
    };
    DWORD at, which, unit;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtcounted: start\r\n");
    AddVectoredExceptionHandler(1, noticed);
    for (at = 0; at < 20; at++) {
        for (which = 0; which < 7; which++) {
            const Counted *counted = which == 0 ? NULL : &GIVEN[which];
            int starred = at == 15 || at == 16;
            WCHAR format[10];
            int answer;
            for (unit = 0; FORMATS[at][unit] != 0; unit++) {
                format[unit] = (unsigned char)FORMATS[at][unit];
            }
            format[unit] = 0;
            add_text(FORMATS[at]);
            add('.');
            add_number(which);
            add('=');
            fresh();
            answer = starred ? _snprintf(buffer, ROOM - 1, FORMATS[at], 7, counted) : _snprintf(buffer, ROOM - 1, FORMATS[at], counted);
            add_result(answer);
            add('|');
            fresh();
            answer = starred ? _snwprintf(wide, ROOM - 1, format, 7, counted) : _snwprintf(wide, ROOM - 1, format, counted);
            for (unit = 0; unit < ROOM; unit++) {
                buffer[unit] = (char)wide[unit];
            }
            add_result(answer);
            finish();
        }
    }
    put("crtcounted: end\r\n");
    ExitProcess(42);
}
