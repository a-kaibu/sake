/* 選択の描き方を、DIB の面の「GDI Generic」で確かめる (select.h)。 */
#include "select.h"

void entry(void) {
    HBITMAP bitmap;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_dib(32, 8, 8, &bitmap);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, 0, 0));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    scenes();
    put("glselect: exit\r\n");
    ExitProcess(42);
}
