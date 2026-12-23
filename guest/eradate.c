/*
 * 日付と時刻を文字にする関数の、暦・読む向きの印・省き方・断る順の縦断シナリオ (kernel32 の GetDateFormatA/W・GetTimeFormatA/W)。
 * 書式の文字と入れ物の大きさは guest/datefmt.c が測る。
 *
 * - 地域の別の暦 (和暦): 元号の境の前後の日付と、元号の無い古い日付を、年・元号・決まった書式で。
 * - 読む向きの印: 左から・右から・自動の旗と、数・文字・引用符・空白を混ぜた書式。
 * - 省き方: 分・秒・印を省く旗と、部分の間に置いた文字・引用符・空白の、どれが残るか。
 * - 断る順: 地域・旗・日付・大きさ・入れ物の誤りを二つずつ重ねる。
 * - 書式の中の ASCII でない文字 (W 版は番号、A 版は地域のコードページのバイト)。
 *
 * W 版の答えは番号で書く。各呼び出しの前に最後のエラーを 1234 にする。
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

#define NOW 99u

static const MOMENT MOMENTS[] = {
    {2019, 5, 0, 1, 0, 0, 0, 0}, {2019, 4, 0, 30, 0, 0, 0, 0}, {1989, 1, 0, 8, 0, 0, 0, 0}, {1989, 1, 0, 7, 0, 0, 0, 0}, {1926, 12, 0, 25, 0, 0, 0, 0}, {1926, 12, 0, 24, 0, 0, 0, 0},
    {1912, 7, 0, 30, 0, 0, 0, 0}, {1912, 7, 0, 29, 0, 0, 0, 0}, {1873, 1, 0, 1, 0, 0, 0, 0}, {1868, 10, 0, 23, 0, 0, 0, 0}, {1868, 9, 0, 8, 0, 0, 0, 0}, {1868, 1, 0, 1, 0, 0, 0, 0},
    {1867, 12, 0, 31, 0, 0, 0, 0}, {1601, 1, 0, 1, 0, 0, 0, 0}, {2020, 2, 0, 9, 0, 0, 0, 0}, {2118, 12, 0, 31, 0, 0, 0, 0}, {9999, 12, 0, 31, 0, 0, 0, 0},
    /* 17 から: 時刻と、範囲の外のもの。 */
    {2026, 1, 1, 5, 13, 45, 59, 7}, {2026, 13, 0, 1, 24, 0, 0, 0}, {30827, 9, 0, 14, 2, 48, 5, 477}, {30828, 1, 0, 1, 1, 1, 1, 1},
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
    const MOMENT *moment = at == NOW ? NULL : &MOMENTS[at];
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
    put_value(" a", at == NOW ? result != 0 : (DWORD)result);
    put_value(" error", error);
    if (at != NOW) {
        put(" bytes=");
        put_bytes((const unsigned char *)text_a, result > 0 && size > 0 ? (DWORD)result : 4);
    }
    SetLastError(MARK);
    result = kind == DATE ? GetDateFormatW(locale, flags, moment, wide_pattern, text_w, size) : GetTimeFormatW(locale, flags, moment, wide_pattern, text_w, size);
    error = GetLastError();
    put_value(" w", at == NOW ? result != 0 : (DWORD)result);
    put_value(" error", error);
    if (at != NOW) {
        put(" units=");
        put_bytes((const unsigned char *)text_w, result > 0 && size > 0 ? 2 * (DWORD)result : 8);
    }
    put("\r\n");
}

static void eras(void) {
    static const char *const PATTERNS[] = {"g|gg|ggg|y|yy|yyy|yyyy|yyyyy", "gg y'x'M d", "yyyy", "gg", "gg'x'yyyy", "dddd MMMM"};
    static const DWORD FLAGS[] = {4, 5, 6, 0xC, 0x80000004u, 0x14, 0x44};
    DWORD i;
    DWORD k;
    for (i = 0; i < 17; i++) {
        format(DATE, 0x0411, 4, i, NULL, ROOM);
        format(DATE, 0x0411, 4, i, PATTERNS[0], ROOM);
    }
    for (k = 1; k < sizeof PATTERNS / sizeof PATTERNS[0]; k++) {
        format(DATE, 0x0411, 4, 0, PATTERNS[k], ROOM);
        format(DATE, 0x0411, 4, 3, PATTERNS[k], ROOM);
        format(DATE, 0x0409, 4, 3, PATTERNS[k], ROOM);
    }
    for (k = 0; k < sizeof FLAGS / sizeof FLAGS[0]; k++) {
        format(DATE, 0x0411, FLAGS[k], 3, NULL, ROOM);
        format(DATE, 0x0409, FLAGS[k], 3, NULL, ROOM);
        format(DATE, 0x007F, FLAGS[k], 3, NULL, ROOM);
        format(DATE, 0x0411, FLAGS[k], 12, NULL, ROOM);
    }
    format(DATE, 0x0411, 4, 0, NULL, 0);
    format(DATE, 0x0411, 4, 0, NULL, 5);
}

static void marks(void) {
    static const char *const PATTERNS[] = {
        "d", "dd MM yyyy", "ddd d", "dddd, MMMM d, yyyy", "'x'd'y'M", "x d y M z", "", "xyz", "'q'", "d  M", "d//M", "/d/M/", " d ", "gg y", "MMM/dd", "d'/'M", "d/'q'/M", "dMy", "d-M-y", "d.M.y", "d:M", "d,M",
    };
    static const DWORD FLAGS[] = {0x10, 0x20, 0x40};
    static const DWORD MIXED[] = {0x11, 0x12, 0x18, 0x22, 0x28, 0x41, 0x42, 0x48, 0x50, 0x60, 0x70, 0x80000010u, 0x80000040u, 0x30, 0x80, 0x100, 0x90, 0x81, 0x84};
    DWORD i;
    DWORD k;
    for (k = 0; k < sizeof FLAGS / sizeof FLAGS[0]; k++) {
        for (i = 0; i < sizeof PATTERNS / sizeof PATTERNS[0]; i++) {
            format(DATE, 0x0409, FLAGS[k], 17, PATTERNS[i], ROOM);
        }
        format(DATE, 0x0411, FLAGS[k], 17, "ddd/dddd M y", ROOM);
        format(DATE, 0x0411, FLAGS[k] | 2, 17, NULL, ROOM);
        format(DATE, 0x0409, FLAGS[k], 17, "d/M/y", 0);
        format(DATE, 0x0409, FLAGS[k], 17, "d/M/y", 6);
    }
    for (k = 0; k < sizeof MIXED / sizeof MIXED[0]; k++) {
        format(DATE, 0x0409, MIXED[k], 17, NULL, ROOM);
        format(DATE, 0x0409, MIXED[k], 17, "d/M", ROOM);
    }
}

static void dropped(void) {
    static const char *const PATTERNS[] = {
        "ha bc mb cd se fe tg", "h'A'mm'C'ss'E'tt'G'", "h'A' mm 'C' ss 'E' tt 'G'", "h 'A'mm 'C'ss 'E'tt 'G'", "h1m2s3t4", "h 'hr' mm 'min' ss 'sec'", "'a''b'h'c''d'm'e''f's", "ss:mm:h", "ss.h", "mm:ss", "mm", "ss", "tt",
        "tt'x'", "'x'tt", " h : mm : ss ", "tt tt h", "h tt mm", "h:mm:ss tt", "h:mm:ss:tt", "h:mm tt:ss", "mm h ss h tt h", "'x' mm 'y'", "'x' ss 'y'", "x mm y", "h  mm", "h:'x':mm", "h'x:'mm", "h:mm:ss'z'", "h:mm:ss z",
        "HH'h'mm'm'ss's'", "[h][mm][ss][tt]", "h''mm''ss", "h:mm'", "'h:mm", "h\tmm\tss",
    };
    DWORD i;
    DWORD flags;
    for (i = 0; i < sizeof PATTERNS / sizeof PATTERNS[0]; i++) {
        for (flags = 0; flags <= 6; flags++) {
            if (flags != 3) {
                format(TIME, 0x0409, flags, 17, PATTERNS[i], ROOM);
            }
        }
    }
}

static void orders(void) {
    static const DWORD LOCALES[] = {0x0409, 0xFFFF, 0x00100409, 0x80000409u};
    static const char *const GOOD = "'x'";
    DWORD kind;
    DWORD i;
    for (kind = 0; kind < 2; kind++) {
        DWORD bad_flags = kind == 0 ? 3 : 0x10;
        DWORD bad_moment = 18;
        for (i = 1; i < sizeof LOCALES / sizeof LOCALES[0]; i++) {
            format((KIND)kind, LOCALES[i], 0, 17, GOOD, ROOM);
        }
        format((KIND)kind, 0xFFFF, bad_flags, 17, NULL, ROOM);
        format((KIND)kind, 0xFFFF, bad_flags, bad_moment, NULL, ROOM);
        format((KIND)kind, 0xFFFF, 0, 17, GOOD, 1);
        format((KIND)kind, 0x0409, bad_flags, bad_moment, NULL, ROOM);
        format((KIND)kind, 0x0409, bad_flags, 17, NULL, -1);
        format((KIND)kind, 0x0409, bad_flags, 17, NULL, 0);
        format((KIND)kind, 0x0409, 0, bad_moment, GOOD, 1);
        format((KIND)kind, 0x0409, 0, bad_moment, GOOD, 0);
        format((KIND)kind, 0x0409, 1, 17, "h d", ROOM);
        format((KIND)kind, 0x0409, 0x80000001u, 17, "h d", ROOM);
        format((KIND)kind, 0x0409, 0x80000000u, 17, "h d", ROOM);
        format((KIND)kind, 0x0409, 0x40000000u, 17, "h d", ROOM);
        format((KIND)kind, 0x0409, 0x40000000u, 17, NULL, ROOM);
        format((KIND)kind, 0x0409, 0, 19, NULL, ROOM);
        format((KIND)kind, 0x0409, 0, 20, NULL, ROOM);
    }
}

/* 入れ物が NULL のとき。 */
static void no_room(void) {
    DWORD kind;
    int size;
    for (kind = 0; kind < 2; kind++) {
        for (size = 0; size < 2; size++) {
            put_value(kind == 0 ? "no_room date size" : "no_room time size", (DWORD)size);
            SetLastError(MARK);
            put_value(" a", (DWORD)(kind == 0 ? GetDateFormatA(0x0409, 0, &MOMENTS[17], "yyyy", NULL, size) : GetTimeFormatA(0x0409, 0, &MOMENTS[17], "HH", NULL, size)));
            put_value(" error", GetLastError());
            SetLastError(MARK);
            put_value(" w", (DWORD)(kind == 0 ? GetDateFormatW(0x0409, 0, &MOMENTS[17], L"yyyy", NULL, size) : GetTimeFormatW(0x0409, 0, &MOMENTS[17], L"HH", NULL, size)));
            put_value(" error", GetLastError());
            put("\r\n");
        }
    }
}

/* 分と秒を省くときの、引用符と空白の並びの全ての組。 */
static void separators(void) {
    static const char *const BETWEEN[] = {"", "'C'", " ", " 'C'", "'C' ", "x", "'C''D'", "'CC'"};
    static const char *const MARKERS[] = {"t", "tt", "ttt", "h"};
    static char pattern[64];
    DWORD count = sizeof BETWEEN / sizeof BETWEEN[0];
    DWORD i;
    DWORD k;
    for (i = 0; i < count * count * 4; i++) {
        const char *const PARTS[] = {"hmm", BETWEEN[i / 4 / count], "ss", BETWEEN[i / 4 % count], MARKERS[i % 4], "'G'"};
        DWORD at = 0;
        DWORD flags;
        for (k = 0; k < sizeof PARTS / sizeof PARTS[0]; k++) {
            DWORD j;
            for (j = 0; PARTS[k][j] != 0; j++) {
                pattern[at++] = PARTS[k][j];
            }
        }
        pattern[at] = 0;
        put("between [");
        put(pattern);
        put("]");
        for (flags = 1; flags <= 5; flags += flags == 1 ? 1 : 3) {
            int result = GetTimeFormatA(0x0409, flags, &MOMENTS[17], pattern, text_a, ROOM);
            put(" [");
            put(result > 0 ? text_a : "~");
            put("]");
        }
        put("\r\n");
    }
}

/* 元号の最初の年の「元」になる書式と、向きの印の付く引用符と、書式と違う長さの答え。 */
static void first_years(void) {
    static const WCHAR WIDE[][8] = {
        {'y', 0x5E74, 0}, {'y', '\'', 0x5E74, '\'', 0}, {'y', 'y', 0x5E74, 0}, {'y', 'y', 'y', 0x5E74, 0}, {'y', ' ', 0x5E74, 0}, {0x5E74, 'y', 0}, {'y', '\'', 0x5E74, 0x5EA6, '\'', 0}, {'y', '\'', '\'', 0x5E74, 0}, {'y', 'd', 0x5E74, 0}, {'g', 'y', 0x5E74, 0},
    };
    static const char *const QUOTES[] = {"''d", "'a''b'd", "'a'd'' M", "d'a''''b'M", "d''M", "'a'  'b'", "d'"};
    static const DWORD COUNTS[] = {7, 8, 14, 15, 31, 100, 40, 41, 42, 60, 80, 90, 126, 127};
    static char pattern[256];
    static char room[2048];
    static WCHAR wide_pattern[256];
    static WCHAR wide_room[2048];
    DWORD i;
    DWORD k;
    for (i = 0; i < sizeof WIDE / sizeof WIDE[0]; i++) {
        int result = GetDateFormatW(0x0411, 4, &MOMENTS[0], WIDE[i], text_w, ROOM);
        put_value("first", i);
        put(" units=");
        put_bytes((const unsigned char *)text_w, result > 0 ? 2 * (DWORD)result : 0);
        result = GetDateFormatW(0x0411, 0, &MOMENTS[0], WIDE[i], text_w, ROOM);
        put(" plain=");
        put_bytes((const unsigned char *)text_w, result > 0 ? 2 * (DWORD)result : 0);
        put("\r\n");
    }
    for (i = 0; i < sizeof QUOTES / sizeof QUOTES[0]; i++) {
        format(DATE, 0x0409, 0x40, 17, QUOTES[i], ROOM);
    }
    format(DATE, 0x0411, 0x40000000u, 17, "ddd", ROOM);
    format(TIME, 0x0411, 0x40000000u, 17, "tt", ROOM);
    format(DATE, 0x0409, 0, 17, "\x8D\x8F\x90\x9D", ROOM);
    /* 答えが書式より長いとき (名前の書式) と短いとき (引用符)。 */
    for (i = 0; i < sizeof COUNTS / sizeof COUNTS[0]; i++) {
        DWORD count = COUNTS[i] * 2;
        for (k = 0; k < count; k++) {
            pattern[k] = i == 5 ? '\'' : "ddddMMMM"[k % 8];
            wide_pattern[k] = (unsigned char)pattern[k];
        }
        pattern[count] = 0;
        wide_pattern[count] = 0;
        put_value("answer", count);
        SetLastError(MARK);
        put_value(" a", (DWORD)GetDateFormatA(0x0409, 0, &MOMENTS[17], pattern, room, 2048));
        put_value(" error", GetLastError());
        SetLastError(MARK);
        put_value(" w", (DWORD)GetDateFormatW(0x0409, 0, &MOMENTS[17], wide_pattern, wide_room, 2048));
        put_value(" error", GetLastError());
        SetLastError(MARK);
        put_value(" size", (DWORD)GetDateFormatA(0x0409, 0, &MOMENTS[17], pattern, NULL, 0));
        put_value(" error", GetLastError());
        put("\r\n");
    }
}

/* 答えの長さの上限: 書式は 256 単位より短く、曜日の名前で答えが 256 単位の前後になる。 */
static void widest(void) {
    static char pattern[300];
    static WCHAR wide_pattern[300];
    static char room[600];
    static WCHAR wide_room[600];
    DWORD count;
    DWORD k;
    for (count = 243; count < 252; count++) {
        for (k = 0; k < count + 4; k++) {
            pattern[k] = k < count ? 'x' : 'd';
            wide_pattern[k] = (unsigned char)pattern[k];
        }
        pattern[count + 4] = 0;
        wide_pattern[count + 4] = 0;
        put_value("widest", count);
        SetLastError(MARK);
        put_value(" a", (DWORD)GetDateFormatA(0x0409, 0, &MOMENTS[17], pattern, room, 600));
        put_value(" error", GetLastError());
        SetLastError(MARK);
        put_value(" w", (DWORD)GetDateFormatW(0x0409, 0, &MOMENTS[17], wide_pattern, wide_room, 600));
        put_value(" error", GetLastError());
        put("\r\n");
    }
}

/* 書式の中の ASCII でない文字。A 版は地域のコードページ (1252・932) のバイト、W 版は番号。 */
static void foreign(void) {
    static const WCHAR WIDE[] = {'y', 0x5E74, 'M', 0x6708, 0xD840, 0xDC0B, 0xD800, 'd', 0x200E, 0xFF59, 0x0130, 0};
    static const char *const BYTES[] = {"y\xE9'M\x80'd", "y\x94\x4E'M'\x8C\x8E d\xB1", "\x83\x64\x83", "y\x81"};
    static const DWORD LOCALES[] = {0x0409, 0x0411, 0x007F};
    DWORD kind;
    DWORD l;
    DWORD i;
    int result;
    for (kind = 0; kind < 2; kind++) {
        for (l = 0; l < 3; l++) {
            put(kind == 0 ? "foreign date" : "foreign time");
            put_value(" locale", LOCALES[l]);
            SetLastError(MARK);
            result = kind == 0 ? GetDateFormatW(LOCALES[l], 0, &MOMENTS[17], WIDE, text_w, ROOM) : GetTimeFormatW(LOCALES[l], 0, &MOMENTS[17], WIDE, text_w, ROOM);
            put_value(" w", (DWORD)result);
            put_value(" error", GetLastError());
            put(" units=");
            put_bytes((const unsigned char *)text_w, result > 0 ? 2 * (DWORD)result : 0);
            for (i = 0; i < sizeof BYTES / sizeof BYTES[0]; i++) {
                SetLastError(MARK);
                result = kind == 0 ? GetDateFormatA(LOCALES[l], 0, &MOMENTS[17], BYTES[i], text_a, ROOM) : GetTimeFormatA(LOCALES[l], 0, &MOMENTS[17], BYTES[i], text_a, ROOM);
                put_value(" a", (DWORD)result);
                put_value(" error", GetLastError());
                put(" bytes=");
                put_bytes((const unsigned char *)text_a, result > 0 ? (DWORD)result : 0);
            }
            put("\r\n");
        }
    }
}

/* 長い書式と長い答え。 */
static void lengths(void) {
    static char pattern[400];
    static char room[2048];
    static WCHAR wide_pattern[400];
    static WCHAR wide_room[2048];
    static const DWORD COUNTS[] = {31, 32, 50, 51, 127, 128, 254, 255, 256, 257, 300};
    DWORD i;
    DWORD k;
    for (i = 0; i < 2 * (sizeof COUNTS / sizeof COUNTS[0]); i++) {
        DWORD count = COUNTS[i / 2];
        for (k = 0; k < count; k++) {
            pattern[k] = i % 2 == 0 ? 'x' : k % 2 == 0 ? 'd' : '-';
            wide_pattern[k] = (unsigned char)pattern[k];
        }
        pattern[count] = 0;
        wide_pattern[count] = 0;
        put_value(i % 2 == 0 ? "length plain" : "length days", count);
        SetLastError(MARK);
        put_value(" date a", (DWORD)GetDateFormatA(0x0409, 0, &MOMENTS[17], pattern, room, 2048));
        put_value(" error", GetLastError());
        SetLastError(MARK);
        put_value(" w", (DWORD)GetDateFormatW(0x0409, 0, &MOMENTS[17], wide_pattern, wide_room, 2048));
        put_value(" error", GetLastError());
        SetLastError(MARK);
        put_value(" time a", (DWORD)GetTimeFormatA(0x0409, 0, &MOMENTS[17], pattern, room, 2048));
        put_value(" error", GetLastError());
        SetLastError(MARK);
        put_value(" w", (DWORD)GetTimeFormatW(0x0409, 0, &MOMENTS[17], wide_pattern, wide_room, 2048));
        put_value(" error", GetLastError());
        put("\r\n");
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("eradate: start\r\n");
    eras();
    marks();
    dropped();
    orders();
    no_room();
    foreign();
    lengths();
    widest();
    separators();
    first_years();
    put("eradate: end\r\n");
    ExitProcess(42);
}
