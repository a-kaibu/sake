/* 選択の描き方を、ウィンドウのドライバー (OpenGL 2.x) で確かめる (select.h)。 */
#include "select.h"

void entry(void) {
    HWND window;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    gl_class("gl2select", 0x20u);
    window = gl_window("gl2select");
    dc = GetDC(window);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_WINDOW | PFD_DOUBLEBUFFER, 32, 0, 0));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glViewport(0, 0, 8, 8);
    scenes();
    put("gl2select: exit\r\n");
    ExitProcess(42);
}
