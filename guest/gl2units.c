/*
 * 固定機能のテクスチャの単位 (0 から 7) と、シェーダーの単位の数を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

typedef void(WINAPI *Unit)(DWORD texture);
typedef void(WINAPI *Coord)(DWORD texture, float s, float t);

#define UNITS(f)                                                                     \
    f(active, "glActiveTexture", void, (DWORD texture))                             \
    f(client_active, "glClientActiveTexture", void, (DWORD texture))                \
    f(multi, "glMultiTexCoord2f", void, (DWORD texture, float s, float t))          \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name)) \
    f(uniform_1i, "glUniform1i", void, (int location, int held))                  \
    f(active_attrib, "glGetActiveAttrib", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name))

UNITS(DECLARE)
#define FIND_ONE(pointer, name, result, arguments)                 \
    pointer = (result(WINAPI *) arguments)wglGetProcAddress(name); \
    line(name, pointer != NULL);                                   \
    all = all && pointer != NULL;

static int found(void) {
    int all = 1;
    UNITS(FIND_ONE)
    return all;
}

static void asked_of(const char *name, DWORD which) {
    static int held[4];
    held[0] = -1;
    glGetIntegerv(which, held);
    value(name, (DWORD)held[0]);
    line("error", glGetError());
}

static void floats(const char *name, DWORD which) {
    static float held[4];
    int i;
    for (i = 0; i < 4; i++) {
        held[i] = -1.0f;
    }
    glGetFloatv(which, held);
    line(name, glGetError());
    for (i = 0; i < 4; i++) {
        value("part", *(DWORD *)&held[i]);
    }
}

static void pixel(int x, int y) {
    static DWORD seen;
    glReadPixels(x, y, 1, 1, 0x1908, 0x1401, &seen);
    value("seen", seen & 0x00FFFFFFu);
}

static void square(void) {
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glVertex2f(-1.0f, -1.0f);
    glVertex2f(1.0f, -1.0f);
    glVertex2f(1.0f, 1.0f);
    glVertex2f(-1.0f, 1.0f);
    glEnd();
}

/* 単位 `unit` に 2x2 の一色のテクスチャを結んで入れる。 */
static void bound(int unit) {
    static DWORD name;
    static BYTE pixels[16];
    int i;
    for (i = 0; i < 4; i++) {
        pixels[i * 4 + 0] = (BYTE)(255 - unit * 20);
        pixels[i * 4 + 1] = (BYTE)(i * 60 + unit * 7);
        pixels[i * 4 + 2] = (BYTE)(120 + unit * 15);
        pixels[i * 4 + 3] = 255;
    }
    active(0x84C0 + unit);
    glGenTextures(1, &name);
    glBindTexture(0x0DE1, name);
    glTexParameteri(0x0DE1, 0x2800, 0x2600);
    glTexParameteri(0x0DE1, 0x2801, 0x2600);
    glTexImage2D(0x0DE1, 0, 0x8058, 2, 2, 0, 0x1908, 0x1401, pixels);
}

static void queries(void) {
    static const struct {
        const char *name;
        DWORD which;
    } LIMITS[] = {{"units", 0x84E2}, {"coords", 0x8871}, {"images", 0x8872}, {"vertex images", 0x8B4C}, {"combined images", 0x8B4D},
                  {"varying floats", 0x8B4B}, {"attribs", 0x8869}, {"fragment uniforms", 0x8B49}, {"vertex uniforms", 0x8B4A},
                  {"draw buffers", 0x8824}, {"lights", 0x0D31}, {"clip planes", 0x0D32}};
    int i;
    for (i = 0; i < (int)(sizeof LIMITS / sizeof LIMITS[0]); i++) {
        asked_of(LIMITS[i].name, LIMITS[i].which);
    }
}

static const DWORD ASKED[] = {0, 1, 2, 7, 8, 31, 32, 0x7FFF};

static void switching(void) {
    int i;
    for (i = 0; i < (int)(sizeof ASKED / sizeof ASKED[0]); i++) {
        active(0x84C0 + ASKED[i]);
        line("active error", glGetError());
        asked_of("active", 0x84E0);
        client_active(0x84C0 + ASKED[i]);
        line("client error", glGetError());
        asked_of("client", 0x84E1);
        multi(0x84C0 + ASKED[i], 0.25f * (float)i, 0.5f);
        line("coord error", glGetError());
        if (ASKED[i] < 8) {
            active(0x84C0 + ASKED[i]);
            floats("current", 0x0B03);
        }
    }
    active(0x84C0);
    client_active(0x84C0);
}

/* 単位ごとの状態 (結び付き、機能、合わせ方、行列、テクスチャの行列の深さ)。 */
static void state_of(int unit) {
    static int held[2];
    active(0x84C0 + unit);
    line("unit", (DWORD)unit);
    line(" 2d", (DWORD)glIsEnabled(0x0DE1));
    glGetIntegerv(0x8069, held);
    value(" binding", (DWORD)held[0]);
    glGetTexEnviv(0x2300, 0x2200, held);
    value(" env", (DWORD)held[0]);
    glGetIntegerv(0x0BA5, held);
    value(" depth", (DWORD)held[0]);
    floats(" matrix", 0x0BA8);
    line("error", glGetError());
}

static void per_unit(void) {
    int unit;
    glPushAttrib(0x40000);
    for (unit = 0; unit < 8; unit++) {
        bound(unit);
        if (unit & 1) {
            glEnable(0x0DE1);
        }
        glTexEnvi(0x2300, 0x2200, unit & 2 ? 0x1E01 : 0x2100);
        glMatrixMode(0x1702);
        glLoadIdentity();
        glTranslatef((float)unit, 0.0f, 0.0f);
        if (unit == 7) {
            glPushMatrix();
        }
        glMatrixMode(0x1700);
    }
    for (unit = 0; unit < 8; unit++) {
        state_of(unit);
    }
    glPopAttrib();
    for (unit = 0; unit < 8; unit++) {
        state_of(unit);
    }
    for (unit = 0; unit < 8; unit++) {
        active(0x84C0 + unit);
        glDisable(0x0DE1);
        glMatrixMode(0x1702);
        if (unit == 7) {
            glPopMatrix();
        }
        glLoadIdentity();
        glMatrixMode(0x1700);
    }
    active(0x84C0);
}

/* 単位 `count` 個を有効にして四角を描く。合わせ方は `mode`。 */
static void combined(DWORD mode, int count) {
    int unit;
    line("count", (DWORD)count);
    glColor3f(1.0f, 0.75f, 0.5f);
    for (unit = 0; unit < count; unit++) {
        active(0x84C0 + unit);
        glEnable(0x0DE1);
        glTexEnvi(0x2300, 0x2200, mode);
        multi(0x84C0 + unit, unit & 1 ? 0.75f : 0.25f, unit & 2 ? 0.75f : 0.25f);
    }
    active(0x84C0);
    square();
    pixel(32, 32);
    for (unit = 0; unit < count; unit++) {
        active(0x84C0 + unit);
        glDisable(0x0DE1);
    }
    active(0x84C0);
}

static DWORD built(const char *vertex, const char *fragment) {
    DWORD program = create_program();
    DWORD first = create_shader(VERTEX_SHADER);
    DWORD second = create_shader(FRAGMENT_SHADER);
    source_of(first, 1, &vertex, 0);
    source_of(second, 1, &fragment, 0);
    compile_shader(first);
    compile_shader(second);
    attach_shader(program, first);
    attach_shader(program, second);
    link_program(program);
    program_is("link status", program, LINK_STATUS);
    return program;
}

/* 固定機能の単位 (8 個) より上の単位で、固定機能の状態を読み書きする。 */
static const float identity[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};

static void beyond(int unit) {
    static int held[2];
    static DWORD name;
    line("beyond", (DWORD)unit);
    active(0x84C0 + unit);
    line("error", glGetError());
    glEnable(0x0DE1);
    line("enable error", glGetError());
    line(" 2d", (DWORD)glIsEnabled(0x0DE1));
    line("query error", glGetError());
    glTexEnvi(0x2300, 0x2200, 0x1E01);
    line("env error", glGetError());
    held[0] = -1;
    glGetTexEnviv(0x2300, 0x2200, held);
    value(" env", (DWORD)held[0]);
    line("query error", glGetError());
    glMatrixMode(0x1702);
    line("mode error", glGetError());
    glTranslatef(2.0f, 0.0f, 0.0f);
    line("translate error", glGetError());
    held[0] = -1;
    glGetIntegerv(0x0BA5, held);
    value(" depth", (DWORD)held[0]);
    line("query error", glGetError());
    floats(" matrix", 0x0BA8);
    glLoadIdentity();
    glMatrixMode(0x1700);
    line("error", glGetError());
    floats(" current", 0x0B03);
    floats(" raster coords", 0x0B06);
    /* 座標の作り方と、行列の積み場の操作。 */
    glTexGeni(0x2000, 0x2500, 0x2402);
    line("gen error", glGetError());
    held[0] = -1;
    glGetTexGeniv(0x2000, 0x2500, held);
    value(" gen", (DWORD)held[0]);
    line("query error", glGetError());
    glEnable(0x0C60);
    line("enable error", glGetError());
    line(" gen on", (DWORD)glIsEnabled(0x0C60));
    held[0] = -1;
    glGetTexEnviv(0x2300, 0x2201, held);
    value(" env color", (DWORD)held[0]);
    line("query error", glGetError());
    glMatrixMode(0x1702);
    glPushMatrix();
    line("push error", glGetError());
    glPopMatrix();
    line("pop error", glGetError());
    glPopMatrix();
    line("pop error", glGetError());
    glLoadMatrixf(identity);
    line("load error", glGetError());
    glMatrixMode(0x1700);
    glPushAttrib(0x40000);
    line("push attrib error", glGetError());
    glPopAttrib();
    line("pop attrib error", glGetError());
    glGetIntegerv(0x84E0, held);
    value(" active", (DWORD)held[0]);
    glGenTextures(1, &name);
    glBindTexture(0x0DE1, name);
    line("bind error", glGetError());
    held[0] = -1;
    glGetIntegerv(0x8069, held);
    value(" binding", (DWORD)held[0]);
    glBindTexture(0x0DE1, 0);
    glDisable(0x0DE1);
    line("disable error", glGetError());
    glTexEnvi(0x2300, 0x2200, 0x2100);
    line("error", glGetError());
    active(0x84C0);
}

static void sampler_units(DWORD program) {
    static const int ASKED_UNITS[] = {8, 31, 32, 159, 160};
    static int held[2];
    int i;
    for (i = 0; i < (int)(sizeof ASKED_UNITS / sizeof ASKED_UNITS[0]); i++) {
        line("sampler unit", (DWORD)ASKED_UNITS[i]);
        uniform_1i(location_of(program, "a"), ASKED_UNITS[i]);
        line("uniform error", glGetError());
        square();
        line("draw error", glGetError());
        pixel(32, 32);
        active(0x84C0 + ASKED_UNITS[i]);
        line("active error", glGetError());
        held[0] = -1;
        glGetIntegerv(0x84E0, held);
        value(" active", (DWORD)held[0]);
        active(0x84C0);
    }
}

/* 8 個の単位の座標を読むプログラムの、有効な属性の並び。 */
static void listed(void) {
    DWORD program = built("void main() { gl_TexCoord[0] = gl_MultiTexCoord0 + gl_MultiTexCoord5 + gl_MultiTexCoord2 + gl_MultiTexCoord7 + gl_MultiTexCoord1;\n"
                          "gl_FrontColor = gl_Color + gl_MultiTexCoord3 + gl_MultiTexCoord6 + gl_MultiTexCoord4; gl_Position = gl_Vertex; }\n",
                          "void main() { gl_FragColor = gl_Color + gl_TexCoord[0]; }\n");
    static int count, length, size;
    static DWORD type;
    static char name[64];
    int i, at;
    count = 0;
    get_program(program, 0x8B89, &count);
    value("attributes", (DWORD)count);
    for (i = 0; i < count && i < 16; i++) {
        length = 0;
        for (at = 0; at < 64; at++) {
            ((volatile char *)name)[at] = 0;
        }
        active_attrib(program, (DWORD)i, 64, &length, &size, &type, name);
        line(name, type);
    }
}

static void shaded(void) {
    DWORD program = built("void main() { gl_TexCoord[0] = gl_MultiTexCoord7; gl_TexCoord[7] = gl_MultiTexCoord3; gl_Position = gl_Vertex; }\n",
                          "uniform sampler2D a; uniform sampler2D b; void main() { gl_FragColor = vec4(texture2D(a, gl_TexCoord[0].st).rg, gl_TexCoord[7].s, 1.0) + texture2D(b, gl_TexCoord[7].st) * 0.25; }\n");
    static const int WHICH[][2] = {{0, 1}, {7, 3}, {31, 2}};
    int i;
    use_program(program);
    multi(0x84C7, 0.25f, 0.75f);
    multi(0x84C3, 0.75f, 0.25f);
    for (i = 0; i < 3; i++) {
        uniform_1i(location_of(program, "a"), WHICH[i][0]);
        uniform_1i(location_of(program, "b"), WHICH[i][1]);
        line("uniform error", glGetError());
        square();
        pixel(32, 32);
    }
    sampler_units(program);
    use_program(0);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    int i, count;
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
        queries();
        switching();
        per_unit();
        for (i = 0; i < 8; i++) {
            bound(i);
        }
        active(0x84C0);
        for (count = 1; count <= 8; count++) {
            combined(0x2100, count);
        }
        combined(0x0104, 3);
        combined(0x2101, 5);
        shaded();
        listed();
        beyond(8);
        beyond(31);
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2units: exit\r\n");
    ExitProcess(42);
}
