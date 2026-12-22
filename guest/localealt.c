/*
 * 並べ方だけが違う地域の名前の列挙 (kernel32 の EnumSystemLocalesEx の LOCALE_ALTERNATE_SORTS)。dwrite.dll の
 * CreateNumberSubstitution は、この名前 (de-DE_phoneb など) も知っている地域として受け取る。
 *
 * - <旗> <名前> flags=F lparam=L: 列挙の順に、呼び戻しへ渡った名前と旗と lParam。
 * - <旗> result: 答え、最後のエラー、呼ばれた数。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef BOOL(WINAPI *LOCALE_ENUMPROCEX)(WCHAR *name, DWORD flags, DWORD lparam);

IMPORT BOOL WINAPI EnumSystemLocalesEx(LOCALE_ENUMPROCEX proc, DWORD flags, DWORD lparam, void *reserved);

#define MARK 1234u

static DWORD calls;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static BOOL WINAPI listed(WCHAR *name, DWORD flags, DWORD lparam) {
    char text[90];
    DWORD i = 0;
    while (name[i] != 0 && i + 1 < sizeof text) {
        text[i] = (char)name[i];
        i++;
    }
    text[i] = 0;
    calls++;
    put_hex(lparam);
    put(" ");
    put(text);
    put_value(" flags", flags);
    put("\r\n");
    return 1;
}

static void enumerate(DWORD flags) {
    BOOL ok;
    DWORD error;
    calls = 0;
    SetLastError(MARK);
    ok = EnumSystemLocalesEx(listed, flags, flags, NULL);
    error = GetLastError();
    put_hex(flags);
    put_value(" result", (DWORD)ok);
    put_value(" error", error);
    put_value(" calls", calls);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("localealt: start\r\n");
    enumerate(4);
    put("localealt: done\r\n");
    ExitProcess(42);
}
