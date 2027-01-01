/*
 * レンダーバッファーの奥行きの形式ごとの、読み出す値と比べ方を確かめる。Windows の互換パックで測る。
 */
#include "glmsaa.h"

IMPORT HDC WINAPI wglGetCurrentDC(void);
IMPORT int WINAPI GetPixelFormat(HDC dc);
IMPORT int WINAPI DescribePixelFormat(HDC dc, int number, UINT size, PIXELFORMATDESCRIPTOR *held);

static const DWORD FORMATS[] = {0x81A5, 0x81A6, 0x81A7, 0x1902, 0x88F0};
static const float CLEARS[] = {0.5f, 0.25f, 0.1f, 0.33333334f, 0.75f, 0.999f, 0.0000001f, 0.50000006f};

static void read_back(const char *name) {
    static DWORD held[1];
    held[0] = 0x11223344u;
    glReadPixels(1, 1, 1, 1, GL_DEPTH_COMPONENT, GL_FLOAT, held);
    line(name, held[0]);
    held[0] = 0x11223344u;
    glReadPixels(1, 1, 1, 1, GL_DEPTH_COMPONENT, 0x1405, held);
    line("as unsigned", held[0]);
}

static void flat(float z, float red) {
    glColor3f(red, 1.0f - red, 0.0f);
    glBegin(7);
    corner(0.0f, 0.0f, z);
    corner(16.0f, 0.0f, z);
    corner(16.0f, 16.0f, z);
    corner(0.0f, 16.0f, z);
    glEnd();
}

static void color_read(const char *name) {
    static DWORD held[1];
    held[0] = 0x11223344u;
    glReadPixels(1, 1, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, held);
    line(name, held[0]);
}

static void measured(DWORD format) {
    int i;
    line("format of depth", format);
    bind_frame(0x8D40, frame_of[0]);
    bind_buffer(0x8D41, color_of[0]);
    store(0x8D41, 0x8058, SIDE, SIDE);
    attach_buffer(0x8D40, 0x8CE0, 0x8D41, color_of[0]);
    bind_buffer(0x8D41, depth_of[0]);
    store(0x8D41, format, SIDE, SIDE);
    attach_buffer(0x8D40, 0x8D00, 0x8D41, depth_of[0]);
    line("status", checked(0x8D40));
    buffer_asked("depth bits", 0x8D54);
    for (i = 0; i < (int)(sizeof CLEARS / sizeof CLEARS[0]); i++) {
        glClearDepth((double)CLEARS[i]);
        glClear(0x100);
        read_back("cleared");
    }
    glClearDepth(1.0);
    glEnable(0x0B71);
    for (i = 0; i < (int)(sizeof CLEARS / sizeof CLEARS[0]); i++) {
        glClear(GL_COLOR_BUFFER_BIT | 0x100);
        flat(CLEARS[i] * 2.0f - 1.0f, 0.0f);
        read_back("drawn");
        glDepthFunc(0x0202);
        flat(CLEARS[i] * 2.0f - 1.0f, 1.0f);
        color_read("equal again");
        glDepthFunc(0x0201);
    }
    glDisable(0x0B71);
    line("error", glGetError());
}

/* ウィンドウに選ばれた形式の番号と奥行きのビット数。 */
static void window_format(void) {
    static PIXELFORMATDESCRIPTOR held;
    static int bits;
    HDC dc = wglGetCurrentDC();
    int number = GetPixelFormat(dc);
    DescribePixelFormat(dc, number, sizeof held, &held);
    glGetIntegerv(0x0D56, &bits);
    line("number", (DWORD)number);
    line("described depth", held.depth_bits);
    line("depth bits", (DWORD)bits);
}

void entry(void) {
    int i;
    msaa_start();
    for (i = 0; i < (int)(sizeof FORMATS / sizeof FORMATS[0]); i++) {
        measured(FORMATS[i]);
    }
    /* ウィンドウの面。 */
    bind_frame(0x8D40, 0);
    line("window", 0);
    window_format();
    for (i = 0; i < (int)(sizeof CLEARS / sizeof CLEARS[0]); i++) {
        glClearDepth((double)CLEARS[i]);
        glClear(0x100);
        read_back("cleared");
    }
    msaa_end("gl2depthbits: exit\r\n");
    ExitProcess(42);
}
