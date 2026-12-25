/*
 * oleaut32 の BSTR (SysAllocStringLen・SysReAllocStringLen・SysFreeString)。体験版 b502b06fe9f1 (QLIE、Delphi の WideString) は
 * フォームの資源を読む間に、中身の無い SysAllocStringLen(NULL, 2) で場所だけを取り、後から書く。
 *
 * 書くもの: 番地の 8 の剰余、前の 4 バイト (バイトの長さ)、終わりの 0、写した中身、NULL の中身で前の内容が残るか、入れ替えた後の
 * 中身と長さ、NULL の BSTR を渡した入れ替え、自分の中を指す元、長さ 0、大きすぎる長さ、それぞれの最後のエラー (前に 1234)。
 * 中身を渡さない SysAllocStringLen の中身は決まっていないので書かない。
 */
#include "out.h"

typedef unsigned short WCHAR;
IMPORT WCHAR *WINAPI SysAllocStringLen(const WCHAR *text, unsigned length);
IMPORT BOOL WINAPI SysReAllocStringLen(WCHAR **string, const WCHAR *text, unsigned length);
IMPORT void WINAPI SysFreeString(WCHAR *string);

#define MARK 1234u

static const WCHAR TEXT[] = {'a', 0x3042, 0, 'b', 'c', 'd', 'e', 'f', 0};

static void show(const char *name, const WCHAR *string, unsigned most) {
    DWORD error = GetLastError();
    DWORD bytes;
    unsigned i;
    put(name);
    put(" error=");
    put_hex(error);
    if (string == NULL) {
        put(" null\r\n");
        return;
    }
    bytes = ((const DWORD *)string)[-1];
    put(" align=");
    put_hex((DWORD)string & 7u);
    put(" bytes=");
    put_hex(bytes);
    put(" end=");
    put_hex(string[bytes / 2]);
    put(" units:");
    for (i = 0; i < most && i < bytes / 2; i++) {
        put(" ");
        put_hex(string[i]);
    }
    put("\r\n");
}

static void alloc(const char *name, const WCHAR *text, unsigned length, unsigned most) {
    WCHAR *string;
    SetLastError(MARK);
    string = SysAllocStringLen(text, length);
    show(name, string, most);
    SetLastError(MARK);
    SysFreeString(string);
    line("  free.error", GetLastError());
}

static void again(const char *name, WCHAR **string, const WCHAR *text, unsigned length, unsigned most) {
    BOOL answer;
    SetLastError(MARK);
    answer = SysReAllocStringLen(string, text, length);
    show(name, *string, most);
    line("  answer", (DWORD)answer);
}

void entry(void) {
    WCHAR *string;
    unsigned i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("bstr: start\r\n");
    alloc("alloc.null.2", NULL, 2, 0);
    alloc("alloc.null.0", NULL, 0, 0);
    alloc("alloc.text.0", TEXT, 0, 0);
    alloc("alloc.text.2", TEXT, 2, 2);
    alloc("alloc.text.8", TEXT, 8, 8);
    alloc("alloc.null.1000", NULL, 1000, 0);
    alloc("alloc.null.70000", NULL, 70000, 0);
    alloc("alloc.7ffffff0", NULL, 0x7FFFFFF0u, 0);
    alloc("alloc.80000000", NULL, 0x80000000u, 0);
    alloc("alloc.ffffffff", NULL, 0xFFFFFFFFu, 0);
    alloc("alloc.3fffffff", NULL, 0x3FFFFFFFu, 0);
    string = NULL;
    again("re.null.text", &string, TEXT, 3, 3);
    again("re.longer", &string, TEXT, 8, 8);
    again("re.grow.null", &string, NULL, 20, 8);
    again("re.shrink.null", &string, NULL, 5, 5);
    again("re.inside", &string, string + 1, 3, 3);
    again("re.zero", &string, TEXT, 0, 0);
    again("re.zero.null", &string, NULL, 0, 0);
    again("re.text", &string, TEXT, 8, 8);
    again("re.huge", &string, NULL, 0xFFFFFFFFu, 8);
    SetLastError(MARK);
    SysFreeString(string);
    line("free", GetLastError());
    SetLastError(MARK);
    SysFreeString(NULL);
    line("free.null", GetLastError());
    /* 多く取って放しても、生きている文字列は混ざらない。 */
    {
        WCHAR *many[64];
        DWORD sum = 0;
        for (i = 0; i < 64; i++) {
            many[i] = SysAllocStringLen(TEXT, i % 8);
            many[i][i % 8] = 0;
        }
        for (i = 0; i < 64; i += 2) {
            SysFreeString(many[i]);
        }
        for (i = 1; i < 64; i += 2) {
            sum += ((const DWORD *)many[i])[-1];
        }
        line("many", sum);
        for (i = 1; i < 64; i += 2) {
            SysFreeString(many[i]);
        }
    }
    put("bstr: exit\r\n");
    ExitProcess(42);
}
