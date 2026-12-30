/*
 * 有効な一様変数と属性の一覧から、使われない変数がどう外れるかを確かめる。場所が -1 かどうかも書き出す。Windows の互換パックで測る。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2program.h"

/* 使われない変数の外れ方を見る組。頂点の段と画素の段の順。 */
static const char *const CASES[][2] = {
    /* 呼ばない関数だけが読むものと、呼ぶ関数が読むもの。 */
    {"uniform float kept;\nuniform float lost;\nfloat never() { return lost; }\nfloat once() { return kept; }\n"
     "void main() { gl_Position = gl_Vertex * once(); }\n",
     "void main() { gl_FragColor = vec4(1.0); }\n"},
    /* 0 を掛ける、使わない局所の変数へ入れる、通らない枝で読む。 */
    {"uniform float zeroed;\nuniform float stored;\nuniform float skipped;\n"
     "void main() { float held = stored; vec4 place = gl_Vertex + vec4(zeroed * 0.0); if (false) { place.x = skipped; } gl_Position = place; }\n",
     "void main() { gl_FragColor = vec4(1.0); }\n"},
    /* 両方の段が読むものと、片方だけが宣言するもの。 */
    {"uniform float zeta;\nuniform float shared;\nuniform float unread;\nvoid main() { gl_Position = gl_Vertex * zeta * shared; }\n",
     "uniform float alpha;\nuniform float shared;\nuniform float unread;\nvoid main() { gl_FragColor = vec4(alpha, shared, 0.0, 1.0); }\n"},
    /* 配列の一部だけを読むもの。 */
    {"uniform float middle[4];\nuniform float first[4];\nuniform float walked[4];\n"
     "void main() { float sum = first[0]; for (int i = 0; i < 2; i++) { sum += walked[i]; } gl_Position = gl_Vertex * (sum + middle[1]); }\n",
     "void main() { gl_FragColor = vec4(1.0); }\n"},
    /* 画素の段が読まない varying へだけ渡る属性と一様変数。 */
    {"attribute float read;\nattribute float passed;\nattribute float declared;\nuniform float carried;\nvarying float out_read;\nvarying float out_lost;\n"
     "void main() { out_read = read; out_lost = passed + carried; gl_Position = gl_Vertex; }\n",
     "varying float out_read;\nvarying float out_lost;\nvoid main() { gl_FragColor = vec4(out_read); }\n"},
    /* 書き替えられて消える読み出し。 */
    {"uniform float replaced;\nuniform float branch;\nuniform float which;\nvoid main() { float held = replaced; held = 1.0; gl_Position = which > 0.5 ? gl_Vertex * held : gl_Vertex * branch; }\n",
     "void main() { gl_FragColor = vec4(1.0); }\n"},
    /* 組み込みの行列と色。 */
    {"varying vec4 tone;\nvoid main() { tone = gl_Color; gl_Position = ftransform(); }\n",
     "uniform vec4 tint;\nvarying vec4 tone;\nvoid main() { gl_FragColor = tint * tone; }\n"},
    {"void main() { gl_Position = gl_ModelViewProjectionMatrix * gl_Vertex; }\n",
     "void main() { gl_FragColor = vec4(1.0); }\n"},
    /* 型の番号。 */
    {"uniform vec2 two;\nuniform vec3 three;\nuniform vec4 four;\nuniform mat2 small;\nuniform mat3 middle;\nuniform mat4 large;\n"
     "attribute vec2 pair;\nattribute vec3 triple;\n"
     "void main() { vec3 kept = middle * three + triple + vec3(small * (two + pair), 0.0); gl_Position = large * four + vec4(kept, 0.0); }\n",
     "uniform sampler2D image;\nvoid main() { gl_FragColor = texture2D(image, vec2(0.5)); }\n"},
    /* 値の分からない添字と、抜ける回の分からない繰り返し。 */
    {"uniform float table[5];\nuniform float chosen;\nuniform float walked[6];\nuniform float bound;\n"
     "void main() { float sum = table[int(chosen)]; for (int i = 0; i < 6; i++) { if (float(i) >= bound) { break; } sum += walked[i]; } gl_Position = gl_Vertex * sum; }\n",
     "void main() { gl_FragColor = vec4(1.0); }\n"},
    /* 組み込みの属性と利用者の属性の順。 */
    {"attribute float own;\nvarying vec4 tone;\nvoid main() { gl_Position = gl_Vertex * own; tone = gl_Color; }\n",
     "varying vec4 tone;\nvoid main() { gl_FragColor = tone; }\n"},
    /* 利用者の一様変数と組み込みの行列の順。 */
    {"uniform float lead;\nvoid main() { gl_Position = ftransform() * lead; }\n",
     "void main() { gl_FragColor = vec4(1.0); }\n"},
};

/* 場所を尋ねる名前。 */
static const char *const ASKED[] = {"lost", "kept", "zeroed", "stored", "skipped", "unread", "alpha", "middle[0]", "middle[3]", "walked[3]",
                                    "carried", "replaced", "branch"};

/* 名前、戻り値、引数。 */
#define ACTIVE(f)                                                                                                         \
    f(location_of, "glGetUniformLocation", int, (DWORD program, const char *name))                                        \
    f(active_uniform, "glGetActiveUniform", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name)) \
    f(active_attrib, "glGetActiveAttrib", void, (DWORD program, DWORD index, int room, int *length, int *size, DWORD *type, char *name))  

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
        for (i = 0; i < (int)(sizeof CASES / sizeof CASES[0]); i++) {
            line("case", (DWORD)i);
            program = built(CASES[i][0], CASES[i][1]);
            list(program);
            for (at = 0; at < (int)(sizeof ASKED / sizeof ASKED[0]); at++) {
                line(ASKED[at], (DWORD)(location_of(program, ASKED[at]) == -1));
            }
        }
        /* 名前の入り切らない大きさと、誤った引数。 */
        program = built(CASES[3][0], CASES[3][1]);
        one(active_uniform, program, 1, 4);
        one(active_uniform, program, 1, 1);
        one(active_uniform, program, 1, 0);
        one(active_uniform, program, 1, -1);
        one(active_uniform, program, 3, 64);
        one(active_attrib, program, 1, 64);
        one(active_uniform, 0, 0, 64);
        one(active_uniform, 99, 0, 64);
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2active: exit\r\n");
    ExitProcess(42);
}
