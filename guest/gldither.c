/*
 * GL の色の番号の形式の面に、端数のある番号で消した画素と、番号の画像を描いた画素を書き出す。
 *
 * - clear.off・clear.on: ディザを切って・掛けて消した、下から 4 行の 4 画素。
 * - mask.off・mask.on: 番号の書き込みの旗を 6 にして、番号 9 の面に番号 5.5 で消す。
 * - draw.off・draw.on: 番号の画像を描く。
 */
#include "glbits.h"

#define WIDTH 4
#define HEIGHT 4

static void wipe(const char *name, float value, const BYTE *pixels, int pitch) {
    glClearIndex(value);
    glClear(GL_COLOR_BUFFER_BIT);
    glFinish();
    dump(name, pixels, pitch, HEIGHT);
}

static void run(const char *name, int bits, BOOL is_565, int index) {
    static const float values[] = {0.0f, 0.25f, 0.5f, 1.0f, 2.25f, 2.75f, 3.0f, 9.0f, 17.0f, 4.5f, 7.25f, 8.5f, 9.5f, 17.5f, 18.5f, 19.5f, 20.5f, 254.5f, 255.0f, 255.75f, 256.0f, -0.25f, -1.0f};
    static const BYTE image[WIDTH * HEIGHT] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 15, 16, 17, 254, 255};
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc = gl_surface(bits, is_565, WIDTH, HEIGHT, &bitmap, &pixels);
    int pitch = ((WIDTH * bits + 31) / 32) * 4;
    PIXELFORMATDESCRIPTOR format;
    int dithered;
    int i;
    put(name);
    DescribePixelFormat(dc, index, sizeof format, &format);
    line("", (DWORD)SetPixelFormat(dc, index, &format));
    line("made", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    for (dithered = 0; dithered < 2; dithered++) {
        if (dithered) {
            glEnable(GL_DITHER);
        } else {
            glDisable(GL_DITHER);
        }
        for (i = 0; i < (int)(sizeof values / sizeof values[0]); i++) {
            wipe(dithered ? "clear.on" : "clear.off", values[i], pixels, pitch);
        }
        glDisable(GL_DITHER);
        glClearIndex(9.0f);
        glClear(GL_COLOR_BUFFER_BIT);
        if (dithered) {
            glEnable(GL_DITHER);
        }
        glIndexMask(6);
        wipe(dithered ? "mask.on" : "mask.off", 5.5f, pixels, pitch);
        glIndexMask(0xFFFFFFFFu);
        glDrawPixels(WIDTH, HEIGHT, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, image);
        glFinish();
        dump(dithered ? "draw.on" : "draw.off", pixels, pitch, HEIGHT);
    }
    line("error", glGetError());
    wglMakeCurrent(NULL, NULL);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    run("dib32", 32, FALSE, 9);
    run("dib24", 24, FALSE, 17);
    run("dib16", 16, FALSE, 23);
    run("dib565", 16, TRUE, 23);
    run("dib8", 8, FALSE, 29);
    run("dib4", 4, FALSE, 35);
    ExitProcess(42);
}
