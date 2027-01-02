/*
 * 名前で地域を渡す kernel32 の関数 (CompareStringEx・GetDateFormatEx・GetTimeFormatEx・IsValidLocaleName) と
 * EnumSystemLocalesW の答えを問うゲスト。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef BOOL(WINAPI *LOCALE_PROC)(WCHAR *);

IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, const char *name);


typedef BOOL(WINAPI *ENUMSYSTEMLOCALESW_PROC)(LOCALE_PROC proc, DWORD flags);
static ENUMSYSTEMLOCALESW_PROC EnumSystemLocalesW_;
typedef BOOL(WINAPI *ISVALIDLOCALENAME_PROC)(const WCHAR *name);
static ISVALIDLOCALENAME_PROC IsValidLocaleName_;
typedef int(WINAPI *COMPARESTRINGEX_PROC)(const WCHAR *locale, DWORD flags, const WCHAR *first, int first_count, const WCHAR *second, int second_count, void *version, void *reserved, void *handle);
static COMPARESTRINGEX_PROC CompareStringEx_;
typedef int(WINAPI *GETDATEFORMATEX_PROC)(const WCHAR *locale, DWORD flags, const SYSTEMTIME *date, const WCHAR *format, WCHAR *text, int size, const WCHAR *calendar);
static GETDATEFORMATEX_PROC GetDateFormatEx_;
typedef int(WINAPI *GETTIMEFORMATEX_PROC)(const WCHAR *locale, DWORD flags, const SYSTEMTIME *time, const WCHAR *format, WCHAR *text, int size);
static GETTIMEFORMATEX_PROC GetTimeFormatEx_;

static const WCHAR *const names[] = {
    NULL, L"", L"!x-sys-default-locale", L"en-US", L"EN-us", L"ja-JP", L"en", L"ja", L"en_US", L"xx-ZZ", L"zz",
    L"english", L"en-US ", L"de-DE", L"de-DE_phoneb",
};

static DWORD seen;
static DWORD hash;

static void number(const char *label, DWORD value) {
    put(label);
    put_hex(value);
}

static void wide_text(const WCHAR *text) {
    int i;
    put(" [");
    for (i = 0; text[i] != 0 && i < 64; i++) {
        char one[2];
        if (text[i] < 0x80) {
            one[0] = (char)text[i];
            one[1] = 0;
            put(one);
        } else {
            put("<");
            put_hex(text[i]);
            put(">");
        }
    }
    put("]");
}

static BOOL WINAPI each(WCHAR *text) {
    int i;
    for (i = 0; text[i] != 0; i++) {
        hash = (hash ^ text[i]) * 16777619u;
    }
    if (seen < 3) {
        wide_text(text);
    }
    seen++;
    return 1;
}

static void listed(DWORD flags, LOCALE_PROC proc) {
    BOOL result;
    seen = 0;
    hash = 2166136261u;
    SetLastError(1234);
    number("enum ", flags);
    result = EnumSystemLocalesW_(proc, flags);
    number(" result=", (DWORD)result);
    number(" error=", GetLastError());
    number(" count=", seen);
    number(" hash=", hash);
    put("\r\n");
}

static void formatted(const char *label, int result, const WCHAR *text) {
    DWORD error = GetLastError();
    put(label);
    number(" ", (DWORD)result);
    number(" ", error);
    if (result > 0) {
        wide_text(text);
    }
    put("\r\n");
}

static void dates(const WCHAR *name) {
    static const SYSTEMTIME when = {2027, 1, 6, 2, 15, 4, 5, 678};
    static const DWORD date_flags[] = {0, 1, 2, 8, 0x10, 0x20, 0x40000000, 0x80000000};
    static const DWORD time_flags[] = {0, 1, 2, 4, 8, 0x80000000, 0x100};
    WCHAR text[128];
    DWORD i;
    for (i = 0; i < sizeof date_flags / sizeof date_flags[0]; i++) {
        SetLastError(1234);
        number(" date ", date_flags[i]);
        formatted("", GetDateFormatEx_(name, date_flags[i], &when, NULL, text, 128, NULL), text);
    }
    for (i = 0; i < sizeof time_flags / sizeof time_flags[0]; i++) {
        SetLastError(1234);
        number(" time ", time_flags[i]);
        formatted("", GetTimeFormatEx_(name, time_flags[i], &when, NULL, text, 128), text);
    }
    SetLastError(1234);
    formatted(" date.format", GetDateFormatEx_(name, 0, &when, L"yyyy-MM-dd dddd MMMM gg", text, 128, NULL), text);
    SetLastError(1234);
    formatted(" time.format", GetTimeFormatEx_(name, 0, &when, L"HH:mm:ss tt h", text, 128), text);
    SetLastError(1234);
    formatted(" date.size0", GetDateFormatEx_(name, 0, &when, NULL, NULL, 0, NULL), L"");
    SetLastError(1234);
    formatted(" date.short", GetDateFormatEx_(name, 0, &when, NULL, text, 3, NULL), text);
    SetLastError(1234);
    formatted(" date.calendar", GetDateFormatEx_(name, 0, &when, NULL, text, 128, L""), text);
}

static void compared(const WCHAR *name, DWORD flags) {
    static const WCHAR *const pairs[][2] = {
        {L"a", L"A"}, {L"a", L"b"}, {L"coop", L"co-op"}, {L"a_b", L"ab"}, {L"ch", L"cz"}, {L"aa", L"z"},
        {L"a2", L"a10"}, {L"abc", L"abc"}, {L"\x3057", L"\x305f"}, {L"\x30d5", L"\x30eb"},
    };
    DWORD i;
    SetLastError(1234);
    number(" compare ", flags);
    put(" ");
    for (i = 0; i < sizeof pairs / sizeof pairs[0]; i++) {
        char one[2];
        one[0] = (char)('0' + CompareStringEx_(name, flags, pairs[i][0], -1, pairs[i][1], -1, NULL, NULL, NULL));
        one[1] = 0;
        put(one);
    }
    number(" ", GetLastError());
    put("\r\n");
}

static void failing(const char *label, int result) {
    DWORD error = GetLastError();
    put(label);
    number(" ", (DWORD)result);
    number(" ", error);
    put("\r\n");
    SetLastError(1234);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("locex: start\r\n");
    EnumSystemLocalesW_ = (ENUMSYSTEMLOCALESW_PROC)GetProcAddress(GetModuleHandleA("kernel32.dll"), "EnumSystemLocalesW");
    IsValidLocaleName_ = (ISVALIDLOCALENAME_PROC)GetProcAddress(GetModuleHandleA("kernel32.dll"), "IsValidLocaleName");
    CompareStringEx_ = (COMPARESTRINGEX_PROC)GetProcAddress(GetModuleHandleA("kernel32.dll"), "CompareStringEx");
    GetDateFormatEx_ = (GETDATEFORMATEX_PROC)GetProcAddress(GetModuleHandleA("kernel32.dll"), "GetDateFormatEx");
    GetTimeFormatEx_ = (GETTIMEFORMATEX_PROC)GetProcAddress(GetModuleHandleA("kernel32.dll"), "GetTimeFormatEx");
    listed(0, each);
    listed(1, each);
    listed(2, each);
    listed(4, each);
    listed(0x100, each);
    listed(1, NULL);
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        SetLastError(1234);
        put("name");
        if (names[i] != NULL) {
            wide_text(names[i]);
        } else {
            put(" null");
        }
        number(" valid=", (DWORD)IsValidLocaleName_(names[i]));
        number(" error=", GetLastError());
        put("\r\n");
        /* de-DE_phoneb の仮名の順は測った表で分かれていないので、名前の判定だけを問う。 */
        if (i + 1 < sizeof names / sizeof names[0]) {
            compared(names[i], 0);
            compared(names[i], 1);
        }
    }
    for (i = 0; i < 6; i++) {
        put("format ");
        put_hex(i);
        put("\r\n");
        dates(names[i]);
    }
    put("format bad\r\n");
    dates(L"zz");
    SetLastError(1234);
    failing("compare.flags", CompareStringEx_(NULL, 0x40000000, L"a", -1, L"a", -1, NULL, NULL, NULL));
    failing("compare.null", CompareStringEx_(NULL, 0, NULL, -1, L"a", -1, NULL, NULL, NULL));
    failing("compare.reserved", CompareStringEx_(NULL, 0, L"a", -1, L"a", -1, NULL, (void *)1, NULL));
    failing("compare.handle", CompareStringEx_(NULL, 0, L"a", -1, L"a", -1, NULL, NULL, (void *)1));
    failing("compare.casing", CompareStringEx_(NULL, 0x08000001, L"a", -1, L"A", -1, NULL, NULL, NULL));
    failing("compare.count", CompareStringEx_(NULL, 0, L"ab", 1, L"ac", 1, NULL, NULL, NULL));
    put("locex: end\r\n");
    ExitProcess(42);
}
