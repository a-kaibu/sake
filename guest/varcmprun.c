/*
 * oleaut32 の VarBstrCmp の、数として比べる長い数字の並びと、一バイトの BSTR。
 *
 * - l.旗.長さ : 9 の並びと、一桁長い 1 と 0 の並びの組。前の 0 の数 0・1・3 ずつの組も。
 * - s.旗.長さ : 数字の並びの、終わりの一桁だけが違う組と、0 を足した組。
 * - z.旗.長さ : 0 だけの並びと、一つ長い 0 だけの並び、1 の組。
 * - o.地域.旗 : 一バイトの BSTR と、空・一文字・0 の文字の BSTR。
 * 答えは 番号 最後のエラー (前に 1234)。
 */
#include "varchange.h"

IMPORT HRESULT WINAPI VarBstrCmp(WCHAR *left, WCHAR *right, DWORD locale, DWORD flags);

static void compared(WCHAR *left, WCHAR *right, DWORD locale, DWORD flags) {
    HRESULT got;
    DWORD error;
    SetLastError(MARK);
    got = VarBstrCmp(left, right, locale, flags);
    error = GetLastError();
    add(' ');
    add_number((DWORD)got);
    add_error(error);
}

/* 前の 0 が zeros 個、始めが first、続く rest が count 個、終わりが last の列。 */
static WCHAR *run(DWORD zeros, char first, char rest, DWORD count, char last) {
    WCHAR units[80];
    DWORD length = 0;
    DWORD i;
    for (i = 0; i < zeros; i++) {
        units[length++] = '0';
    }
    if (first != 0) {
        units[length++] = (WCHAR)first;
    }
    for (i = 0; i < count; i++) {
        units[length++] = (WCHAR)rest;
    }
    if (last != 0) {
        units[length++] = (WCHAR)last;
    }
    return SysAllocStringLen(units, length);
}

static void both(WCHAR *left, WCHAR *right, DWORD flags) {
    compared(left, right, ENGLISH, flags);
    compared(right, left, ENGLISH, flags);
    SysFreeString(left);
    SysFreeString(right);
}

static void label(char name, DWORD flags, DWORD length) {
    add(name);
    add('.');
    add_number(flags);
    add('.');
    add_number(length);
}

static void lengths(DWORD flags) {
    static const DWORD ZEROS[] = {0, 1, 3};
    DWORD length;
    DWORD i;
    DWORD j;
    for (length = 1; length < 48; length++) {
        label('l', flags, length);
        for (i = 0; i < 3; i++) {
            for (j = 0; j < 3; j++) {
                both(run(ZEROS[i], 0, '9', length, 0), run(ZEROS[j], '1', '0', length, 0), flags);
            }
        }
        finish();
        label('s', flags, length);
        both(run(0, 0, '5', length, '1'), run(0, 0, '5', length, '2'), flags);
        both(run(0, 0, '5', length, 0), run(0, 0, '5', length, '0'), flags);
        both(run(0, 0, '5', length, 0), run(1, 0, '5', length, 0), flags);
        both(run(0, 0, '5', length, 'a'), run(1, 0, '5', length, 0), flags);
        both(run(length, 0, '5', 1, 0), run(0, 0, '5', 1, 0), flags);
        both(run(length, 0, '5', 1, 0), run(0, 0, '4', 1, 0), flags);
        both(run(length, 0, '5', 1, 0), run(0, 0, '6', 1, 0), flags);
        both(run(length, 0, '5', 1, 0), run(length + 1, 0, '5', 1, 0), flags);
        both(run(length, 0, '5', 1, 0), run(length + 1, 0, '4', 1, 0), flags);
        both(run(length, 0, '5', 2, 0), run(length + 1, 0, '5', 1, 0), flags);
        finish();
        label('z', flags, length);
        both(run(length, 0, '0', 0, 0), run(length + 1, 0, '0', 0, 0), flags);
        both(run(length, 0, '0', 0, 0), run(0, 0, '0', 1, 0), flags);
        both(run(length, 0, '0', 0, 0), run(0, 0, '1', 1, 0), flags);
        both(run(length, 0, '0', 0, 'a'), run(0, 0, '0', 1, 0), flags);
        both(run(length, 0, '0', 0, 'a'), run(0, 0, '1', 1, 'a'), flags);
        finish();
    }
}

static void odd(DWORD locale, DWORD flags) {
    static const struct {
        DWORD bytes;
        WCHAR units[2];
    } TEXTS[] = {{0, {0}}, {1, {'a'}}, {1, {'b'}}, {2, {0}}, {2, {'a'}}, {3, {0, 'a'}}, {4, {0, 0}}, {2, {1}}, {2, {'-'}}};
    DWORD i;
    DWORD j;
    label('o', locale, flags);
    for (i = 0; i < sizeof TEXTS / sizeof TEXTS[0]; i++) {
        add_text(" |");
        for (j = 0; j < sizeof TEXTS / sizeof TEXTS[0]; j++) {
            WCHAR *left = SysAllocStringByteLen((const char *)TEXTS[i].units, TEXTS[i].bytes);
            WCHAR *right = SysAllocStringByteLen((const char *)TEXTS[j].units, TEXTS[j].bytes);
            compared(left, right, locale, flags);
            SysFreeString(left);
            SysFreeString(right);
        }
        add_text(" /");
        {
            WCHAR *left = SysAllocStringByteLen((const char *)TEXTS[i].units, TEXTS[i].bytes);
            compared(left, NULL, locale, flags);
            compared(NULL, left, locale, flags);
            SysFreeString(left);
        }
    }
    finish();
}

void entry(void) {
    static const DWORD FLAGS[] = {0, 1, 4, 8, 0xC, 0x1000, 0x40};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varcmprun: start\r\n");
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        odd(ENGLISH, FLAGS[i]);
    }
    odd(0, 0);
    odd(0x9999, 0);
    lengths(8);
    put("varcmprun: end\r\n");
    ExitProcess(42);
}
