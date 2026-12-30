/*
 * 汎用の頂点属性の問い合わせ。glGetVertexAttrib{i,f,d}v と glGetVertexAttribPointerv の名前ごとの値、今の値の型の変換、
 * 番号 0 の今の値、名前と番号の誤りの順、glBegin の中、表示リストの中で呼んだときを確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

/* 名前、戻り値、引数。 */
#define QUERIES(f)                                                                                                       \
    f(pointer_to, "glVertexAttribPointer", void, (DWORD index, int size, DWORD type, BYTE normalized, int stride, const void *at)) \
    f(enable_array, "glEnableVertexAttribArray", void, (DWORD index))                                                    \
    f(attrib4f, "glVertexAttrib4f", void, (DWORD index, float x, float y, float z, float w))                             \
    f(get_iv, "glGetVertexAttribiv", void, (DWORD index, DWORD name, int *out))                                          \
    f(get_fv, "glGetVertexAttribfv", void, (DWORD index, DWORD name, float *out))                                        \
    f(get_dv, "glGetVertexAttribdv", void, (DWORD index, DWORD name, double *out))                                       \
    f(get_pointer, "glGetVertexAttribPointerv", void, (DWORD index, DWORD name, const void **out))                       \
    f(gen_buffers, "glGenBuffers", void, (int count, DWORD *names))                                                      \
    f(bind_buffer, "glBindBuffer", void, (DWORD target, DWORD name))                                                     \
    f(delete_buffers, "glDeleteBuffers", void, (int count, const DWORD *names))                                          \
    f(buffer_data, "glBufferData", void, (DWORD target, int size, const void *data, DWORD usage))

QUERIES(DECLARE)
#define FIND_ONE(pointer, name, result, arguments)                    \
    pointer = (result(WINAPI *) arguments)wglGetProcAddress(name);    \
    line(name, pointer != NULL);                                      \
    all = all && pointer != NULL;

static int found(void) {
    int all = 1;
    QUERIES(FIND_ONE)
    return all;
}

/* ENABLED、SIZE、STRIDE、TYPE、CURRENT、NORMALIZED、BUFFER_BINDING、POINTER。 */
static const DWORD NAMES[8] = {0x8622, 0x8623, 0x8624, 0x8625, 0x8626, 0x886A, 0x889F, 0x8645};

/* 4 語の中身と誤りを、答えた語の数が分かるように書き出す。 */
static void words(const char *name, const DWORD *got) {
    static const char *const AT[4] = {" 0", " 1", " 2", " 3"};
    int i;
    value(name, got[0]);
    for (i = 1; i < 4; i++) {
        line(AT[i], got[i]);
    }
}

static void integers(const char *name, DWORD index, DWORD which) {
    static int out[4];
    int i;
    for (i = 0; i < 4; i++) {
        out[i] = 0x7777;
    }
    get_iv(index, which, out);
    words(name, (const DWORD *)out);
}

static void floats(const char *name, DWORD index, DWORD which) {
    static float out[4];
    int i;
    for (i = 0; i < 4; i++) {
        out[i] = 1234.0f;
    }
    get_fv(index, which, out);
    words(name, (const DWORD *)out);
}

static void doubles(const char *name, DWORD index, DWORD which) {
    static double out[4];
    int i;
    for (i = 0; i < 4; i++) {
        out[i] = 1234.0;
    }
    get_dv(index, which, out);
    value(name, ((DWORD *)out)[1]);
    for (i = 1; i < 4; i++) {
        line(" d", ((DWORD *)out)[i * 2 + 1]);
    }
}

static void place(const char *name, DWORD index, DWORD which, const void *base) {
    static const void *out;
    out = (const void *)(DWORD)0x7777;
    get_pointer(index, which, &out);
    value(name, out == (const void *)(DWORD)0x7777 ? 0x7777u : (DWORD)((const BYTE *)out - (const BYTE *)base));
}

static void all_of(DWORD index, const void *base) {
    int i;
    line("index", index);
    for (i = 0; i < 7; i++) {
        integers("i", index, NAMES[i]);
        floats("f", index, NAMES[i]);
    }
    doubles("d size", index, 0x8623);
    doubles("d current", index, 0x8626);
    place("pointer", index, 0x8645, base);
}

void entry(void) {
    static float XY[8];
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD name = 0;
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
    if (find() && found()) {
        all_of(0, NULL);
        all_of(1, NULL);
        all_of(15, NULL);
        pointer_to(1, 3, 0x1402, 1, 12, XY + 2);
        enable_array(1);
        attrib4f(1, 2.5f, -2.5f, 3.75f, -0.25f);
        all_of(1, XY);
        attrib4f(2, 0.5f, 1.5f, 100000000.0f, -3.5f);
        integers("rounding", 2, 0x8626);
        gen_buffers(1, &name);
        bind_buffer(0x8892, name);
        buffer_data(0x8892, sizeof XY, XY, 0x88E4);
        pointer_to(3, 2, 0x1406, 0, 0, (const void *)8);
        bind_buffer(0x8892, 0);
        integers("binding", 3, 0x889F);
        place("offset", 3, 0x8645, NULL);
        delete_buffers(1, &name);
        integers("deleted", 3, 0x889F);
        integers("index past", 16, 0x8622);
        floats("index past", 16, 0x8622);
        doubles("index past", 16, 0x8622);
        place("index past", 16, 0x8645, NULL);
        integers("bad name", 1, 0x8645);
        floats("bad name", 1, 0x1234);
        place("bad name", 1, 0x8622, NULL);
        integers("both bad", 16, 0x1234);
        place("both bad", 16, 0x1234, NULL);
        integers("zero and bad", 0, 0x1234);
        glBegin(7);
        integers("between", 1, 0x8622);
        place("between", 1, 0x8645, NULL);
        glEnd();
        value("after", 0);
        {
            DWORD inside;
            integers("pending", 16, 0x8622);
            get_iv(16, 0x8622, (int *)XY);
            glBegin(7);
            inside = glGetError();
            glEnd();
            line("inside", inside);
            line("first", glGetError());
            line("second", glGetError());
            get_iv(16, 0x8622, (int *)XY);
            glBegin(7);
            inside = glGetError();
            glEnd();
            line("inside", inside);
            line("first", glGetError());
            line("second", glGetError());
        }
        glNewList(1, 0x1300);
        integers("listing", 1, 0x8623);
        glEndList();
        value("ended", 0);
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2attribget: exit\r\n");
    ExitProcess(42);
}
