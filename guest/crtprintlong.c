/*
 * msvcrt.dll の書式つきの書き出しの、有限でない数・長い精度・桁のあふれる幅と精度。行の形は printcut.h。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"
#define UNIT char
#define ROOM 1400
#include "safecall.h"
#include "printcut.h"
int _fltused = 0;

IMPORT int _snprintf(char *text, size_t count, const char *format, ...);
IMPORT int sprintf_s(char *text, size_t size, const char *format, ...);

static void fresh(DWORD count) {
    DWORD at;
    for (at = 0; at < count; at++) {
        buffer[at] = '~';
    }
    begin();
}

/* 有限でない数と、精度の上限。 */
static void longs(void) {
    static const char *const FORMATS[17] = {
        "%f", "%e", "%g", "%G", "%.0f", "%10.1f|", "%010.1f|", "%.3g", "%.511f", "%.512f", "%.513f", "%.600f", "%.600e", "%.600g", "%#.600g", "%.600a", "%.1000f",
    };
    static const unsigned long long VALUES[7] = {
        0x7FF0000000000000ull, 0xFFF0000000000000ull, 0x7FF8000000000000ull, 0xFFF8000000000000ull, 0x7FF0000000000001ull, 0x3FF8000000000000ull, 0x7FEFFFFFFFFFFFFFull,
    };
    DWORD at, value;
    for (at = 0; at < 17; at++) {
        for (value = 0; value < 7; value++) {
            Real real;
            int answer;
            real.bits = VALUES[value];
            fresh(ROOM);
            answer = _snprintf(buffer, ROOM, FORMATS[at], real.value);
            add_case("long", FORMATS[at], value);
            add_written(answer);
        }
    }
    {
        static const char *const WHOLES[8] = {"%.511d", "%.512d", "%.513d", "%.600d", "%.600x", "%600d", "%.1000I64d", "%#.600o"};
        for (at = 0; at < 8; at++) {
            int answer;
            fresh(ROOM);
            answer = _snprintf(buffer, ROOM, WHOLES[at], 7, 0);
            add_case("whole", WHOLES[at], 0);
            add_written(answer);
        }
    }
}

/* 32 ビットに収まらない幅と精度。 */
static void huge(void) {
    static const char *const FORMATS[14] = {
        "%4294967297d", "%4294967299d", "%99999999999d", "%2147483648d", "%2147483647d", "%2147483649d", "%.4294967297d", "%.4294967299d", "%.99999999999d", "%.2147483648d", "%.2147483649d", "%.4294967297s", "%.2147483648s", "%4294967299s",
    };
    DWORD at;
    for (at = 0; at < 14; at++) {
        DWORD given = at > 10 ? (DWORD) "xy" : 7;
        int answer;
        fresh(80);
        answer = _snprintf(buffer, 60, FORMATS[at], given);
        add_case("huge", FORMATS[at], 0);
        add_written(answer);
        fresh(80);
        answer = sprintf_s(buffer, 60, FORMATS[at], given);
        add_case("huge", FORMATS[at], 1);
        add_written(answer);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtprintlong: start\r\n");
    AddVectoredExceptionHandler(1, noticed);
    longs();
    huge();
    put("crtprintlong: end\r\n");
    ExitProcess(42);
}
