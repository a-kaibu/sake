#include "out.h"

/*
 * oleaut32 の VARIANT と BSTR のゲスト (体験版 35b2 の Unity が WMI の項目を文字列へ直す): SysAllocString、VariantInit、
 * VariantClear の欄と拒む型、VariantChangeType で BSTR へ直した文字列。
 */

typedef unsigned short WCHAR;
typedef struct {
    unsigned short vt, a, b, c;
    DWORD low, high;
} VARIANT;

IMPORT WCHAR *WINAPI SysAllocString(const WCHAR *text);
IMPORT void WINAPI SysFreeString(WCHAR *text);
IMPORT void WINAPI VariantInit(VARIANT *variant);
IMPORT DWORD WINAPI VariantClear(VARIANT *variant);
IMPORT DWORD WINAPI VariantChangeType(VARIANT *to, const VARIANT *from, unsigned short flags, unsigned short type);

static VARIANT variant;

static void fields(void) {
    put("  vt=");
    put_hex(variant.vt);
    put(" abc=");
    put_hex((DWORD)variant.a);
    put(" ");
    put_hex((DWORD)variant.b);
    put(" ");
    put_hex((DWORD)variant.c);
    put(" low=");
    put_hex(variant.low);
    put(" high=");
    put_hex(variant.high);
    put("\r\n");
}

static void set(DWORD vt, DWORD low, DWORD high) {
    variant.vt = (unsigned short)vt;
    variant.a = 0xAAAA;
    variant.b = 0xBBBB;
    variant.c = 0xCCCC;
    variant.low = low;
    variant.high = high;
    SetLastError(1234u);
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void text(const WCHAR *wide) {
    char narrow[80];
    DWORD i;
    for (i = 0; i < 79 && wide[i] != 0; i++) {
        narrow[i] = wide[i] < 0x7F ? (char)wide[i] : '?';
    }
    narrow[i] = 0;
    put("  text=");
    put(narrow);
    put("\r\n");
}

static void change(const char *name, DWORD vt, DWORD low, DWORD high, DWORD type) {
    DWORD got;
    set(vt, low, high);
    got = VariantChangeType(&variant, &variant, 0, (unsigned short)type);
    result(name, got);
    line("  vt", variant.vt);
    if (variant.vt == 8 && variant.low != 0) {
        text((const WCHAR *)variant.low);
        line("  bytes", ((DWORD *)variant.low)[-1]);
        VariantClear(&variant);
    } else {
        line("  low", variant.low);
    }
}

void entry(void) {
    static const DWORD plain[] = {0, 1, 2, 3, 4, 5, 6, 7, 10, 11, 14, 16, 17, 18, 19, 20, 21, 22, 23, 15, 24, 77, 0x4003, 0x4008};
    WCHAR *made;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("variant: start\r\n");
    SetLastError(1234u);
    made = SysAllocString(NULL);
    result("alloc.null", (DWORD)made);
    made = SysAllocString(L"");
    result("alloc.empty", made != NULL);
    line("  bytes", ((DWORD *)made)[-1]);
    SysFreeString(made);
    made = SysAllocString(L"\\\\.\\root\\cimv2");
    result("alloc.path", made != NULL);
    line("  bytes", ((DWORD *)made)[-1]);
    line("  end", made[14]);
    line("  aligned", (DWORD)made & 7u);
    text(made);
    SysFreeString(made);
    result("free", 0);
    SysFreeString(NULL);
    result("free.null", 0);
    set(8, 5, 6);
    VariantInit(&variant);
    result("init", 0);
    fields();
    for (i = 0; i < sizeof plain / sizeof plain[0]; i++) {
        set(plain[i], 0x1234, 0x5678);
        result("clear", VariantClear(&variant));
        fields();
    }
    set(8, (DWORD)SysAllocString(L"text"), 0x5678);
    result("clear.text", VariantClear(&variant));
    line("  vt", variant.vt);
    line("  kept", variant.low != 0);
    set(8, 0, 0);
    result("clear.null_text", VariantClear(&variant));
    fields();
    set(9, 0, 0);
    result("clear.null_dispatch", VariantClear(&variant));
    fields();
    set(13, 0, 0);
    result("clear.null_unknown", VariantClear(&variant));
    fields();
    change("change.i4", 3, 0x12345u, 0, 8);
    change("change.i4_negative", 3, 0xFFFFFFFFu, 0, 8);
    change("change.i4_least", 3, 0x80000000u, 0, 8);
    change("change.ui4", 19, 0xFFFFFFFFu, 0, 8);
    change("change.i2", 2, 0x1FFFFu, 0, 8);
    change("change.ui1", 17, 0x1FFu, 0, 8);
    change("change.true", 11, 0xFFFFu, 0, 8);
    change("change.false", 11, 0, 0, 8);
    change("change.empty", 0, 5, 0, 8);
    change("change.null", 1, 5, 0, 8);
    change("change.i8", 20, 0xFFFFFFFEu, 0x7Fu, 8);
    change("change.text", 8, (DWORD)SysAllocString(L"Adapter (R)"), 0, 8);
    change("change.null_text", 8, 0, 0, 8);
    put("variant: end\r\n");
    ExitProcess(42);
}
