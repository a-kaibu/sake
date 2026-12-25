/*
 * glGetTexImage と画素の変え方 (opengl32 の「GDI Generic」): 変え方を決めた時と、確かめる命令の時と、読む時の順。
 *
 * - plain.*: 変え方を決めて入れ、そのまま読む。
 * - late.*: 入れてから変え方を決め、すぐに読む。
 * - begun.*: 入れてから変え方を決め、glBegin と glEnd を挟んで読む。
 * - left.*: begun のあと、変え方を元に戻して読む。
 * - failed.*: 断られる glTexImage1D を挟み、変え方を元に戻して読む。
 * - scaled.*・mapped.*: 倍率と足す値だけ、表だけの begun。
 */
#include "glbits.h"
#include "wgl.h"

#define ONE 0xDE0u

static const DWORD INNER[] = {4, 3, 0x805B, 0x8054, 0x8049, 0x1909, 0x1906, 0x190A, 1, 2};
static const DWORD FORMATS[] = {GL_RGBA, 0x1907, 0x1903, 0x1906, 0x1909, 0x190A, 0x80E1};
#define COUNT(list) (sizeof(list) / sizeof(list)[0])

static void scale(BOOL is_on) {
    glPixelTransferf(0xD14, is_on ? 0.75f : 1.0f);
    glPixelTransferf(0xD15, is_on ? 0.125f : 0.0f);
    glPixelTransferf(0xD18, is_on ? 1.5f : 1.0f);
    glPixelTransferf(0xD1B, is_on ? 0.0625f : 0.0f);
    glPixelTransferf(0xD1D, is_on ? -0.25f : 0.0f);
}

static void map(BOOL is_on) {
    glPixelTransferi(0xD10, is_on);
}

static void maps(void) {
    static const float reds[] = {0.9f, 0.1f, 0.5f, 0.3f};
    static const float greens[] = {0.2f, 0.6f, 0.8f};
    static const float blues[] = {0.4f, 0.7f};
    static const float alphas[] = {0.15f, 0.35f, 0.65f, 0.85f};
    glPixelMapfv(0xC76, 4, reds);
    glPixelMapfv(0xC77, 3, greens);
    glPixelMapfv(0xC78, 2, blues);
    glPixelMapfv(0xC79, 4, alphas);
}

static void store(DWORD inner, DWORD type) {
    static const float texels[] = {0.1f, 0.9f, -0.5f, 1.5f, 0.3f, 0.7f, 0.2f, 0.6f};
    glTexImage1D(ONE, 0, (int)inner, 2, 0, GL_RGBA, type, texels);
}

/* 今のテクスチャを形式 `format` の単精度で読む。 */
static void show(const char *name, DWORD inner, DWORD format) {
    static DWORD texels[8];
    int bytes;
    int i;
    for (i = 0; i < 8; i++) {
        ((volatile DWORD *)texels)[i] = 0x5A5A5A5Au;
    }
    glGetTexImage(ONE, 0, format, GL_FLOAT, texels);
    glGetTexLevelParameteriv(ONE, 0, 0x1003, &bytes);
    put(name);
    put(" ");
    put_hex(inner);
    put(" ");
    put_hex(format);
    put(" ");
    put_hex((DWORD)*(volatile int *)&bytes);
    for (i = 0; i < 8; i++) {
        put(" ");
        put_hex(((volatile DWORD *)texels)[i]);
    }
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

static void reads(DWORD inner, DWORD format) {
    scale(TRUE);
    map(TRUE);
    store(inner, GL_FLOAT);
    show("plain", inner, format);
    scale(FALSE);
    map(FALSE);
    store(inner, GL_FLOAT);
    show("none", inner, format);
    scale(TRUE);
    map(TRUE);
    show("late", inner, format);
    show("late.again", inner, format);
    glBegin(0);
    glEnd();
    show("begun", inner, format);
    scale(FALSE);
    map(FALSE);
    show("left", inner, format);
    show("left.again", inner, format);
    glBegin(0);
    glEnd();
    show("settled", inner, format);
    scale(TRUE);
    glBegin(0);
    glEnd();
    show("scaled", inner, format);
    scale(FALSE);
    map(TRUE);
    glBegin(0);
    glEnd();
    show("mapped", inner, format);
    scale(TRUE);
    store(0x805B, 0x1A00);
    line("failed", glGetError());
    scale(FALSE);
    map(FALSE);
    show("failed", inner, format);
    store(4, 0x1A00);
    line("refused", glGetError());
    show("refused", inner, format);
}

void entry(void) {
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc;
    DWORD i;
    DWORD f;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, 4, 4, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    maps();
    for (i = 0; i < COUNT(INNER); i++) {
        for (f = 0; f < COUNT(FORMATS); f++) {
            reads(INNER[i], FORMATS[f]);
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gltexread: exit\r\n");
    ExitProcess(42);
}
