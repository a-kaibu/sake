/*
 * dnsapi の名前の比べ方 (DnsNameCompare_W) が、字ごとの写しか、並べ方の重みか。等しい字の組を選んで比べる。
 *
 * - like.*: `a` に続けた二つの字の答えと、変わった最後のエラー。caret: `^` と等しい 0x80 以上の字。
 */
#include "row.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI DnsNameCompare_W(const WCHAR *left, const WCHAR *right);

static void like(const char *label, WCHAR left, WCHAR right) {
    WCHAR a[3] = {'a', 0, 0}, b[3] = {'a', 0, 0};
    a[1] = left;
    b[1] = right;
    add_text("like.");
    add_text(label);
    add('=');
    SetLastError(MARK);
    add_number((DWORD)DnsNameCompare_W(a, b));
    add_error(GetLastError());
    finish();
}

void entry(void) {
    WCHAR caret[2] = {'^', 0}, other[2] = {0, 0};
    DWORD unit;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dnslike: start\r\n");
    like("caret", '^', 0x2C6);
    like("ignored", 0xAD, 0x200D);
    like("width", 'b', 0xFF42);
    like("kana", 0x3042, 0x30A2);
    like("sharp", 0xDF, 0x1E9E);
    like("greek", 0x3C3, 0x3C2);
    like("turkish", 'i', 0x130);
    like("dotless", 'i', 0x131);
    like("kelvin", 'k', 0x212A);
    like("same", 0x3042, 0x3042);
    like("case", 'b', 'B');
    add_text("caret=");
    for (unit = 0x80; unit < 0x10000; unit++) {
        other[0] = (WCHAR)unit;
        if (DnsNameCompare_W(caret, other)) {
            add(' ');
            add_number(unit);
        }
    }
    finish();
    put("dnslike: end\r\n");
    ExitProcess(42);
}
