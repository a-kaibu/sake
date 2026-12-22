/*
 * SetWindowWord (user32) が GWL_STYLE の下の語を替えるときに送るメッセージと答え。様式の下の語が 0 でない子で、同じ値・違う値・0 に替え、
 * GWL_EXSTYLE と GWL_ID も同じようにして、手続きに来るメッセージと、替えた後の GetWindowLongA を書く。
 */
#include "wintree.h"

IMPORT unsigned short WINAPI GetWindowWord(HWND hwnd, int index);
IMPORT unsigned short WINAPI SetWindowWord(HWND hwnd, int index, unsigned short value);

static int heard_on;

static LRESULT WINAPI heard(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (heard_on) {
        put("  msg=");
        put_hex(msg);
        put(" wparam=");
        put_hex(wparam);
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void change(HWND hwnd, int index, unsigned short value) {
    DWORD error;
    unsigned short got;
    put_hex((DWORD)index);
    put(" value=");
    put_hex(value);
    put("\r\n");
    SetLastError(MARK);
    heard_on = 1;
    got = SetWindowWord(hwnd, index, value);
    heard_on = 0;
    error = GetLastError();
    put("  got=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put(" long=");
    put_hex((DWORD)GetWindowLongA(hwnd, index));
    SetLastError(MARK);
    got = GetWindowWord(hwnd, index);
    error = GetLastError();
    put(" word=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    HWND child;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    put("styleword: start\r\n");
    child = planted(0, WS_CHILD | 0x1234u, 0, 0, 10, 10, tree[LONE]);
    SetWindowLongA(child, -4, (LONG)heard);
    change(child, -16, 0x5678);
    change(child, -16, 0x5678);
    change(child, -16, 0);
    change(child, -16, 0xFFFF);
    change(child, -20, 0x5678);
    change(child, -12, 0x5678);
    put("styleword: end\r\n");
    ExitProcess(42);
}
