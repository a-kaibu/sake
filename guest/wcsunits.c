/*
 * msvcrt.dll の 16 ビットの単位の種類の、0x7FFF までの単位の答え (残りは guest/wcsunith.c)。
 * ctype.<初め>-<終わり>=<GetStringTypeW の CT_CTYPE1>/<iswctype(0xFFFF) の答え>: 二つが違う単位。
 */
#ifndef FIRST
#define NAME "wcsunits"
#define FIRST 0u
#define LAST 0x7FFFu
#endif

#include "row.h"
#include "crt.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI GetStringTypeW(DWORD kind, const WCHAR *text, int count, WCHAR *types);
IMPORT int iswctype(WCHAR unit, WCHAR mask);

#include "unitruns.h"

static WCHAR units[0x10000], types[0x10000];

static void kinds(void) {
    DWORD unit;
    for (unit = 0; unit < 0x10000; unit++) {
        units[unit] = (WCHAR)unit;
    }
    GetStringTypeW(1, units, 0x10000, types);
    for (unit = FIRST; unit <= LAST; unit++) {
        DWORD got = (DWORD)iswctype((WCHAR)unit, 0xFFFF);
        if (got != types[unit]) {
            note("ctype.", unit, (DWORD)types[unit] << 16 | got);
        }
    }
    close("ctype.");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(NAME ": start\r\n");
    kinds();
    put(NAME ": end\r\n");
    ExitProcess(42);
}
