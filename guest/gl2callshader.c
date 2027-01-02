/*
 * シェーダーとプログラムと属性の配列の関数 (コアと ARB の名前)。値と番地の受け渡しを、問い合わせの答えで確かめる。
 * x64 では番地と大きさが 8 バイトで、5 つ目からの引数はスタックで渡る。
 */
#include "glcallsetup.h"

typedef DWORD(WINAPI *Make)(DWORD type);
typedef DWORD(WINAPI *New)(void);
typedef void(WINAPI *One)(DWORD name);
typedef void(WINAPI *Two)(DWORD a, DWORD b);
typedef BYTE(WINAPI *Is)(DWORD name);
typedef void(WINAPI *Source)(DWORD shader, int count, const char *const *texts, const int *lengths);
typedef void(WINAPI *Held)(DWORD name, DWORD which, int *out);
typedef void(WINAPI *Log)(DWORD name, int size, int *length, char *out);
typedef void(WINAPI *Attached)(DWORD program, int size, int *count, DWORD *out);
typedef void(WINAPI *Bind)(DWORD program, DWORD index, const char *name);
typedef void(WINAPI *Active)(DWORD program, DWORD index, int size, int *length, int *count, DWORD *type, char *name);
typedef int(WINAPI *Locate)(DWORD program, const char *name);
typedef void(WINAPI *Floats)(DWORD program, int at, float *out);
typedef void(WINAPI *Ints)(DWORD program, int at, int *out);
typedef DWORD(WINAPI *Handle)(DWORD which);
typedef void(WINAPI *Pointer)(DWORD index, int size, DWORD type, BYTE normalized, int stride, const void *data);
typedef void(WINAPI *Where)(DWORD index, DWORD which, void **out);
typedef void(WINAPI *Doubles)(DWORD index, DWORD which, double *out);
typedef void(WINAPI *Singles)(DWORD index, DWORD which, float *out);
typedef void(WINAPI *Integers)(DWORD index, DWORD which, int *out);
typedef const char *(WINAPI *Indexed)(DWORD name, DWORD index);
typedef void(WINAPI *Depth)(float depth);

IMPORT void *WINAPI wglGetDefaultProcAddress(const char *name);

static const char VERTEX[] = "#version 110\nattribute vec4 place;\nuniform float scale;\n"
                             "void main() { gl_Position = place * scale; }";
static const char FRAGMENT[] = "#version 110\nvoid main() { gl_FragColor = vec4(1.0); }";

/* 書いた語の数と中身。 */
static int written[8];
static char text[256];

static void shown(const char *name) {
    int i;
    ints(name, written, 8);
    put(text);
    put("|\r\n");
    for (i = 0; i < 8; i++) {
        written[i] = 0;
    }
    text[0] = 0;
}

/* プログラムに画素の段を付ける。引数は、作る・置く・訳す・付ける関数の名前。 */
static void painted(DWORD program, const char *make, const char *place, const char *compile, const char *attach) {
    const char *colors = FRAGMENT;
    DWORD pixel = ((Make)wglGetProcAddress(make))(0x8B30);
    ((Source)wglGetProcAddress(place))(pixel, 1, &colors, NULL);
    ((One)wglGetProcAddress(compile))(pixel);
    ((Two)wglGetProcAddress(attach))(program, pixel);
}

static void plain(void) {
    const char *source = VERTEX;
    DWORD shader = 0;
    DWORD program = 0;
    WITH(Make, glCreateShader) shader = glCreateShader(0x8B31);
    WITH(Is, glIsShader) written[0] = glIsShader(shader);
    WITH(Source, glShaderSource) glShaderSource(shader, 1, &source, NULL);
    WITH(Log, glGetShaderSource) glGetShaderSource(shader, sizeof text, written, text);
    WITH(One, glCompileShader) glCompileShader(shader);
    WITH(Held, glGetShaderiv) glGetShaderiv(shader, 0x8B81, written);
    WITH(Log, glGetShaderInfoLog) glGetShaderInfoLog(shader, sizeof text, written, text);
    WITH(New, glCreateProgram) program = glCreateProgram();
    WITH(Is, glIsProgram) written[0] = glIsProgram(program);
    WITH(Two, glAttachShader) glAttachShader(program, shader);
    WITH(Attached, glGetAttachedShaders) glGetAttachedShaders(program, 4, written, (DWORD *)written + 1);
    painted(program, "glCreateShader", "glShaderSource", "glCompileShader", "glAttachShader");
    WITH(Bind, glBindAttribLocation) glBindAttribLocation(program, 3, "place");
    WITH(One, glLinkProgram) glLinkProgram(program);
    WITH(Held, glGetProgramiv) glGetProgramiv(program, 0x8B82, written);
    WITH(Log, glGetProgramInfoLog) glGetProgramInfoLog(program, sizeof text, written, text);
    WITH(One, glValidateProgram) glValidateProgram(program);
    WITH(One, glUseProgram) glUseProgram(program);
    WITH(Active, glGetActiveAttrib) glGetActiveAttrib(program, 0, sizeof text, written, written + 1, (DWORD *)written + 2, text);
    WITH(Active, glGetActiveUniform) glGetActiveUniform(program, 0, sizeof text, written, written + 1, (DWORD *)written + 2, text);
    WITH(Locate, glGetAttribLocation) written[0] = glGetAttribLocation(program, "place");
    WITH(Locate, glGetUniformLocation) written[0] = glGetUniformLocation(program, "scale");
    WITH(Floats, glGetUniformfv) glGetUniformfv(program, 0, (float *)written);
    WITH(Ints, glGetUniformiv) glGetUniformiv(program, 0, written);
    WITH(Two, glDetachShader) glDetachShader(program, shader);
    WITH(One, glUseProgram) glUseProgram(0);
    WITH(One, glDeleteShader) glDeleteShader(shader);
    WITH(One, glDeleteProgram) glDeleteProgram(program);
}

static void arb(void) {
    const char *source = VERTEX;
    DWORD shader = 0;
    DWORD program = 0;
    WITH(Make, glCreateShaderObjectARB) shader = glCreateShaderObjectARB(0x8B31);
    WITH(Source, glShaderSourceARB) glShaderSourceARB(shader, 1, &source, NULL);
    WITH(Log, glGetShaderSourceARB) glGetShaderSourceARB(shader, sizeof text, written, text);
    WITH(One, glCompileShaderARB) glCompileShaderARB(shader);
    WITH(Held, glGetObjectParameterivARB) glGetObjectParameterivARB(shader, 0x8B81, written);
    WITH(Log, glGetInfoLogARB) glGetInfoLogARB(shader, sizeof text, written, text);
    WITH(New, glCreateProgramObjectARB) program = glCreateProgramObjectARB();
    WITH(Two, glAttachObjectARB) glAttachObjectARB(program, shader);
    painted(program, "glCreateShaderObjectARB", "glShaderSourceARB", "glCompileShaderARB", "glAttachObjectARB");
    WITH(Bind, glBindAttribLocationARB) glBindAttribLocationARB(program, 4, "place");
    WITH(One, glLinkProgramARB) glLinkProgramARB(program);
    WITH(One, glValidateProgramARB) glValidateProgramARB(program);
    WITH(One, glUseProgramObjectARB) glUseProgramObjectARB(program);
    WITH(Handle, glGetHandleARB) written[0] = (int)glGetHandleARB(0x8B40);
    WITH(Active, glGetActiveAttribARB) glGetActiveAttribARB(program, 0, sizeof text, written, written + 1, (DWORD *)written + 2, text);
    WITH(Active, glGetActiveUniformARB) glGetActiveUniformARB(program, 0, sizeof text, written, written + 1, (DWORD *)written + 2, text);
    WITH(Locate, glGetAttribLocationARB) written[0] = glGetAttribLocationARB(program, "place");
    WITH(Locate, glGetUniformLocationARB) written[0] = glGetUniformLocationARB(program, "scale");
    WITH(Floats, glGetUniformfvARB) glGetUniformfvARB(program, 0, (float *)written);
    WITH(Ints, glGetUniformivARB) glGetUniformivARB(program, 0, written);
    WITH(Is, glIsProgramARB) written[0] = glIsProgramARB(program);
    WITH(Held, glGetProgramivARB) glGetProgramivARB(0x8620, 0x8627, written);
    WITH(One, glUseProgramObjectARB) glUseProgramObjectARB(0);
    WITH(One, glDeleteObjectARB) glDeleteObjectARB(shader);
    WITH(One, glDeleteObjectARB) glDeleteObjectARB(program);
}

/* 属性の配列の番地と、問い合わせの三つの型 (コアと ARB の名前)。 */
static void arrays(void) {
    static const float data[4] = {1.0f, 2.0f, 3.0f, 4.0f};
    WITH(One, glEnableVertexAttribArray) glEnableVertexAttribArray(5);
    WITH(Pointer, glVertexAttribPointer) glVertexAttribPointer(5, 3, 0x1406, 1, 16, data);
    WITH(Where, glGetVertexAttribPointerv) {
        void *at = NULL;
        glGetVertexAttribPointerv(5, 0x8645, &at);
        written[0] = at == (const void *)data;
    }
    WITH(Integers, glGetVertexAttribiv) glGetVertexAttribiv(5, 0x8624, written);
    WITH(Singles, glGetVertexAttribfv) glGetVertexAttribfv(5, 0x8625, (float *)written);
    WITH(Doubles, glGetVertexAttribdv) glGetVertexAttribdv(5, 0x8623, (double *)written);
    WITH(One, glDisableVertexAttribArray) glDisableVertexAttribArray(5);
    WITH(One, glEnableVertexAttribArrayARB) glEnableVertexAttribArrayARB(6);
    WITH(Pointer, glVertexAttribPointerARB) glVertexAttribPointerARB(6, 2, 0x1402, 0, 8, data);
    WITH(Where, glGetVertexAttribPointervARB) {
        void *at = NULL;
        glGetVertexAttribPointervARB(6, 0x8645, &at);
        written[0] = at == (const void *)data;
    }
    WITH(Integers, glGetVertexAttribivARB) glGetVertexAttribivARB(6, 0x8624, written);
    WITH(Singles, glGetVertexAttribfvARB) glGetVertexAttribfvARB(6, 0x8625, (float *)written);
    WITH(Doubles, glGetVertexAttribdvARB) glGetVertexAttribdvARB(6, 0x8623, (double *)written);
    WITH(One, glDisableVertexAttribArrayARB) glDisableVertexAttribArrayARB(6);
    WITH(Indexed, glGetStringi) written[0] = glGetStringi(0x1F03, 0) != NULL;
    WITH(Depth, glClearDepthf) glClearDepthf(0.25f);
    glGetFloatv(0x0B73, (float *)written);
    shown("depth");
}

/* 画素の段だけのプログラムの、一様変数。 */
static void alone(void) {
    const char *source = "#version 110\nuniform vec4 tint;\nvoid main() { gl_FragColor = tint; }";
    DWORD shader = ((Make)wglGetProcAddress("glCreateShader"))(0x8B30);
    DWORD program = ((New)wglGetProcAddress("glCreateProgram"))();
    ((Source)wglGetProcAddress("glShaderSource"))(shader, 1, &source, NULL);
    ((One)wglGetProcAddress("glCompileShader"))(shader);
    ((Two)wglGetProcAddress("glAttachShader"))(program, shader);
    ((One)wglGetProcAddress("glLinkProgram"))(program);
    WITH(Held, glGetProgramiv) glGetProgramiv(program, 0x8B82, written);
    WITH(Held, glGetProgramiv) glGetProgramiv(program, 0x8B86, written);
    WITH(Active, glGetActiveUniform) glGetActiveUniform(program, 0, sizeof text, written, written + 1, (DWORD *)written + 2, text);
    WITH(Locate, glGetUniformLocation) written[0] = glGetUniformLocation(program, "tint");
    ((One)wglGetProcAddress("glDeleteShader"))(shader);
    ((One)wglGetProcAddress("glDeleteProgram"))(program);
}

void entry(void) {
    open_gl("gl2callshader");
    line("default", wglGetDefaultProcAddress("glCreateShader") != NULL);
    line("proc", wglGetProcAddress("glCreateShader") != NULL);
    line("default table", wglGetDefaultProcAddress("glColorTableEXT") != NULL);
    line("default range", wglGetDefaultProcAddress("glDrawRangeElementsWIN") != NULL);
    line("default hint", wglGetDefaultProcAddress("glAddSwapHintRectWIN") != NULL);
    plain();
    arb();
    arrays();
    alone();
    put("gl2callshader: exit\r\n");
    ExitProcess(42);
}
