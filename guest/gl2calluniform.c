/*
 * glUniform の全ての形 (コアと ARB の名前)。値の受け渡しを、書いた一様変数の値で確かめる。x64 では小数が XMM レジスタで渡る。
 */
#include "glcallsetup.h"
typedef void(WINAPI *U1f)(int at, float x);
typedef void(WINAPI *U1fv)(int at, int count, const float *v);
typedef void(WINAPI *U1i)(int at, int x);
typedef void(WINAPI *U1iv)(int at, int count, const int *v);
typedef void(WINAPI *U2f)(int at, float x, float y);
typedef void(WINAPI *U2fv)(int at, int count, const float *v);
typedef void(WINAPI *U2i)(int at, int x, int y);
typedef void(WINAPI *U2iv)(int at, int count, const int *v);
typedef void(WINAPI *U3f)(int at, float x, float y, float z);
typedef void(WINAPI *U3fv)(int at, int count, const float *v);
typedef void(WINAPI *U3i)(int at, int x, int y, int z);
typedef void(WINAPI *U3iv)(int at, int count, const int *v);
typedef void(WINAPI *U4f)(int at, float x, float y, float z, float w);
typedef void(WINAPI *U4fv)(int at, int count, const float *v);
typedef void(WINAPI *U4i)(int at, int x, int y, int z, int w);
typedef void(WINAPI *U4iv)(int at, int count, const int *v);
typedef void(WINAPI *Um)(int at, int count, BYTE transpose, const float *v);

typedef DWORD(WINAPI *Make)(DWORD type);
typedef void(WINAPI *Source)(DWORD shader, int count, const char *const *texts, const int *lengths);
typedef void(WINAPI *One)(DWORD name);
typedef void(WINAPI *Two)(DWORD program, DWORD shader);
typedef DWORD(WINAPI *New)(void);
typedef int(WINAPI *Locate)(DWORD program, const char *name);
typedef void(WINAPI *Value)(DWORD program, int at, float *out);

static DWORD program;
static int at;
static Locate locate_of;
static Value value_of;

static const char VERTEX[] = "#version 120\nuniform float f1;\nuniform vec2 f2;\nuniform vec3 f3;\nuniform vec4 f4;\nuniform int i1;\nuniform ivec2 i2;\nuniform ivec3 i3;\nuniform ivec4 i4;\nuniform mat2 m2;\nuniform mat3 m3;\nuniform mat4 m4;\nuniform mat2x3 m2x3;\nuniform mat3x2 m3x2;\nuniform mat2x4 m2x4;\nuniform mat4x2 m4x2;\nuniform mat3x4 m3x4;\nuniform mat4x3 m4x3;\nvoid main() { gl_Position = vec4(f1 + f2.x + f2.y + f3.x + f3.z + f4.x + f4.w + float(i1) + float(i2.y) + float(i3.z) + float(i4.w) + m2[0].x + m2[1].y + m3[0].x + m3[1].y + m4[0].x + m4[1].y + m2x3[0].x + m2x3[1].y + m3x2[0].x + m3x2[1].y + m2x4[0].x + m2x4[1].y + m4x2[0].x + m4x2[1].y + m3x4[0].x + m3x4[1].y + m4x3[0].x + m4x3[1].y); }";

static int locate(const char *name) {
    return locate_of(program, name);
}

static void build(void) {
    const char *source = VERTEX;
    DWORD shader = 0;
    WITH(New, glCreateProgram) program = glCreateProgram();
    WITH(Make, glCreateShader) shader = glCreateShader(0x8B31);
    WITH(Source, glShaderSource) glShaderSource(shader, 1, &source, NULL);
    WITH(One, glCompileShader) glCompileShader(shader);
    WITH(Two, glAttachShader) glAttachShader(program, shader);
    WITH(One, glLinkProgram) glLinkProgram(program);
    WITH(One, glUseProgram) glUseProgram(program);
    locate_of = (Locate)load("glGetUniformLocation");
    value_of = (Value)load("glGetUniformfv");
    if (locate_of == NULL || value_of == NULL) {
        ExitProcess(1);
    }
}

static void shown(const char *name) {
    float held[16];
    int i;
    for (i = 0; i < 16; i++) {
        held[i] = 0;
    }
    if (value_of != NULL && at >= 0) {
        value_of(program, at, held);
    }
    line("location", (DWORD)at);
    floats(name, held, 16);
}

static void calls0(void) {
    at = locate("f1"); WITH(U1f, glUniform1f) glUniform1f(at, 4.25f);
    at = locate("f1"); { static const float v[] = {7.25f}; WITH(U1fv, glUniform1fv) glUniform1fv(at, 1, v); }
    at = locate("i1"); WITH(U1i, glUniform1i) glUniform1i(at, 10);
    at = locate("i1"); { static const int v[] = {13}; WITH(U1iv, glUniform1iv) glUniform1iv(at, 1, v); }
    at = locate("f2"); WITH(U2f, glUniform2f) glUniform2f(at, 16.25f, -23.25f);
    at = locate("f2"); { static const float v[] = {19.25f, -26.25f}; WITH(U2fv, glUniform2fv) glUniform2fv(at, 1, v); }
    at = locate("i2"); WITH(U2i, glUniform2i) glUniform2i(at, 22, -29);
    at = locate("i2"); { static const int v[] = {25, -32}; WITH(U2iv, glUniform2iv) glUniform2iv(at, 1, v); }
    at = locate("f3"); WITH(U3f, glUniform3f) glUniform3f(at, 28.25f, -35.25f, 1.25f);
    at = locate("f3"); { static const float v[] = {31.25f, -38.25f, 4.25f}; WITH(U3fv, glUniform3fv) glUniform3fv(at, 1, v); }
    at = locate("i3"); WITH(U3i, glUniform3i) glUniform3i(at, 34, -41, 7);
    at = locate("i3"); { static const int v[] = {37, -3, 10}; WITH(U3iv, glUniform3iv) glUniform3iv(at, 1, v); }
    at = locate("f4"); WITH(U4f, glUniform4f) glUniform4f(at, 40.25f, -6.25f, 13.25f, -20.25f);
    at = locate("f4"); { static const float v[] = {2.25f, -9.25f, 16.25f, -23.25f}; WITH(U4fv, glUniform4fv) glUniform4fv(at, 1, v); }
    at = locate("i4"); WITH(U4i, glUniform4i) glUniform4i(at, 5, -12, 19, -26);
    at = locate("i4"); { static const int v[] = {8, -15, 22, -29}; WITH(U4iv, glUniform4iv) glUniform4iv(at, 1, v); }
    at = locate("m2"); { static const float v[] = {11.25f, -18.25f, 25.25f, -32.25f}; WITH(Um, glUniformMatrix2fv) glUniformMatrix2fv(at, 1, 0, v); }
    at = locate("m2"); { static const float v[] = {14.25f, -21.25f, 28.25f, -35.25f}; WITH(Um, glUniformMatrix2fv) glUniformMatrix2fv(at, 1, 1, v); }
    at = locate("m3"); { static const float v[] = {17.25f, -24.25f, 31.25f, -38.25f, 4.25f, -11.25f, 18.25f, -25.25f, 32.25f}; WITH(Um, glUniformMatrix3fv) glUniformMatrix3fv(at, 1, 0, v); }
    at = locate("m3"); { static const float v[] = {20.25f, -27.25f, 34.25f, -41.25f, 7.25f, -14.25f, 21.25f, -28.25f, 35.25f}; WITH(Um, glUniformMatrix3fv) glUniformMatrix3fv(at, 1, 1, v); }
    at = locate("m4"); { static const float v[] = {23.25f, -30.25f, 37.25f, -3.25f, 10.25f, -17.25f, 24.25f, -31.25f, 38.25f, -4.25f, 11.25f, -18.25f, 25.25f, -32.25f, 39.25f, -5.25f}; WITH(Um, glUniformMatrix4fv) glUniformMatrix4fv(at, 1, 0, v); }
    at = locate("m4"); { static const float v[] = {26.25f, -33.25f, 40.25f, -6.25f, 13.25f, -20.25f, 27.25f, -34.25f, 41.25f, -7.25f, 14.25f, -21.25f, 28.25f, -35.25f, 1.25f, -8.25f}; WITH(Um, glUniformMatrix4fv) glUniformMatrix4fv(at, 1, 1, v); }
    at = locate("m2x3"); { static const float v[] = {29.25f, -36.25f, 2.25f, -9.25f, 16.25f, -23.25f}; WITH(Um, glUniformMatrix2x3fv) glUniformMatrix2x3fv(at, 1, 0, v); }
    at = locate("m2x3"); { static const float v[] = {32.25f, -39.25f, 5.25f, -12.25f, 19.25f, -26.25f}; WITH(Um, glUniformMatrix2x3fv) glUniformMatrix2x3fv(at, 1, 1, v); }
    at = locate("m3x2"); { static const float v[] = {35.25f, -1.25f, 8.25f, -15.25f, 22.25f, -29.25f}; WITH(Um, glUniformMatrix3x2fv) glUniformMatrix3x2fv(at, 1, 0, v); }
    at = locate("m3x2"); { static const float v[] = {38.25f, -4.25f, 11.25f, -18.25f, 25.25f, -32.25f}; WITH(Um, glUniformMatrix3x2fv) glUniformMatrix3x2fv(at, 1, 1, v); }
    at = locate("m2x4"); { static const float v[] = {41.25f, -7.25f, 14.25f, -21.25f, 28.25f, -35.25f, 1.25f, -8.25f}; WITH(Um, glUniformMatrix2x4fv) glUniformMatrix2x4fv(at, 1, 0, v); }
    at = locate("m2x4"); { static const float v[] = {3.25f, -10.25f, 17.25f, -24.25f, 31.25f, -38.25f, 4.25f, -11.25f}; WITH(Um, glUniformMatrix2x4fv) glUniformMatrix2x4fv(at, 1, 1, v); }
    at = locate("m4x2"); { static const float v[] = {6.25f, -13.25f, 20.25f, -27.25f, 34.25f, -41.25f, 7.25f, -14.25f}; WITH(Um, glUniformMatrix4x2fv) glUniformMatrix4x2fv(at, 1, 0, v); }
    at = locate("m4x2"); { static const float v[] = {9.25f, -16.25f, 23.25f, -30.25f, 37.25f, -3.25f, 10.25f, -17.25f}; WITH(Um, glUniformMatrix4x2fv) glUniformMatrix4x2fv(at, 1, 1, v); }
    at = locate("m3x4"); { static const float v[] = {12.25f, -19.25f, 26.25f, -33.25f, 40.25f, -6.25f, 13.25f, -20.25f, 27.25f, -34.25f, 41.25f, -7.25f}; WITH(Um, glUniformMatrix3x4fv) glUniformMatrix3x4fv(at, 1, 0, v); }
    at = locate("m3x4"); { static const float v[] = {15.25f, -22.25f, 29.25f, -36.25f, 2.25f, -9.25f, 16.25f, -23.25f, 30.25f, -37.25f, 3.25f, -10.25f}; WITH(Um, glUniformMatrix3x4fv) glUniformMatrix3x4fv(at, 1, 1, v); }
    at = locate("m4x3"); { static const float v[] = {18.25f, -25.25f, 32.25f, -39.25f, 5.25f, -12.25f, 19.25f, -26.25f, 33.25f, -40.25f, 6.25f, -13.25f}; WITH(Um, glUniformMatrix4x3fv) glUniformMatrix4x3fv(at, 1, 0, v); }
    at = locate("m4x3"); { static const float v[] = {21.25f, -28.25f, 35.25f, -1.25f, 8.25f, -15.25f, 22.25f, -29.25f, 36.25f, -2.25f, 9.25f, -16.25f}; WITH(Um, glUniformMatrix4x3fv) glUniformMatrix4x3fv(at, 1, 1, v); }
    at = locate("f1"); WITH(U1f, glUniform1fARB) glUniform1fARB(at, 24.25f);
    at = locate("f1"); { static const float v[] = {27.25f}; WITH(U1fv, glUniform1fvARB) glUniform1fvARB(at, 1, v); }
    at = locate("i1"); WITH(U1i, glUniform1iARB) glUniform1iARB(at, 30);
    at = locate("i1"); { static const int v[] = {33}; WITH(U1iv, glUniform1ivARB) glUniform1ivARB(at, 1, v); }
    at = locate("f2"); WITH(U2f, glUniform2fARB) glUniform2fARB(at, 36.25f, -2.25f);
    at = locate("f2"); { static const float v[] = {39.25f, -5.25f}; WITH(U2fv, glUniform2fvARB) glUniform2fvARB(at, 1, v); }
    at = locate("i2"); WITH(U2i, glUniform2iARB) glUniform2iARB(at, 1, -8);
    at = locate("i2"); { static const int v[] = {4, -11}; WITH(U2iv, glUniform2ivARB) glUniform2ivARB(at, 1, v); }
    at = locate("f3"); WITH(U3f, glUniform3fARB) glUniform3fARB(at, 7.25f, -14.25f, 21.25f);
    at = locate("f3"); { static const float v[] = {10.25f, -17.25f, 24.25f}; WITH(U3fv, glUniform3fvARB) glUniform3fvARB(at, 1, v); }
    at = locate("i3"); WITH(U3i, glUniform3iARB) glUniform3iARB(at, 13, -20, 27);
    at = locate("i3"); { static const int v[] = {16, -23, 30}; WITH(U3iv, glUniform3ivARB) glUniform3ivARB(at, 1, v); }
    at = locate("f4"); WITH(U4f, glUniform4fARB) glUniform4fARB(at, 19.25f, -26.25f, 33.25f, -40.25f);
    at = locate("f4"); { static const float v[] = {22.25f, -29.25f, 36.25f, -2.25f}; WITH(U4fv, glUniform4fvARB) glUniform4fvARB(at, 1, v); }
    at = locate("i4"); WITH(U4i, glUniform4iARB) glUniform4iARB(at, 25, -32, 39, -5);
    at = locate("i4"); { static const int v[] = {28, -35, 1, -8}; WITH(U4iv, glUniform4ivARB) glUniform4ivARB(at, 1, v); }
    at = locate("m2"); { static const float v[] = {31.25f, -38.25f, 4.25f, -11.25f}; WITH(Um, glUniformMatrix2fvARB) glUniformMatrix2fvARB(at, 1, 0, v); }
    at = locate("m2"); { static const float v[] = {34.25f, -41.25f, 7.25f, -14.25f}; WITH(Um, glUniformMatrix2fvARB) glUniformMatrix2fvARB(at, 1, 1, v); }
    at = locate("m3"); { static const float v[] = {37.25f, -3.25f, 10.25f, -17.25f, 24.25f, -31.25f, 38.25f, -4.25f, 11.25f}; WITH(Um, glUniformMatrix3fvARB) glUniformMatrix3fvARB(at, 1, 0, v); }
    at = locate("m3"); { static const float v[] = {40.25f, -6.25f, 13.25f, -20.25f, 27.25f, -34.25f, 41.25f, -7.25f, 14.25f}; WITH(Um, glUniformMatrix3fvARB) glUniformMatrix3fvARB(at, 1, 1, v); }
    at = locate("m4"); { static const float v[] = {2.25f, -9.25f, 16.25f, -23.25f, 30.25f, -37.25f, 3.25f, -10.25f, 17.25f, -24.25f, 31.25f, -38.25f, 4.25f, -11.25f, 18.25f, -25.25f}; WITH(Um, glUniformMatrix4fvARB) glUniformMatrix4fvARB(at, 1, 0, v); }
    at = locate("m4"); { static const float v[] = {5.25f, -12.25f, 19.25f, -26.25f, 33.25f, -40.25f, 6.25f, -13.25f, 20.25f, -27.25f, 34.25f, -41.25f, 7.25f, -14.25f, 21.25f, -28.25f}; WITH(Um, glUniformMatrix4fvARB) glUniformMatrix4fvARB(at, 1, 1, v); }
}

void entry(void) {
    open_gl("gl2calluniform");
    build();
    calls0();
    put("gl2calluniform: exit\r\n");
    ExitProcess(42);
}
