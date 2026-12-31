/*
 * x64 の oleaut32 の、文字列の置き場所と VARIANT を番地の幅で受ける関数: SysReAllocString・SysReAllocStringLen・VarBstrCat・
 * VarBstrFromBool・VarBstrFromR8・VarBstrCmp・VarCmp・VarParseNumFromStr。
 *
 * 置き場所は番地の 8 バイト全てを書き戻すので、書く前の値と違えば中身を書き、同じなら `kept`。VARIANT は 24 バイト。
 */
#include "row.h"

int _fltused = 0;

typedef unsigned short WCHAR;
typedef long HRESULT;

typedef struct {
    unsigned short type;
    unsigned short spare[3];
    unsigned long long value;
    void *info;
} VARIANT;

typedef struct {
    DWORD digits, in, out, used, shift, scale;
} NUMPARSE;

IMPORT WCHAR *WINAPI SysAllocString(const WCHAR *text);
IMPORT void WINAPI SysFreeString(WCHAR *string);
IMPORT int WINAPI SysReAllocString(WCHAR **place, const WCHAR *text);
IMPORT int WINAPI SysReAllocStringLen(WCHAR **place, const WCHAR *text, unsigned length);
IMPORT HRESULT WINAPI VarBstrCat(WCHAR *left, WCHAR *right, WCHAR **to);
IMPORT HRESULT WINAPI VarBstrFromBool(DWORD value, DWORD locale, DWORD flags, WCHAR **to);
IMPORT HRESULT WINAPI VarBstrFromR8(double value, DWORD locale, DWORD flags, WCHAR **to);
IMPORT HRESULT WINAPI VarBstrCmp(WCHAR *left, WCHAR *right, DWORD locale, DWORD flags);
IMPORT HRESULT WINAPI VarCmp(const VARIANT *left, const VARIANT *right, DWORD locale, DWORD flags);
IMPORT HRESULT WINAPI VarParseNumFromStr(const WCHAR *text, DWORD locale, DWORD flags, NUMPARSE *parsed, unsigned char *digits);

#define ENGLISH 0x409u
#define UNTOUCHED ((WCHAR *)0x5A5A5A5A5A5A5A5Aull)

static void answer(DWORD got) {
    DWORD error = GetLastError();
    add('=');
    add_number(got);
    add_error(error);
}

/* 置き場所の番地と、BSTR のバイトの長さと中身。 */
static void string(const WCHAR *value, const WCHAR *before) {
    DWORD i, units;
    if (value == before) {
        add_text(" kept");
        return;
    }
    if (value == NULL) {
        add_text(" null");
        return;
    }
    add(' ');
    add_number(((const DWORD *)value)[-1]);
    units = ((const DWORD *)value)[-1] / 2;
    add(' ');
    for (i = 0; i < units; i++) {
        add((char)value[i]);
    }
}

static void reallocate(const char *name, WCHAR **place, const WCHAR *text) {
    WCHAR *before = *place;
    int got;
    add_text(name);
    SetLastError(MARK);
    got = SysReAllocString(place, text);
    answer((DWORD)got);
    string(*place, before);
    finish();
}

static void resize(const char *name, WCHAR **place, const WCHAR *text, unsigned length) {
    int got;
    add_text(name);
    SetLastError(MARK);
    got = SysReAllocStringLen(place, text, length);
    answer((DWORD)got);
    add(' ');
    add_number(((const DWORD *)*place)[-1]);
    finish();
}

static void cat(const char *name, WCHAR *left, WCHAR *right) {
    WCHAR *to = UNTOUCHED;
    HRESULT got;
    add_text(name);
    SetLastError(MARK);
    got = VarBstrCat(left, right, &to);
    answer((DWORD)got);
    string(to, UNTOUCHED);
    finish();
}

static void truth(const char *name, DWORD value, int missing) {
    WCHAR *to = UNTOUCHED;
    HRESULT got;
    add_text(name);
    SetLastError(MARK);
    got = VarBstrFromBool(value, ENGLISH, 0, missing ? NULL : &to);
    answer((DWORD)got);
    string(to, UNTOUCHED);
    finish();
}

static void real(const char *name, double value) {
    WCHAR *to = UNTOUCHED;
    HRESULT got;
    add_text(name);
    SetLastError(MARK);
    got = VarBstrFromR8(value, ENGLISH, 0, &to);
    answer((DWORD)got);
    string(to, UNTOUCHED);
    finish();
}

static void strings_compare(const char *name, WCHAR *left, WCHAR *right) {
    HRESULT got;
    add_text(name);
    SetLastError(MARK);
    got = VarBstrCmp(left, right, ENGLISH, 0);
    answer((DWORD)got);
    finish();
}

static VARIANT make(unsigned short type, unsigned long long value) {
    VARIANT made = {type, {0, 0, 0}, value, NULL};
    return made;
}

static void compare(const char *name, VARIANT left, VARIANT right) {
    HRESULT got;
    add_text(name);
    SetLastError(MARK);
    got = VarCmp(&left, &right, ENGLISH, 0);
    answer((DWORD)got);
    finish();
}

static void parse(const char *name, const WCHAR *text) {
    NUMPARSE parsed = {16, 0x1FFF, 0xEEEEEEEEu, 0xEEEEEEEEu, 0xEEEEEEEEu, 0xEEEEEEEEu};
    unsigned char digits[20];
    HRESULT got;
    DWORD i;
    for (i = 0; i < sizeof(digits); i++) {
        digits[i] = 0x55;
    }
    add_text(name);
    SetLastError(MARK);
    got = VarParseNumFromStr(text, ENGLISH, 0, &parsed, digits);
    answer((DWORD)got);
    add(' ');
    add_number(parsed.digits);
    add(' ');
    add_number(parsed.out);
    add(' ');
    add_number(parsed.used);
    add(' ');
    add_number(parsed.scale);
    for (i = 0; i < 4; i++) {
        add(' ');
        add_number(digits[i]);
    }
    finish();
}

void entry(void) {
    WCHAR *apple, *banana, *held, *empty = NULL;
    long one = 1, two = 2;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64oautstr: start\r\n");
    apple = SysAllocString((const WCHAR *)L"apple");
    banana = SysAllocString((const WCHAR *)L"banana");
    held = SysAllocString((const WCHAR *)L"held");
    reallocate("re.text", &held, (const WCHAR *)L"replaced");
    reallocate("re.self", &held, held + 2);
    reallocate("re.null", &held, NULL);
    reallocate("re.empty", &empty, (const WCHAR *)L"from null");
    resize("resize.grow", &empty, (const WCHAR *)L"0123456789abcdef", 16);
    resize("resize.shrink", &empty, (const WCHAR *)L"012", 3);
    resize("resize.blank", &empty, NULL, 5);
    cat("cat.both", apple, banana);
    cat("cat.left", apple, NULL);
    cat("cat.none", NULL, NULL);
    truth("bool.true", 1, 0);
    truth("bool.false", 0, 0);
    truth("bool.nowhere", 1, 1);
    real("real.half", 1.5);
    real("real.negative", -123456.25);
    real("real.large", 1e20);
    strings_compare("bstr.less", apple, banana);
    strings_compare("bstr.same", apple, apple);
    strings_compare("bstr.null", apple, NULL);
    compare("var.int", make(3, 1), make(3, 2));
    compare("var.empty.null", make(0, 0), make(1, 0));
    compare("var.text", make(8, (unsigned long long)apple), make(8, (unsigned long long)banana));
    compare("var.double", make(5, 0x3FF8000000000000ull), make(5, 0x3FF0000000000000ull));
    compare("var.byref", make(0x4003, (unsigned long long)&two), make(0x4003, (unsigned long long)&one));
    compare("var.byref.text", make(0x4008, (unsigned long long)&apple), make(8, (unsigned long long)apple));
    parse("parse.int", (const WCHAR *)L"1234");
    parse("parse.decimal", (const WCHAR *)L"-12.5");
    parse("parse.bad", (const WCHAR *)L"abc");
    SysFreeString(apple);
    SysFreeString(banana);
    SysFreeString(empty);
    put("x64oautstr: end\r\n");
    ExitProcess(42);
}
