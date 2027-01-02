/*
 * 性能の契約の OpenGL のゲスト (glloop): frames.txt に書いた数の画面を、消して、テクスチャを貼った四角形を glBegin で、
 * 色の付いた三角形を頂点の配列で描いて、入れ替える。1 画面あたりの確保の回数を、画面の数だけ違う二つの実行の差で
 * 測る (contracts/allocs.rs)。
 */
#include "glbits.h"
#include "frames.h"

void entry(void) {
    static const float PLACES[9] = {-0.9f, -0.9f, 0.0f, 0.9f, -0.9f, 0.0f, 0.0f, 0.9f, 0.0f};
    static const DWORD TEXELS[4] = {0xff0000ffu, 0xff00ff00u, 0xffff0000u, 0xffffffffu};
    HWND window;
    HDC dc;
    DWORD i, count = frames();
    gl_class("glloop", 0x20u);
    window = gl_window("glloop");
    dc = GetDC(window);
    if (!pick(dc, PFD_DRAW_TO_WINDOW | PFD_DOUBLEBUFFER, 32, 0, 0) || !wglMakeCurrent(dc, wglCreateContext(dc))) {
        ExitProcess(1);
    }
    glTexImage2D(0x0DE1, 0, 4, 2, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, TEXELS);
    glTexParameteri(0x0DE1, 0x2801, 0x2600);
    glVertexPointer(3, GL_FLOAT, 0, PLACES);
    glEnableClientState(0x8074);
    for (i = 0; i < count; i++) {
        glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
        glEnable(0x0DE1);
        glBegin(7);
        glTexCoord2f(0.0f, 0.0f);
        glVertex2f(-0.5f, -0.5f);
        glTexCoord2f(1.0f, 0.0f);
        glVertex2f(0.5f, -0.5f);
        glTexCoord2f(1.0f, 1.0f);
        glVertex2f(0.5f, 0.5f);
        glTexCoord2f(0.0f, 1.0f);
        glVertex2f(-0.5f, 0.5f);
        glEnd();
        glDisable(0x0DE1);
        glDrawArrays(4, 0, 3);
        SwapBuffers(dc);
    }
    ExitProcess(42);
}
