/*
 * msvcrt.dll の iswalpha・iswdigit・iswspace の答えを iswctype (0x103・4・8) の答えと比べる。単位は 0xFFF までの全てと、その先の 7 つおき。
 *
 * - alpha・digit・space.<初め>-<終わり>=<答え>/<iswctype の答え>: 二つが違う単位。same.<名前>=<同じ単位の数>。
 */
#include "row.h"
#include "crt.h"

typedef unsigned short WCHAR;

IMPORT int iswctype(WCHAR unit, WCHAR mask);
IMPORT int iswalpha(WCHAR unit);
IMPORT int iswdigit(WCHAR unit);
IMPORT int iswspace(WCHAR unit);

#include "unitruns.h"

static void compare(const char *label, int (*kind)(WCHAR), WCHAR mask) {
    DWORD unit, same = 0;
    for (unit = 0; unit < 0x10000; unit += unit < 0xFFF ? 1 : 7) {
        DWORD got = (DWORD)kind((WCHAR)unit), wanted = (DWORD)iswctype((WCHAR)unit, mask);
        if (got == wanted) {
            same++;
        } else {
            note(label, unit, got << 16 | wanted);
        }
    }
    close(label);
    add_text("same.");
    add_text(label);
    add('=');
    add_number(same);
    finish();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wcskinds: start\r\n");
    compare("alpha.", iswalpha, 0x103);
    compare("digit.", iswdigit, 4);
    compare("space.", iswspace, 8);
    put("wcskinds: end\r\n");
    ExitProcess(42);
}
