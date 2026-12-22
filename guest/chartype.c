/*
 * 文字の種類と、文字ごとの前後への移動の縦断シナリオ (user32 の IsCharAlphaA・IsCharAlphaNumericA・IsCharUpperA・
 * IsCharLowerA・IsCharAlphaW・CharNextW・CharPrevW・CharNextExA・CharPrevExA・CharLowerBuffW・CharUpperBuffW)。
 *
 * - <関数>.a=...: 256 バイトの答えが 0 でないバイトのビット (下位のバイトから 32 ずつ 8 語)。<関数>.a.values: 0 でない答えの OR。
 *   <関数>.a.high: 引数の上位の 24 ビットに 0x123456 を足しても同じ答えだった数 (256 のうち)。
 * - alpha.w.*: IsCharAlphaW が、GetStringTypeW(CT_CTYPE1) の C1_ALPHA (0x100) と違う単位の数と、違った単位。
 * - next.<前>: CharNextW が文字列 <前><単位>b で進む数が 1 でない単位の範囲 (前が無ければ単位から始める)。start>end:進む数。
 * - prev.<前>: CharPrevW が文字列 <前><単位>b の b の位置から戻る数が 1 でない単位の範囲。
 * - next.marks・prev.marks: 結合文字の続く文字列の、全ての位置から進む・戻る数。
 * - nextex.<頁>・prevex.<頁>: 256 バイトのうち、CharNextExA が 2 進む (次のバイトが 0x40・0x81・0)、CharPrevExA が
 *   2 戻るバイトのビット。
 * - lower.*・upper.*: CharLowerBuffW・CharUpperBuffW が LCMapStringW と違う単位の数と、長さ・NUL・NULL の答え。
 *
 * どの行も、呼ぶ前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI IsCharAlphaA(char c);
IMPORT BOOL WINAPI IsCharAlphaNumericA(char c);
IMPORT BOOL WINAPI IsCharUpperA(char c);
IMPORT BOOL WINAPI IsCharLowerA(char c);
IMPORT BOOL WINAPI IsCharAlphaW(DWORD c);
IMPORT WCHAR *WINAPI CharNextW(const WCHAR *text);
IMPORT WCHAR *WINAPI CharPrevW(const WCHAR *start, const WCHAR *current);
IMPORT char *WINAPI CharNextExA(unsigned short page, const char *current, DWORD flags);
IMPORT char *WINAPI CharPrevExA(unsigned short page, const char *start, const char *current, DWORD flags);
IMPORT DWORD WINAPI CharLowerBuffW(WCHAR *text, DWORD length);
IMPORT DWORD WINAPI CharUpperBuffW(WCHAR *text, DWORD length);
IMPORT BOOL WINAPI GetStringTypeW(DWORD kind, const WCHAR *text, int length, unsigned short *types);
IMPORT int WINAPI LCMapStringW(DWORD locale, DWORD flags, const WCHAR *text, int len, WCHAR *dest, int dest_len);

#define MARK 1234u
#define CT_CTYPE1 1u
#define C1_ALPHA 0x100u
#define LCMAP_LOWERCASE 0x100u
#define LCMAP_UPPERCASE 0x200u
#define CHUNK 256u

typedef BOOL(WINAPI *BYTE_KIND)(DWORD c);
typedef DWORD(WINAPI *WIDE_BUFF)(WCHAR *text, DWORD length);

static DWORD bits[8];

static void clear_bits(void) {
    int i;
    for (i = 0; i < 8; i++) {
        bits[i] = 0;
    }
}

static void set_bit(DWORD at) {
    bits[at / 32] |= 1u << (at % 32);
}

static void put_bits(const char *name, const char *part) {
    int i;
    put(name);
    put(part);
    put("=");
    for (i = 0; i < 8; i++) {
        put(i == 0 ? "" : " ");
        put_hex(bits[i]);
    }
    put("\r\n");
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void put_unit(DWORD value) {
    static const char digits[] = "0123456789abcdef";
    char text[5];
    int i;
    for (i = 0; i < 4; i++) {
        text[i] = digits[(value >> (12 - 4 * i)) & 0xFu];
    }
    text[4] = 0;
    put(text);
}

static void bytes(const char *name, BYTE_KIND kind) {
    DWORD byte;
    DWORD values = 0;
    DWORD same = 0;
    clear_bits();
    for (byte = 0; byte < 256; byte++) {
        DWORD got;
        SetLastError(MARK);
        got = (DWORD)kind(byte);
        values |= got;
        if (got != 0) {
            set_bit(byte);
        }
        if ((DWORD)kind(byte | 0x12345600u) == got) {
            same++;
        }
    }
    put_bits(name, ".a");
    put(name);
    result(".a.values", values);
    put(name);
    line(".a.high", same);
}

static void wide_alpha(void) {
    DWORD unit;
    DWORD values = 0;
    DWORD other = 0;
    DWORD high = 0;
    SetLastError(MARK);
    for (unit = 0; unit < 0x10000u; unit++) {
        WCHAR one = (WCHAR)unit;
        unsigned short type = 0;
        DWORD got = (DWORD)IsCharAlphaW(unit);
        GetStringTypeW(CT_CTYPE1, &one, 1, &type);
        values |= got;
        if ((got != 0) != ((type & C1_ALPHA) != 0)) {
            other++;
            if (other <= 64) {
                put("alpha.w.other=");
                put_unit(unit);
                put(":");
                put_hex(type);
                put("\r\n");
            }
        }
        if ((DWORD)IsCharAlphaW(unit | 0x12340000u) == got) {
            high++;
        }
    }
    result("alpha.w.values", values);
    line("alpha.w.others", other);
    line("alpha.w.high", high);
}

/* 値が 1 でない単位の範囲を書く。 */
static DWORD run_start;
static DWORD run_value;

static void run_flush(DWORD end) {
    if (run_value != 1) {
        put(" ");
        put_unit(run_start);
        put(">");
        put_unit(end - 1);
        put(":");
        put_unit(run_value & 0xFFFFu);
    }
}

static void run_step(DWORD unit, DWORD value) {
    if (unit == 0) {
        run_start = 0;
        run_value = value;
    } else if (value != run_value) {
        run_flush(unit);
        run_start = unit;
        run_value = value;
    }
}

static void moves(const char *name, DWORD before, DWORD count) {
    WCHAR text[8];
    DWORD unit;
    DWORD i;
    put("next.");
    put(name);
    put("=");
    for (unit = 0; unit < 0x10000u; unit++) {
        for (i = 0; i < count; i++) {
            text[i] = (WCHAR)before;
        }
        text[count] = (WCHAR)unit;
        text[count + 1] = 'b';
        text[count + 2] = 0;
        run_step(unit, (DWORD)(CharNextW(text) - text));
    }
    run_flush(0x10000u);
    put("\r\nprev.");
    put(name);
    put("=");
    for (unit = 0; unit < 0x10000u; unit++) {
        text[count] = (WCHAR)unit;
        run_step(unit, (DWORD)(text + count + 1 - CharPrevW(text, text + count + 1)));
    }
    run_flush(0x10000u);
    put("\r\n");
}

static void positions(const char *name, const WCHAR *text, DWORD count) {
    DWORD at;
    SetLastError(MARK);
    put(name);
    put(".next=");
    for (at = 0; at <= count; at++) {
        put_unit((DWORD)(CharNextW(text + at) - text));
        put(" ");
    }
    result("last", 0);
    SetLastError(MARK);
    put(name);
    put(".prev=");
    for (at = 0; at <= count; at++) {
        put_unit((DWORD)(CharPrevW(text, text + at) - text));
        put(" ");
    }
    result("last", 0);
    SetLastError(MARK);
    put(name);
    put(".prev.from1=");
    for (at = 0; at <= count; at++) {
        put_unit((DWORD)(CharPrevW(text + 1, text + at) - text) & 0xFFFFu);
        put(" ");
    }
    result("last", 0);
}

static void page(const char *name, unsigned short number, DWORD flags) {
    static const unsigned char seconds[3] = {0x40, 0x81, 0x00};
    static const char *const parts[3] = {".next40", ".next81", ".next00"};
    char text[4];
    DWORD byte;
    DWORD odd = 0;
    int i;
    SetLastError(MARK);
    for (i = 0; i < 3; i++) {
        clear_bits();
        for (byte = 0; byte < 256; byte++) {
            DWORD moved;
            text[0] = (char)byte;
            text[1] = (char)seconds[i];
            text[2] = 'b';
            text[3] = 0;
            moved = (DWORD)(CharNextExA(number, text, flags) - text);
            if (moved == 2) {
                set_bit(byte);
            } else if (moved != (byte == 0 ? 0u : 1u)) {
                odd++;
            }
        }
        put(name);
        put_bits("", parts[i]);
    }
    clear_bits();
    for (byte = 0; byte < 256; byte++) {
        DWORD back;
        text[0] = (char)byte;
        text[1] = 0x40;
        text[2] = 'b';
        text[3] = 0;
        back = (DWORD)(text + 2 - CharPrevExA(number, text, text + 2, flags));
        if (back == 2) {
            set_bit(byte);
        } else if (back != 1) {
            odd++;
        }
    }
    put(name);
    put_bits("", ".prev");
    /* 戻る先を決めるのに初めから歩くか: 先頭のバイトだけが続く列。 */
    text[0] = (char)0x81;
    text[1] = (char)0x81;
    text[2] = (char)0x81;
    text[3] = 0;
    put(name);
    put(".chain=");
    for (i = 0; i <= 3; i++) {
        put_unit((DWORD)(CharPrevExA(number, text, text + i, flags) - text));
        put(" ");
    }
    result("odd", odd);
}

static void buff(const char *name, WIDE_BUFF change, DWORD map) {
    static WCHAR text[CHUNK];
    static WCHAR source[CHUNK];
    static WCHAR mapped[CHUNK];
    DWORD first;
    DWORD other = 0;
    DWORD lengths = 0;
    DWORD i;
    for (first = 0; first < 0x10000u; first += CHUNK) {
        for (i = 0; i < CHUNK; i++) {
            source[i] = (WCHAR)(first + i);
            text[i] = (WCHAR)(first + i);
        }
        LCMapStringW(0x400u, map, source, (int)CHUNK, mapped, (int)CHUNK);
        lengths += change(text, CHUNK);
        for (i = 0; i < CHUNK; i++) {
            if (text[i] != mapped[i]) {
                other++;
            }
        }
    }
    put(name);
    line(".others", other);
    put(name);
    line(".lengths", lengths);
    text[0] = 'a';
    text[1] = 'B';
    text[2] = 0;
    text[3] = 'c';
    text[4] = 'D';
    text[5] = 'e';
    text[6] = 'F';
    SetLastError(MARK);
    i = change(text, 5);
    put(name);
    result(".five", i);
    put(name);
    put(".text=");
    for (i = 0; i < 7; i++) {
        put_unit(text[i]);
        put(" ");
    }
    put("\r\n");
    SetLastError(MARK);
    i = change(text, 0);
    put(name);
    result(".zero", i);
    SetLastError(MARK);
    i = change(NULL, 0);
    put(name);
    result(".null", i);
}

void entry(void) {
    static const WCHAR marks[] = {'a', 0x0300, 0x0301, 'b', 0x3099, 0x304B, 0x3099, 0xD842, 0xDFB7, 'c', 0};
    static const WCHAR lead_marks[] = {0x0300, 0x0301, 'b', 0x0300, 0};
    static const WCHAR empty[] = {0, 'a', 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("chartype: start\r\n");
    bytes("alpha", (BYTE_KIND)IsCharAlphaA);
    bytes("alnum", (BYTE_KIND)IsCharAlphaNumericA);
    bytes("upper", (BYTE_KIND)IsCharUpperA);
    bytes("lower", (BYTE_KIND)IsCharLowerA);
    wide_alpha();
    moves("bare", 0, 0);
    moves("a", 'a', 1);
    moves("kana", 0x304B, 1);
    moves("mark", 0x0300, 2);
    positions("marks", marks, 10);
    positions("lead_marks", lead_marks, 4);
    positions("empty", empty, 2);
    page("acp", 0, 0);
    page("oem", 1, 0);
    page("mac", 2, 0);
    page("thread", 3, 0);
    page("symbol", 42, 0);
    page("p437", 437, 0);
    page("p932", 932, 0);
    page("p932.flags", 932, 1);
    page("p936", 936, 0);
    page("p949", 949, 0);
    page("p950", 950, 0);
    page("p1252", 1252, 0);
    page("p1361", 1361, 0);
    page("p20932", 20932, 0);
    page("p50220", 50220, 0);
    page("p51932", 51932, 0);
    page("p54936", 54936, 0);
    page("p65001", 65001, 0);
    page("p9999", 9999, 0);
    buff("lowerbuff", CharLowerBuffW, LCMAP_LOWERCASE);
    buff("upperbuff", CharUpperBuffW, LCMAP_UPPERCASE);
    ExitProcess(42);
}
