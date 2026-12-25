/*
 * oleaut32 の VarCmp の、VT_HARDTYPE (0x8000) の付いた数と文字列の組。
 *
 * - h.印.数 : 印 1 は数に、2 は文字列に、3 は両方に VT_HARDTYPE を付けた、文字列の全てとの、数を左と右に置いた答え。
 * - p.地域.旗 : 地域と旗ごとの、印 1 と 2 の、三つの数と五つの文字列の組。
 * - x.印 : 文字列どうしと、数どうしの組。
 * 答えは 番号 最後のエラー (前に 1234)。
 */
#include "varvalue.h"

IMPORT HRESULT WINAPI VarCmp(VARIANT *left, VARIANT *right, DWORD locale, DWORD flags);

#define HARD 0x8000

static const Sample NUMBERS[] = {
    {0, 0, 0, 0, 0, 0, NULL}, {1, 0, 0, 0, 0, 0, NULL},
    /* I2、I4、I8 の最大、UI1、BOOL の真と偽と 5 */
    {2, 0, 0, 0, 0, 5, NULL}, {3, 0, 0, 0, 0, 0xFFFFFFFF, NULL}, {3, 0, 0, 0, 0, 1000, NULL}, {20, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {17, 0, 0, 0, 0, 5, NULL}, {11, 0, 0, 0, 0, 0xFFFF, NULL}, {11, 0, 0, 0, 0, 0, NULL}, {11, 0, 0, 0, 0, 5, NULL},
    /* R4 の 0.1、R8 の 0.1・1.5・5・1e100・無限・NaN */
    {4, 0, 0, 0, 0, 0x3DCCCCCD, NULL}, {5, 0, 0, 0, 0x3FB99999, 0x9999999A, NULL}, {5, 0, 0, 0, 0x3FF80000, 0, NULL}, {5, 0, 0, 0, 0x40140000, 0, NULL}, {5, 0, 0, 0, 0x54B249AD, 0x2594C37D, NULL}, {5, 0, 0, 0, 0x7FF00000, 0, NULL}, {5, 0, 0, 0, 0x7FF80000, 0, NULL},
    /* CY の 5 と 0.1、DATE の 5 と 1.5、DECIMAL の 5 と 5.0 と 0.1 */
    {6, 0, 0, 0, 0, 50000, NULL}, {6, 0, 0, 0, 0, 1000, NULL}, {7, 0, 0, 0, 0x40140000, 0, NULL}, {7, 0, 0, 0, 0x3FF80000, 0, NULL}, {14, 0, 0, 0, 0, 5, NULL}, {14, 1, 0, 0, 0, 50, NULL}, {14, 1, 0, 0, 0, 1, NULL},
    /* I8 の 2^53+1、VT_INT、VT_ERROR、VT_DISPATCH */
    {20, 0, 0, 0, 0x200000, 1, NULL}, {22, 0, 0, 0, 0, 5, NULL}, {10, 0, 0, 0, 0, 5, NULL}, {9, 0, 0, 0, 0, 0, NULL},
};
static const char *const TEXTS[] = {NULL, "", "0", "5", "5.0", " 5 ", "4", "10", "-1", "True", "true", "False", "abc", "0.1", ".1", "1.5", "1,000", "1000", "&H5", "1e100", "$5", "1/4/1900", "12:00", "#", "9223372036854775807", "1E+100",
    "5.4", "0.10001", "0.1000000000000000055", "-1e100", "-1e-300", "-0", "1e999", "-1e999", "9007199254740993", "0.3", "1.2.3", "-5"};
#define TEXT_COUNT (sizeof TEXTS / sizeof TEXTS[0])

static void text(VARIANT *value, const char *from) {
    WCHAR units[24];
    DWORD length = 0;
    VariantInit(value);
    value->type = VT_BSTR;
    if (from == NULL) {
        return;
    }
    while (from[length] != 0) {
        units[length] = (WCHAR)(unsigned char)from[length];
        length++;
    }
    value->data[0] = (DWORD)SysAllocStringLen(units, length);
}

static void compared(VARIANT *left, VARIANT *right, DWORD locale, DWORD flags) {
    HRESULT got;
    DWORD error;
    SetLastError(MARK);
    got = VarCmp(left, right, locale, flags);
    error = GetLastError();
    add(' ');
    add_number((DWORD)got);
    add_error(error);
}

static void free_text(VARIANT *value) {
    value->type &= ~HARD;
    VariantClear(value);
}

static void pair(const Sample *number, const char *from, DWORD marks, DWORD locale, DWORD flags) {
    VARIANT first;
    VARIANT second;
    sample(&first, number);
    text(&second, from);
    if (marks & 1) {
        first.type |= HARD;
    }
    if (marks & 2) {
        second.type |= HARD;
    }
    add_text(" |");
    compared(&first, &second, locale, flags);
    compared(&second, &first, locale, flags);
    free_text(&second);
}

static void hard(DWORD marks) {
    DWORD at;
    DWORD i;
    for (at = 0; at < sizeof NUMBERS / sizeof NUMBERS[0]; at++) {
        add_text("h.");
        add_number(marks);
        add('.');
        add_number(at);
        for (i = 0; i < TEXT_COUNT; i++) {
            if (i != 0 && i % 13 == 0) {
                finish();
                add_text("h.");
                add_number(marks);
                add('.');
                add_number(at);
                add('.');
                add_number(i);
            }
            pair(&NUMBERS[at], TEXTS[i], marks, ENGLISH, 0);
        }
        finish();
    }
}

static void settings(DWORD locale, DWORD flags) {
    static const unsigned char PICKED[] = {2, 7, 12, 19};
    static const unsigned char WORDS[] = {0, 1, 3, 9, 12, 15, 21};
    DWORD marks;
    DWORD i;
    DWORD j;
    for (marks = 1; marks < 3; marks++) {
        add_text("p.");
        add_number(locale);
        add('.');
        add_number(flags);
        add('.');
        add_number(marks);
        for (i = 0; i < sizeof PICKED; i++) {
            for (j = 0; j < sizeof WORDS; j++) {
                pair(&NUMBERS[PICKED[i]], TEXTS[WORDS[j]], marks, locale, flags);
            }
        }
        finish();
    }
}

static void alike(DWORD marks) {
    static const unsigned char PICKED[] = {0, 1, 2, 5, 7, 10, 11, 16, 18, 19, 23};
    static const unsigned char WORDS[] = {0, 1, 3, 4, 7, 9, 12};
    DWORD i;
    DWORD j;
    add_text("x.");
    add_number(marks);
    for (i = 0; i < sizeof WORDS; i++) {
        for (j = 0; j < sizeof WORDS; j++) {
            VARIANT first;
            VARIANT second;
            text(&first, TEXTS[WORDS[i]]);
            text(&second, TEXTS[WORDS[j]]);
            first.type |= marks & 1 ? HARD : 0;
            second.type |= marks & 2 ? HARD : 0;
            compared(&first, &second, ENGLISH, 0);
            free_text(&first);
            free_text(&second);
        }
    }
    finish();
    add_text("y.");
    add_number(marks);
    for (i = 0; i < sizeof PICKED; i++) {
        for (j = 0; j < sizeof PICKED; j++) {
            VARIANT first;
            VARIANT second;
            sample(&first, &NUMBERS[PICKED[i]]);
            sample(&second, &NUMBERS[PICKED[j]]);
            first.type |= marks & 1 ? HARD : 0;
            second.type |= marks & 2 ? HARD : 0;
            compared(&first, &second, ENGLISH, 0);
        }
    }
    finish();
}

void entry(void) {
    static const DWORD LOCALES[] = {0, 0x400, 0x411};
    static const DWORD FLAGS[] = {1, 8, 0x1000, 0x40, 0x80000000};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varcmphard: start\r\n");
    for (i = 1; i < 4; i++) {
        hard(i);
    }
    for (i = 0; i < sizeof LOCALES / sizeof LOCALES[0]; i++) {
        settings(LOCALES[i], 0);
    }
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        settings(ENGLISH, FLAGS[i]);
    }
    for (i = 0; i < 4; i++) {
        alike(i);
    }
    put("varcmphard: end\r\n");
    ExitProcess(42);
}
