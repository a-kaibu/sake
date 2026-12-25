/*
 * oleaut32 の VarParseNumFromStr (英語)。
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
    static const struct {
        const char *text;
        DWORD bytes;
    } TEXTS[] = {
        TEXT(""), TEXT(" "), TEXT("0"), TEXT("000"), TEXT("0.0"), TEXT("0.00"), TEXT("7"), TEXT("-1"), TEXT("+5"), TEXT(" 12 "), TEXT("\t5\r\n"), TEXT("- 5"), TEXT("--5"), TEXT("+-5"), TEXT("5-"), TEXT("5 -"), TEXT("5+"), TEXT("5--"), TEXT("-5-"),
        TEXT("(5)"), TEXT("( 5 )"), TEXT("(-5)"), TEXT("(5"), TEXT("5)"), TEXT("1 2"), TEXT("007"), TEXT("1,234"), TEXT("1,2,34"), TEXT(",5"), TEXT("5,"), TEXT("1,,2"), TEXT("1.5,3"), TEXT("1,234.56"), TEXT("1.5"), TEXT(".5"), TEXT("5."), TEXT("."), TEXT("-"), TEXT("-."),
        TEXT("1.2.3"), TEXT("0.001"), TEXT("0.00120"), TEXT("120"), TEXT("1200.00"), TEXT("100.5"), TEXT("1e3"), TEXT("1E+3"), TEXT("1e-3"), TEXT("1.25e-3"), TEXT("120e2"), TEXT("0e5"), TEXT("1e"), TEXT("1e+"), TEXT("1ex"), TEXT("1e+x"), TEXT("e3"), TEXT("1 e3"), TEXT("1e 3"), TEXT("1d3"), TEXT("1e99999"), TEXT("1e-99999"), TEXT("1e32767"), TEXT("1e32768"), TEXT("1e4294967297"),
        TEXT("&H10"), TEXT("&h1f"), TEXT("&HFFFFFFFF"), TEXT("&H0012"), TEXT("&H1200"), TEXT("&H1FFFFFFFFFFFFFFFF"), TEXT("&HG"), TEXT("&H"), TEXT("-&H10"), TEXT(" &H10 "), TEXT("&H10x"), TEXT("&O17"), TEXT("&o770"), TEXT("&O8"), TEXT("&17"), TEXT("&"), TEXT("&H0"), TEXT("0x10"),
        TEXT("$5"), TEXT("-$5"), TEXT("$-5"), TEXT("($5)"), TEXT("5$"), TEXT("$ 5"), TEXT("$1,234.56"), TEXT("$$5"), TEXT("$"), TEXT("$ "), TEXT("5%"), TEXT("abc"), TEXT("5a"), TEXT("5 a"), TEXT("5 - a"), TEXT("~1~2"), TEXT("~-~5~.~2"), TEXT("~$5"), TEXT("\xA0" "5\xA0"),
        TEXT("12345678901234567890123456789"), TEXT("1234567890123456789012345678901234567890"), TEXT("1000000000000000000000000000000000"), TEXT("0.12345678901234567890123456789012345"), TEXT("100000000000000000000000000000000001"), TEXT("99999999999999999999999999999999999"),
    };
    static const char *const EACH[] = {"  +1,234.50e+2  ", "($&H12)", " 5- ", " 5+", "&O17", "$1,0"};
    WCHAR units[64];
    DWORD i;
    DWORD bit;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varparse: start\r\n");
    for (i = 0; i < sizeof TEXTS / sizeof TEXTS[0]; i++) {
        DWORD count = widened(TEXTS[i].text, TEXTS[i].bytes, units);
        add_units(units, count);
        parse(units, ENGLISH, 0x1FFF, 30);
        parse(units, ENGLISH, 0xFFF, 30);
        parse(units, ENGLISH, 0, 30);
        finish();
    }
    for (i = 0; i < sizeof EACH / sizeof EACH[0]; i++) {
        DWORD length = 0;
        while (EACH[i][length] != 0) {
            length++;
        }
        length = widened(EACH[i], length, units);
        for (bit = 0; bit < 13; bit++) {
            add_text("b.");
            add_units(units, length);
            parse(units, ENGLISH, 0x1FFFu & ~(1u << bit), 30);
            parse(units, ENGLISH, 0xFFFu & ~(1u << bit), 30);
            parse(units, ENGLISH, 1u << bit, 30);
            finish();
        }
    }
    for (i = 0; i < 9; i++) {
        static const char *const CUT[] = {"1234567", "129.96", "0.001255", "1000", "10001", "&H12345", "&O12345", "999.9", "12e3"};
        DWORD length = 0;
        while (CUT[i][length] != 0) {
            length++;
        }
        length = widened(CUT[i], length, units);
        add_text("d.");
        add_units(units, length);
        for (bit = 0; bit < 8; bit++) {
            parse(units, ENGLISH, 0x1FFF, bit);
        }
        parse(units, ENGLISH, 0x1FFF, 0xFFFFFFFFu);
        finish();
    }
    for (i = 0; i < 5; i++) {
        static const DWORD LOCALES[] = {0, 0x400, 0x800, 0x409, 0x411};
        widened("1,234.5", 7, units);
        add_text("l.");
        add_number(LOCALES[i]);
        parse(units, LOCALES[i], 0x1FFF, 30);
        widened("~1~2", 4, units);
        parse(units, LOCALES[i], 0x1FFF, 30);
        widened("\xA5" "5", 2, units);
        parse(units, LOCALES[i], 0x1FFF, 30);
        finish();
    }
    for (bit = 13; bit < 32; bit++) {
        widened("-5", 2, units);
        add_text("in.");
        add_number(1u << bit);
        parse(units, ENGLISH, 0x1FFFu | 1u << bit, 30);
        finish();
    }
    add_text("none.text");
    parse(NULL, ENGLISH, 0x1FFF, 30);
    finish();
    put("varparse: end\r\n");
    ExitProcess(42);
}
