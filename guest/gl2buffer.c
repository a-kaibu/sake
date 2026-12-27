/*
 * OpenGL 2.x のバッファ オブジェクト。GPU のドライバーのある PC と同じ答えを、Windows の互換パック (OpenGLOn12) で測る。
 * 仕様で決まる値 (状態の問い合わせ、誤り、画素の中心の色) だけを書き出し、版の文字列や上限は書かない。
 */
#include "glbits.h"
#include "wgl.h"

IMPORT void *WINAPI wglGetProcAddress(const char *name);

#define GL_ARRAY_BUFFER 0x8892u
#define GL_ELEMENT_ARRAY_BUFFER 0x8893u
#define GL_ARRAY_BUFFER_BINDING 0x8894u
#define GL_ELEMENT_ARRAY_BUFFER_BINDING 0x8895u
#define GL_STATIC_DRAW 0x88E4u
#define GL_DYNAMIC_DRAW 0x88E8u
#define GL_READ_ONLY 0x88B8u
#define GL_WRITE_ONLY 0x88B9u
#define GL_READ_WRITE 0x88BAu
#define GL_VERTEX_ARRAY 0x8074u

typedef void(WINAPI *Named)(int count, DWORD *names);
typedef void(WINAPI *Dropped)(int count, const DWORD *names);
typedef void(WINAPI *Bound)(DWORD target, DWORD name);
typedef BYTE(WINAPI *Asked)(DWORD name);
typedef void(WINAPI *Filled)(DWORD target, int size, const void *data, DWORD usage);
typedef void(WINAPI *Changed)(DWORD target, int offset, int size, const void *data);
typedef void(WINAPI *Read)(DWORD target, int offset, int size, void *data);
typedef void(WINAPI *Told)(DWORD target, DWORD name, int *out);
typedef void *(WINAPI *Mapped)(DWORD target, DWORD access);
typedef BYTE(WINAPI *Unmapped)(DWORD target);
typedef void(WINAPI *Pointed)(DWORD target, DWORD name, void **out);

static const char *const NAMES[] = {"glGenBuffers", "glDeleteBuffers", "glBindBuffer", "glIsBuffer", "glBufferData",
                                    "glBufferSubData", "glGetBufferSubData", "glGetBufferParameteriv", "glMapBuffer", "glUnmapBuffer", "glGetBufferPointerv"};
static const char *const ARB[] = {"glGenBuffersARB", "glDeleteBuffersARB", "glBindBufferARB", "glIsBufferARB", "glBufferDataARB",
                                  "glBufferSubDataARB", "glGetBufferSubDataARB", "glGetBufferParameterivARB", "glMapBufferARB",
                                  "glUnmapBufferARB", "glGetBufferPointervARB"};
static void *procs[11];

static void value(const char *name, DWORD got) {
    line(name, got);
    line("error", glGetError());
}

static void binding(const char *name, DWORD which) {
    int held = -1;
    glGetIntegerv(which, &held);
    value(name, (DWORD)held);
}

static void told(const char *name, DWORD target, DWORD what) {
    int held = -1;
    ((Told)procs[7])(target, what, &held);
    value(name, (DWORD)held);
}

static void parameters(DWORD target) {
    told("size", target, 0x8764);
    told("usage", target, 0x8765);
    told("access", target, 0x88BB);
    told("mapped", target, 0x88BC);
}

static void contents(DWORD target, int size) {
    static BYTE read[64];
    int i;
    for (i = 0; i < 64; i++) {
        ((volatile BYTE *)read)[i] = 0xEE;
    }
    ((Read)procs[6])(target, 0, size, read);
    value("read", 0);
    dump("bytes", read, 64, 1);
}

static void pixel(const char *name, int x, int y) {
    static DWORD seen;
    glReadPixels(x, y, 1, 1, 0x1908, 0x1401, &seen);
    /* アルファは描く先の画素の形式 (実装ごと) で決まるので、色だけを比べる。 */
    value(name, seen & 0x00FFFFFFu);
}

static void *pointer(void) {
    void *held = (void *)1;
    ((Pointed)procs[10])(GL_ARRAY_BUFFER, 0x88BD, &held);
    return held;
}

static int holds(const char *all, const char *part) {
    int i;
    int j;
    for (i = 0; all[i] != 0; i++) {
        for (j = 0; part[j] != 0 && all[i + j] == part[j]; j++) {
        }
        if (part[j] == 0) {
            return 1;
        }
    }
    return 0;
}

static void buffers(void) {
    static const BYTE data[16] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};
    static const float square[] = {-0.5f, -0.5f, 0.5f, -0.5f, 0.5f, 0.5f, -0.5f, 0.5f};
    static const unsigned short order[] = {0, 1, 2, 3};
    DWORD names[3] = {0, 0, 0};
    BYTE *at;
    Bound bind = (Bound)procs[2];
    Asked is = (Asked)procs[3];
    Filled fill = (Filled)procs[4];
    Changed change = (Changed)procs[5];
    Mapped map = (Mapped)procs[8];
    Unmapped unmap = (Unmapped)procs[9];

    ((Named)procs[0])(3, names);
    value("named", names[0] != 0 && names[1] != 0 && names[2] != 0 && names[0] != names[1] && names[1] != names[2]);
    value("is unbound", is(names[0]));
    value("is zero", is(0));
    binding("array", GL_ARRAY_BUFFER_BINDING);
    told("size none", GL_ARRAY_BUFFER, 0x8764);
    value("map none", map(GL_ARRAY_BUFFER, GL_READ_WRITE) != NULL);
    value("unmap none", unmap(GL_ARRAY_BUFFER));
    contents(GL_ARRAY_BUFFER, 16);
    fill(GL_ARRAY_BUFFER, 16, data, GL_STATIC_DRAW);
    value("fill none", 0);
    change(GL_ARRAY_BUFFER, 0, 4, data);
    value("change none", 0);
    bind(GL_ARRAY_BUFFER, names[0]);
    value("is bound", is(names[0]));
    binding("array", GL_ARRAY_BUFFER_BINDING);
    binding("element", GL_ELEMENT_ARRAY_BUFFER_BINDING);
    parameters(GL_ARRAY_BUFFER);
    fill(GL_ARRAY_BUFFER, 16, data, GL_STATIC_DRAW);
    value("fill", 0);
    parameters(GL_ARRAY_BUFFER);
    contents(GL_ARRAY_BUFFER, 16);
    change(GL_ARRAY_BUFFER, 4, 4, data);
    value("change", 0);
    change(GL_ARRAY_BUFFER, 12, 8, data);
    value("change past", 0);
    change(GL_ARRAY_BUFFER, -1, 4, data);
    value("change before", 0);
    change(GL_ARRAY_BUFFER, 0, -4, data);
    value("change negative", 0);
    contents(GL_ARRAY_BUFFER, 16);
    contents(GL_ARRAY_BUFFER, 20);
    fill(GL_ARRAY_BUFFER, -1, data, GL_STATIC_DRAW);
    value("fill negative", 0);
    fill(GL_ARRAY_BUFFER, 8, data, 0x1234);
    value("fill usage", 0);
    fill(0x1234, 8, data, GL_STATIC_DRAW);
    value("fill target", 0);
    bind(0x1234, names[1]);
    value("bind target", 0);
    told("told name", GL_ARRAY_BUFFER, 0x1234);
    parameters(GL_ARRAY_BUFFER);
    at = map(GL_ARRAY_BUFFER, GL_READ_WRITE);
    value("map", at != NULL);
    if (at != NULL) {
        value("mapped byte", ((volatile BYTE *)at)[5]);
        ((volatile BYTE *)at)[0] = 0x5A;
    }
    parameters(GL_ARRAY_BUFFER);
    value("map pointer", pointer() == (void *)at);
    value("map twice", map(GL_ARRAY_BUFFER, GL_READ_ONLY) != NULL);
    change(GL_ARRAY_BUFFER, 0, 4, data);
    value("change mapped", 0);
    value("unmap", unmap(GL_ARRAY_BUFFER));
    value("unmap twice", unmap(GL_ARRAY_BUFFER));
    value("pointer after unmap", pointer() != NULL);
    contents(GL_ARRAY_BUFFER, 16);
    value("map access", map(GL_ARRAY_BUFFER, 0x1234) != NULL);
    value("map write", map(GL_ARRAY_BUFFER, GL_WRITE_ONLY) != NULL);
    told("access", GL_ARRAY_BUFFER, 0x88BB);
    fill(GL_ARRAY_BUFFER, 8, NULL, GL_DYNAMIC_DRAW);
    value("fill while mapped", 0);
    parameters(GL_ARRAY_BUFFER);

    fill(GL_ARRAY_BUFFER, sizeof square, square, GL_STATIC_DRAW);
    bind(GL_ELEMENT_ARRAY_BUFFER, names[1]);
    fill(GL_ELEMENT_ARRAY_BUFFER, sizeof order, order, GL_STATIC_DRAW);
    value("fill element", 0);
    glEnableClientState(GL_VERTEX_ARRAY);
    glVertexPointer(2, GL_FLOAT, 0, (const void *)0);
    value("pointer", 0);
    binding("vertex array buffer", 0x8896);
    glClear(GL_COLOR_BUFFER_BIT);
    glColor4f(1.0f, 0.0f, 0.0f, 1.0f);
    glDrawArrays(7, 0, 4);
    value("draw arrays", 0);
    pixel("inside", 32, 32);
    pixel("outside", 4, 4);
    glClear(GL_COLOR_BUFFER_BIT);
    glColor4f(0.0f, 1.0f, 0.0f, 1.0f);
    glDrawElements(7, 4, 0x1403, (const void *)0);
    value("draw elements", 0);
    pixel("inside", 32, 32);
    pixel("outside", 4, 4);
    /* 束ねを解いても、配列の指す先は決めたときのバッファのまま。 */
    bind(GL_ARRAY_BUFFER, 0);
    glClear(GL_COLOR_BUFFER_BIT);
    glColor4f(0.0f, 0.0f, 1.0f, 1.0f);
    glDrawArrays(7, 0, 4);
    value("draw unbound", 0);
    pixel("inside", 32, 32);
    ((Dropped)procs[1])(3, names);
    value("deleted", 0);
    value("is deleted", is(names[0]));
    binding("array", GL_ARRAY_BUFFER_BINDING);
    binding("element", GL_ELEMENT_ARRAY_BUFFER_BINDING);
    ((Named)procs[0])(-1, names);
    value("name negative", 0);
    ((Dropped)procs[1])(-1, names);
    value("drop negative", 0);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    int i;
    int all = 1;
    int index;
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
    index = ChoosePixelFormat(dc, &want);
    line("format", SetPixelFormat(dc, index, &want));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    line("version at least 2", glGetString(0x1F02)[0] >= '2');
    for (i = 0; i < 11; i++) {
        procs[i] = wglGetProcAddress(NAMES[i]);
        line(NAMES[i], procs[i] != NULL);
        all &= procs[i] != NULL;
    }
    line("error", glGetError());
    {
        int named = 1;
        for (i = 0; i < 11; i++) {
            named &= wglGetProcAddress(ARB[i]) != NULL;
        }
        line("arb names", named);
    }
    line("arb extension", holds((const char *)glGetString(0x1F03), "GL_ARB_vertex_buffer_object"));
    if (all) {
        glViewport(0, 0, 64, 64);
        glDisable(GL_DITHER);
        buffers();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2buffer: exit\r\n");
    ExitProcess(42);
}
