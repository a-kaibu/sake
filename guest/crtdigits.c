/*
 * msvcrt.dll の整数と文字列の写し、商と余り、二分探索。
 *
 * - itoa.<値>.<基数>: _itoa・_ltoa・_ultoa・_itow・_ltow・_ultow の文字列 (初めの文字列と同じなら `=`)。戻り値が置き場所でなければ `!`。
 * - i64toa.<上の語>.<下の語>.<基数>: _i64toa・_ui64toa・_i64tow・_ui64tow。
 * - parse.<番>.<基数>: 文字列の番の wcstol・wcstoul・_wcstoi64・_wcstoui64 の値、終わりの位置、errno (変わったとき `!`)。
 * - narrow.<番>.<基数>: 同じ文字列をバイトにした strtol・strtoul・_strtoi64・_strtoui64、narrow.<番>: atoi・atol・_atoi64。
 * - plain.<番>: _wtoi・_wtol・_wtoi64 と errno。abs・div: abs・labs・div・ldiv。
 * - find.<数>.<鍵>: bsearch が比べた要素の順と答え。
 */
#include "row.h"
#include "crt.h"

int _fltused = 0;

typedef unsigned short WCHAR;
typedef struct {
    int quotient;
    int remainder;
} div_t;

IMPORT char *_itoa(int value, char *text, int base);
IMPORT char *_ltoa(long value, char *text, int base);
IMPORT char *_ultoa(unsigned long value, char *text, int base);
IMPORT char *_i64toa(long long value, char *text, int base);
IMPORT char *_ui64toa(unsigned long long value, char *text, int base);
IMPORT WCHAR *_itow(int value, WCHAR *text, int base);
IMPORT WCHAR *_ltow(long value, WCHAR *text, int base);
IMPORT WCHAR *_ultow(unsigned long value, WCHAR *text, int base);
IMPORT WCHAR *_i64tow(long long value, WCHAR *text, int base);
IMPORT WCHAR *_ui64tow(unsigned long long value, WCHAR *text, int base);
IMPORT long wcstol(const WCHAR *text, WCHAR **end, int base);
IMPORT unsigned long wcstoul(const WCHAR *text, WCHAR **end, int base);
IMPORT long long _wcstoi64(const WCHAR *text, WCHAR **end, int base);
IMPORT unsigned long long _wcstoui64(const WCHAR *text, WCHAR **end, int base);
IMPORT int _wtoi(const WCHAR *text);
IMPORT long _wtol(const WCHAR *text);
IMPORT long long _wtoi64(const WCHAR *text);
IMPORT int abs(int value);
IMPORT long labs(long value);
IMPORT div_t div(int a, int b);
IMPORT div_t ldiv(long a, long b);
IMPORT void *bsearch(const void *key, const void *base, size_t count, size_t width, int(__cdecl *compare)(const void *, const void *));

static char first[80];

static void shown(const char *text, const char *place) {
    DWORD at = 0;
    add(' ');
    if (text != place) {
        add('!');
    }
    while (text[at] != 0 && text[at] == first[at]) {
        at++;
    }
    if (text[at] == first[at]) {
        add('=');
        return;
    }
    add_text(text);
    for (at = 0; text[at] != 0; at++) {
        first[at] = text[at];
    }
    first[at] = 0;
}

static void shown_wide(const WCHAR *text, const WCHAR *place) {
    static char narrow[80];
    DWORD at = 0;
    if (text != place) {
        add('!');
    }
    do {
        narrow[at] = text[at] < 0x80 ? (char)text[at] : '?';
    } while (text[at++] != 0);
    shown(narrow, narrow);
}

static const DWORD VALUES[14] = {0, 1, 9, 10, 35, 36, 255, 65535, 1234567890, 0x7FFFFFFF, 0x80000000, 0x80000001, 0xFFFFFFF6, 0xFFFFFFFF};

static void to_text(void) {
    static char text[80];
    static WCHAR wide[80];
    DWORD at, high;
    int base;
    for (at = 0; at < 14; at++) {
        for (base = 2; base <= 36; base++) {
            DWORD value = VALUES[at];
            add_text("itoa.");
            add_number(value);
            add('.');
            add_number((DWORD)base);
            add('=');
            first[0] = 1;
            first[1] = 0;
            shown(_itoa((int)value, text, base), text);
            shown(_ltoa((long)value, text, base), text);
            shown_wide(_itow((int)value, wide, base), wide);
            shown_wide(_ltow((long)value, wide, base), wide);
            shown(_ultoa(value, text, base), text);
            shown_wide(_ultow(value, wide, base), wide);
            finish();
        }
        for (high = 0; high < 14; high++) {
            unsigned long long value = (unsigned long long)VALUES[high] << 32 | VALUES[at];
            for (base = 2; base <= 36; base += high % 2 == 0 ? 8 : 7) {
                add_text("i64toa.");
                add_number(VALUES[high]);
                add('.');
                add_number(VALUES[at]);
                add('.');
                add_number((DWORD)base);
                add('=');
                first[0] = 1;
                first[1] = 0;
                shown(_i64toa((long long)value, text, base), text);
                shown_wide(_i64tow((long long)value, wide, base), wide);
                shown(_ui64toa(value, text, base), text);
                shown_wide(_ui64tow(value, wide, base), wide);
                finish();
            }
        }
    }
}

#define TEXTS 37
static const WCHAR *const PARSED[TEXTS] = {
    L"", L" ", L"0", L"7", L"-7", L"+7", L"--7", L"+-7", L" \t\n\v\f\r12x", L"0x1F", L"0X", L"0xg", L"-0x10", L"010", L"08", L"zZ9", L"2147483647", L"2147483648",
    L"-2147483648", L"-2147483649", L"4294967295", L"4294967296", L"-4294967295", L"-4294967296", L"9223372036854775807", L"9223372036854775808",
    L"-9223372036854775808", L"-9223372036854775809", L"18446744073709551615", L"18446744073709551616", L"99999999999999999999999", L"\xFF11\xFF12", (L"\x3000" L"5"), L"1 2", L"\xFF10x12", (L"\xFF10" L"17"), L"\xFF10",
};
static const int BASES[9] = {0, 2, 8, 10, 16, 36, 1, 37, -1};

static void add_wide_value(unsigned long long value) {
    add(' ');
    if ((DWORD)(value >> 32) != 0) {
        add_number((DWORD)(value >> 32));
        add_hex((DWORD)value, 8);
    } else {
        add_number((DWORD)value);
    }
}

/* 終わりの位置 (元の文字列からの単位の数) と、変わった errno。 */
static void ended(DWORD place) {
    add('@');
    add_number(place);
    if (*_errno() != 99) {
        add('!');
        add_number((DWORD)*_errno());
    }
    *_errno() = 99;
}

static void from_text(void) {
    DWORD at, base;
    *_errno() = 99;
    for (at = 0; at < TEXTS; at++) {
        const WCHAR *text = PARSED[at];
        for (base = 0; base < 9; base++) {
            WCHAR *end = (WCHAR *)text - 1;
            add_text("parse.");
            add_number(at);
            add('.');
            add_number((DWORD)BASES[base]);
            add('=');
            add_wide_value((DWORD)wcstol(text, &end, BASES[base]));
            ended((DWORD)(end - text));
            end = (WCHAR *)text - 1;
            add_wide_value(wcstoul(text, &end, BASES[base]));
            ended((DWORD)(end - text));
            end = (WCHAR *)text - 1;
            add_wide_value((unsigned long long)_wcstoi64(text, &end, BASES[base]));
            ended((DWORD)(end - text));
            end = (WCHAR *)text - 1;
            add_wide_value(_wcstoui64(text, &end, BASES[base]));
            ended((DWORD)(end - text));
            finish();
        }
        add_text("plain.");
        add_number(at);
        add('=');
        add_wide_value((DWORD)_wtoi(text));
        ended(0);
        add_wide_value((DWORD)_wtol(text));
        ended(0);
        add_wide_value((unsigned long long)_wtoi64(text));
        ended(0);
        finish();
    }
}

static void from_bytes(void) {
    static char text[40];
    DWORD at, base, unit;
    *_errno() = 99;
    for (at = 0; at < TEXTS; at++) {
        for (unit = 0; unit == 0 || PARSED[at][unit - 1] != 0; unit++) {
            text[unit] = (char)PARSED[at][unit];
        }
        for (base = 0; base < 9; base++) {
            char *end;
            add_text("narrow.");
            add_number(at);
            add('.');
            add_number((DWORD)BASES[base]);
            add('=');
            add_wide_value((DWORD)strtol(text, &end, BASES[base]));
            ended((DWORD)(end - text));
            add_wide_value(strtoul(text, &end, BASES[base]));
            ended((DWORD)(end - text));
            add_wide_value((unsigned long long)_strtoi64(text, &end, BASES[base]));
            ended((DWORD)(end - text));
            add_wide_value(_strtoui64(text, &end, BASES[base]));
            ended((DWORD)(end - text));
            finish();
        }
        add_text("narrow.");
        add_number(at);
        add('=');
        add_wide_value((DWORD)atoi(text));
        ended(0);
        add_wide_value((DWORD)atol(text));
        ended(0);
        add_wide_value((unsigned long long)_atoi64(text));
        ended(0);
        finish();
    }
}

static void divisions(void) {
    static const int parts[8] = {0, 1, 7, -7, 100, -100, 0x7FFFFFFF, (int)0x80000000};
    DWORD left, right;
    for (left = 0; left < 8; left++) {
        add_text("abs.");
        add_number(left);
        add('=');
        add_number((DWORD)abs(parts[left]));
        add(' ');
        add_number((DWORD)labs(parts[left]));
        finish();
        for (right = 1; right < 8; right++) {
            div_t got = div(parts[left], parts[right]), other = ldiv(parts[left], parts[right]);
            add_text("div.");
            add_number(left);
            add_number(right);
            add('=');
            add_number((DWORD)got.quotient);
            add(' ');
            add_number((DWORD)got.remainder);
            add(got.quotient == other.quotient && got.remainder == other.remainder ? '=' : '!');
            finish();
        }
    }
}

static const int *searched;

static int __cdecl compare(const void *key, const void *element) {
    add(' ');
    add_number((DWORD)((const int *)element - searched));
    return *(const int *)key - *(const int *)element;
}

static void finds(void) {
    static const int sorted[9] = {1, 3, 5, 7, 9, 11, 13, 15, 17};
    static const int same[4] = {5, 5, 5, 5};
    DWORD count;
    int key;
    searched = sorted;
    for (count = 0; count <= 9; count++) {
        for (key = 0; key <= 2 * (int)count; key++) {
            const int *got;
            add_text("find.");
            add_number(count);
            add('.');
            add_number((DWORD)key);
            add('=');
            got = bsearch(&key, sorted, count, sizeof(int), compare);
            add('>');
            add_number(got == NULL ? 0xFF : (DWORD)(got - sorted));
            finish();
        }
    }
    searched = same;
    key = 5;
    add_text("find.same=");
    add_number((DWORD)((const int *)bsearch(&key, same, 4, sizeof(int), compare) - same));
    finish();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("crtdigits: start\r\n");
    to_text();
    from_text();
    from_bytes();
    divisions();
    finds();
    put("crtdigits: end\r\n");
    ExitProcess(42);
}
