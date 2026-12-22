/*
 * 地域の番号と名前、番号の比べ方、8.3 の名前の調べ、コードページの番号の縦断シナリオ (kernel32 の LCIDToLocaleName・
 * LocaleNameToLCID・ConvertDefaultLocale・GetSystemDefaultLocaleName・CompareStringOrdinal・CheckNameLegalDOS8Dot3A/W・
 * GetOEMCP・GetConsoleCP・GetConsoleOutputCP・SetFileApisToANSI・AreFileApisANSI)。
 *
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT int WINAPI LCIDToLocaleName(DWORD locale, WCHAR *name, int size, DWORD flags);
IMPORT DWORD WINAPI LocaleNameToLCID(const WCHAR *name, DWORD flags);
IMPORT DWORD WINAPI ConvertDefaultLocale(DWORD locale);
IMPORT int WINAPI GetSystemDefaultLocaleName(WCHAR *name, int size);
IMPORT int WINAPI CompareStringOrdinal(const WCHAR *one, int one_length, const WCHAR *two, int two_length, BOOL ignore_case);
IMPORT BOOL WINAPI CheckNameLegalDOS8Dot3A(LPCSTR name, char *oem, DWORD oem_size, BOOL *spaces, BOOL *legal);
IMPORT BOOL WINAPI CheckNameLegalDOS8Dot3W(const WCHAR *name, char *oem, DWORD oem_size, BOOL *spaces, BOOL *legal);
IMPORT DWORD WINAPI GetOEMCP(void);
IMPORT DWORD WINAPI GetConsoleCP(void);
IMPORT DWORD WINAPI GetConsoleOutputCP(void);
IMPORT void WINAPI SetFileApisToANSI(void);
IMPORT void WINAPI SetFileApisToOEM(void);
IMPORT BOOL WINAPI AreFileApisANSI(void);

#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

/* 値と最後のエラー。 */
static void answer(const char *label, DWORD result) {
    DWORD error = GetLastError();
    put_value(label, result);
    put_value(" error", error);
}

static WCHAR wide[300];
static char narrow[300];

static const WCHAR *widened(LPCSTR text) {
    static WCHAR room[128];
    DWORD i;
    for (i = 0; i == 0 || text[i - 1] != 0; i++) {
        room[i] = (unsigned char)text[i];
    }
    return room;
}

static void put_wide(const WCHAR *text) {
    DWORD i;
    for (i = 0; i < 299 && text[i] != 0; i++) {
        narrow[i] = text[i] < 0x80 ? (char)text[i] : '?';
    }
    narrow[i] = 0;
    put("[");
    put(narrow);
    put("]");
}

static void fill(void) {
    DWORD i;
    for (i = 0; i < 299; i++) {
        wide[i] = '~';
    }
    wide[4] = 0;
    wide[299] = 0;
}

static void ids(void) {
    static const DWORD LOCALES[] = {
        0x0409, 0x0411, 0x007F, 0x0400, 0x0800, 0, 0x0009, 0x0011, 0x0809, 0x0407, 0x0007, 0x0804, 0x0404, 0x0004, 0x7C04, 0x0412, 0x10411, 0x40411, 0x10407, 0x0C00, 0x1000, 0x1400, 0x0401, 0x0C0A, 0x040A, 0x1009, 0x2009, 0x0C04,
        0x1004, 0x1404, 0xFFFF, 0x0003, 0x00FF, 0x3C09, 0x20409, 0x100409, 0x80000409u, 0xFFFFFFFFu, 0x0416, 0x0816, 0x0419, 0x040C, 0x0410, 0x042A, 0x041E,
    };
    static const char *const NAMES[] = {
        "en-US", "EN-us", "ja-JP", "ja", "en", "", "de", "de-DE", "de-DE_phoneb", "ja-JP_radstr", "zh-Hans", "zh-Hant", "zh-CHS", "zh-CN", "zh-TW", "ko-KR", "xx-YY", "xx", "en-", "en_US", "-US", "en-US-x", "qps-ploc", "en-DE",
        "!x-sys-default-locale", "en-001", "es-ES_tradnl", "abcdefghi", "a", "en-US ", "x-x", "1", "a-b-c-d",
    };
    static const DWORD FLAGS[] = {0, 0x08000000u, 1, 0x80000000u};
    DWORD i;
    DWORD k;
    for (i = 0; i < sizeof LOCALES / sizeof LOCALES[0]; i++) {
        put_value("lcid", LOCALES[i]);
        for (k = 0; k < 4; k++) {
            fill();
            SetLastError(MARK);
            answer(k == 0 ? " name" : k == 1 ? " neutral" : k == 2 ? " flag1" : " flag80000000", (DWORD)LCIDToLocaleName(LOCALES[i], wide, 85, FLAGS[k]));
            put_wide(wide);
        }
        SetLastError(MARK);
        answer(" converted", ConvertDefaultLocale(LOCALES[i]));
        put("\r\n");
    }
    for (i = 0; i <= sizeof NAMES / sizeof NAMES[0]; i++) {
        BOOL null = i == sizeof NAMES / sizeof NAMES[0];
        put("locale_name [");
        put(null ? "NULL" : NAMES[i]);
        put("]");
        for (k = 0; k < 4; k++) {
            SetLastError(MARK);
            answer(k == 0 ? " lcid" : k == 1 ? " neutral" : k == 2 ? " flag1" : " flag80000000", LocaleNameToLCID(null ? NULL : widened(NAMES[i]), FLAGS[k]));
        }
        put("\r\n");
    }
    for (i = 0; i < 8; i++) {
        int size = i == 7 ? -1 : (int)i;
        put_value("lcid size", (DWORD)size);
        fill();
        SetLastError(MARK);
        answer(" result", (DWORD)LCIDToLocaleName(0x0409, wide, size, 0));
        put_wide(wide);
        fill();
        SetLastError(MARK);
        answer(" default", (DWORD)GetSystemDefaultLocaleName(wide, size));
        put_wide(wide);
        SetLastError(MARK);
        answer(" null", (DWORD)LCIDToLocaleName(0x0409, NULL, size, 0));
        /* 5 からは NULL へ書いて例外になる (guest/rawptrk.c)。 */
        if (size < 5) {
            SetLastError(MARK);
            answer(" default_null", (DWORD)GetSystemDefaultLocaleName(NULL, size));
        }
        SetLastError(MARK);
        answer(" bad_and_size", (DWORD)LCIDToLocaleName(0xFFFF, wide, size, 0));
        SetLastError(MARK);
        answer(" bad_flags", (DWORD)LCIDToLocaleName(0x0409, wide, size, 1));
        put("\r\n");
    }
}

static void compares(void) {
    static const WCHAR ONE[] = {'a', 'B', 0xE9, 0x0131, 0x00DF, 0x01C5, 0xFF41, 0xD801, 0xDC28, 0};
    static const WCHAR TWO[] = {'A', 'b', 0xC9, 'I', 0x1E9E, 0x01C4, 0xFF21, 0xD801, 0xDC00, 0};
    static const WCHAR ZERO[] = {'a', 0, 'b', 0};
    static const WCHAR ZERO_UPPER[] = {'A', 0, 'B', 0};
    DWORD i;
    DWORD unit;
    DWORD first = 0;
    DWORD pairs = 0;
    DWORD sum = 0;
    for (i = 0; i < 9; i++) {
        put_value("ordinal unit", ONE[i]);
        SetLastError(MARK);
        answer(" exact", (DWORD)CompareStringOrdinal(ONE + i, 1, TWO + i, 1, FALSE));
        SetLastError(MARK);
        answer(" folded", (DWORD)CompareStringOrdinal(ONE + i, 1, TWO + i, 1, TRUE));
        SetLastError(MARK);
        answer(" folded2", (DWORD)CompareStringOrdinal(ONE + i, 1, TWO + i, 1, 2));
        put("\r\n");
    }
    SetLastError(MARK);
    answer("ordinal lengths both", (DWORD)CompareStringOrdinal(L"ab", -1, L"abc", -1, FALSE));
    SetLastError(MARK);
    answer(" minus2", (DWORD)CompareStringOrdinal(L"ab", -2, L"abc", -1, FALSE));
    SetLastError(MARK);
    answer(" second_minus2", (DWORD)CompareStringOrdinal(L"ab", -1, L"abc", -2, FALSE));
    SetLastError(MARK);
    answer(" zero", (DWORD)CompareStringOrdinal(L"ab", 0, L"abc", 0, FALSE));
    SetLastError(MARK);
    answer(" null_one", (DWORD)CompareStringOrdinal(NULL, 0, L"abc", 0, FALSE));
    SetLastError(MARK);
    answer(" null_two", (DWORD)CompareStringOrdinal(L"ab", 1, NULL, 0, FALSE));
    SetLastError(MARK);
    answer(" embedded", (DWORD)CompareStringOrdinal(ZERO, 3, ZERO_UPPER, 3, TRUE));
    SetLastError(MARK);
    answer(" embedded_to_end", (DWORD)CompareStringOrdinal(ZERO, -1, ZERO_UPPER, 3, TRUE));
    SetLastError(MARK);
    answer(" high", (DWORD)CompareStringOrdinal(L"\xFFFF", 1, L"a", 1, FALSE));
    put("\r\n");
    /* 区別しない比べ方で、全ての番号を、ビット 5 だけ違う番号と一つ後の番号と比べ、等しくなる組の数と、組の番号を混ぜた値を書く。 */
    for (unit = 0; unit < 0x10000; unit++) {
        WCHAR left = (WCHAR)unit;
        WCHAR right = (WCHAR)(unit ^ 0x20);
        if (left < right && CompareStringOrdinal(&left, 1, &right, 1, TRUE) == 2) {
            pairs++;
            sum = sum * 31 + unit;
        }
        right = (WCHAR)(unit + 1);
        if (unit < 0xFFFF && CompareStringOrdinal(&left, 1, &right, 1, TRUE) == 2) {
            first++;
            sum = sum * 31 + unit;
        }
    }
    put_value("ordinal pairs", pairs);
    put_value(" neighbours", first);
    put_value(" mixed", sum);
    put("\r\n");
}

static void legal(void) {
    static const char *const NAMES[] = {
        "ab.txt", "AB.TXT", "abcdefgh.txt", "abcdefghi.txt", "ab.text", "ab", "ab.", ".ab", ".", "..", "...", "", "a b.txt", " ab.txt", "ab .txt", "ab. tx", "a.b.c", "a+b.txt", "a,b.txt", "a;b.txt", "a=b.txt", "a[b.txt", "a]b.txt",
        "a|b", "a*b", "a?b", "a:b", "a\"b", "a<b", "a>b", "a/b", "a\\b", "a~1.txt", "a\xE9.txt", "\x01.txt", "C:\\ab.txt", "a!#$%&'().@^", "_-`{}~.a", "a.\xE9", "abcdefgh ", "abcdefgh.txt ", "\xE9\xE9\xE9\xE9\xE9\xE9\xE9\xE9.txt", "NUL", "con.txt",
    };
    DWORD i;
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        DWORD k;
        put("legal [");
        put(NAMES[i]);
        put("]");
        for (k = 0; k < 2; k++) {
            char oem[16] = "~~~~~~~~~~~~~~~";
            BOOL spaces = 0x5A;
            BOOL good = 0x5A;
            DWORD at;
            SetLastError(MARK);
            answer(k == 0 ? " a" : " w", (DWORD)(k == 0 ? CheckNameLegalDOS8Dot3A(NAMES[i], oem, 13, &spaces, &good) : CheckNameLegalDOS8Dot3W(widened(NAMES[i]), oem, 13, &spaces, &good)));
            put_value(" legal", (DWORD)good);
            put_value(" spaces", (DWORD)spaces);
            for (at = 0; at < 15; at += 4) {
                put(at == 0 ? " oem=" : ".");
                put_hex(*(DWORD *)(void *)(oem + at));
            }
        }
        put("\r\n");
    }
    for (i = 0; i < 14; i++) {
        char oem[16] = "~~~~~~~~~~~~~~~";
        BOOL good = 0x5A;
        put_value("legal size", i);
        SetLastError(MARK);
        answer(" result", (DWORD)CheckNameLegalDOS8Dot3A("abcdefgh.txt", oem, i, NULL, &good));
        put_value(" legal", (DWORD)good);
        put(" oem=");
        put(oem);
        SetLastError(MARK);
        answer(" null", (DWORD)CheckNameLegalDOS8Dot3A("abcdefgh.txt", NULL, i, NULL, &good));
        put("\r\n");
    }
    SetLastError(MARK);
    answer("legal null_name", (DWORD)CheckNameLegalDOS8Dot3A(NULL, NULL, 0, NULL, (BOOL *)(void *)wide));
    SetLastError(MARK);
    answer(" null_legal", (DWORD)CheckNameLegalDOS8Dot3A("ab.txt", NULL, 0, NULL, NULL));
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("localeids: start\r\n");
    ids();
    compares();
    legal();
    SetLastError(MARK);
    answer("page oem", GetOEMCP());
    /* コンソールのコードページは起こした側の設定なので、同じかどうかだけを書く。 */
    SetLastError(MARK);
    put_value(" console_same", GetConsoleCP() == GetConsoleOutputCP());
    SetFileApisToOEM();
    put_value(" file_apis", (DWORD)AreFileApisANSI());
    SetLastError(MARK);
    SetFileApisToANSI();
    answer(" ansi", (DWORD)AreFileApisANSI());
    put("\r\nlocaleids: end\r\n");
    ExitProcess(42);
}
