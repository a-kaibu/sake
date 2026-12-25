/*
 * msvcrt.dll の整数の読み書きを、標準入力の行で呼ぶ。固定の行は Windows の実機の出力 (guest/crtprop.golden) と照らし、
 * 任意の行は Rust の計算と照らす (crates/sake/tests/msvcrtprop.rs)。
 *
 * - `s 基数 文字列`: strtol・strtoul・_strtoi64 の値 (16 進)、読み終えた位置、errno。
 * - `w 基数 上の語 下の語` (どれも 16 進): _i64toa の字、下の語の _itoa と _ultoa の字。
 */
#include "row.h"
#include "crt.h"

IMPORT long strtol(const char *text, char **end, int radix);
IMPORT unsigned long strtoul(const char *text, char **end, int radix);
IMPORT LONGLONG _strtoi64(const char *text, char **end, int radix);
IMPORT char *_i64toa(LONGLONG value, char *to, int radix);
IMPORT char *_itoa(int value, char *to, int radix);
IMPORT char *_ultoa(unsigned long value, char *to, int radix);
IMPORT int *_errno(void);
IMPORT BOOL WINAPI ReadFile(HANDLE file, void *buffer, DWORD len, DWORD *read, LPVOID overlapped);

#define INPUT_ROOM 8192

static char input[INPUT_ROOM + 1];

static DWORD hex(const char **at) {
    DWORD value = 0;
    while (**at != 0 && **at != ' ') {
        char c = *(*at)++;
        value = value * 16 + (DWORD)(c <= '9' ? c - '0' : c - 'a' + 10);
    }
    if (**at == ' ') {
        (*at)++;
    }
    return value;
}

static void answered(DWORD high, DWORD low, const char *end, const char *text) {
    add(' ');
    add_hex(high, 8);
    add_hex(low, 8);
    add('@');
    add_number((DWORD)(end - text));
    add('e');
    add_number((DWORD)*_errno());
}

static void parse(const char *line, int radix) {
    char *end;
    long one;
    unsigned long two;
    LONGLONG three;
    add('s');
    *_errno() = 0;
    one = strtol(line, &end, radix);
    answered(0, (DWORD)one, end, line);
    *_errno() = 0;
    two = strtoul(line, &end, radix);
    answered(0, two, end, line);
    *_errno() = 0;
    three = _strtoi64(line, &end, radix);
    answered((DWORD)((unsigned long long)three >> 32), (DWORD)three, end, line);
}

static void written(const char *line, int radix) {
    char text[72];
    DWORD high = hex(&line);
    DWORD low = hex(&line);
    add_text("w ");
    add_text(_i64toa((LONGLONG)(((unsigned long long)high << 32) | low), text, radix));
    add(' ');
    add_text(_itoa((int)low, text, radix));
    add(' ');
    add_text(_ultoa(low, text, radix));
}

void entry(void) {
    DWORD total = 0;
    DWORD got = 0;
    char *at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    while (total < INPUT_ROOM && ReadFile(GetStdHandle((DWORD)-10), input + total, INPUT_ROOM - total, &got, NULL) && got != 0) {
        total += got;
    }
    input[total] = 0;
    at = input;
    while (*at != 0) {
        char *line = at;
        const char *rest;
        char kind;
        int radix;
        while (*at != 0 && *at != '\n') {
            at++;
        }
        if (*at != 0) {
            *at++ = 0;
        }
        kind = line[0];
        rest = line + 2;
        radix = (int)hex(&rest);
        if (kind == 's') {
            parse(rest, radix);
        } else {
            written(rest, radix);
        }
        finish();
    }
    ExitProcess(42);
}
