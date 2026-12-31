/*
 * OpenGL 2.x の固定機能の色と線形フィルターの丸め。gl2buffer と同じく、Windows の互換パックで測る。
 * 8 ビットの面の真ん中の値、頂点の間の色、テクスチャの間の値と端の扱い、テクスチャと色の積、段の間の混ぜ、glClear の色を書き出す。
 */
#include "glbits.h"
#include "wgl.h"

static void value(const char *name, DWORD got) {
    line(name, got);
}

static void pixel(const char *name, int x, int y) {
    static DWORD seen;
    glReadPixels(x, y, 1, 1, 0x1908, 0x1401, &seen);
    value(name, seen & 0x00FFFFFFu);
}

static void square(float s0, float s1, float t) {
    glBegin(7);
    glTexCoord2f(s0, t);
    glVertex2f(-0.5f, -0.5f);
    glTexCoord2f(s1, t);
    glVertex2f(0.5f, -0.5f);
    glTexCoord2f(s1, t);
    glVertex2f(0.5f, 0.5f);
    glTexCoord2f(s0, t);
    glVertex2f(-0.5f, 0.5f);
    glEnd();
}

/* 一色の四角。値は三つずつ、赤・緑・青に置く。 */
static void flat(void) {
    static const float values[] = {0.1f, 0.3f, 0.5f, 0.7f, 0.9f, 0.002f, 0.4999f, 0.5001f, 0.25f, 0.75f, 0.999f, 0.998f};
    int i;
    for (i = 0; i < (int)(sizeof values / sizeof *values); i += 3) {
        glClear(GL_COLOR_BUFFER_BIT);
        glColor3f(values[i], values[i + 1], values[i + 2]);
        square(0.0f, 0.0f, 0.0f);
        pixel("flat", 32, 32);
    }
}

static void gradient(void) {
    int x;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glColor3f(0.0f, 0.1f, 1.0f);
    glVertex2f(-0.5f, -0.5f);
    glColor3f(1.0f, 0.4f, 0.2f);
    glVertex2f(0.5f, -0.5f);
    glVertex2f(0.5f, 0.5f);
    glColor3f(0.0f, 0.1f, 1.0f);
    glVertex2f(-0.5f, 0.5f);
    glEnd();
    for (x = 16; x < 48; x += 3) {
        pixel("gradient", x, 32);
    }
}

/* 2 × 2 の画像の、画素の間の値。座標は四角の全ての点で同じ。 */
static void image(DWORD filter, DWORD grow, int width, int height, const void *texels, int level) {
    glTexParameteri(0x0DE1, 0x2801, (int)filter);
    glTexParameteri(0x0DE1, 0x2800, (int)grow);
    glTexImage2D(0x0DE1, level, 0x1908, width, height, 0, 0x1908, 0x1401, texels);
}

static void linear(void) {
    static const DWORD texels[4] = {0xFF000000u, 0xFF64C8FFu, 0xFF32961Eu, 0xFFFFFFFFu};
    static const float places[] = {0.25f, 0.3f, 0.375f, 0.4f, 0.5f, 0.6f, 0.65f, 0.7f};
    static const float wraps[] = {-0.3f, 0.0f, 0.1f, 0.2f, 0.9f, 1.0f, 1.3f};
    int i;
    int j;
    image(0x2601, 0x2601, 2, 2, texels, 0);
    glEnable(0x0DE1);
    glColor3f(1.0f, 1.0f, 1.0f);
    for (j = 0; j < 3; j++) {
        for (i = 0; i < (int)(sizeof places / sizeof *places); i++) {
            glClear(GL_COLOR_BUFFER_BIT);
            square(places[i], places[i], places[j + 1]);
            pixel("linear", 32, 32);
        }
    }
    /* 画素ごとに座標が進む四角 */
    glClear(GL_COLOR_BUFFER_BIT);
    square(0.2f, 0.8f, 0.4f);
    for (i = 16; i < 48; i += 3) {
        pixel("sweep", i, 32);
    }
    /* 繰り返し (0x2901) と端で止める (0x2900) */
    for (j = 0; j < 2; j++) {
        glTexParameteri(0x0DE1, 0x2802, j ? 0x2900 : 0x2901);
        glTexParameteri(0x0DE1, 0x2803, j ? 0x2900 : 0x2901);
        for (i = 0; i < (int)(sizeof wraps / sizeof *wraps); i++) {
            glClear(GL_COLOR_BUFFER_BIT);
            square(wraps[i], wraps[i], 0.3f);
            pixel("wrapped linear", 32, 32);
        }
        image(0x2600, 0x2600, 2, 2, texels, 0);
        for (i = 0; i < (int)(sizeof wraps / sizeof *wraps); i++) {
            glClear(GL_COLOR_BUFFER_BIT);
            square(wraps[i], wraps[i], 0.3f);
            pixel("wrapped nearest", 32, 32);
        }
        /* 画素の中心が画素の境目に当たる座標 */
        glClear(GL_COLOR_BUFFER_BIT);
        square(0.0f, 1.0f, 0.5f);
        for (i = 30; i < 35; i++) {
            pixel("edge nearest", i, 32);
        }
        image(0x2601, 0x2601, 2, 2, texels, 0);
    }
    glTexParameteri(0x0DE1, 0x2802, 0x2901);
    glTexParameteri(0x0DE1, 0x2803, 0x2901);
}

static void modulated(void) {
    static const DWORD texel = 0xFF7F33C9u;
    static const float colors[] = {0.1f, 0.3f, 0.5f, 0.7f, 0.9f, 0.6f, 1.0f, 0.25f, 0.75f};
    int i;
    image(0x2600, 0x2600, 1, 1, &texel, 0);
    glEnable(0x0DE1);
    for (i = 0; i < (int)(sizeof colors / sizeof *colors); i += 3) {
        glClear(GL_COLOR_BUFFER_BIT);
        glColor3f(colors[i], colors[i + 1], colors[i + 2]);
        square(0.5f, 0.5f, 0.5f);
        pixel("modulate", 32, 32);
    }
    glColor3f(1.0f, 1.0f, 1.0f);
}

/* 段の間の混ぜ。四角は 32 画素で、画素あたりの素の画素の数が段の小数を決める。 */
static void chain(DWORD filter, DWORD grow) {
    static DWORD first[64];
    static DWORD second[16];
    static DWORD third[4];
    static const DWORD last = 0xFF000000u;
    int i;
    for (i = 0; i < 64; i++) {
        first[i] = 0xFFFFFFFFu;
    }
    for (i = 0; i < 16; i++) {
        second[i] = 0xFF000000u;
    }
    for (i = 0; i < 4; i++) {
        third[i] = 0xFF6496C8u;
    }
    image(filter, grow, 8, 8, first, 0);
    image(filter, grow, 4, 4, second, 1);
    image(filter, grow, 2, 2, third, 2);
    image(filter, grow, 1, 1, &last, 3);
}

static void mipmapped(void) {
    static const DWORD filters[] = {0x2700, 0x2701, 0x2702, 0x2703, 0x2601, 0x2600};
    static const float steps[] = {0.5f, 0.9f, 1.0f, 1.1f, 1.25f, 1.4f, 1.5f, 1.75f, 2.0f, 2.5f, 3.0f, 4.0f};
    int i;
    int j;
    for (j = 0; j < (int)(sizeof filters / sizeof *filters); j++) {
        chain(filters[j], j & 1 ? 0x2601 : 0x2600);
        for (i = 0; i < (int)(sizeof steps / sizeof *steps); i++) {
            glClear(GL_COLOR_BUFFER_BIT);
            square(0.0f, steps[i] * 4.0f, 0.5f);
            pixel("mipmap", 32, 32);
        }
    }
    /* 割る数の変わる座標は、画素ごとに段が変わる */
    chain(0x2703, 0x2601);
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glTexCoord4f(0.0f, 0.0f, 0.0f, 1.0f);
    glVertex2f(-0.5f, -0.5f);
    glTexCoord4f(2.0f, 0.0f, 0.0f, 4.0f);
    glVertex2f(0.5f, -0.5f);
    glTexCoord4f(2.0f, 8.0f, 0.0f, 4.0f);
    glVertex2f(0.5f, 0.5f);
    glTexCoord4f(0.0f, 2.0f, 0.0f, 1.0f);
    glVertex2f(-0.5f, 0.5f);
    glEnd();
    for (i = 16; i < 48; i += 5) {
        for (j = 16; j < 48; j += 7) {
            pixel("projected", i, j);
        }
    }
}

/* 画素の中心を辺が通る四角を、二つの三角形に分けて塗る。どちらの三角形が画素を持つかを色で読む。 */
static void split(int rising) {
    static const float low = -0.484375f, high = -0.234375f; /* 16.5 と 24.5 の画素の位置 */
    static const int at[] = {15, 16, 17, 20, 23, 24, 25};
    int i;
    int j;
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(4);
    glColor3f(1.0f, 0.0f, 0.0f);
    glVertex2f(low, low);
    glVertex2f(high, low);
    glVertex2f(rising ? high : low, high);
    glColor3f(0.0f, 1.0f, 0.0f);
    glVertex2f(high, rising ? low : high);
    glVertex2f(high, high);
    glVertex2f(low, high);
    glEnd();
    for (i = 0; i < 7; i++) {
        for (j = 0; j < 7; j++) {
            pixel("edge", at[i], at[j]);
        }
    }
}

IMPORT void *WINAPI wglGetProcAddress(const char *name);

/* 画面の上下を返さないフレームバッファーでも同じ辺を読む。 */
static void edges(void) {
    void(WINAPI * generate)(int count, DWORD *names) = (void(WINAPI *)(int, DWORD *))wglGetProcAddress("glGenFramebuffers");
    void(WINAPI * bind)(DWORD target, DWORD name) = (void(WINAPI *)(DWORD, DWORD))wglGetProcAddress("glBindFramebuffer");
    void(WINAPI * attach)(DWORD target, DWORD point, DWORD kind, DWORD name, int level) =
        (void(WINAPI *)(DWORD, DWORD, DWORD, DWORD, int))wglGetProcAddress("glFramebufferTexture2D");
    DWORD frame = 0, texture = 0;
    split(1);
    split(0);
    generate(1, &frame);
    bind(0x8D40, frame);
    glGenTextures(1, &texture);
    glBindTexture(0x0DE1, texture);
    glTexImage2D(0x0DE1, 0, 0x1908, 64, 64, 0, 0x1908, 0x1401, NULL);
    attach(0x8D40, 0x8CE0, 0x0DE1, texture, 0);
    split(1);
    split(0);
    bind(0x8D40, 0);
}

static void cleared(void) {
    static const float values[] = {0.1f, 0.3f, 0.5f, 0.7f, 0.9f, 0.002f};
    int i;
    for (i = 0; i < (int)(sizeof values / sizeof *values); i += 3) {
        glClearColor(values[i], values[i + 1], values[i + 2], 1.0f);
        glClear(GL_COLOR_BUFFER_BIT);
        pixel("clear", 32, 32);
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
    flat();
    gradient();
    linear();
    modulated();
    mipmapped();
    glDisable(0x0DE1);
    cleared();
    edges();
    line("error", glGetError());
    wglMakeCurrent(NULL, NULL);
    put("gl2round: exit\r\n");
    ExitProcess(42);
}
