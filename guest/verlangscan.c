/* VerLanguageNameA・W がすべての言語 ID に返す名前を、同じ答えの続く範囲にまとめて出す測定用のゲスト。 */
#define OUT_HELD 1048576
#include "out.h"

IMPORT DWORD WINAPI VerLanguageNameA(DWORD id, char *name, DWORD size);
IMPORT DWORD WINAPI VerLanguageNameW(DWORD id, unsigned short *name, DWORD size);

static char now[256], before[256];
static unsigned short wide[256], wide_before[256];

static void hex4(DWORD value) {
    char text[5];
    DWORD i;
    for (i = 0; i < 4; i++)
        text[i] = "0123456789abcdef"[(value >> (12 - 4 * i)) & 15];
    text[4] = 0;
    put(text);
}

static void escaped(const unsigned short *text) {
    char one[2];
    one[1] = 0;
    for (; *text != 0; text++) {
        if (*text >= 0x20 && *text < 0x7F) {
            one[0] = (char)*text;
            put(one);
        } else {
            put("\\u");
            hex4(*text);
        }
    }
}

static void bytes(const char *text) {
    char one[2];
    one[1] = 0;
    for (; *text != 0; text++) {
        unsigned char c = (unsigned char)*text;
        if (c >= 0x20 && c < 0x7F) {
            one[0] = (char)c;
            put(one);
        } else {
            put("\\x");
            hex4(c);
        }
    }
}

static int same(void) {
    DWORD i;
    for (i = 0; i < 256; i++) {
        if (wide[i] != wide_before[i] || now[i] != before[i])
            return 0;
        if (wide[i] == 0)
            break;
    }
    return 1;
}

static void flush(DWORD first, DWORD last, DWORD na, DWORD nw, DWORD error) {
    DWORD i;
    hex4(first);
    put("-");
    hex4(last);
    put(" a=");
    hex4(na);
    put(" w=");
    hex4(nw);
    put(" e=");
    hex4(error);
    put(" ");
    escaped(wide_before);
    for (i = 0; i < 256; i++)
        if (before[i] != (char)wide_before[i])
            break;
        else if (before[i] == 0)
            break;
    if (i < 256 && before[i] != (char)wide_before[i]) {
        put(" | ");
        bytes(before);
    }
    put("\r\n");
}

void entry(void) {
    DWORD id, first = 0, na_before = 0, nw_before = 0, error_before = 0, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("verlangscan\r\n");
    for (id = 0; id <= 0xFFFF; id++) {
        DWORD na, nw, error;
        now[0] = 0;
        wide[0] = 0;
        SetLastError(1234);
        na = VerLanguageNameA(id, now, 256);
        nw = VerLanguageNameW(id, wide, 256);
        error = GetLastError();
        if (id != 0 && (na != na_before || nw != nw_before || error != error_before || !same())) {
            flush(first, id - 1, na_before, nw_before, error_before);
            first = id;
        }
        na_before = na;
        nw_before = nw;
        error_before = error;
        for (i = 0; i < 256; i++) {
            before[i] = now[i];
            wide_before[i] = wide[i];
        }
    }
    flush(first, 0xFFFF, na_before, nw_before, error_before);
    SetLastError(1234);
    line("high", VerLanguageNameA(0x00010411, now, 256));
    put(now);
    put("\r\n");
    line("high.w", VerLanguageNameW(0xFFFF0409, wide, 256));
    escaped(wide);
    put("\r\n");
    SetLastError(1234);
    line("zero.null", VerLanguageNameA(0x0411, 0, 0));
    line("zero.null.error", GetLastError());
    SetLastError(1234);
    line("zero.null.w", VerLanguageNameW(0x0411, 0, 0));
    line("zero.null.w.error", GetLastError());
    SetLastError(1234);
    now[0] = 0;
    line("short", VerLanguageNameA(0x0411, now, 4));
    line("short.error", GetLastError());
    put("verlangscan: end\r\n");
    put_held();
    ExitProcess(42);
}
