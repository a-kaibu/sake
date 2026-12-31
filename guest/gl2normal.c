/*
 * 法線 gl_Normal と法線の行列 gl_NormalMatrix を読むシェーダーの、描いた画素と一覧と場所を確かめる。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

/* 法線と法線の行列を読む組。頂点の段と画素の段の順。 */
#define SPREAD "vec4 spread(float v) { return vec4(fract(v), fract(v * 256.0), fract(v * 65536.0), 1.0); }\n"
#define COLUMN(at, row) \
    {"varying float held;\nvoid main() { vec3 made = gl_NormalMatrix * vec3(" at "); held = made." row " * 0.125 + 0.5; gl_Position = gl_Vertex; }\n", \
     SPREAD "varying float held;\nvoid main() { gl_FragColor = spread(held); }\n"}

static const char *const CASES[][2] = {
    {"varying vec3 tone;\nvoid main() { tone = gl_Normal * 0.5 + 0.5; gl_Position = gl_Vertex; }\n",
     "varying vec3 tone;\nvoid main() { gl_FragColor = vec4(tone, 1.0); }\n"},
    {"attribute float own;\nuniform float lead;\nvarying vec3 tone;\nvoid main() { tone = gl_NormalMatrix * gl_Normal * lead + own; gl_Position = ftransform(); }\n",
     "varying vec3 tone;\nvoid main() { gl_FragColor = vec4(tone, 1.0); }\n"},
    COLUMN("1.0, 0.0, 0.0", "x"), COLUMN("1.0, 0.0, 0.0", "y"), COLUMN("1.0, 0.0, 0.0", "z"),
    COLUMN("0.0, 1.0, 0.0", "x"), COLUMN("0.0, 1.0, 0.0", "y"), COLUMN("0.0, 1.0, 0.0", "z"),
    COLUMN("0.0, 0.0, 1.0", "x"), COLUMN("0.0, 0.0, 1.0", "y"), COLUMN("0.0, 0.0, 1.0", "z"),
    /* 固定の行列と属性の一覧の順。 */
    {"varying vec4 tone;\nvoid main() { tone = gl_Color + gl_MultiTexCoord0 + gl_MultiTexCoord1 + vec4(gl_NormalMatrix * gl_Normal, 1.0); tone += gl_ProjectionMatrix * tone + gl_ModelViewMatrix * tone; gl_Position = gl_ModelViewProjectionMatrix * gl_Vertex; }\n",
     "varying vec4 tone;\nvoid main() { gl_FragColor = tone; }\n"},
    {"varying vec3 tone;\nvoid main() { tone = gl_NormalMatrix * vec3(1.0); gl_Position = gl_ModelViewMatrix * gl_Vertex; }\n",
     "varying vec3 tone;\nvoid main() { gl_FragColor = vec4(tone, 1.0); }\n"},
};

/* 場所を尋ねる名前。 */
static const char *const ASKED[] = {"gl_NormalMatrix", "gl_Normal", "lead"};

/* 名前、戻り値、引数。 */
#define ACTIVE(f)                                                                                                         \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))                                        \
    f(active_uniform, "glGetActiveUniform", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name)) \
    f(active_attrib, "glGetActiveAttrib", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name)) \
    f(uniform_1f, "glUniform1f", void, (int location, float held)) \
    f(uniform_4fv, "glUniform4fv", void, (int location, int count, const float *held))

ACTIVE(DECLARE)
#define FIND_ONE(pointer, name, result, arguments)                    \
    pointer = (result(WINAPI *) arguments)wglGetProcAddress(name);    \
    line(name, pointer != NULL);                                      \
    all = all && pointer != NULL;

static int found(void) {
    int all = 1;
    ACTIVE(FIND_ONE)
    return all;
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

typedef void(WINAPI *ask)(DWORD, DWORD, int, int *, int *, DWORD *, char *);

static void one(ask asked, DWORD program, DWORD index, int room) {
    static char name[64];
    static int length, size;
    static DWORD type;
    int i;
    for (i = 0; i < 63; i++) {
        ((volatile char *)name)[i] = '#';
    }
    name[63] = 0;
    length = 0x7777;
    size = 0x7777;
    type = 0x7777;
    asked(program, index, room, &length, &size, &type, name);
    value(name, type);
    line(" size", (DWORD)size);
    line(" length", (DWORD)length);
}

static void list(DWORD program) {
    static int uniforms, attributes;
    int i;
    program_is("uniforms", program, 0x8B86);
    program_is("uniform length", program, 0x8B87);
    program_is("attributes", program, 0x8B89);
    program_is("attribute length", program, 0x8B8A);
    uniforms = 0;
    attributes = 0;
    get_program(program, 0x8B86, &uniforms);
    get_program(program, 0x8B89, &attributes);
    for (i = 0; i < uniforms && i < 32; i++) {
        line("uniform", (DWORD)i);
        one(active_uniform, program, (DWORD)i, 64);
    }
    for (i = 0; i < attributes && i < 32; i++) {
        line("attribute", (DWORD)i);
        one(active_attrib, program, (DWORD)i, 64);
    }
}


static void pixel(int x, int y) {
    static DWORD seen;
    glReadPixels(x, y, 1, 1, 0x1908, 0x1401, &seen);
    value("seen", seen & 0x00FFFFFFu);
}

/* モデルビューの行列。回して、伸ばして、ずらしたものと、射影を含まないもの。 */
static void placed(int which) {
    static const float SKEW[16] = {0.5f, 0.1f, 0.3f, 0.0f, -0.7f, 1.3f, 0.2f, 0.0f, 0.4f, -0.2f, 0.9f, 0.0f, 0.1f, 0.2f, 0.3f, 1.0f};
    glMatrixMode(0x1700);
    glLoadIdentity();
    if (which == 0) {
        glRotatef(30.0f, 1.0f, 2.0f, 3.0f);
        glScalef(2.0f, 0.5f, 3.0f);
    } else if (which == 1) {
        glLoadMatrixf(SKEW);
    } else if (which == 2) {
        /* 回さずに、ずらして伸ばす。 */
        glTranslatef(0.3f, -0.1f, 0.2f);
        glScalef(3.0f, 0.7f, 1.3f);
    } else if (which == 3) {
        glRotatef(37.0f, 0.0f, 0.0f, 1.0f);
    } else if (which == 4) {
        glRotatef(53.0f, 2.0f, -1.0f, 1.0f);
        glScalef(1.7f, 1.7f, 1.7f);
    } else {
        /* 下の行が 0 0 0 1 でない行列。 */
        static float bent[16];
        int i;
        for (i = 0; i < 16; i++) {
            ((volatile float *)bent)[i] = SKEW[i];
        }
        bent[3] = 0.25f;
        bent[11] = -0.5f;
        glLoadMatrixf(bent);
    }
}

/* モデルビューの行列の語を書き出す。 */
static void matrix(int which) {
    static union {
        float held[16];
        DWORD words[16];
    } read;
    int i;
    placed(which);
    glGetFloatv(0x0BA6, read.held);
    line("placed", (DWORD)which);
    for (i = 0; i < 16; i++) {
        value("m", read.words[i]);
    }
}

/* 法線を変えながら四角形を描いて画素を読む。 */
static void drawn(DWORD program, int which) {
    static const int AT[3][2] = {{8, 8}, {32, 32}, {56, 56}};
    int i;
    use_program(program);
    uniform_1f(location_of(program, "lead"), 1.0f);
    placed(which);
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glNormal3f(0.25f, -0.5f, 0.75f);
    glVertex2f(-1.0f, -1.0f);
    glVertex2f(1.0f, -1.0f);
    glNormal3f(-1.0f, 1.0f, 0.125f);
    glVertex2f(1.0f, 1.0f);
    glVertex2f(-1.0f, 1.0f);
    glEnd();
    for (i = 0; i < 3; i++) {
        pixel(AT[i][0], AT[i][1]);
    }
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD program;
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
        int at;
        glViewport(0, 0, 64, 64);
        for (at = 0; at < 6; at++) {
            /* 4 番 (回してから同じ比で伸ばす) の行列の語は、固定の行列の計算の測定 (docs/measured/opengl32.md) に分ける。 */
            if (at != 4) {
                matrix(at);
            }
        }
        for (i = 0; i < (int)(sizeof CASES / sizeof CASES[0]); i++) {
            line("case", (DWORD)i);
            program = built(CASES[i][0], CASES[i][1]);
            list(program);
            for (at = 0; at < (int)(sizeof ASKED / sizeof ASKED[0]); at++) {
                line(ASKED[at], (DWORD)(location_of(program, ASKED[at]) == -1));
            }
            for (at = 0; at < 6; at++) {
                drawn(program, at);
            }
        }
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2normal: exit\r\n");
    ExitProcess(42);
}
