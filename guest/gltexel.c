/*
 * テクスチャの画像の画素 (opengl32 の「GDI Generic」) のうち、kikizake の照合に無いところ。
 *
 * - store.*: 画像の形式と要素の型の全ての組を、画素の変え方 (倍率・足す値・表) を通して入れ、glGetTexImage で読む。
 * - index.*: 色の番号の画像。番号のずらし方と、中身のある表。
 * - pack.*: glGetTexImage の形式と要素の型の全ての組と、メモリの並び。
 * - part.*・copy.*: 一部の書き換えと、面から写す関数。
 * - numbered.*: 色の番号の形式の面の文脈で、同じこと。
 */
#include "glbits.h"

#define ONE 0xDE0u
#define TWO 0xDE1u
#define SIZE 1024

static BYTE source[SIZE];

static void reals(const char *name, DWORD target, int level, int count) {
    static DWORD texels[256];
    int i;
    for (i = 0; i < 256; i++) {
        ((volatile DWORD *)texels)[i] = 0x5A5A5A5Au;
    }
    glGetTexImage(target, level, GL_RGBA, GL_FLOAT, texels);
    put(name);
    for (i = 0; i < count * 4; i++) {
        put(" ");
        put_hex(((volatile DWORD *)texels)[i]);
    }
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

static void word(DWORD value) {
    put_hex(value);
    put(" ");
}

static const DWORD FORMATS[] = {0x1901, 0x1902, 0x1903, 0x1904, 0x1905, 0x1906, 0x1907, 0x1908, 0x1909, 0x190A, 0x80E0, 0x80E1};
#define FORMAT_COUNT (sizeof FORMATS / sizeof FORMATS[0])
static const DWORD TYPES[] = {0x1400, 0x1401, 0x1402, 0x1403, 0x1404, 0x1405, 0x1406, 0x1A00, 0x8033};
#define TYPE_COUNT (sizeof TYPES / sizeof TYPES[0])

/* 単精度の要素だけは、小さな数を並べる (乱数のビットは数でない値になる)。 */
static const void *elements(DWORD type) {
    static const float singles[] = {0.1f, 0.9f, -0.5f, 1.5f, 0.3f, 0.7f, 0.0f, 1.0f, 0.55f, 0.45f, 0.2f, 0.8f, 0.01f, 0.99f, 0.6f, 0.4f, 0.12f, 0.34f, 0.56f, 0.78f};
    return type == GL_FLOAT ? (const void *)singles : (const void *)source;
}

static void changes(BOOL is_on) {
    static const float reds[] = {0.9f, 0.1f, 0.5f, 0.3f};
    static const float ramp[] = {0.0f, 1.0f};
    glPixelTransferf(0xD14, is_on ? 0.75f : 1.0f);
    glPixelTransferf(0xD15, is_on ? 0.125f : 0.0f);
    glPixelTransferf(0xD18, is_on ? 1.5f : 1.0f);
    glPixelTransferf(0xD1D, is_on ? -0.25f : 0.0f);
    glPixelTransferi(0xD10, is_on);
    glPixelMapfv(0xC76, 4, reds);
    glPixelMapfv(0xC77, 2, ramp);
    glPixelMapfv(0xC78, 2, ramp);
    glPixelMapfv(0xC79, 2, ramp);
}

static void stores(void) {
    static const int inner[] = {4, 0x805B, 0x8045};
    DWORD f;
    DWORD t;
    DWORD i;
    glPixelStorei(0xCF5, 1);
    for (f = 0; f < FORMAT_COUNT; f++) {
        for (t = 0; t < TYPE_COUNT; t++) {
            for (i = 0; i < 3; i++) {
                changes(i == 1);
                glTexImage1D(ONE, 0, inner[i], 2, 0, FORMATS[f], TYPES[t], elements(TYPES[t]));
                word(FORMATS[f]);
                word(TYPES[t]);
                word((DWORD)inner[i]);
                word(glGetError());
                changes(FALSE);
                reals("store", ONE, 0, 2);
            }
        }
    }
}

/* 番号の画像。番号の面 (`is_numbered`) では、番号をずらすものだけ (ずらさないと、Windows は並びの崩れた色を入れる)。 */
static void indexes(BOOL is_numbered) {
    static const float red[] = {0.1f, 0.2f, 0.3f, 0.4f, 0.5f, 0.6f, 0.7f, 0.8f};
    static const float green[] = {1.0f, 0.0f, 0.25f, 0.75f};
    static const float blue[] = {0.0f, 0.5f};
    static const float alpha[] = {0.2f, 0.4f, 0.6f, 0.8f};
    static const float numbers[] = {1.0f, 2.6f, -1.0f, 7.0f};
    DWORD t;
    int shift;
    glPixelMapfv(0xC72, 8, red);
    glPixelMapfv(0xC73, 4, green);
    glPixelMapfv(0xC74, 2, blue);
    glPixelMapfv(0xC75, 4, alpha);
    for (t = 0; t < TYPE_COUNT; t++) {
        for (shift = -1; shift <= 1; shift++) {
            if (is_numbered && shift == 0) {
                continue;
            }
            glPixelTransferi(0xD12, shift);
            glPixelTransferi(0xD13, shift * 3);
            glTexImage2D(TWO, 0, 4, 4, 1, 0, GL_COLOR_INDEX, TYPES[t], TYPES[t] == GL_FLOAT ? (const void *)numbers : (const void *)source);
            word(TYPES[t]);
            word((DWORD)shift);
            word(glGetError());
            glPixelTransferi(0xD12, 0);
            glPixelTransferi(0xD13, 0);
            reals("index", TWO, 0, 4);
        }
    }
    if (is_numbered) {
        return;
    }
    glPixelStorei(0xCF1, 1);
    glPixelStorei(0xCF4, 3);
    glTexImage2D(TWO, 0, 4, 4, 2, 0, GL_COLOR_INDEX, 0x1A00, source);
    reals("index.bits", TWO, 0, 8);
    glPixelStorei(0xCF1, 0);
    glPixelStorei(0xCF4, 0);
    glTexSubImage2D(TWO, 0, 0, 0, 1, 1, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, source);
    line("index.part", glGetError());
}

static void packs(void) {
    static BYTE out_bytes[160];
    static const int inner[] = {0x805B, 3, 0x1909, 0x8049, 0x1906, 0x190A};
    static const DWORD stored[][2] = {{0xD00, 1}, {0xD02, 5}, {0xD03, 1}, {0xD04, 2}, {0xD05, 8}};
    DWORD f;
    DWORD t;
    DWORD i;
    glPixelStorei(0xD05, 1);
    for (i = 0; i < 6; i++) {
        glTexImage1D(ONE, 0, inner[i], 2, 0, GL_RGBA, GL_FLOAT, elements(GL_FLOAT));
        for (f = 0; f <= FORMAT_COUNT; f++) {
            for (t = 0; t < TYPE_COUNT; t++) {
                DWORD format = f == FORMAT_COUNT ? GL_COLOR_INDEX : FORMATS[f];
                if (i != 0 && TYPES[t] != GL_UNSIGNED_BYTE && TYPES[t] != GL_FLOAT) {
                    continue;
                }
                wash(out_bytes, 34);
                glGetTexImage(ONE, 0, format, TYPES[t], out_bytes);
                word((DWORD)inner[i]);
                word(format);
                word(TYPES[t]);
                word(glGetError());
                dump("pack", out_bytes, 34, 1);
            }
        }
    }
    glTexImage2D(TWO, 0, 0x805B, 2, 2, 0, GL_RGBA, GL_FLOAT, elements(GL_FLOAT));
    for (i = 0; i < 5; i++) {
        glPixelStorei(stored[i][0], (int)stored[i][1]);
        wash(out_bytes, sizeof out_bytes);
        glGetTexImage(TWO, 0, 0x1907, 0x1403, out_bytes);
        line("pack.store", glGetError());
        dump("pack.store", out_bytes, 40, 4);
    }
    for (i = 0; i < 4; i++) {
        glPixelStorei(stored[i][0], 0);
    }
    changes(TRUE);
    wash(out_bytes, 34);
    glGetTexImage(ONE, 0, GL_RGBA, GL_FLOAT, out_bytes);
    dump("pack.changed", out_bytes, 34, 1);
    glGetTexImage(TWO, 0, 0x1909, GL_FLOAT, out_bytes);
    dump("pack.changed", out_bytes, 34, 1);
    changes(FALSE);
    glPixelStorei(0xD05, 4);
}

/* 色が所ごとに違う面。 */
static void paint(void) {
    int x;
    int y;
    glEnable(GL_SCISSOR_TEST);
    for (y = 0; y < 4; y++) {
        for (x = 0; x < 8; x++) {
            glScissor(x, y, 1, 1);
            glClearColor((float)x / 7.0f, (float)y / 3.0f, (float)(x + y) / 10.0f, (float)(x * y) / 21.0f);
            glClearIndex((float)(x + 8 * y));
            glClear(GL_COLOR_BUFFER_BIT);
        }
    }
    glDisable(GL_SCISSOR_TEST);
}

static void parts(void) {
    static const int outside[][4] = {{-1, 0, 1, 1}, {-2, 0, 1, 1}, {0, 0, 5, 1}, {0, 0, 1, 3}, {0, 0, 0, 0}, {4, 2, 0, 0}, {5, 0, 0, 0}, {0, 0, -1, 1}, {3, 1, 2, 1}};
    DWORD i;
    glPixelStorei(0xCF5, 1);
    glTexImage2D(TWO, 0, 4, 4, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, source);
    reals("part.whole", TWO, 0, 8);
    glTexSubImage2D(TWO, 0, 1, 1, 2, 1, 0x1907, GL_UNSIGNED_BYTE, source);
    line("part", glGetError());
    reals("part", TWO, 0, 8);
    for (i = 0; i < sizeof outside / sizeof outside[0]; i++) {
        glTexSubImage2D(TWO, 0, outside[i][0], outside[i][1], outside[i][2], outside[i][3], GL_RGBA, GL_UNSIGNED_BYTE, source);
        line("part.outside", glGetError());
        glCopyTexSubImage2D(TWO, 0, outside[i][0], outside[i][1], 0, 0, outside[i][2], outside[i][3]);
        line("part.outside.copy", glGetError());
    }
    reals("part.outside", TWO, 0, 8);
    glTexImage1D(ONE, 0, 0x8045, 6, 1, GL_RGBA, GL_UNSIGNED_BYTE, source);
    glTexSubImage1D(ONE, 0, -1, 2, GL_RGBA, GL_UNSIGNED_BYTE, source + 64);
    line("part.border", glGetError());
    reals("part.border", ONE, 0, 6);
    glGetTexImage(ONE, 1, GL_RGBA, GL_FLOAT, source);
    line("part.empty", glGetError());
}

static void copies(void) {
    static const DWORD inner[] = {4, 3, 1, 0x805B, 0x8045, 0x803C, 0x8049, 0x80E5, 0x1900, 0};
    DWORD i;
    paint();
    glFinish();
    for (i = 0; i < sizeof inner / sizeof inner[0]; i++) {
        changes((i & 1) != 0);
        glCopyTexImage1D(ONE, 0, inner[i], 1, 2, 4, 0);
        word(glGetError());
        glCopyTexImage2D(TWO, 0, inner[i], 2, 1, 2, 2, 0);
        word(glGetError());
        glCopyTexSubImage1D(ONE, 0, 2, 5, 1, 2);
        word(glGetError());
        glCopyTexSubImage2D(TWO, 0, 1, 0, 6, 3, 1, 1);
        word(glGetError());
        changes(FALSE);
        word(inner[i]);
        reals("copy", ONE, 0, 4);
        reals("copy", TWO, 0, 4);
    }
    /* 中の形式だけの誤りと、他の引数の誤りとの順。 */
    for (i = 0; i < 4; i++) {
        static const int forms[] = {0x1908, 4, 0x1234, 0x80E5};
        glCopyTexImage1D(ONE, 0, (DWORD)forms[i], 0, 0, 3, 0);
        line("copy.odd", glGetError());
        glCopyTexImage2D(0x8064, 0, (DWORD)forms[i], 0, 0, 2, 2, 0);
        line("copy.proxy", glGetError());
        glCopyTexImage2D(TWO, 0, (DWORD)forms[i], 0, 0, 2, 2, 2);
        line("copy.border", glGetError());
        glCopyTexImage2D(TWO, 11, (DWORD)forms[i], 0, 0, 2, 2, 0);
        line("copy.level", glGetError());
        glCopyTexImage2D(TWO, 0, (DWORD)forms[i], 0, 0, 2048, 2, 0);
        line("copy.large", glGetError());
    }
}

static HDC start(int bits, int format) {
    PIXELFORMATDESCRIPTOR want;
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc = gl_surface(bits, FALSE, 8, 4, &bitmap, &pixels);
    DescribePixelFormat(dc, format, sizeof want, &want);
    line("format", (DWORD)SetPixelFormat(dc, format, &want));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glDisable(GL_DITHER);
    return dc;
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wash(source, SIZE);
    start(32, 5);
    stores();
    indexes(FALSE);
    packs();
    parts();
    copies();
    wash(source, SIZE);
    start(8, 29);
    indexes(TRUE);
    parts();
    wglMakeCurrent(NULL, NULL);
    put("gltexel: exit\r\n");
    ExitProcess(42);
}
