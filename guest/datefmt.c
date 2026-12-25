/*
 * 日付と時刻を文字にする縦断シナリオ (kernel32 の GetDateFormatA/W・GetTimeFormatA/W)。
 *
 * 地域は 0x0409 (英語、米国)・0x0411 (日本語)・0x007F (地域によらない) と、受け付けない 0xFFFF。日付は 2026-01-05 (月)・
 * 2024-02-29 (木)・1999-12-31 (金) と、範囲の外のもの。時刻は 0:05:09・12:00:00・13:45:59 と、範囲の外のもの。
 *
 * - 書式の文字: d・M・y・g の 1〜6 個、h・H・m・s・t の 1〜4 個、引用符、引用符の重なり、閉じない引用符、他の文字、空。
 * - 旗: 短い・長い・年と月、分と秒を省く・印を省く・24 時間、書式と一緒に渡したもの、知らない旗。
 * - 入れ物: 大きさ 0・足りない・ちょうど、曜日が日付と合わないもの、NULL の時刻 (今) は書いた長さが 0 でないかだけ。
 *
 * A 版と W 版の両方を呼び、W 版は番号で書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned short WORD16;

typedef struct {
    WORD16 year;
    WORD16 month;
    WORD16 weekday;
    WORD16 day;
    WORD16 hour;
    WORD16 minute;
    WORD16 second;
    WORD16 milliseconds;
} MOMENT;

IMPORT int WINAPI GetDateFormatA(DWORD locale, DWORD flags, const MOMENT *moment, LPCSTR format, char *text, int size);
IMPORT int WINAPI GetDateFormatW(DWORD locale, DWORD flags, const MOMENT *moment, const WCHAR *format, WCHAR *text, int size);
IMPORT int WINAPI GetTimeFormatA(DWORD locale, DWORD flags, const MOMENT *moment, LPCSTR format, char *text, int size);
IMPORT int WINAPI GetTimeFormatW(DWORD locale, DWORD flags, const MOMENT *moment, const WCHAR *format, WCHAR *text, int size);

#define MARK 1234u
#define ROOM 120

static char text_a[ROOM];
static WCHAR text_w[ROOM];
static WCHAR wide[ROOM];

static const MOMENT MOMENTS[] = {
    {2026, 1, 1, 5, 0, 5, 9, 7}, {2024, 2, 4, 29, 12, 0, 0, 0}, {1999, 12, 5, 31, 13, 45, 59, 999},
    {2026, 1, 3, 5, 23, 59, 59, 0}, {2023, 2, 0, 29, 24, 0, 0, 0}, {2026, 13, 0, 1, 1, 60, 0, 0}, {1600, 1, 0, 1, 1, 0, 60, 0}, {2026, 4, 0, 31, 1, 0, 0, 1000}, {1601, 1, 1, 1, 0, 0, 0, 0},
    {2026, 1, 7, 5, 1, 1, 1, 1}, {2026, 1, 0, 0, 1, 1, 1, 1},
};

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_bytes(const unsigned char *bytes, DWORD count) {
    static const char DIGITS[] = "0123456789abcdef";
    DWORD i;
    char pair[3];
    pair[2] = 0;
    for (i = 0; i < count; i++) {
        pair[0] = DIGITS[bytes[i] >> 4];
        pair[1] = DIGITS[bytes[i] & 15];
        put(pair);
    }
}

typedef enum { DATE, TIME } KIND;

static void format(KIND kind, DWORD locale, DWORD flags, DWORD at, LPCSTR pattern, int size) {
    const MOMENT *moment = at == 99 ? NULL : &MOMENTS[at];
    const WCHAR *wide_pattern = pattern == NULL ? NULL : wide;
    int result;
    int i;
    DWORD error;
    if (pattern != NULL) {
        for (i = 0; i == 0 || pattern[i - 1] != 0; i++) {
            wide[i] = (unsigned char)pattern[i];
        }
    }
    for (i = 0; i < ROOM; i++) {
        text_a[i] = '~';
        text_w[i] = '~';
    }
    put(kind == DATE ? "date" : "time");
    put_value(" locale", locale);
    put_value(" flags", flags);
    put_value(" at", at);
    put(" [");
    put(pattern == NULL ? "NULL" : pattern);
    put("]");
    put_value(" size", (DWORD)size);
    SetLastError(MARK);
    result = kind == DATE ? GetDateFormatA(locale, flags, moment, pattern, text_a, size) : GetTimeFormatA(locale, flags, moment, pattern, text_a, size);
    error = GetLastError();
    put_value(" a", at == 99 ? result != 0 : (DWORD)result);
    put_value(" error", error);
    if (at != 99) {
        put(" bytes=");
        put_bytes((const unsigned char *)text_a, result > 0 && size > 0 ? (DWORD)result : 4);
    }
    SetLastError(MARK);
    result = kind == DATE ? GetDateFormatW(locale, flags, moment, wide_pattern, text_w, size) : GetTimeFormatW(locale, flags, moment, wide_pattern, text_w, size);
    error = GetLastError();
    put_value(" w", at == 99 ? result != 0 : (DWORD)result);
    put_value(" error", error);
    if (at != 99) {
        put(" units=");
        put_bytes((const unsigned char *)text_w, result > 0 && size > 0 ? 2 * (DWORD)result : 8);
    }
    put("\r\n");
}

static void dates(void) {
    static const DWORD LOCALES[] = {0x0409, 0x0411, 0x007F};
    static const char *const PATTERNS[] = {
        "d|dd|ddd|dddd|ddddd", "M|MM|MMM|MMMM|MMMMM", "y|yy|yyy|yyyy|yyyyy|yyyyyy", "g|gg|ggg", "yyyy'-'MM'-'dd", "'it''s' d", "'open d", "''d''", "D Y h m s t H", "d MMMM", "MMMM d", "", "\\d\"d\"",
        "ddMMyyyy", "yyyy\\MM",
    };
    static const DWORD FLAGS[] = {0, 1, 2, 8, 3, 9, 0x80000000u, 0x80000001u, 4, 0x10, 0x20, 0x30, 0x40, 0x80, 0x100};
    DWORD l;
    DWORD i;
    for (l = 0; l < 3; l++) {
        for (i = 0; i < sizeof PATTERNS / sizeof PATTERNS[0]; i++) {
            format(DATE, LOCALES[l], 0, i % 3, PATTERNS[i], ROOM);
        }
        for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
            format(DATE, LOCALES[l], FLAGS[i], 0, NULL, ROOM);
        }
    }
    for (i = 0; i < sizeof MOMENTS / sizeof MOMENTS[0]; i++) {
        format(DATE, 0x0409, 0, i, "dddd yyyy MM dd", ROOM);
    }
    for (i = 0; i < 12; i++) {
        format(DATE, 0x0409, 0, 0, "yyyy-MM-dd", (int)i);
    }
    format(DATE, 0x0409, 0, 0, "yyyy-MM-dd", -1);
    format(DATE, 0x0409, 1, 0, "yyyy", ROOM);
    format(DATE, 0x0409, 0x80000000u, 0, "yyyy", ROOM);
    format(DATE, 0xFFFF, 0, 0, "yyyy", ROOM);
    format(DATE, 0x0409, 0, 99, "yyyy", ROOM);
    format(DATE, 0x0400, 0, 0, "ddd", ROOM);
    format(DATE, 0x0800, 0, 0, "ddd", ROOM);
    format(DATE, 0, 0, 0, "ddd", ROOM);
}

static void clocks(void) {
    static const DWORD LOCALES[] = {0x0409, 0x0411, 0x007F};
    static const char *const PATTERNS[] = {
        "h|hh|hhh", "H|HH|HHH", "m|mm|mmm", "s|ss|sss", "t|tt|ttt", "hh':'mm':'ss tt", "'o''clock' h", "'open h", "d M y g", "HHmmss", "", "h.m,s", "tt h:mm", "h:mm tt", "h\\m",
    };
    static const DWORD FLAGS[] = {0, 1, 2, 3, 4, 8, 6, 0xC, 0xE, 0xF, 0x10, 0x80000000u, 0x80000008u};
    DWORD l;
    DWORD i;
    for (l = 0; l < 3; l++) {
        for (i = 0; i < 3 * (sizeof PATTERNS / sizeof PATTERNS[0]); i++) {
            if (l == 0 || i % 3 == 2) {
                format(TIME, LOCALES[l], 0, i % 3, PATTERNS[i / 3], ROOM);
            }
        }
        for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
            format(TIME, LOCALES[l], FLAGS[i], 2, NULL, ROOM);
        }
    }
    for (i = 1; i < 0x10; i++) {
        format(TIME, 0x0409, i, 2, "'a' h ':' mm '-' ss '=' tt '!'", ROOM);
        format(TIME, 0x0409, i, 2, "tt h:mm:ss", ROOM);
    }
    for (i = 0; i < sizeof MOMENTS / sizeof MOMENTS[0]; i++) {
        format(TIME, 0x0409, 0, i, "HH:mm:ss", ROOM);
    }
    for (i = 6; i < 11; i++) {
        format(TIME, 0x0409, 0, 0, "HH:mm:ss", (int)i);
    }
    format(TIME, 0x0409, 0, 0, "HH:mm:ss", 0);
    format(TIME, 0x0409, 0, 0, "HH:mm:ss", -1);
    format(TIME, 0xFFFF, 0, 0, "HH", ROOM);
    format(TIME, 0x0409, 0, 99, "HH:mm", ROOM);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("datefmt: start\r\n");
    dates();
    clocks();
    put("datefmt: end\r\n");
    ExitProcess(42);
}
