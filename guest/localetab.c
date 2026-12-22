/*
 * 地域の番号と名前の対応の表の縦断シナリオ (kernel32 の LCIDToLocaleName・LocaleNameToLCID)。
 *
 * 主の言葉 256 個と副の言葉 64 個の全ての組と、名前のある組の整列の番号 1 から 5 について、名前のあるものだけを、名前・
 * LOCALE_ALLOW_NEUTRAL_NAMES の名前・それぞれの名前から戻した番号と一緒に書く。
 */
#include "out.h"

typedef unsigned short WCHAR16;

IMPORT int WINAPI LCIDToLocaleName(DWORD locale, WCHAR16 *name, int size, DWORD flags);
IMPORT DWORD WINAPI LocaleNameToLCID(const WCHAR16 *name, DWORD flags);

#define NEUTRAL 0x08000000u

static WCHAR16 name[86];
static WCHAR16 neutral[86];

static void put_name(const WCHAR16 *text) {
    static char narrow[86];
    int i;
    for (i = 0; text[i] != 0; i++) {
        narrow[i] = (char)text[i];
    }
    narrow[i] = 0;
    put(narrow);
}

static BOOL row(DWORD locale) {
    if (LCIDToLocaleName(locale, name, 86, 0) == 0) {
        return FALSE;
    }
    LCIDToLocaleName(locale, neutral, 86, NEUTRAL);
    put_hex(locale);
    put(" [");
    put_name(name);
    put("] ");
    put_hex(LocaleNameToLCID(name, 0));
    put(" neutral [");
    put_name(neutral);
    put("] ");
    put_hex(LocaleNameToLCID(neutral, 0));
    put(" ");
    put_hex(LocaleNameToLCID(neutral, NEUTRAL));
    put("\r\n");
    return TRUE;
}

void entry(void) {
    DWORD language;
    DWORD sub;
    DWORD sort;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("localetab: start\r\n");
    for (language = 0; language < 1024; language++) {
        for (sub = 0; sub < 64; sub++) {
            DWORD locale = sub << 10 | language;
            if (row(locale)) {
                for (sort = 1; sort <= 5; sort++) {
                    row(sort << 16 | locale);
                }
            }
        }
    }
    put("localetab: end\r\n");
    ExitProcess(42);
}
