/*
 * 2 の累乗でない大きさのテクスチャ。受け付ける大きさ、読み戻し、引き方と端の外、段の揃いと mipmap の作り方を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

static void(WINAPI *generate)(DWORD target);

static BYTE texels[16 * 16 * 4];
static DWORD back[16 * 16];

/* 番号ごとに違う色の画像。 */
static void paint(int width, int height, int bytes, int seed) {
    int i;
    for (i = 0; i < width * height * bytes; i++) {
        texels[i] = (BYTE)(seed + i * 37 + (i / bytes) * 11);
    }
}

static void level_is(const char *name, DWORD target, int level) {
    int width = -1, height = -1;
    glGetTexLevelParameteriv(target, level, 0x1000, &width);
    glGetTexLevelParameteriv(target, level, 0x1001, &height);
    line(name, (DWORD)width);
    value("height", (DWORD)height);
}

static void readback(const char *name, int level, int count) {
    int i;
    for (i = 0; i < count; i++) {
        back[i] = 0x55555555u;
    }
    glGetTexImage(0x0DE1, level, 0x1908, 0x1401, back);
    for (i = 0; i < count; i++) {
        value(name, back[i]);
    }
}

static void image(int level, DWORD internal, int width, int height, int border, DWORD format, const void *data) {
    glTexImage2D(0x0DE1, level, internal, width, height, border, format, 0x1401, data);
}

static void sized(const char *name, int width, int height, int border) {
    paint(width, height, 4, 3);
    image(0, 4, width, height, border, 0x1908, texels);
    line(name, glGetError());
    level_is("width", 0x0DE1, 0);
}

static void sizes(void) {
    sized("three by five", 3, 5, 0);
    sized("six by four", 6, 4, 0);
    sized("bordered five", 7, 6, 1);
    sized("bordered six", 8, 4, 1);
    image(0, 4, 3, 5, 0, 0x1908, NULL);
    glTexImage2D(0x8064, 0, 4, 100, 75, 0, 0x1908, 0x1401, NULL);
    line("proxy", glGetError());
    level_is("width", 0x8064, 0);
    glTexImage1D(0x0DE0, 0, 4, 3, 0, 0x1908, 0x1401, texels);
    line("line of three", glGetError());
    level_is("width", 0x0DE0, 0);
    paint(3, 3, 4, 9);
    image(0, 4, 4, 4, 0, 0x1908, texels);
    glTexSubImage2D(0x0DE1, 0, 1, 1, 3, 3, 0x1908, 0x1401, texels);
    line("odd part", glGetError());
    glClearColor(0.2f, 0.4f, 0.6f, 0.8f);
    glClear(GL_COLOR_BUFFER_BIT);
    glCopyTexImage2D(0x0DE1, 0, 0x1908, 0, 0, 5, 3, 0);
    line("copied", glGetError());
    level_is("width", 0x0DE1, 0);
    glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
}

static void alphas(void) {
    paint(3, 1, 3, 5);
    image(0, 3, 3, 1, 0, 0x1907, texels);
    value("three from three", glGetError());
    readback("texel", 0, 3);
    paint(3, 1, 4, 5);
    image(0, 0x1907, 3, 1, 0, 0x1908, texels);
    value("three from four", glGetError());
    readback("texel", 0, 3);
    paint(2, 2, 3, 5);
    image(0, 0x8051, 2, 2, 0, 0x1907, texels);
    value("square three", glGetError());
    readback("texel", 0, 4);
    paint(3, 1, 1, 5);
    image(0, 1, 3, 1, 0, 0x1909, texels);
    value("luminance", glGetError());
    readback("texel", 0, 3);
}

/* 画面全体の四角。テクスチャの座標は幅の外まで。 */
static void quad(float low, float high, float size) {
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glTexCoord2f(low, low);
    glVertex2f(-1.0f, -1.0f);
    glTexCoord2f(high, low);
    glVertex2f(-1.0f + 2.0f * size, -1.0f);
    glTexCoord2f(high, high);
    glVertex2f(-1.0f + 2.0f * size, -1.0f + 2.0f * size);
    glTexCoord2f(low, high);
    glVertex2f(-1.0f, -1.0f + 2.0f * size);
    glEnd();
}

static void pixel(int x, int y) {
    static DWORD seen;
    glReadPixels(x, y, 1, 1, 0x1908, 0x1401, &seen);
    value("pixel", seen & 0x00FFFFFFu);
}

static void filtered(int shrink, int grow, int wrap) {
    glTexParameteri(0x0DE1, 0x2801, shrink);
    glTexParameteri(0x0DE1, 0x2800, grow);
    glTexParameteri(0x0DE1, 0x2802, wrap);
    glTexParameteri(0x0DE1, 0x2803, wrap);
}

static void drawn(int width, int height) {
    static const int WRAPS[2] = {0x2901, 0x2900};
    int wrap, at;
    paint(width, height, 4, 21);
    image(0, 4, width, height, 0, 0x1908, texels);
    line("drawn", (DWORD)width);
    value("by", (DWORD)height);
    /* 混ぜる見つけ方の間の値は実装ごとに丸めが違うので、画素を一つ選ぶ見つけ方だけを比べる。 */
    for (wrap = 0; wrap < 2; wrap++) {
        filtered(0x2600, 0x2600, WRAPS[wrap]);
        line("wrap", (DWORD)WRAPS[wrap]);
        put("\r\n");
        quad(-0.7f, 1.9f, 1.0f);
        for (at = 1; at < 64; at += 3) {
            pixel(at, 32);
        }
        for (at = 2; at < 64; at += 7) {
            pixel(20, at);
        }
    }
}

/* 縁のある画像。問い合わせる大きさと縁、読み戻し、部分の置き換え、端の外の色を確かめる。 */
static void bordered(void) {
    static const float EDGE[4] = {1.0f, 0.0f, 0.0f, 1.0f};
    int border = -1, at;
    paint(6, 4, 4, 33);
    image(0, 4, 6, 4, 1, 0x1908, texels);
    value("bordered", glGetError());
    level_is("width", 0x0DE1, 0);
    glGetTexLevelParameteriv(0x0DE1, 0, 0x1005, &border);
    value("border", (DWORD)border);
    readback("texel", 0, 24);
    paint(1, 1, 4, 200);
    glTexSubImage2D(0x0DE1, 0, -1, -1, 1, 1, 0x1908, 0x1401, texels);
    value("corner part", glGetError());
    glTexSubImage2D(0x0DE1, 0, 0, 0, 1, 1, 0x1908, 0x1401, texels);
    value("inner part", glGetError());
    readback("texel", 0, 24);
    glTexParameterfv(0x0DE1, 0x1004, EDGE);
    filtered(0x2600, 0x2600, 0x2900);
    quad(-0.7f, 1.9f, 1.0f);
    for (at = 1; at < 64; at += 3) {
        pixel(at, 32);
    }
    glTexImage1D(0x0DE0, 0, 4, 5, 1, 0x1908, 0x1401, texels);
    value("bordered line", glGetError());
    level_is("width", 0x0DE0, 0);
    glTexImage2D(0x8064, 0, 4, 10, 10, 1, 0x1908, 0x1401, NULL);
    value("bordered proxy", glGetError());
    level_is("width", 0x8064, 0);
}

/* 手で渡す段。二段目の大きさ `width`・`height` で揃いが決まる。 */
static void chained(const char *name, int width, int height) {
    
    int at;
    paint(5, 3, 4, 40);
    image(0, 4, 5, 3, 0, 0x1908, texels);
    paint(width, height, 4, 90);
    image(1, 4, width, height, 0, 0x1908, texels);
    paint(1, 1, 4, 160);
    image(2, 4, 1, 1, 0, 0x1908, texels);
    value(name, glGetError());
    filtered(0x2700, 0x2600, 0x2901);
    quad(0.0f, 1.0f, 0.0625f);
    for (at = 0; at < 4; at++) {
        pixel(at, at);
    }
    quad(0.0f, 2.0f, 0.0625f);
    for (at = 0; at < 4; at++) {
        pixel(at, at);
    }
}

static void made(int width, int height, int bytes) {
    DWORD format = bytes == 4 ? 0x1908 : 0x1907;
    int level = 0, wide = width, high = height;
    paint(width, height, bytes, 70);
    image(0, bytes, width, height, 0, format, texels);
    generate(0x0DE1);
    line("made", (DWORD)width);
    value("by", (DWORD)height);
    value("error", glGetError());
    while (wide > 1 || high > 1) {
        level++;
        wide = wide > 1 ? wide / 2 : 1;
        high = high > 1 ? high / 2 : 1;
        level_is("width", 0x0DE1, level);
        readback("texel", level, wide * high);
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
    generate = (void(WINAPI *)(DWORD))wglGetProcAddress("glGenerateMipmap");
    value("generate", generate != NULL);
    if (generate != NULL) {
        glViewport(0, 0, 64, 64);
        glPixelStorei(0x0CF5, 1);
        glPixelStorei(0x0D05, 1);
        sizes();
        alphas();
        glEnable(0x0DE1);
        drawn(3, 1);
        drawn(5, 3);
        drawn(6, 7);
        bordered();
        chained("halved down", 2, 1);
        chained("halved up", 3, 2);
        glTexParameteri(0x0DE1, 0x2801, 0x2600);
        made(5, 3, 4);
        made(7, 5, 4);
        made(11, 3, 3);
        made(1, 13, 4);
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2npot: exit\r\n");
    ExitProcess(42);
}
