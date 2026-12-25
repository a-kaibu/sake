/*
 * 段の値を読む関数と、画像の有るテクスチャの印と、画像の関数を呼べない時 (opengl32 の「GDI Generic」)。
 *
 * - none: 文脈の無いとき。
 * - level.*: glGetTexLevelParameter の全ての名前。
 * - resident.*: glAreTexturesResident の、画像を渡す前と後。
 * - inside: glBegin と glEnd の間の全ての関数。
 */
#include "glbits.h"

#define BLANK 0x5A5A5A5Au
#define ONE 0xDE0u
#define TWO 0xDE1u

static void words(const void *values, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        put(" ");
        put_hex(((const volatile DWORD *)values)[i]);
    }
}

static void blank(void *values, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        ((volatile DWORD *)values)[i] = BLANK;
    }
}

/* 書かれた語まで。 */
static void written(const DWORD *values, DWORD n) {
    while (n > 0 && ((const volatile DWORD *)values)[n - 1] == BLANK) {
        n--;
    }
    words(values, n);
}

static void level(const char *name, DWORD target, int which) {
    static const DWORD names[] = {0x1000, 0x1001, 0x1002, 0x1003, 0x1004, 0x1005, 0x805B, 0x805C, 0x805D, 0x805E, 0x805F, 0x8060, 0x8061, 0x8062};
    DWORD out[2];
    DWORD i;
    put(name);
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        blank(out, 2);
        glGetTexLevelParameteriv(target, which, names[i], (int *)out);
        written(out, 2);
        blank(out, 2);
        glGetTexLevelParameterfv(target, which, names[i], (float *)out);
        put(" f");
        written(out, 2);
        put(" ");
        put_hex(glGetError());
    }
    put("\r\n");
}

static void levels(void) {
    static BYTE bytes[4 * 64];
    wash(bytes, sizeof bytes);
    level("level.empty.1d", ONE, 0);
    level("level.empty.2d", TWO, 10);
    level("level.empty.proxy", 0x8063, 0);
    level("level.low", TWO, -1);
    level("level.high", TWO, 11);
    level("level.target", 0, 0);
    glTexImage1D(ONE, 1, 3, 6, 1, GL_RGBA, GL_UNSIGNED_BYTE, bytes);
    line("level.1d", glGetError());
    level("level.1d", ONE, 1);
    glTexImage2D(TWO, 2, 0x8052, 4, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, bytes);
    line("level.2d", glGetError());
    level("level.2d", TWO, 2);
    glTexImage2D(0x8064, 0, 0x8045, 1024, 1024, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
    line("level.proxy", glGetError());
    level("level.proxy", 0x8064, 0);
    glTexImage2D(0x8064, 0, 0x8045, 2048, 1024, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
    line("level.proxy.large", glGetError());
    level("level.proxy.large", 0x8064, 0);
}

static void resident(const char *name, int count, const DWORD *names) {
    BYTE flags[8];
    DWORD i;
    for (i = 0; i < 8; i++) {
        ((volatile BYTE *)flags)[i] = 0x5A;
    }
    put(name);
    put(" ");
    put_hex(glAreTexturesResident(count, names, flags));
    dump("", flags, 8, 1);
    line(name, glGetError());
}

/* 二つの種類の名前に、一つずつ画像を渡す。 */
static void residents(void) {
    static const DWORD known[] = {5, 9};
    static BYTE bytes[4 * 16];
    glBindTexture(TWO, 5);
    glBindTexture(ONE, 9);
    resident("resident.none", 2, known);
    glTexImage1D(ONE, 0, 4, 4, 0, GL_RGBA, GL_UNSIGNED_BYTE, bytes);
    resident("resident.one", 2, known);
    glTexImage2D(TWO, 0, 4, 4, 4, 0, GL_RGBA, GL_UNSIGNED_BYTE, bytes);
    resident("resident.both", 2, known);
    glBindTexture(TWO, 0);
    glBindTexture(ONE, 0);
}

/* 画像の関数を一度ずつ。文脈が無いときと、glBegin と glEnd の間のとき。 */
static void every(const char *name) {
    static DWORD out[8];
    static const DWORD some[] = {1, 2};
#define INSIDE(call) if (is_inside) { glBegin(0); } call; if (is_inside) { glEnd(); } line(name, glGetError())
    BOOL is_inside = name[0] == 'i';
    blank(out, 8);
    INSIDE(glGetTexLevelParameterfv(TWO, 0, 0x1003, (float *)&out[0]));
    INSIDE(glGetTexLevelParameteriv(TWO, 0, 0x1003, (int *)&out[0]));
    INSIDE(glGetTexImage(TWO, 0, GL_RGBA, GL_UNSIGNED_BYTE, &out[1]));
    INSIDE(glTexImage1D(ONE, 0, 3, 1, 0, GL_RGBA, GL_UNSIGNED_BYTE, some));
    INSIDE(glTexImage2D(TWO, 0, 3, 1, 1, 0, GL_RGBA, GL_UNSIGNED_BYTE, some));
    INSIDE(glTexSubImage1D(ONE, 0, 0, 1, GL_RGBA, GL_UNSIGNED_BYTE, some));
    INSIDE(glTexSubImage2D(TWO, 0, 0, 0, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, some));
    INSIDE(glCopyTexImage1D(ONE, 0, GL_RGBA, 0, 0, 1, 0));
    INSIDE(glCopyTexImage2D(TWO, 0, GL_RGBA, 0, 0, 1, 1, 0));
    INSIDE(glCopyTexSubImage1D(ONE, 0, 0, 0, 0, 1));
    INSIDE(glCopyTexSubImage2D(TWO, 0, 0, 0, 0, 0, 1, 1));
    put(name);
    words(out, 8);
    put("\r\n");
}

void entry(void) {
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    every("none");
    dc = gl_surface(32, FALSE, 8, 4, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    levels();
    residents();
    every("inside");
    wglMakeCurrent(NULL, NULL);
    put("gltexlev: exit\r\n");
    ExitProcess(42);
}
