/*
 * 地域の名前の列挙 (kernel32 の EnumSystemLocalesEx と GetLocaleInfoEx)。Visual C++ 2015 以後の C 実行時ライブラリは
 * setlocale の "japanese" のような名前を、EnumSystemLocalesEx(LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL) で列挙した名前の
 * GetLocaleInfoEx (英語の言語と国の名前、略した名前) と比べて探す。
 *
 * - loc.<名前> flags=F lparam=L |値|...: 列挙の順に、呼び戻しへ渡った名前と旗と lParam、GetLocaleInfoEx の
 *   0x1001・0x1002・3・7・0x1004・0xB・0x5C・0x59・0x5A の値 (無ければ !誤りの番号)。ASCII でない文字は \uXXXX。
 * - stop: 3 番目で FALSE を返した列挙の答えと呼ばれた数。
 * - null: NULL の呼び戻しの答えと最後のエラー。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef BOOL(WINAPI *LOCALE_ENUMPROCEX)(WCHAR *name, DWORD flags, DWORD lparam);

IMPORT BOOL WINAPI EnumSystemLocalesEx(LOCALE_ENUMPROCEX proc, DWORD flags, DWORD lparam, void *reserved);
IMPORT int WINAPI GetLocaleInfoEx(const WCHAR *name, DWORD type, WCHAR *data, int size);

#define MARK 1234u

static const DWORD TYPES[9] = {0x1001, 0x1002, 3, 7, 0x1004, 0xB, 0x5C, 0x59, 0x5A};
static const char HEX[] = "0123456789abcdef";

static char row[1024];
static DWORD at;
static DWORD calls;
static DWORD stop_after;

static void add(const char *text) {
    while (*text != 0 && at < sizeof(row) - 3) {
        row[at++] = *text++;
    }
}

static void add_hex(DWORD value, int digits) {
    int i;
    for (i = digits - 1; i >= 0 && at < sizeof(row) - 3; i--) {
        row[at++] = HEX[(value >> (4 * i)) & 0xFu];
    }
}

static void add_wide(const WCHAR *text) {
    while (*text != 0) {
        if (*text >= 0x20 && *text < 0x7F && *text != '\\' && *text != '|') {
            char one[2];
            one[0] = (char)*text;
            one[1] = 0;
            add(one);
        } else {
            add("\\u");
            add_hex(*text, 4);
        }
        text++;
    }
}

static void flush(void) {
    row[at++] = '\r';
    row[at++] = '\n';
    row[at] = 0;
    put(row);
    at = 0;
}

static BOOL WINAPI listed(WCHAR *name, DWORD flags, DWORD lparam) {
    DWORD k;
    WCHAR value[128];
    add("loc.");
    add_wide(name);
    add(" flags=");
    add_hex(flags, 8);
    add(" lparam=");
    add_hex(lparam, 8);
    for (k = 0; k < 9; k++) {
        int n;
        SetLastError(MARK);
        n = GetLocaleInfoEx(name, TYPES[k], value, 128);
        add("|");
        if (n > 0) {
            add_wide(value);
        } else {
            add("!");
            add_hex(GetLastError(), 4);
        }
    }
    flush();
    return TRUE;
}

static BOOL WINAPI counted(WCHAR *name, DWORD flags, DWORD lparam) {
    (void)name;
    (void)flags;
    (void)lparam;
    calls++;
    return calls < stop_after;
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

void entry(void) {
    DWORD got;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("localesex: start\r\n");
    SetLastError(MARK);
    got = (DWORD)EnumSystemLocalesEx(listed, 3, 0x5678u, NULL);
    result("all", got);
    calls = 0;
    stop_after = 3;
    SetLastError(MARK);
    got = (DWORD)EnumSystemLocalesEx(counted, 3, 0, NULL);
    result("stop", got);
    line("stop.calls", calls);
    SetLastError(MARK);
    result("null", (DWORD)EnumSystemLocalesEx(NULL, 3, 0, NULL));
    put("localesex: exit\r\n");
    ExitProcess(42);
}
