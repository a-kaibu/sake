/*
 * oleaut32 の VarParseNumFromStr の失敗した時と途中まで読んだ時の欄。空白・符号・通貨の印・括弧・点・コンマの置き方を全て組み合わせる。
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
        "  ", "   ", " a", "  a", "a ", " -", "  -", "-  ", " $", "  $", " (", "  (", " .", "  .", " ,", " &", "  &H", " &H ", "( ", " )", "-a", "- a", " - a", "  -  a", " $ a", "$a", "(a", "( a", " .a", " 5", "  5", "  5  x", "5  x", "5x  ", "5 ,", "5 .", "5 1", "5  )", "(5  ", "(5 x", " (5", "5 -x", "5- ", "5 - ", "5$ ", "5 $", "5$$", "5-$", "5$-", "$5$", "-5$", "(5)$", "(5$)", "($5 )", "5.$", "5,$", "5 ,1", "1, 2", "1,.5", "1.,5", ".,5", "1..5", "1e5 ", "1e5x", "1e5-", "-1e5", "1e-", "1e 5 ", "&H1 ", "&H1-", "&H 1", "& 1", "&-1", "&H1)", "(&H1)", "$&H1", "&H1$", "+&H1", "&H1,0", "&H1.5", "&H1e5",
    };
    static const DWORD FLAGS[] = {0x1FFF, 0xFFF, 1, 0x1001, 0x1FFE, 0x50, 0x1050};
    WCHAR units[64];
    DWORD i;
    DWORD f;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varparsefail: start\r\n");
    for (i = 0; i < sizeof TEXTS / sizeof TEXTS[0]; i++) {
        DWORD length = 0;
        while (TEXTS[i][length] != 0) {
            length++;
        }
        length = widened(TEXTS[i], length, units);
        add_units(units, length);
        for (f = 0; f < sizeof FLAGS / sizeof FLAGS[0]; f++) {
            parse(units, ENGLISH, FLAGS[f], 30);
        }
        finish();
    }
    put("varparsefail: end\r\n");
    ExitProcess(42);
}
