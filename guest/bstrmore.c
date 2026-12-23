/*
 * oleaut32 の BSTR の残り (SysAllocString・SysAllocStringByteLen・SysReAllocString・SysStringLen・SysStringByteLen)。
 *
 * 一行は `名前 答え 最後のエラー (前に 1234)`。BSTR の答えは番地の 8 の剰余、バイトの長さ、終わりの 2 バイト、中身。
 * - text: NUL で終わる元。NULL と空の列と、代用対の片割れ。
 * - bytes.N: バイトの長さ。奇数の長さと、NULL の元 (中身は決まっていないので書かない) と、大きすぎる長さ。
 * - re.*: 入れ替え。NULL の BSTR、NULL の元、自分の中を指す元。
 * - len.*: NULL、奇数のバイトの長さ、中の 0。
 */
#include "row.h"

typedef unsigned short WCHAR;
IMPORT WCHAR *WINAPI SysAllocString(const WCHAR *text);
IMPORT WCHAR *WINAPI SysAllocStringLen(const WCHAR *text, unsigned length);
IMPORT WCHAR *WINAPI SysAllocStringByteLen(const char *text, unsigned length);
IMPORT BOOL WINAPI SysReAllocString(WCHAR **string, const WCHAR *text);
IMPORT unsigned WINAPI SysStringLen(const WCHAR *string);
IMPORT unsigned WINAPI SysStringByteLen(const WCHAR *string);
IMPORT void WINAPI SysFreeString(WCHAR *string);

static const WCHAR TEXT[] = {'a', 0x3042, 0xD800, 'b', 0, 'c', 0};
static const WCHAR EMPTY[] = {0};

static void show(const WCHAR *string, DWORD error, int contents) {
    const unsigned char *at = (const unsigned char *)string;
    DWORD bytes;
    DWORD i;
    if (string == NULL) {
        add_text("null");
        add_error(error);
        return;
    }
    bytes = ((const DWORD *)string)[-1];
    add_text("align ");
    add_number((DWORD)string & 7u);
    add_text(" bytes ");
    add_number(bytes);
    add_text(" end ");
    add_number((DWORD)at[bytes] | (DWORD)at[bytes + 1] << 8);
    if (contents) {
        add_text(" :");
        for (i = 0; i < bytes; i++) {
            add(' ');
            add_number(at[i]);
        }
    }
    add_error(error);
}

static void lengths(const char *name, const WCHAR *string) {
    DWORD units;
    DWORD bytes;
    add_text(name);
    add('=');
    SetLastError(MARK);
    units = SysStringLen(string);
    add_number(units);
    add_error(GetLastError());
    add(' ');
    SetLastError(MARK);
    bytes = SysStringByteLen(string);
    add_number(bytes);
    add_error(GetLastError());
    finish();
}

static void text(const char *name, const WCHAR *from) {
    WCHAR *made;
    add_text(name);
    add('=');
    SetLastError(MARK);
    made = SysAllocString(from);
    show(made, GetLastError(), 1);
    finish();
    SysFreeString(made);
}

static void bytes(const char *from, DWORD length, int contents) {
    WCHAR *made;
    add_text(from == NULL ? "null." : "bytes.");
    add_number(length);
    add('=');
    SetLastError(MARK);
    made = SysAllocStringByteLen(from, length);
    show(made, GetLastError(), contents);
    if (made != NULL) {
        add_text(" len ");
        add_number(SysStringLen(made));
        add(' ');
        add_number(SysStringByteLen(made));
    }
    finish();
    SysFreeString(made);
}

static void again(const char *name, WCHAR **string, const WCHAR *from) {
    BOOL answer;
    add_text(name);
    add('=');
    SetLastError(MARK);
    answer = SysReAllocString(string, from);
    {
        DWORD error = GetLastError();
        add_number((DWORD)answer);
        add(' ');
        show(*string, error, 1);
    }
    finish();
}

void entry(void) {
    static const DWORD HUGE[] = {0x7FFFFFE0u, 0x7FFFFFF0u, 0x80000000u, 0xFFFFFFE0u, 0xFFFFFFE4u, 0xFFFFFFE8u, 0xFFFFFFE9u, 0xFFFFFFEAu, 0xFFFFFFEBu, 0xFFFFFFECu, 0xFFFFFFEDu, 0xFFFFFFEEu, 0xFFFFFFEFu, 0xFFFFFFF0u, 0xFFFFFFFFu};
    WCHAR *string = NULL;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("bstrmore: start\r\n");
    text("text.null", NULL);
    text("text.empty", EMPTY);
    text("text", TEXT);
    for (i = 0; i < 8; i++) {
        bytes("abcdefgh", i, 1);
        bytes(NULL, i, 0);
    }
    for (i = 0; i < sizeof HUGE / sizeof HUGE[0]; i++) {
        bytes(NULL, HUGE[i], 0);
    }
    again("re.null", &string, TEXT);
    again("re.text", &string, TEXT + 3);
    again("re.empty", &string, EMPTY);
    again("re.back", &string, TEXT);
    again("re.inside", &string, string + 1);
    again("re.none", &string, NULL);
    string = NULL;
    again("re.none.null", &string, NULL);
    lengths("len.null", NULL);
    string = SysAllocStringLen(TEXT, 6);
    lengths("len.zero", string);
    SysFreeString(string);
    string = SysAllocStringByteLen("abc", 3);
    lengths("len.odd", string);
    SysFreeString(string);
    put("bstrmore: end\r\n");
    ExitProcess(42);
}
