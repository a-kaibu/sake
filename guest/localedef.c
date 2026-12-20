/*
 * 既定の地域の値 (kernel32 の GetLocaleInfoEx)。Visual C++ 2015 以後の C 実行時ライブラリは利用者の既定の地域の名前で、
 * 月と曜日の名前、日付と時刻の書式、通貨と数の書き方を GetLocaleInfoEx で読む (数の欄は LOCALE_RETURN_NUMBER)。
 *
 * sake の既定の地域 ja-JP (コードページ 932) と en-US (1252)、その言語だけの地域 ja・en の、それぞれの種類について:
 * - def.<名前>.<種類>=|値: 文字列の値 (ASCII でない文字と \・| は \uXXXX)。無ければ =!誤りの番号。
 * - num.<名前>.<種類>=値: LOCALE_RETURN_NUMBER を足した答えの数 (16 進)。無ければ =!誤りの番号。
 * 種類は 0x1..0x7F と 0x1000..0x1014。
 * - wsame.<LCID>=数 と wdiff.<LCID>.<種類>: GetLocaleInfoW (0x411・0x409・LOCALE_USER_DEFAULT 0x400・LOCALE_SYSTEM_DEFAULT
 *   0x800・0) と、その地域の名前の
 *   GetLocaleInfoEx の答え (戻り値・最後のエラー・文字列か数) が同じだった種類の数と、違った種類。
 * - wshort.<LCID>: GetLocaleInfoW(LOCALE_SENGLISHLANGUAGENAME) の大きさ 2 の答え、最後のエラー、書いた 4 単位。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT int WINAPI GetLocaleInfoEx(const WCHAR *name, DWORD type, WCHAR *data, int size);
IMPORT int WINAPI GetLocaleInfoW(DWORD locale, DWORD type, WCHAR *data, int size);

#define MARK 1234u
#define RETURN_NUMBER 0x20000000u

static const WCHAR JA_JP[] = {'j', 'a', '-', 'J', 'P', 0};
static const WCHAR EN_US[] = {'e', 'n', '-', 'U', 'S', 0};
static const WCHAR JA[] = {'j', 'a', 0};
static const WCHAR EN[] = {'e', 'n', 0};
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

/* GetLocaleInfoW(locale) と GetLocaleInfoEx(name) を全ての種類 (文字列と LOCALE_RETURN_NUMBER) で比べる。 */
static void compare_w(DWORD locale, const WCHAR *name) {
    static WCHAR a[512];
    static WCHAR b[512];
    DWORD type;
    DWORD same = 0;
    DWORD pass;
    for (pass = 0; pass < 2; pass++) {
        DWORD first = pass == 0 ? 0x1u : 0x1000u;
        DWORD last = pass == 0 ? 0x7Fu : 0x1014u;
        for (type = first; type <= last; type++) {
            DWORD flag;
            for (flag = 0; flag < 2; flag++) {
                DWORD asked = type | (flag == 0 ? 0u : RETURN_NUMBER);
                int na;
                int nb;
                DWORD ea;
                DWORD eb;
                int i;
                int differ;
                for (i = 0; i < 512; i++) {
                    a[i] = 0x2323;
                    b[i] = 0x2323;
                }
                SetLastError(MARK);
                na = GetLocaleInfoW(locale, asked, a, flag == 0 ? 512 : 2);
                ea = GetLastError();
                SetLastError(MARK);
                nb = GetLocaleInfoEx(name, asked, b, flag == 0 ? 512 : 2);
                eb = GetLastError();
                differ = na != nb || ea != eb;
                for (i = 0; i < 512; i++) {
                    if (a[i] != b[i]) {
                        differ = 1;
                    }
                }
                if (differ) {
                    add("wdiff.");
                    add_hex(locale, 4);
                    add(".");
                    add_hex(asked, 8);
                    add("=");
                    add_hex((DWORD)na, 8);
                    add(" error=");
                    add_hex(ea, 8);
                    add(" |");
                    add_wide(a);
                    flush();
                } else {
                    same++;
                }
            }
        }
    }
    add("wsame.");
    add_hex(locale, 4);
    add("=");
    add_hex(same, 8);
    flush();
}

/* GetLocaleInfoW の足りない入れ物。 */
static void short_w(DWORD locale) {
    WCHAR data[4] = {0x2323, 0x2323, 0x2323, 0x2323};
    int n;
    int i;
    SetLastError(MARK);
    n = GetLocaleInfoW(locale, 0x1001, data, 2);
    add("wshort.");
    add_hex(locale, 4);
    add("=");
    add_hex((DWORD)n, 8);
    add(" error=");
    add_hex(GetLastError(), 8);
    add(" units=");
    for (i = 0; i < 4; i++) {
        add(i == 0 ? "" : ",");
        add_hex(data[i], 4);
    }
    flush();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("localedef: start\r\n");
    all("ja-JP", JA_JP);
    all("en-US", EN_US);
    all("ja", JA);
    all("en", EN);
    compare_w(0x411, JA_JP);
    compare_w(0x409, EN_US);
    compare_w(0x400, EN_US);
    compare_w(0x800, EN_US);
    compare_w(0, EN_US);
    short_w(0x411);
    short_w(0x409);
    ExitProcess(42);
}
