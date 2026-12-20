/*
 * 地域の名前の列挙 (kernel32 の EnumSystemLocalesEx と GetLocaleInfoEx)。Visual C++ 2015 以後の C 実行時ライブラリは
 * setlocale の "japanese" のような名前を、EnumSystemLocalesEx(LOCALE_WINDOWS | LOCALE_SUPPLEMENTAL) で列挙した名前の
 * GetLocaleInfoEx (英語の言語と国の名前、略した名前) と比べて探す。
 *
 * - loc.<名前> flags=F lparam=L |値|...: 列挙の順に、呼び戻しへ渡った名前と旗と lParam、GetLocaleInfoEx の
 *   0x1001・0x1002・3・7・0x1004・0xB・0x5C・0x59・0x5A の値 (無ければ !誤りの番号)。ASCII でない文字は \uXXXX。
 * - stop: 3 番目で FALSE を返した列挙の答えと呼ばれた数。
 * - null: NULL の呼び戻しの答えと最後のエラー。
 * - info.*: GetLocaleInfoEx の約束 (大きさを問う、足りない入れ物、LOCALE_RETURN_NUMBER、大文字と小文字、知らない名前、
 *   NULL と !x-sys-default-locale の名前、知らない種類)。答え、最後のエラー、書いた 8 単位。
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

static const WCHAR JA_JP[] = {'j', 'a', '-', 'J', 'P', 0};
static const WCHAR JA_JP_MIXED[] = {'J', 'A', '-', 'j', 'p', 0};
static const WCHAR UNKNOWN[] = {'x', 'x', '-', 'Z', 'Z', 0};
static const WCHAR SYSTEM[] = {'!', 'x', '-', 's', 'y', 's', '-', 'd', 'e', 'f', 'a', 'u', 'l', 't', '-',
                               'l', 'o', 'c', 'a', 'l', 'e', 0};

/* GetLocaleInfoEx(name, type, data, size) の答え、最後のエラー、書いた単位 (0x2323 で埋めた 8 単位)。 */
static void info(const char *label, const WCHAR *name, DWORD type, int size, int null_data) {
    WCHAR value[16];
    int i;
    int n;
    for (i = 0; i < 16; i++) {
        value[i] = 0x2323u;
    }
    SetLastError(MARK);
    n = GetLocaleInfoEx(name, type, null_data ? NULL : value, size);
    add(label);
    add("=");
    add_hex((DWORD)n, 8);
    add(" error=");
    add_hex(GetLastError(), 8);
    add(" units=");
    for (i = 0; i < 8; i++) {
        if (i != 0) {
            add(",");
        }
        add_hex(value[i], 4);
    }
    flush();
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
    info("info.size", JA_JP, 0x1001, 0, 1);
    info("info.short", JA_JP, 0x1001, 3, 0);
    info("info.number", JA_JP, 0x20001004, 2, 0);
    info("info.number_short", JA_JP, 0x20001004, 1, 0);
    info("info.number_size", JA_JP, 0x20001004, 0, 1);
    info("info.mixed_case", JA_JP_MIXED, 0x5C, 16, 0);
    info("info.unknown_name", UNKNOWN, 0x5C, 16, 0);
    info("info.null_name", NULL, 0x5C, 16, 0);
    info("info.system_name", SYSTEM, 0x5C, 16, 0);
    info("info.unknown_type", JA_JP, 0x9999, 16, 0);
    put("localesex: exit\r\n");
    ExitProcess(42);
}
