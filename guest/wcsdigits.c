/*
 * msvcrt.dll の wcstol が数字と読む単位を、0x7FFF までの単位で調べる (残りは guest/wcsdigith.c)。number.<単位>=<単位と値の差>: 一字の文字列 (基数 36) を数と読んだ単位。
 */
#ifndef FIRST
#define NAME "wcsdigits"
#define FIRST 1u
#define LAST 0x7FFFu
#endif

#include "row.h"
#include "crt.h"

typedef unsigned short WCHAR;

IMPORT long wcstol(const WCHAR *text, WCHAR **end, int base);

#include "unitruns.h"

static void numbers(DWORD unit, DWORD last) {
    WCHAR text[2] = {0, 0}, *end;
    for (; unit <= last; unit++) {
        long got;
        text[0] = (WCHAR)unit;
        got = wcstol(text, &end, 36);
        if (end != text) {
            note("number.", unit, (unit - (DWORD)got) & 0xFFFFu);
        }
    }
    close("number.");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(NAME ": start\r\n");
    numbers(FIRST, LAST);
    put(NAME ": end\r\n");
    ExitProcess(42);
}
