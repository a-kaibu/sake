/*
 * プロセスで最初の GetSystemMetrics の準備 (AdjustWindowRectEx などが共にし、最後のエラーを 0 にする) を、CreateIcon と
 * DestroyIcon が済ませないかの縦断シナリオ (user32)。
 *
 * 最後のエラーを 1234 にして CreateIcon (16x16 の白黒) と DestroyIcon を呼び、後の最後のエラーを書く。次に最後のエラーを 1234 にして
 * AdjustWindowRectEx (準備がまだなら最後のエラーが 0 になる) を呼び、後の最後のエラーを書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT HANDLE WINAPI CreateIcon(HINSTANCE instance, int width, int height, unsigned char planes, unsigned char bits, const unsigned char *mask, const unsigned char *color);
IMPORT BOOL WINAPI DestroyIcon(HANDLE icon);

#define MARK 1234u

static unsigned char bits[32];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

void entry(void) {
    HANDLE icon;
    RECT rect;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncecreateicon: start\r\n");
    SetLastError(MARK);
    icon = CreateIcon(NULL, 16, 16, 1, 1, bits, bits);
    put_value("create.error", GetLastError());
    put_value(" made", icon != NULL);
    put("\r\n");
    SetLastError(MARK);
    put_value("destroy", (DWORD)DestroyIcon(icon));
    put_value(" error", GetLastError());
    put("\r\n");
    rect.left = 0;
    rect.top = 0;
    rect.right = 640;
    rect.bottom = 480;
    SetLastError(MARK);
    put_value("adjustex", (DWORD)AdjustWindowRectEx(&rect, 0x02CA0000u, FALSE, 0x100u));
    put_value(" error", GetLastError());
    put("\r\n");
    put("oncecreateicon: end\r\n");
    ExitProcess(42);
}
