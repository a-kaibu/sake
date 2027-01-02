/*
 * CopyImage を x64 から呼ぶ (user32)。写せたか・元と同じか・最後のエラーを読む。
 */
#include "paint.h"
#include "out.h"

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT HANDLE WINAPI CopyImage(HANDLE image, UINT type, int cx, int cy, UINT flags);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bpp, const void *bits);

#define MARK 1234u

static void copy(HANDLE source, UINT type, int cx, int cy, UINT flags) {
    HANDLE made;
    DWORD error;
    SetLastError(MARK);
    made = CopyImage(source, type, cx, cy, flags);
    error = GetLastError();
    line(" made", made != NULL);
    line(" same", made == source);
    line(" error", error);
}

void entry(void) {
    static const DWORD pixels[12] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12};
    HBITMAP source;
    GetSystemMetrics(0);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64copyimage: start\r\n");
    source = CreateBitmap(4, 3, 1, 32, pixels);
    copy(source, 0, 0, 0, 0);
    copy(source, 0, 8, 6, 0);
    copy(source, 0, 0, 0, 0x0004u);
    copy(NULL, 0, 0, 0, 0);
    put("x64copyimage: end\r\n");
    ExitProcess(42);
}
