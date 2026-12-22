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

/* 色の表 (8 ビット以下) か色のマスク (565) を付け、`pixels` に画素の番地を渡す DIB。負の高さは上から並ぶ。 */
static inline HDC gl_surface(int bits, BOOL is_565, int width, int height, HBITMAP *bitmap, BYTE **pixels) {
    static BITMAPINFO256 info;
    static const DWORD masks[] = {0xF800u, 0x07E0u, 0x001Fu};
    HDC dc = CreateCompatibleDC(NULL);
    int i;
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = (WORD)bits;
    info.header.compression = is_565 ? 3u : BI_RGB;
    for (i = 0; i < 3 && is_565; i++) {
        ((volatile DWORD *)info.colors)[i] = masks[i];
    }
    *pixels = NULL;
    *bitmap = CreateDIBSection(NULL, &info, DIB_RGB_COLORS, (LPVOID *)pixels, NULL, 0);
    SelectObject(dc, *bitmap);
    return dc;
}

static inline HDC gl_dib(int bits, int width, int height, HBITMAP *bitmap) {
    BYTE *pixels;
    return gl_surface(bits, FALSE, width, height, bitmap, &pixels);
}

#endif
