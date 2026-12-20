/*
 * 既定の地域の値 (kernel32 の GetLocaleInfoEx)。Visual C++ 2015 以後の C 実行時ライブラリは利用者の既定の地域の名前で、
 * 月と曜日の名前、日付と時刻の書式、通貨と数の書き方を GetLocaleInfoEx で読む (数の欄は LOCALE_RETURN_NUMBER)。
 *
 * sake の既定の地域 ja-JP (コードページ 932) と en-US (1252) の、それぞれの種類について:
 * - def.<名前>.<種類>=|値: 文字列の値 (ASCII でない文字と \・| は \uXXXX)。無ければ =!誤りの番号。
 * - num.<名前>.<種類>=値: LOCALE_RETURN_NUMBER を足した答えの数 (16 進)。無ければ =!誤りの番号。
 * 種類は 0x1..0x7F と 0x1000..0x1014。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT int WINAPI GetLocaleInfoEx(const WCHAR *name, DWORD type, WCHAR *data, int size);

#define MARK 1234u
#define RETURN_NUMBER 0x20000000u

static const WCHAR JA_JP[] = {'j', 'a', '-', 'J', 'P', 0};
static const WCHAR EN_US[] = {'e', 'n', '-', 'U', 'S', 0};
static const char HEX[] = "0123456789abcdef";

static char row[2048];
static DWORD at;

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

static void one(const char *label, const WCHAR *name, DWORD type) {
    WCHAR value[512];
    DWORD number = 0;
    int n;
    add("def.");
    add(label);
    add(".");
    add_hex(type, 8);
    SetLastError(MARK);
    n = GetLocaleInfoEx(name, type, value, 512);
    if (n == 0) {
        add("=!");
        add_hex(GetLastError(), 8);
    } else {
        add("=|");
        add_wide(value);
    }
    flush();
    add("num.");
    add(label);
    add(".");
    add_hex(type, 8);
    SetLastError(MARK);
    n = GetLocaleInfoEx(name, type | RETURN_NUMBER, (WCHAR *)&number, 2);
    if (n == 0) {
        add("=!");
        add_hex(GetLastError(), 8);
    } else {
        add("=");
        add_hex(number, 8);
    }
    flush();
}

static void all(const char *label, const WCHAR *name) {
    DWORD type;
    for (type = 0x1; type <= 0x7F; type++) {
        one(label, name, type);
    }
    for (type = 0x1000; type <= 0x1014; type++) {
        one(label, name, type);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("localedef: start\r\n");
    all("ja-JP", JA_JP);
    all("en-US", EN_US);
    ExitProcess(42);
}
