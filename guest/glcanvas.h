/* OpenGL のゲストが描く先: ウィンドウの DC と、指定のビット数の DIB セクションを選んだメモリ DC。 */
#ifndef SAKE_GUEST_GLCANVAS_H
#define SAKE_GUEST_GLCANVAS_H

#include "gl.h"

#define WS_OVERLAPPEDWINDOW 0x00CF0000u
#define WS_CLIPSIBLINGS 0x04000000u
#define WS_CLIPCHILDREN 0x02000000u

static LRESULT CALLBACK gl_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static inline ATOM gl_class(LPCSTR name, UINT style) {
    WNDCLASSA wc;
    wc.style = style;
    wc.proc = gl_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = name;
    return RegisterClassA(&wc);
}

static inline HWND gl_window(LPCSTR name) {
    return CreateWindowExA(0, name, "gl", WS_OVERLAPPEDWINDOW | WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0, 0, 200, 160, NULL, NULL,
                           GetModuleHandleA(NULL), NULL);
}

static inline HDC gl_dib(int bits, int width, int height, HBITMAP *bitmap) {
    static BITMAPINFO256 info;
    LPVOID pixels = NULL;
    HDC dc = CreateCompatibleDC(NULL);
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = (WORD)bits;
    info.header.compression = BI_RGB;
    *bitmap = CreateDIBSection(NULL, &info, DIB_RGB_COLORS, &pixels, NULL, 0);
    SelectObject(dc, *bitmap);
    return dc;
}

#endif
