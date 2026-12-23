/*
 * oleaut32 の VariantChangeTypeEx (英語) の、数の文字列から全ての種類への変換。書き方は guest/varchange.h。行の名前は元の文字列
 * (空白は _、ASCII でない字は {番号})。日時の文字列は guest/vardate.c。
 */
#include "varchange.h"

static void text(const char *from, DWORD bytes) {
    WCHAR units[64];
    VARIANT value;
    DWORD count = 0;
    DWORD i;
    for (i = 0; i < bytes; i++) {
        /* `~` の後の一字は、全角にする。 */
        if (from[i] == '~') {
            i++;
            units[count++] = (WCHAR)(0xFF00 + from[i] - 0x20);
        } else {
            units[count++] = (WCHAR)(unsigned char)from[i];
        }
    }
    for (i = 0; i < count; i++) {
        if (units[i] == ' ') {
            add('_');
        } else if (units[i] > 0x20 && units[i] < 0x7F) {
            add((char)units[i]);
        } else {
            add('{');
            add_number(units[i]);
            add('}');
        }
    }
    add_text(" :");
    set_variant(&value, VT_BSTR, (DWORD)SysAllocStringLen(units, count), 0);
    all_changed(&value, 0);
    finish();
    VariantClear(&value);
}

#define TEXT(literal) {literal, sizeof(literal) - 1}

void entry(void) {
    static const struct {
        const char *text;
        DWORD bytes;
    } TEXTS[] = {
        TEXT(""), TEXT(" "), TEXT("0"), TEXT("1"), TEXT("-1"), TEXT("+5"), TEXT(" 12 "), TEXT("\t5"), TEXT("5\r\n"), TEXT("- 5"), TEXT("--5"),
        TEXT("+-5"), TEXT("5-"), TEXT("5 -"), TEXT("5+"), TEXT("(5)"), TEXT("( 5 )"), TEXT("(-5)"), TEXT("(5"), TEXT("1 2 3"), TEXT("007"),
        TEXT("1,234"), TEXT("1,2,34"), TEXT("12,34,5"), TEXT(",5"), TEXT("5,"), TEXT("1,,2"), TEXT("1.5,3"), TEXT("1,234.56"), TEXT("1.5"),
        TEXT("2.5"), TEXT("-2.5"), TEXT(".5"), TEXT("5."), TEXT("."), TEXT("-"), TEXT("1.2.3"), TEXT("1e3"), TEXT("1E+3"), TEXT("1e-3"), TEXT("1d3"),
        TEXT("1e"), TEXT("1e+"), TEXT("e3"), TEXT("1 e3"), TEXT("1e 3"), TEXT("1.5e2,0"), TEXT("&H10"), TEXT("&h1f"), TEXT("&HFFFF"), TEXT("&H7FFF"),
        TEXT("&H8000"), TEXT("&H10000"), TEXT("&HFFFFFFFF"), TEXT("&H80000000"), TEXT("&H1FFFFFFFF"), TEXT("&HFFFFFFFFFFFFFFFF"),
        TEXT("&H1FFFFFFFFFFFFFFFF"), TEXT("&HG"), TEXT("&H"), TEXT("-&H10"), TEXT(" &H10 "), TEXT("&O17"), TEXT("&o777"), TEXT("&O177777"),
        TEXT("&O8"), TEXT("&17"), TEXT("&"), TEXT("0x10"), TEXT("$5"), TEXT("-$5"), TEXT("$-5"), TEXT("($5)"), TEXT("5$"), TEXT("$ 5"),
        TEXT("$1,234.56"), TEXT("5%"), TEXT("True"), TEXT("false"), TEXT("TRUE"), TEXT(" True"), TEXT("True "), TEXT("#TRUE#"), TEXT("#FALSE#"),
        TEXT("#true#"), TEXT("T"), TEXT("Yes"), TEXT("abc"), TEXT("5a"), TEXT("a5"), TEXT("127"), TEXT("127.5"), TEXT("128"), TEXT("-128.5"),
        TEXT("-129"), TEXT("255.4"), TEXT("255.5"), TEXT("256"), TEXT("-0.5"), TEXT("-0.6"), TEXT("0.5"), TEXT("0.49999999999999999999"),
        TEXT("32767.5"), TEXT("32768"), TEXT("-32768.5"), TEXT("65535.5"), TEXT("2147483647.4"), TEXT("2147483647.5"), TEXT("-2147483648.5"),
        TEXT("4294967295.5"), TEXT("9223372036854775807"), TEXT("9223372036854775808"), TEXT("-9223372036854775808"), TEXT("18446744073709551615"),
        TEXT("18446744073709551616"), TEXT("922337203685477.5807"), TEXT("922337203685477.5808"), TEXT("0.00005"), TEXT("0.00015"), TEXT("0.00025"),
        TEXT("1.23456789012345678901234567890123456789"), TEXT("79228162514264337593543950335"), TEXT("79228162514264337593543950335.5"),
        TEXT("79228162514264337593543950336"), TEXT("0.0000000000000000000000000001"), TEXT("0.00000000000000000000000000005"),
        TEXT("0.00000000000000000000000000001"), TEXT("1.500"), TEXT("100.00"), TEXT("0.0"), TEXT("-0"), TEXT("-0.0"), TEXT("1e28"), TEXT("1e29"), TEXT("1e38"), TEXT("3.4028235e38"), TEXT("3.4028236e38"),
        TEXT("1e39"), TEXT("1e308"), TEXT("1.7976931348623157e308"), TEXT("1.7976931348623159e308"), TEXT("1e309"), TEXT("1e-307"), TEXT("4.9e-324"), TEXT("1e-324"),
        TEXT("1e-400"), TEXT("1e99999"), TEXT("0e99999"), TEXT("0.1"), TEXT("0.30000000000000004"), TEXT("123456789.987654321"), TEXT("9007199254740993"),
        TEXT("2.2250738585072011e-308"), TEXT("~1~2"), TEXT("~-~5~.~2"), TEXT("~$5"), TEXT("~&~H~1~0"), TEXT("~1~,~2~3~4"), TEXT("\xA0" "5"), TEXT("5\xA0"),
        TEXT("1\0"), TEXT("1\0" "2"), TEXT("\0"), TEXT("1'000"), TEXT("1_000"), TEXT("nan"), TEXT("inf"), TEXT("1.#INF"), TEXT("\xA5" "5"), TEXT("\x80" "5"), TEXT("USD5"),
        TEXT("1234567890123456789012345678901234567890"), TEXT("\v5"), TEXT("\f5"), TEXT("5 \t "), TEXT("$"), TEXT("()"), TEXT("+$5"), TEXT("+(5)"), TEXT("(5)-"), TEXT("$(5)"),
    };
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("vartext: start\r\n");
    for (i = 0; i < sizeof TEXTS / sizeof TEXTS[0]; i++) {
        text(TEXTS[i].text, TEXTS[i].bytes);
    }
    put("vartext: end\r\n");
    ExitProcess(42);
}
