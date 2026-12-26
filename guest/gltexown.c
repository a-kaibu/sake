/*
 * テクスチャの持ち主 (opengl32 の「GDI Generic」): wglShareLists で分け合う文脈どうしの、名前と物と、消した後。
 *
 * - alone.*: 分け合わない文脈。
 * - both.*: 一方の作った名前・値・画像を、もう一方で読む。
 * - gone.*: 一方が使っているテクスチャを、もう一方が消す。同じ名前の作り直し、もう一方の描く色。
 * - late.*: テクスチャのある文脈どうしを、後から分け合わせる。
 * - left.*: 作った文脈を消した後。
 * - copied.*: wglCopyContext の写すテクスチャの組。
 * - flush.*: 一方の変えた値が、どの呼び出しの後でもう一方から見えるか。
 * - share.*: 名前のある文脈、今の文脈、使った文脈を、分け合わせる相手にする。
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

/* 名前 `name` のテクスチャの、もう一方の文脈から見た描き方。 */
static void peek(HGLRC other, DWORD name, int step) {
    int value = -1;
    use(other);
    bind(name);
    glGetTexParameteriv(TWO, 0x2800, &value);
    bind(0);
    put("flush.");
    put_hex((DWORD)step);
    put(" ");
    put_hex(*(volatile DWORD *)&value);
    put("\r\n");
}

/* 値を変えた後の、一つの呼び出し。 */
static void flush_step(int step) {
    static BYTE texels[64];
    float weight = 0.5f;
    DWORD name;
    int value;
    glGetIntegerv(0x8069, &value);
    name = *(volatile DWORD *)&value;
    switch (step) {
    case 1: glGetTexParameteriv(TWO, 0x2800, &value); break;
    case 2: glDisable(TWO); glRectf(-1.0f, -1.0f, 1.0f, 1.0f); break;
    case 3: glEnable(TWO); glRectf(-1.0f, -1.0f, 1.0f, 1.0f); glDisable(TWO); break;
    case 4: glGetTexImage(TWO, 0, GL_RGBA, GL_UNSIGNED_BYTE, texels); break;
    case 5: glClear(GL_COLOR_BUFFER_BIT); break;
    case 6: glReadPixels(0, 0, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, texels); break;
    case 7: glFlush(); break;
    case 8: glFinish(); break;
    case 9: bind(0); break;
    case 10: wglMakeCurrent(NULL, NULL); break;
    case 11: glBegin(0); glEnd(); break;
    case 12: glEnable(TWO); glBegin(0); glEnd(); glDisable(TWO); break;
    case 13: glPushAttrib(0x40000); glPopAttrib(); break;
    case 14: glPrioritizeTextures(1, &name, &weight); break;
    case 15: glTexImage2D(TWO, 0, 3, 2, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, texels); break;
    case 16: glIsTexture(name); break;
    case 17: glEnable(0xDE0u); glRectf(-1.0f, -1.0f, 1.0f, 1.0f); glDisable(0xDE0u); break;
    case 18: glRasterPos2i(0, 0); break;
    case 19: glDrawPixels(1, 1, GL_RGBA, GL_UNSIGNED_BYTE, texels); break;
    case 20: glTexEnvi(0x2300, 0x2200, 0x1E01); break;
    default: break;
    }
}

static void flushes(void) {
    HGLRC a = made();
    HGLRC b = made();
    int step;
    line("flush.share", (DWORD)wglShareLists(a, b));
    for (step = 0; step <= 20; step++) {
        DWORD name = (DWORD)step + 1;
        use(a);
        glTexEnvi(0x2300, 0x2200, 0x2100);
        bind(name);
        glTexParameteri(TWO, 0x2800, 0x2600);
        flush_step(step);
        peek(b, name, step);
    }
    /* 描いた後にもう一度変えた値。 */
    use(a);
    bind(40);
    image(0x10, 0x20);
    glEnable(TWO);
    glRectf(-1.0f, -1.0f, 1.0f, 1.0f);
    glTexParameteri(TWO, 0x2800, 0x2601);
    peek(b, 40, 40);
    /* もう一方の変えた値と、こちらの持つ値。 */
    use(b);
    bind(40);
    glTexParameteri(TWO, 0x2800, 0x2600);
    glRectf(-1.0f, -1.0f, 1.0f, 1.0f);
    bind(0);
    use(a);
    see("flush.kept");
    bind(40);
    see("flush.again");
    wglMakeCurrent(NULL, NULL);
}

/* 相手の使われ方 `kind` ごとに、分け合わせた答えと、両方から見える名前。 */
static void shares(void) {
    int kind;
    for (kind = 0; kind < 7; kind++) {
        HGLRC a = made();
        HGLRC b = made();
        DWORD given = 0;
        use(b);
        switch (kind) {
        case 1: glGenTextures(1, &given); break;
        case 2: bind(5); break;
        case 3: bind(5); drop(5); break;
        case 4: image(0x10, 0x20); break;
        case 5: glBindTexture(0xDE0u, 5); break;
        default: break;
        }
        if (kind != 6) {
            wglMakeCurrent(NULL, NULL);
        }
        SetLastError(0x1234);
        line("share", (DWORD)wglShareLists(a, b));
        line("share.error", GetLastError());
        use(a);
        bind(7);
        use(b);
        line("share.seen", glIsTexture(7) | (DWORD)glIsTexture(5) << 8);
        wglMakeCurrent(NULL, NULL);
    }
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
    flushes();
    shares();
    put("gltexown: exit\r\n");
    ExitProcess(42);
}
