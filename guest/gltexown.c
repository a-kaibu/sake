/*
 * テクスチャの持ち主 (opengl32 の「GDI Generic」): wglShareLists で分け合う文脈どうしの、名前と物と、消した後。
 *
 * - alone.*: 分け合わない文脈。
 * - both.*: 一方の作った名前・値・画像を、もう一方で読む。
 * - gone.*: 一方が使っているテクスチャを、もう一方が消す。同じ名前の作り直し、もう一方の描く色。
 * - late.*: テクスチャのある文脈どうしを、後から分け合わせる。
 * - left.*: 作った文脈を消した後。
 * - copied.*: wglCopyContext の写すテクスチャの組。
 */
#include "glbits.h"
#include "wgl.h"

#define TWO 0xDE1u

static HDC dc;

static HGLRC made(void) {
    HGLRC context = wglCreateContext(dc);
    line("context", context != NULL);
    return context;
}

static void use(HGLRC context) {
    if (!wglMakeCurrent(dc, context)) {
        line("current", GetLastError());
    }
}

/* 4 つの画素の一色のテクスチャの画像。 */
static void image(BYTE red, BYTE green) {
    BYTE texels[16];
    int i;
    for (i = 0; i < 16; i += 4) {
        ((volatile BYTE *)texels)[i] = red;
        ((volatile BYTE *)texels)[i + 1] = green;
        ((volatile BYTE *)texels)[i + 2] = 0x33;
        ((volatile BYTE *)texels)[i + 3] = 0xFF;
    }
    glTexParameteri(TWO, 0x2801, 0x2600);
    glTexParameteri(TWO, 0x2800, 0x2600);
    glTexImage2D(TWO, 0, 3, 2, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, texels);
}

/* 今の文脈から見えるもの: 結んだ名前、名前 1 から 3 の印、描き方と優先度、画像の幅、描いた色、誤り。 */
static void see(const char *name) {
    int values[3];
    float weight = -1.0f;
    DWORD pixel = 0;
    DWORD i;
    ((volatile int *)values)[0] = -1;
    ((volatile int *)values)[1] = -1;
    ((volatile int *)values)[2] = -1;
    glGetIntegerv(0x8069, &values[0]);
    glGetTexParameteriv(TWO, 0x2800, &values[1]);
    glGetTexLevelParameteriv(TWO, 0, 0x1000, &values[2]);
    glGetTexParameterfv(TWO, 0x8066, &weight);
    put(name);
    for (i = 0; i < 3; i++) {
        put(" ");
        put_hex((DWORD)((volatile int *)values)[i]);
    }
    put(" ");
    put_hex(*(volatile DWORD *)&weight);
    for (i = 1; i < 4; i++) {
        put(glIsTexture(i) ? " +" : " -");
    }
    glEnable(TWO);
    glTexEnvi(0x2300, 0x2200, 0x1E01);
    glColor4f(1.0f, 1.0f, 1.0f, 1.0f);
    glRectf(-1.0f, -1.0f, 1.0f, 1.0f);
    glReadPixels(1, 1, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, &pixel);
    put(" ");
    put_hex(*(volatile DWORD *)&pixel);
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

static void bind(DWORD name) {
    glBindTexture(TWO, name);
}

static void drop(DWORD name) {
    glDeleteTextures(1, &name);
}

static void names(const char *name) {
    DWORD given[2];
    glGenTextures(2, given);
    line(name, ((volatile DWORD *)given)[0]);
    line(name, ((volatile DWORD *)given)[1]);
    glDeleteTextures(2, given);
}

void entry(void) {
    HBITMAP bitmap;
    BYTE *pixels;
    HGLRC a;
    HGLRC b;
    HGLRC c;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, 4, 4, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8));
    a = made();
    b = made();
    c = made();
    use(a);
    bind(1);
    image(0x10, 0x20);
    see("alone.a");
    use(c);
    see("alone.c");
    line("both.share", (DWORD)wglShareLists(a, b));
    use(b);
    see("both.start");
    names("both.names");
    bind(1);
    see("both.bound");
    image(0x40, 0x50);
    use(a);
    see("both.changed");
    bind(2);
    image(0x60, 0x70);
    use(b);
    see("both.unbound");
    bind(2);
    see("both.second");
    /* b が、a の結んでいる 2 を消す。 */
    drop(2);
    see("gone.here");
    use(a);
    see("gone.there");
    glTexParameteri(TWO, 0x2800, 0x2601);
    image(0x70, 0x80);
    see("gone.written");
    names("gone.names");
    use(b);
    bind(2);
    see("gone.again");
    image(0x90, 0xA0);
    see("gone.new");
    use(a);
    see("gone.old");
    bind(2);
    see("gone.rebound");
    /* a の積んだ状態の指す名前を、b が消して作り直す。 */
    glPushAttrib(0x40000);
    bind(1);
    use(b);
    drop(2);
    bind(2);
    image(0xB0, 0xC0);
    use(a);
    glPopAttrib();
    see("gone.popped");
    /* a が自分の結んでいるものを消したとき、b。 */
    use(b);
    bind(1);
    use(a);
    bind(1);
    drop(1);
    see("gone.own");
    use(b);
    see("gone.other");
    bind(0);
    see("gone.default");
    image(0x11, 0x22);
    use(a);
    bind(0);
    see("both.default");
    use(c);
    bind(3);
    image(0x44, 0x55);
    line("late.share", (DWORD)wglShareLists(a, c));
    line("late.turned", (DWORD)wglShareLists(c, a));
    see("late.c");
    use(a);
    see("late.a");
    bind(3);
    see("late.bound");
    line("left.none", (DWORD)wglMakeCurrent(NULL, NULL));
    use(b);
    bind(2);
    wglMakeCurrent(NULL, NULL);
    line("left.delete", (DWORD)wglDeleteContext(a));
    use(b);
    see("left.b");
    wglMakeCurrent(NULL, NULL);
    a = made();
    line("copied", (DWORD)wglCopyContext(b, a, 0x40000));
    use(a);
    see("copied.apart");
    glTexParameteri(TWO, 0x2800, 0x2601);
    use(b);
    see("copied.source");
    wglMakeCurrent(NULL, NULL);
    a = made();
    line("copied.share", (DWORD)wglShareLists(b, a));
    line("copied", (DWORD)wglCopyContext(b, a, 0x40000));
    use(a);
    see("copied.together");
    wglMakeCurrent(NULL, NULL);
    put("gltexown: exit\r\n");
    ExitProcess(42);
}
