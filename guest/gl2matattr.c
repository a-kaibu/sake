/*
 * 行列の頂点属性の場所と値。列ごとに場所を 1 つ使うか、有効な一覧の型と大きさ、glBindAttribLocation と重なりと
 * はみ出し、列ごとの値と配列を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

/* 名前、戻り値、引数。 */
#define ATTRIBUTES(f)                                                                       \
    f(location_of, "glGetAttribLocation", int, (DWORD program, const char *name))            \
    f(bind, "glBindAttribLocation", void, (DWORD program, DWORD index, const char *name))    \
    f(attrib4f, "glVertexAttrib4f", void, (DWORD index, float x, float y, float z, float w)) \
    f(attrib_pointer, "glVertexAttribPointer", void,                                         \
      (DWORD index, int size, DWORD type, BYTE normalized, int stride, const void *data))    \
    f(enable_array, "glEnableVertexAttribArray", void, (DWORD index))                        \
    f(disable_array, "glDisableVertexAttribArray", void, (DWORD index))                      \
    f(draw_arrays, "glDrawArrays", void, (DWORD mode, int first, int count))                 \
    f(active_attrib, "glGetActiveAttrib", void,                                              \
      (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name))

ATTRIBUTES(DECLARE)
#define FIND_ONE(pointer, name, result, arguments)                 \
    pointer = (result(WINAPI *) arguments)wglGetProcAddress(name); \
    line(name, pointer != NULL);                                   \
    all = all && pointer != NULL;

static int found(void) {
    int all = 1;
    ATTRIBUTES(FIND_ONE)
    return all;
}

static DWORD built(const char *vertex) {
    static const char *const HELD = "#version 120\nvarying vec4 held;\nvoid main() { gl_FragColor = held; }\n";
    DWORD program = create_program();
    DWORD first = create_shader(VERTEX_SHADER);
    DWORD second = create_shader(FRAGMENT_SHADER);
    source_of(first, 1, &vertex, 0);
    source_of(second, 1, &HELD, 0);
    compile_shader(first);
    compile_shader(second);
    attach_shader(program, first);
    attach_shader(program, second);
    link_program(program);
    program_is("link status", program, LINK_STATUS);
    return program;
}

#define HEAD "#version 120\nvarying vec4 held;\n"
#define TAIL " gl_Position = gl_Vertex; }\n"

static const char *const MIXED = HEAD "attribute vec4 one;\nattribute mat4 big;\nattribute vec2 two;\nattribute mat3 mid;\n"
    "attribute mat2 low;\nattribute float last;\n"
    "void main() { held = one + big[0] * 2.0 + big[3] + vec4(two, mid[1].xy) + vec4(low[1], last, mid[2].z);" TAIL;
static const char *const OBLIQUE = HEAD "attribute mat2x3 tall;\nattribute mat4x2 flat_;\nattribute mat3x4 deep;\n"
    "void main() { held = vec4(tall[1], 0.0) + vec4(flat_[3], 0.0, 0.0) + deep[2];" TAIL;
static const char *const PAIR = HEAD "attribute mat3 mid;\nattribute vec4 one;\nvoid main() { held = vec4(mid[0] + mid[1], 0.0) + vec4(0.0, 0.0, mid[2].x, 0.0) + one;" TAIL;
static const char *const FIRST_ONLY = HEAD "attribute mat4 big;\nattribute vec4 one;\nvoid main() { held = big[1] + one;" TAIL;

static void listed(DWORD program) {
    static char name[64];
    static int length, size, count;
    static DWORD type;
    int i;
    count = 0;
    get_program(program, 0x8B89, &count);
    value("active", (DWORD)count);
    for (i = 0; i < count; i++) {
        length = size = 0;
        type = 0;
        name[0] = 0;
        active_attrib(program, (DWORD)i, (int)sizeof name, &length, &size, &type, name);
        line(name, type);
        line(" size", (DWORD)size);
        line(" location", (DWORD)location_of(program, name));
    }
    line("error", glGetError());
}

static void pixel(void) {
    static DWORD seen;
    glReadPixels(32, 32, 1, 1, 0x1908, 0x1401, &seen);
    value("seen", seen);
}

static void square(void) {
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glVertex2f(-1.0f, -1.0f);
    glVertex2f(1.0f, -1.0f);
    glVertex2f(1.0f, 1.0f);
    glVertex2f(-1.0f, 1.0f);
    glEnd();
    pixel();
}

/* 場所ごとに違う値を入れる。 */
static void numbered(void) {
    int i;
    for (i = 1; i < 16; i++) {
        float part = (float)i / 255.0f;
        attrib4f((DWORD)i, part, part * 2.0f, part * 3.0f, part * 4.0f);
    }
}

static DWORD linked(const char *vertex) {
    DWORD program = built(vertex);
    use_program(program);
    listed(program);
    numbered();
    square();
    return program;
}

static void relinked(DWORD program) {
    link_program(program);
    program_is("link status", program, LINK_STATUS);
    line("error", glGetError());
}

static void bindings(void) {
    static const struct {
        DWORD mid, one;
    } CASES[] = {{5, 1}, {13, 1}, {14, 1}, {15, 1}, {2, 4}, {2, 5}, {2, 2}, {0, 3}};
    int i;
    for (i = 0; i < (int)(sizeof CASES / sizeof CASES[0]); i++) {
        DWORD program = built(PAIR);
        line("mid at", CASES[i].mid);
        line("one at", CASES[i].one);
        bind(program, CASES[i].mid, "mid");
        bind(program, CASES[i].one, "one");
        line("bind error", glGetError());
        relinked(program);
        line("mid", (DWORD)location_of(program, "mid"));
        line("one", (DWORD)location_of(program, "one"));
        line("column", (DWORD)location_of(program, "mid[1]"));
    }
}

/* 空きが飛び飛びのときに、行列が置かれる所。 */
static void gaps(void) {
    static const DWORD AT[] = {1, 2, 3, 5, 8, 12, 13};
    int i;
    for (i = 0; i < (int)(sizeof AT / sizeof AT[0]); i++) {
        DWORD program = built(PAIR);
        line("one at", AT[i]);
        bind(program, AT[i], "one");
        relinked(program);
        line("mid", (DWORD)location_of(program, "mid"));
    }
}

static void arrayed(void) {
    static const float XY[4][2] = {{-1.0f, -1.0f}, {1.0f, -1.0f}, {1.0f, 1.0f}, {-1.0f, 1.0f}};
    static float columns[4][9];
    DWORD program = linked(PAIR);
    int mid = location_of(program, "mid");
    int i, j;
    for (i = 0; i < 4; i++) {
        for (j = 0; j < 9; j++) {
            columns[i][j] = (float)(j + 1) / 40.0f;
        }
    }
    bind(program, 0, "one");
    relinked(program);
    use_program(program);
    mid = location_of(program, "mid");
    line("mid", (DWORD)mid);
    attrib_pointer(0, 2, 0x1406, 0, 0, XY);
    enable_array(0);
    for (i = 0; i < 3; i++) {
        attrib_pointer((DWORD)(mid + i), 3, 0x1406, 0, 36, &columns[0][i * 3]);
        enable_array((DWORD)(mid + i));
    }
    glClear(GL_COLOR_BUFFER_BIT);
    draw_arrays(7, 0, 4);
    pixel();
    for (i = 0; i < 3; i++) {
        disable_array((DWORD)(mid + i));
    }
    disable_array(0);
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
    if (find() && found()) {
        glViewport(0, 0, 64, 64);
        linked(MIXED);
        linked(OBLIQUE);
        linked(FIRST_ONLY);
        bindings();
        gaps();
        arrayed();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2matattr: exit\r\n");
    ExitProcess(42);
}
