/*
 * glu32 の行列・投影・文字列の関数 (opengl32 の「GDI Generic」)。
 *
 * - matrix.*: gluOrtho2D・gluPerspective・gluLookAt・gluPickMatrix が今の行列に掛ける値と、何も掛けない引数。
 * - project.*: gluProject と gluUnProject の値と、失敗する行列。
 * - text.*: gluErrorString・gluErrorUnicodeStringEXT・gluGetString。
 */
#include "glbits.h"
#include "glu.h"
#include "wgl.h"

#define COUNT(list) (sizeof(list) / sizeof(list)[0])

static void word(DWORD value) {
    put(" ");
    put_hex(value);
}

static void wide_word(const double *value) {
    const volatile DWORD *parts = (const volatile DWORD *)value;
    word(parts[1]);
    put_hex(parts[0]);
}

static void close_line(void) {
    word(glGetError());
    put("\r\n");
}

/* 行列 `name` の今の値 (単精度の 16 個) と、誤り。 */
static void matrix(const char *label, DWORD name) {
    static float values[16];
    int i;
    glGetFloatv(name, values);
    put(label);
    for (i = 0; i < 16; i++) {
        word(((volatile DWORD *)values)[i]);
    }
    close_line();
}

/* 単位の行列から始める。 */
static void start(DWORD mode) {
    glMatrixMode(mode);
    glLoadIdentity();
}

static void orthos(void) {
    static const double sides[][4] = {
        {0, 640, 0, 480}, {0, 640, 480, 0}, {-1, 1, -1, 1}, {0.1, 0.7, -3.3, 1234567.875},
        {5, 5, 0, 1}, {0, 1, 2, 2}, {1e300, -1e300, 0, 1},
    };
    DWORD i;
    for (i = 0; i < COUNT(sides); i++) {
        start(0x1701);
        gluOrtho2D(sides[i][0], sides[i][1], sides[i][2], sides[i][3]);
        matrix("matrix.ortho", 0xBA7);
    }
}

static void perspectives(void) {
    static const double cases[][4] = {
        {60, 1.3333333333333333, 0.1, 100}, {45, 1, 1, 1000}, {90, 2, 0.5, 2}, {179.9, 0.5, 1, 2},
        {-60, 1, 1, 10}, {60, -1, 1, 10}, {60, 1, 10, 1}, {60, 1, -1, -10}, {60, 1, 0, 10},
        {0, 1, 1, 10}, {360, 1, 1, 10}, {180, 1, 1, 10}, {60, 0, 1, 10}, {60, 1, 5, 5},
    };
    DWORD i;
    for (i = 0; i < COUNT(cases); i++) {
        start(0x1701);
        gluPerspective(cases[i][0], cases[i][1], cases[i][2], cases[i][3]);
        matrix("matrix.perspective", 0xBA7);
    }
}

static void looks(void) {
    static const double cases[][9] = {
        {0, 0, 5, 0, 0, 0, 0, 1, 0}, {3, 4, 5, 1, 2, 3, 0, 1, 0}, {10, -7.5, 0.25, -3, 2, 8, 0.3, 0.4, 0.5},
        {1, 1, 1, 1, 1, 1, 0, 1, 0}, {0, 5, 0, 0, 0, 0, 0, 1, 0}, {0, 0, 5, 0, 0, 0, 0, 0, 0},
        {1e-20, 0, 0, 0, 0, 0, 0, 1, 0}, {1e20, 1e20, 0, 0, 0, 0, 0, 0, 1},
    };
    DWORD i;
    for (i = 0; i < COUNT(cases); i++) {
        start(0x1700);
        gluLookAt(cases[i][0], cases[i][1], cases[i][2], cases[i][3], cases[i][4], cases[i][5], cases[i][6], cases[i][7], cases[i][8]);
        matrix("matrix.look", 0xBA6);
    }
}

static void picks(void) {
    static int viewport[] = {10, 20, 640, 480};
    static const double cases[][4] = {
        {100, 100, 5, 5}, {0.5, 700.25, 3.5, 0.125}, {0, 0, 0, 5}, {0, 0, 5, 0}, {0, 0, -1, 5}, {0, 0, 5, -1},
    };
    DWORD i;
    for (i = 0; i < COUNT(cases); i++) {
        start(0x1701);
        gluPickMatrix(cases[i][0], cases[i][1], cases[i][2], cases[i][3], viewport);
        matrix("matrix.pick", 0xBA7);
    }
}

/* 掛ける順、begin と end の間、表示リスト。 */
static void orders(void) {
    static const double turned[16] = {0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1, 0, 2, 3, 4, 1};
    int viewport[] = {0, 0, 8, 8};
    start(0x1701);
    glMultMatrixd(turned);
    gluOrtho2D(0, 8, 0, 4);
    matrix("matrix.after", 0xBA7);
    start(0x1700);
    glBegin(0);
    gluOrtho2D(0, 8, 0, 4);
    gluPerspective(60, 1, 1, 10);
    gluLookAt(1, 2, 3, 0, 0, 0, 0, 1, 0);
    gluPickMatrix(1, 1, 2, 2, viewport);
    glEnd();
    matrix("matrix.inside", 0xBA6);
    glNewList(1, 0x1300);
    gluOrtho2D(0, 8, 0, 4);
    gluPerspective(60, 1, 1, 10);
    gluLookAt(1, 2, 3, 0, 0, 0, 0, 1, 0);
    matrix("matrix.compiling", 0xBA6);
    glEndList();
    start(0x1700);
    glCallList(1);
    matrix("matrix.called", 0xBA6);
}

static void projects(void) {
    static const double identity[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    static const double view[16] = {0.8, 0.1, -0.6, 0, 0, 1, 0.1, 0, 0.6, -0.1, 0.8, 0, 0.3, -1.7, -5.5, 1};
    static const double frustum[16] = {1.3, 0, 0, 0, 0, 1.7320508075688774, 0, 0, 0.1, -0.2, -1.002002002002002, -1, 0, 0, -0.2002002002002002, 0};
    static const double flat[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};
    static const double empty[16] = {0};
    static const double huge[16] = {1e200, 0, 0, 0, 0, 1e200, 0, 0, 0, 0, 1e200, 0, 0, 0, 0, 1e200};
    static const double tiny[16] = {1e-200, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    static const int viewport[] = {10, 20, 640, 480};
    static const int thin[] = {0, 0, 0, 0};
    static const double points[][3] = {{0, 0, 0}, {0.3, -0.7, 0.9}, {123.5, 456.25, -7}, {10, 20, 0.5}};
    const double *models[] = {identity, view, identity, flat, empty, huge, tiny};
    const double *projs[] = {identity, frustum, frustum, identity, identity, identity, identity};
    static double got[3];
    DWORD i;
    DWORD j;
    DWORD port;
    for (i = 0; i < COUNT(models); i++) {
        for (j = 0; j < COUNT(points); j++) {
            for (port = 0; port < 2; port++) {
                const int *at = port ? thin : viewport;
                got[0] = got[1] = got[2] = -77.0;
                put("project.to");
                word((DWORD)gluProject(points[j][0], points[j][1], points[j][2], models[i], projs[i], at, got, got + 1, got + 2));
                wide_word(got);
                wide_word(got + 1);
                wide_word(got + 2);
                close_line();
                got[0] = got[1] = got[2] = -77.0;
                put("project.from");
                word((DWORD)gluUnProject(points[j][0], points[j][1], points[j][2], models[i], projs[i], at, got, got + 1, got + 2));
                wide_word(got);
                wide_word(got + 1);
                wide_word(got + 2);
                close_line();
            }
        }
    }
}

static void narrow(const BYTE *text) {
    if (text == NULL) {
        put(" null");
    } else {
        put(" \"");
        put((const char *)text);
        put("\"");
    }
}

static void message(DWORD code) {
    const BYTE *text = gluErrorString(code);
    const WCHAR *wide = gluErrorUnicodeStringEXT(code);
    if (text == NULL && wide == NULL) {
        return;
    }
    put("text.error");
    word(code);
    narrow(text);
    word((DWORD)(text == gluErrorString(code)));
    if (wide == NULL) {
        put(" null");
    } else {
        /* GL_TESS_ERROR7 と 8 は狭い文字の文を返すので、その後のメモリは読まない。 */
        DWORD left = code == 100157 || code == 100158 ? 14 : 100;
        for (; left != 0 && *(const volatile WCHAR *)wide != 0; wide++, left--) {
            word(*wide);
        }
    }
    close_line();
}

/* 文のある番号を全て (番号の範囲を順に当たる)。 */
static void texts(void) {
    static const DWORD ranges[][2] = {{0, 8}, {0x4FE, 0x510}, {0x8030, 0x8036}, {99990, 100200}, {100200, 100320}, {100890, 100920}, {0xFFFFFFFFu, 0}};
    static const DWORD names[] = {0, 100800, 100801, 100802, 0x1F02};
    DWORD i;
    for (i = 0; i < COUNT(ranges); i++) {
        DWORD code = ranges[i][0];
        do {
            message(code);
            code++;
        } while (code != ranges[i][1] && code != 0);
    }
    for (i = 0; i < COUNT(names); i++) {
        put("text.name");
        word(names[i]);
        narrow(gluGetString(names[i]));
        close_line();
    }
}

void entry(void) {
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, 8, 8, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, 0, 0));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    orthos();
    perspectives();
    looks();
    picks();
    orders();
    projects();
    texts();
    put("glumatrix: exit\r\n");
    ExitProcess(42);
}
