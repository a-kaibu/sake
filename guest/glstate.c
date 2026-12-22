/*
 * 描画の文脈の初めの状態と、状態を読む関数の縦断シナリオ (opengl32 の「GDI Generic」)。
 *
 * - none.*: 今の文脈が無いときの答え。
 * - get.<名前>: 1 枚の面のウィンドウで、glGet が知っている全ての名前の値。整数・単精度・倍精度・真偽で読んだ語。
 *   書かなかった名前は誤りだけなので、名前の数だけを数える。続く <面>.<名前> は、他の面で違う値だけ。
 * - enabled.<面>: 初めから入っている機能。
 * - draw.*・read.*: glDrawBuffer と glReadBuffer が受け付ける面。
 * - light.*・material.*・scene.*: 光と材質を、単精度と整数で書いて読む。
 * - begin.*: glBegin と glEnd の間で、状態を読む関数が返すもの。
 */
#include "out.h"
#include "glcanvas.h"
#include "glread.h"

static const struct {
    DWORD first;
    DWORD last;
} ranges[] = {{0xB00, 0xDFF}, {0x2A00, 0x2A02}, {0x3000, 0x3005}, {0x4000, 0x4007}, {0x8037, 0x8038}, {0x8068, 0x8092}, {0x80E0, 0x80F0}};

static Answer first[0x400];

static void all(const char *kind, BOOL base) {
    static Answer answer;
    DWORD r;
    DWORD name;
    DWORD known = 0;
    DWORD slot = 0;
    DWORD refused = 0;
    for (r = 0; r < sizeof ranges / sizeof ranges[0]; r++) {
        for (name = ranges[r].first; name <= ranges[r].last; name++, slot++) {
            if (!base && count(&first[slot]) == 0) {
                glGetIntegerv(name, answer.integers);
                refused += glGetError() == 0x500;
                continue;
            }
            read(name, base ? &first[slot] : &answer);
            if (count(base ? &first[slot] : &answer) != 0) {
                known++;
            }
            if (base ? count(&first[slot]) != 0 : !same(&answer, &first[slot])) {
                show(kind, name, base ? &first[slot] : &answer);
            }
        }
    }
    put(kind);
    line(".known", known);
    put(kind);
    line(".refused", refused);
    put(kind);
    line(".error", glGetError());
    put(kind);
    line(".error_again", glGetError());
}

static void enabled(const char *kind) {
    DWORD cap;
    put("enabled.");
    put(kind);
    for (cap = 0; cap < 0x9000; cap++) {
        if (glIsEnabled(cap)) {
            put(" ");
            put_hex(cap);
        }
    }
    put(" error=");
    put_hex(glGetError());
    put("\r\n");
}

static void buffers(const char *kind) {
    DWORD name;
    int now;
    for (name = 0x3FF; name <= 0x40D; name++) {
        DWORD buffer = name == 0x3FF ? 0 : name;
        put("buffer.");
        put(kind);
        put(".");
        put_hex(buffer);
        glDrawBuffer(buffer);
        put(" draw=");
        put_hex(glGetError());
        glGetIntegerv(0xC01, &now);
        put(" now=");
        put_hex((DWORD)now);
        glReadBuffer(buffer);
        put(" read=");
        put_hex(glGetError());
        glGetIntegerv(0xC02, &now);
        put(" now=");
        put_hex((DWORD)now);
        put("\r\n");
    }
}

static void strings(const char *kind) {
    DWORD name;
    for (name = 0x1EFF; name <= 0x1F04; name++) {
        const BYTE *text = glGetString(name);
        put("string.");
        put(kind);
        put(".");
        put_hex(name);
        put("=");
        put(text == NULL ? "NULL" : (const char *)text);
        put(" error=");
        put_hex(glGetError());
        put("\r\n");
    }
}

static void four(const char *kind, const char *name, DWORD what, const void *values) {
    DWORD i;
    put(kind);
    put(".");
    put(name);
    put(".");
    put_hex(what);
    for (i = 0; i < 4; i++) {
        put(" ");
        put_hex(word(values, i));
    }
    put(" error=");
    put_hex(glGetError());
    put("\r\n");
}

static void light(const char *name, DWORD what) {
    Answer answer;
    blank(&answer);
    glGetLightfv(0x4000, what, answer.singles);
    glGetLightiv(0x4000, what, answer.integers);
    four("light.single", name, what, answer.singles);
    four("light.integer", name, what, answer.integers);
}

static void material(const char *name, DWORD face, DWORD what) {
    Answer answer;
    blank(&answer);
    glGetMaterialfv(face, what, answer.singles);
    glGetMaterialiv(face, what, answer.integers);
    four(face == 0x404 ? "front.single" : "back.single", name, what, answer.singles);
    four(face == 0x404 ? "front.integer" : "back.integer", name, what, answer.integers);
}

static void lights(void) {
    static const float singles[][4] = {{0.25f, 0.5f, 0.668f, 0.2f}, {-3.0f, 100.0f, 7.5f, 0.0f}, {91.0f, 1.0f, 2.0f, 1.0f}, {180.0f, 0.0f, 0.0f, 2.0f}};
    static const int integers[][4] = {{0, 0x7FFFFFFF, (int)0x80000000, 0x40000000}, {45, 1, 2, 1}, {-1, 5, 6, 0}, {180, 3, 4, 7}};
    static const float matrices[][16] = {
        {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0.1f, 0.2f, 0.3f, 1},
        {0.8f, 0.6f, 0, 0, -0.6f, 0.8f, 0, 0, 0, 0, 1, 0, 0.1f, 0.2f, 0.3f, 1},
        {0.8f, 0.6f, 0.1f, 0, -0.6f, 0.8f, 0, 0, 0, 0, 1, 0, 0.1f, 0.2f, 0.3f, 1},
        {2, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, 0.1f, 0.2f, 0.3f, 1},
        {1.1f, 0.3f, 0.7f, 0.2f, 0.4f, 1.3f, 0.9f, 0.1f, 0.6f, 0.2f, 1.7f, 0.5f, 0.3f, 0.8f, 0.4f, 1.9f},
    };
    static const char *const names[] = {"a", "b", "c", "d"};
    static const char *const places[] = {"shift", "turn", "slant", "flat", "any"};
    DWORD k;
    DWORD m;
    DWORD what;
    for (k = 0; k < 4; k++) {
        for (what = 0x1200; what <= 0x120A; what++) {
            glLightfv(0x4000, what, singles[k]);
            light(names[k], what);
            glLightiv(0x4000, what, integers[k]);
            light(names[k], what);
        }
        for (what = 0x1600; what <= 0x1604; what++) {
            glMaterialfv(0x404, what, singles[k]);
            material(names[k], 0x404, what);
            glMaterialiv(0x408, what, integers[k]);
            material(names[k], 0x405, what);
        }
    }
    for (m = 0; m < 5; m++) {
        glLoadMatrixf(matrices[m]);
        for (k = 0; k < 4; k++) {
            put(places[m]);
            put(" ");
            glLightfv(0x4000, 0x1203, singles[k]);
            light(names[k], 0x1203);
            put(places[m]);
            put(" ");
            glLightfv(0x4000, 0x1204, singles[k]);
            light(names[k], 0x1204);
        }
    }
    for (k = 0; k < 4; k++) {
        for (what = 0xB51; what <= 0xB53; what++) {
            Answer answer;
            glLightModelfv(what, singles[k]);
            read(what, &answer);
            show("scene.single", what, &answer);
            glLightModeliv(what, integers[k]);
            read(what, &answer);
            show("scene.integer", what, &answer);
        }
    }
    line("scene.error", glGetError());
}

static void inside(void) {
    int integer = 0x55;
    int before;
    glBegin(0);
    line("begin.error", glGetError());
    glGetIntegerv(0xD36, &integer);
    line("begin.integer", (DWORD)integer);
    before = glIsEnabled(0xBD0);
    line("begin.enabled", (DWORD)before);
    line("begin.string", glGetString(0x1F00) != NULL);
    glFlush();
    glFinish();
    glEnd();
    line("begin.after", glGetError());
    line("begin.after_again", glGetError());
    glEnd();
    line("begin.end_twice", glGetError());
}

static HGLRC start(HDC dc, int format) {
    PIXELFORMATDESCRIPTOR want;
    HGLRC context;
    DescribePixelFormat(dc, format, sizeof want, &want);
    line("set", (DWORD)SetPixelFormat(dc, format, &want));
    context = wglCreateContext(dc);
    line("current", (DWORD)wglMakeCurrent(dc, context));
    return context;
}

static void surface(const char *name, HDC dc, int format) {
    HGLRC context = start(dc, format);
    all(name, FALSE);
    enabled(name);
    buffers(name);
    strings(name);
    wglMakeCurrent(NULL, NULL);
    line("delete", (DWORD)wglDeleteContext(context));
}

void entry(void) {
    static const struct {
        const char *name;
        int bits;
        int format;
    } dibs[] = {{"dib32", 32, 2}, {"dib32index", 32, 9}, {"dib24", 24, 13}, {"dib16alpha", 16, 21}, {"dib8", 8, 25}, {"dib8index", 8, 29}, {"dib4", 4, 31}, {"dib4index", 4, 36}};
    HWND window;
    HWND twice;
    HGLRC context;
    HBITMAP bitmap;
    int value = 0x55;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("class", gl_class("SakeGlState", 0x20u) != 0);
    window = gl_window("SakeGlState");
    twice = gl_window("SakeGlState");

    line("none.error", glGetError());
    line("none.string", glGetString(0x1F00) != NULL);
    glGetIntegerv(0xD36, &value);
    line("none.integer", (DWORD)value);
    line("none.enabled", glIsEnabled(0xBD0));
    glEnable(0xB71);
    glEnd();
    line("none.after", glGetError());

    context = start(GetDC(window), 1);
    line("made.error", glGetError());
    all("get", TRUE);
    enabled("window");
    buffers("window");
    strings("window");
    inside();
    glPushAttrib(0xFFFFFFFFu);
    glDisable(0xBD0);
    glPopAttrib();
    glPopAttrib();
    line("attribute.error", glGetError());
    glGetIntegerv(0xBB0, &value);
    line("attribute.depth", (DWORD)value);
    lights();
    wglMakeCurrent(NULL, NULL);
    line("delete", (DWORD)wglDeleteContext(context));

    surface("double", GetDC(twice), 3);
    for (i = 0; i < sizeof dibs / sizeof dibs[0]; i++) {
        surface(dibs[i].name, gl_dib(dibs[i].bits, 24, 20, &bitmap), dibs[i].format);
    }
    put("glstate: exit\r\n");
    ExitProcess(42);
}
