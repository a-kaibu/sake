/*
 * oleaut32 の、BSTR を作る関数 (VarBstrCat・VarBstrFromBool・VarBstrFromR8)。
 *
 * 一行は `名前=答え 最後のエラー (前に 1234)`、置き場所の番地が変わったか、BSTR のバイトの長さと中身。
 * - cat.左.右: NULL、空、奇数のバイトの長さ、中の 0。cat.same は左右が同じ BSTR、cat.over は置き場所に左の BSTR が在る時。
 * - bool.値.ロケール.旗 と r8.上.下.ロケール.旗。
 * - none.*: 置き場所が NULL の時。
 */
#include "variant.h"

IMPORT HRESULT WINAPI VarBstrCat(WCHAR *left, WCHAR *right, WCHAR **to);
IMPORT HRESULT WINAPI VarBstrFromBool(DWORD value, DWORD locale, DWORD flags, WCHAR **to);
/* 倍精度の数は二語で渡す (積み方は同じ)。 */
IMPORT HRESULT WINAPI VarBstrFromR8(DWORD low, DWORD high, DWORD locale, DWORD flags, WCHAR **to);

#define ENGLISH 0x409u
#define UNTOUCHED ((WCHAR *)0x5A5A5A5A)

static void answer(HRESULT got, WCHAR *string) {
    add_answer(got);
    if (string == UNTOUCHED) {
        add_text(" untouched");
    } else if (string == NULL) {
        add_text(" null");
    } else {
        const unsigned char *at = (const unsigned char *)string;
        DWORD bytes = ((const DWORD *)string)[-1];
        DWORD i;
        add(' ');
        add_number(bytes);
        add_text(" :");
        for (i = 0; i < bytes + 2; i++) {
            add(' ');
            add_number(at[i]);
        }
        SysFreeString(string);
    }
    finish();
}

static void cat(void) {
    static const WCHAR ZERO[] = {'x', 0, 'y'};
    static const char *const NAMES[] = {"null", "empty", "ab", "odd1", "odd3", "zero"};
    WCHAR *strings[6];
    WCHAR *to;
    HRESULT got;
    int left;
    int right;
    strings[0] = NULL;
    strings[1] = SysAllocStringLen(ZERO, 0);
    strings[2] = SysAllocStringByteLen("a\0b\0", 4);
    strings[3] = SysAllocStringByteLen("Q", 1);
    strings[4] = SysAllocStringByteLen("RST", 3);
    strings[5] = SysAllocStringLen(ZERO, 3);
    for (left = 0; left < 6; left++) {
        for (right = 0; right < 6; right++) {
            add_text("cat.");
            add_text(NAMES[left]);
            add('.');
            add_text(NAMES[right]);
            to = UNTOUCHED;
            SetLastError(MARK);
            got = VarBstrCat(strings[left], strings[right], &to);
            answer(got, to);
        }
    }
    add_text("cat.over");
    to = strings[2];
    SetLastError(MARK);
    got = VarBstrCat(strings[2], strings[5], &to);
    answer(got, to);
    /* 置き場所の前の BSTR は残り、まだ読める。 */
    add_text("cat.over.old ");
    add_number(((const DWORD *)strings[2])[-1]);
    add(' ');
    add_number(strings[2][1]);
    finish();
    add_text("none.cat");
    SetLastError(MARK);
    got = VarBstrCat(strings[2], strings[5], NULL);
    add_answer(got);
    finish();
    add_text("none.cat.null");
    SetLastError(MARK);
    got = VarBstrCat(NULL, NULL, NULL);
    add_answer(got);
    finish();
    for (left = 1; left < 6; left++) {
        SysFreeString(strings[left]);
    }
}

static void truth(DWORD value, DWORD locale, DWORD flags) {
    WCHAR *to = UNTOUCHED;
    HRESULT got;
    add_text("bool.");
    add_number(value);
    add('.');
    add_number(locale);
    add('.');
    add_number(flags);
    SetLastError(MARK);
    got = VarBstrFromBool(value, locale, flags, &to);
    answer(got, to);
}

static void number(DWORD high, DWORD low, DWORD locale, DWORD flags) {
    WCHAR *to = UNTOUCHED;
    HRESULT got;
    add_text("r8.");
    add_number(high);
    add('.');
    add_number(low);
    add('.');
    add_number(locale);
    add('.');
    add_number(flags);
    SetLastError(MARK);
    got = VarBstrFromR8(low, high, locale, flags, &to);
    answer(got, to);
}

void entry(void) {
    static const DWORD LOCALES[] = {0, 0x400, 0x800, 0x409, 0x411};
    static const DWORD FLAGS[] = {0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x12, 0x80000000u, 0x80000002u, 0x80000010u};
    static const DWORD VALUES[] = {0, 1, 2, 0xFFFF, 0x8000, 0x7FFF, 0x12340000, 0xFFFFFFFFu};
    static const DWORD REALS[][2] = {
        {0, 0},
        {0x80000000u, 0},
        {0x3FF00000, 0},
        {0xBFF80000u, 0},
        {0x3FB99999, 0x9999999Au},
        {0x3FD55555, 0x55555555},
        {0x40FE240C, 0x9FBE76C9},
        {0x42D6BCC4, 0x1E900000},
        {0x430C6BF5, 0x26340000},
        {0x4341C379, 0x37E08000},
        {0x7FEFFFFF, 0xFFFFFFFFu},
        {0, 1},
        {0x3F1A36E2, 0xEB1C432D},
        {0x7FF00000, 0},
        {0xFFF00000u, 0},
        {0x7FF80000, 0},
        {0xFFF80000u, 0},
    };
    HRESULT got;
    DWORD i;
    DWORD j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varbstr: start\r\n");
    cat();
    for (i = 0; i < sizeof VALUES / sizeof VALUES[0]; i++) {
        truth(VALUES[i], ENGLISH, 0);
        truth(VALUES[i], ENGLISH, 2);
        truth(VALUES[i], ENGLISH, 0x10);
    }
    for (i = 0; i < sizeof LOCALES / sizeof LOCALES[0]; i++) {
        for (j = 0; j < sizeof FLAGS / sizeof FLAGS[0]; j++) {
            truth(0xFFFF, LOCALES[i], FLAGS[j]);
        }
        truth(0, LOCALES[i], 0x10);
    }
    for (i = 0; i < sizeof REALS / sizeof REALS[0]; i++) {
        number(REALS[i][0], REALS[i][1], ENGLISH, 0);
    }
    for (i = 0; i < sizeof LOCALES / sizeof LOCALES[0]; i++) {
        number(0xC0934A45u, 0x6D5CFAAD, LOCALES[i], 0);
    }
    for (j = 0; j < sizeof FLAGS / sizeof FLAGS[0]; j++) {
        number(0xC0934A45u, 0x6D5CFAAD, ENGLISH, FLAGS[j]);
    }
    add_text("none.bool");
    SetLastError(MARK);
    got = VarBstrFromBool(0xFFFF, ENGLISH, 0, NULL);
    add_answer(got);
    finish();
    add_text("none.r8");
    SetLastError(MARK);
    got = VarBstrFromR8(0, 0x3FF00000, ENGLISH, 0, NULL);
    add_answer(got);
    finish();
    put("varbstr: end\r\n");
    ExitProcess(42);
}
