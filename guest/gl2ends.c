/*
 * 線の端が画素の角や辺の真ん中にあるときに、どの画素が点くかを確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

#define FROM 10
#define SIDE 12

/* 線を一本描いて、点いた画素を左の下から順に 1 つの数にして出す。 */
static void drawn(float x0, float y0, float x1, float y1) {
    static DWORD seen[SIDE * SIDE];
    DWORD count = 0;
    int i;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(1);
    glVertex2f(x0 / 32.0f - 1.0f, y0 / 32.0f - 1.0f);
    glVertex2f(x1 / 32.0f - 1.0f, y1 / 32.0f - 1.0f);
    glEnd();
    glReadPixels(FROM, FROM, SIDE, SIDE, GL_RGBA, GL_UNSIGNED_BYTE, seen);
    for (i = 0; i < SIDE * SIDE; i++) {
        if (seen[i] & 0x00FFFFFFu) {
            line("lit", (DWORD)((FROM + i % SIDE) * 100 + FROM + i / SIDE));
            count++;
        }
    }
    line("count", count);
}

/* 傾きが 45 度でない線。 */
static void slanted(void) {
    static const int WAY[8][2] = {{4, 1}, {-4, -1}, {1, 4}, {-1, -4}, {-4, 2}, {4, -2}, {2, -3}, {-2, 3}};
    int way, fx, fy;
    for (way = 0; way < 8; way++) {
        for (fx = 0; fx < 4; fx++) {
            for (fy = 0; fy < 4; fy++) {
                float x = 16.0f + 0.25f * (float)fx;
                float y = 16.0f + 0.25f * (float)fy;
                line("case", (DWORD)(800 + way * 100 + fx * 10 + fy));
                drawn(x - (float)WAY[way][0], y - (float)WAY[way][1], x, y);
            }
        }
    }
}

/* 45 度の線を、端を 8 分の 1 画素ずつずらして描く。 */
static void diagonal(void) {
    int fx, fy;
    for (fx = 0; fx < 8; fx++) {
        for (fy = 0; fy < 8; fy++) {
            float x = 16.0f + 0.125f * (float)fx;
            float y = 16.0f + 0.125f * (float)fy;
            line("case", (DWORD)(1600 + fx * 10 + fy));
            drawn(x - 3.0f, y - 3.0f, x, y);
        }
    }
}

static void all(void) {
    static const int WAY[8][2] = {{1, 0}, {-1, 0}, {0, 1}, {0, -1}, {1, 1}, {-1, 1}, {1, -1}, {-1, -1}};
    int way, fx, fy;
    for (way = 0; way < 8; way++) {
        for (fx = 0; fx < 4; fx++) {
            for (fy = 0; fy < 4; fy++) {
                float x = 16.0f + 0.25f * (float)fx;
                float y = 16.0f + 0.25f * (float)fy;
                line("case", (DWORD)(way * 100 + fx * 10 + fy));
                drawn(x - 3.0f * (float)WAY[way][0], y - 3.0f * (float)WAY[way][1], x, y);
            }
        }
    }
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    gl_class("gl2", 0x20u);
    window = gl_window("gl2");
    dc = GetDC(window);
    for (i = 0; i < (int)sizeof want; i++) {
        ((volatile BYTE *)&want)[i] = 0;
    }
    want.size = sizeof want;
    want.version = 1;
    want.flags = PFD_SUPPORT_OPENGL | PFD_DRAW_TO_WINDOW | PFD_DOUBLEBUFFER;
    want.color_bits = 32;
    line("format", SetPixelFormat(dc, ChoosePixelFormat(dc, &want), &want));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glViewport(0, 0, 64, 64);
    all();
    slanted();
    diagonal();
    line("error", glGetError());
    wglMakeCurrent(NULL, NULL);
    put("gl2ends: exit\r\n");
    ExitProcess(42);
}
