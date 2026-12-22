/*
 * msvcrt.dll の wcstol が読み飛ばす単位を、0x7FFF までの単位で調べる (残りは guest/wcsblanh.c)。blank.<単位>: `<単位>7` (基数 8) を 7 と読む単位。
 */
#ifndef FIRST
#define NAME "wcsblank"
#define FIRST 1u
#define LAST 0x7FFFu
#endif

#include "row.h"
#include "crt.h"

typedef unsigned short WCHAR;

IMPORT long wcstol(const WCHAR *text, WCHAR **end, int base);

#include "unitruns.h"

static void blanks(void) {
    DWORD unit;
    WCHAR text[3] = {0, '7', 0}, *end;
    for (unit = FIRST; unit <= LAST; unit++) {
        text[0] = (WCHAR)unit;
        if (wcstol(text, &end, 8) == 7 && end == text + 2) {
            note("blank.", unit, 7);
        }
    }
    close("blank.");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(NAME ": start\r\n");
    blanks();
    put(NAME ": end\r\n");
    ExitProcess(42);
}
