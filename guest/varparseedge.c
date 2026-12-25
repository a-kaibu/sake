/*
 * oleaut32 の VarParseNumFromStr の境の値。括弧と符号の組、大きい指数、桁の入れ物の無い時、空白の文字、NULL の置き場所。
 *
 * 一行は `文字列 入る旗/入る桁の数=答え 最後のエラー (前に 1234)、桁の数、出た旗、使った文字の数、底のずれ、10 の指数、桁` の並び。
 * 構造体と桁の置き場所は前に 0x55 で埋め、書かれなかった欄は `-` と書く。文字列の書き方は guest/varchange.h。
 * - 一文字列に、全ての旗 (0x1FFF)、終わりまで使わなくてよい旗 (0xFFF)、旗なし。
 * - b.* は旗を一つずつ除いた時と、一つだけの時。d.* は桁の数ごと。none.* は NULL の引数。
 */
#include "varchange.h"

typedef struct {
    DWORD digits;
    DWORD in;
    DWORD flags;
    DWORD used;
    DWORD shift;
    DWORD power;
} NUMPARSE;

IMPORT HRESULT WINAPI VarParseNumFromStr(const WCHAR *text, DWORD locale, DWORD flags, NUMPARSE *parsed, unsigned char *digits);

#define FILLED 0x55555555u
#define ROOM 48

static void field(DWORD value) {
    add(' ');
    if (value == FILLED) {
        add('-');
    } else {
        add_number(value);
    }
}

static void parse(const WCHAR *text, DWORD locale, DWORD in, DWORD count) {
    NUMPARSE parsed = {count, in, FILLED, FILLED, FILLED, FILLED};
    unsigned char digits[ROOM];
    HRESULT got;
    DWORD error;
    DWORD last = 0;
    DWORD i;
    for (i = 0; i < ROOM; i++) {
        digits[i] = 0x55;
    }
    SetLastError(MARK);
    got = VarParseNumFromStr(text, locale, 0, &parsed, digits);
    error = GetLastError();
    add_text(" | ");
    add_number(in);
    add('/');
    add_number(count);
    add('=');
    add_number((DWORD)got);
    add_error(error);
    field(parsed.digits);
    if (parsed.in != in) {
        add_text(" in ");
        add_number(parsed.in);
    }
    field(parsed.flags);
    field(parsed.used);
    field(parsed.shift);
    field(parsed.power);
    add(' ');
    for (i = 0; i < ROOM; i++) {
        if (digits[i] != 0x55) {
            last = i + 1;
        }
    }
    for (i = 0; i < last; i++) {
        if (digits[i] == 0x55) {
            add('-');
        } else {
            add_number(digits[i]);
        }
    }
}

/* `~` の後の一字は、全角にする。 */
static DWORD widened(const char *from, DWORD bytes, WCHAR *units) {
    DWORD count = 0;
    DWORD i;
    for (i = 0; i < bytes; i++) {
        if (from[i] == '~') {
            i++;
            units[count++] = (WCHAR)(0xFF00 + from[i] - 0x20);
        } else {
            units[count++] = (WCHAR)(unsigned char)from[i];
        }
    }
    units[count] = 0;
    return count;
}

#define TEXT(literal) {literal, sizeof(literal) - 1}

void entry(void) {
    static const char *const TEXTS[] = {
        "(5-)", "(5)-", "(5-", "5-)", "5))", "(5))", "((5))", "5+-", "5-+", "-5+", "+5-", "(+5)", "-(5)", "5$$$", "5 $ - ", "$.5", ".$5", "-.5", "(.5)", ". 5", "1.$5", "1$.5", "1$,2", "1$2", "1$e5", "1-e5", "1 e5 ", "1e5.", "1e5,0", "1e5$", "1e5)", "(1e5)",
        "1e2147483647", "1e2147483648", "1e-2147483647", "1e-2147483648", "1e4294967295", "1e4294967296", "1e999999999", "1e9999999999", "1e0000000000000000000001", "0e4294967297", "1.5e-2147483647", "10e2147483647", "1e2147483648x", "(1e4294967297", "1e4294967297 ",
    };
    static const char *const SMALL[] = {"0", "000", "0.00", "0e5", "&H0", "&H0001", "&H000", "&O00012", "10", "100.000", "1.0000000001"};
    static const WCHAR SPACES[] = {9, 10, 11, 12, 13, 0x1C, 0x1F, 0x20, 0x85, 0xA0, 0x1680, 0x180E, 0x2000, 0x2007, 0x200A, 0x200B, 0x2028, 0x2029, 0x202F, 0x205F, 0x2060, 0x3000, 0xFEFF, 0};
    WCHAR units[64];
    DWORD i;
    DWORD cap;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varparseedge: start\r\n");
    for (i = 0; i < sizeof TEXTS / sizeof TEXTS[0]; i++) {
        DWORD length = 0;
        while (TEXTS[i][length] != 0) {
            length++;
        }
        length = widened(TEXTS[i], length, units);
        add_units(units, length);
        parse(units, ENGLISH, 0x1FFF, 30);
        parse(units, ENGLISH, 0xFFF, 30);
        finish();
    }
    for (i = 0; i < sizeof SMALL / sizeof SMALL[0]; i++) {
        DWORD length = 0;
        while (SMALL[i][length] != 0) {
            length++;
        }
        length = widened(SMALL[i], length, units);
        add_text("d.");
        add_units(units, length);
        for (cap = 0; cap < 4; cap++) {
            parse(units, ENGLISH, 0x1FFF, cap);
        }
        parse(units, ENGLISH, 0x1FFF, 0x80000000u);
        finish();
    }
    for (i = 0; i < sizeof SPACES / sizeof SPACES[0]; i++) {
        units[0] = SPACES[i];
        units[1] = '5';
        units[2] = SPACES[i];
        units[3] = 0;
        add_text("w.");
        add_number(SPACES[i]);
        parse(units, ENGLISH, 0x1FFF, 30);
        finish();
    }
    {
        static const WCHAR five[] = {'5', 0};
        NUMPARSE parsed = {30, 0x1FFF, FILLED, FILLED, FILLED, FILLED};
        unsigned char digits[ROOM];
        add_text("null.digits=");
        finish();
        SetLastError(MARK);
        add_number((DWORD)VarParseNumFromStr(five, ENGLISH, 0, &parsed, NULL));
        finish();
        add_text("null.parsed=");
        finish();
        add_number((DWORD)VarParseNumFromStr(five, ENGLISH, 0, NULL, digits));
        finish();
    }
    put("varparseedge: end\r\n");
    ExitProcess(42);
}
