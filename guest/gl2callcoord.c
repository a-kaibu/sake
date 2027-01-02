/*
 * glMultiTexCoord の全ての型の形 (コアと ARB の名前)。値の受け渡しを、その単位の今のテクスチャ座標で確かめる。x64 では小数が XMM レジスタとスタックで渡る。
 */
#include "glcallsetup.h"
typedef void(WINAPI *T1d)(DWORD unit, double s);
typedef void(WINAPI *T1dv)(DWORD unit, const double *v);
typedef void(WINAPI *T1f)(DWORD unit, float s);
typedef void(WINAPI *T1fv)(DWORD unit, const float *v);
typedef void(WINAPI *T1i)(DWORD unit, int s);
typedef void(WINAPI *T1iv)(DWORD unit, const int *v);
typedef void(WINAPI *T1s)(DWORD unit, short s);
typedef void(WINAPI *T1sv)(DWORD unit, const short *v);
typedef void(WINAPI *T2d)(DWORD unit, double s, double t);
typedef void(WINAPI *T2dv)(DWORD unit, const double *v);
typedef void(WINAPI *T2f)(DWORD unit, float s, float t);
typedef void(WINAPI *T2fv)(DWORD unit, const float *v);
typedef void(WINAPI *T2i)(DWORD unit, int s, int t);
typedef void(WINAPI *T2iv)(DWORD unit, const int *v);
typedef void(WINAPI *T2s)(DWORD unit, short s, short t);
typedef void(WINAPI *T2sv)(DWORD unit, const short *v);
typedef void(WINAPI *T3d)(DWORD unit, double s, double t, double r);
typedef void(WINAPI *T3dv)(DWORD unit, const double *v);
typedef void(WINAPI *T3f)(DWORD unit, float s, float t, float r);
typedef void(WINAPI *T3fv)(DWORD unit, const float *v);
typedef void(WINAPI *T3i)(DWORD unit, int s, int t, int r);
typedef void(WINAPI *T3iv)(DWORD unit, const int *v);
typedef void(WINAPI *T3s)(DWORD unit, short s, short t, short r);
typedef void(WINAPI *T3sv)(DWORD unit, const short *v);
typedef void(WINAPI *T4d)(DWORD unit, double s, double t, double r, double q);
typedef void(WINAPI *T4dv)(DWORD unit, const double *v);
typedef void(WINAPI *T4f)(DWORD unit, float s, float t, float r, float q);
typedef void(WINAPI *T4fv)(DWORD unit, const float *v);
typedef void(WINAPI *T4i)(DWORD unit, int s, int t, int r, int q);
typedef void(WINAPI *T4iv)(DWORD unit, const int *v);
typedef void(WINAPI *T4s)(DWORD unit, short s, short t, short r, short q);
typedef void(WINAPI *T4sv)(DWORD unit, const short *v);

typedef void(WINAPI *Unit)(DWORD unit);
#define UNIT 0x84C1u

static void shown(const char *name) {
    float held[4] = {0, 0, 0, 0};
    glGetFloatv(0x0B03, held);
    floats(name, held, 4);
}

static void calls0(void) {
    WITH(T1d, glMultiTexCoord1d) glMultiTexCoord1d(UNIT, 4.25);
    { static const double v[] = {7.25}; WITH(T1dv, glMultiTexCoord1dv) glMultiTexCoord1dv(UNIT, v); }
    WITH(T1f, glMultiTexCoord1f) glMultiTexCoord1f(UNIT, 10.25f);
    { static const float v[] = {13.25f}; WITH(T1fv, glMultiTexCoord1fv) glMultiTexCoord1fv(UNIT, v); }
    WITH(T1i, glMultiTexCoord1i) glMultiTexCoord1i(UNIT, 16);
    { static const int v[] = {19}; WITH(T1iv, glMultiTexCoord1iv) glMultiTexCoord1iv(UNIT, v); }
    WITH(T1s, glMultiTexCoord1s) glMultiTexCoord1s(UNIT, 22);
    { static const short v[] = {25}; WITH(T1sv, glMultiTexCoord1sv) glMultiTexCoord1sv(UNIT, v); }
    WITH(T2d, glMultiTexCoord2d) glMultiTexCoord2d(UNIT, 28.25, -35.25);
    { static const double v[] = {31.25, -38.25}; WITH(T2dv, glMultiTexCoord2dv) glMultiTexCoord2dv(UNIT, v); }
    WITH(T2f, glMultiTexCoord2f) glMultiTexCoord2f(UNIT, 34.25f, -41.25f);
    { static const float v[] = {37.25f, -3.25f}; WITH(T2fv, glMultiTexCoord2fv) glMultiTexCoord2fv(UNIT, v); }
    WITH(T2i, glMultiTexCoord2i) glMultiTexCoord2i(UNIT, 40, -6);
    { static const int v[] = {2, -9}; WITH(T2iv, glMultiTexCoord2iv) glMultiTexCoord2iv(UNIT, v); }
    WITH(T2s, glMultiTexCoord2s) glMultiTexCoord2s(UNIT, 5, -12);
    { static const short v[] = {8, -15}; WITH(T2sv, glMultiTexCoord2sv) glMultiTexCoord2sv(UNIT, v); }
    WITH(T3d, glMultiTexCoord3d) glMultiTexCoord3d(UNIT, 11.25, -18.25, 25.25);
    { static const double v[] = {14.25, -21.25, 28.25}; WITH(T3dv, glMultiTexCoord3dv) glMultiTexCoord3dv(UNIT, v); }
    WITH(T3f, glMultiTexCoord3f) glMultiTexCoord3f(UNIT, 17.25f, -24.25f, 31.25f);
    { static const float v[] = {20.25f, -27.25f, 34.25f}; WITH(T3fv, glMultiTexCoord3fv) glMultiTexCoord3fv(UNIT, v); }
    WITH(T3i, glMultiTexCoord3i) glMultiTexCoord3i(UNIT, 23, -30, 37);
    { static const int v[] = {26, -33, 40}; WITH(T3iv, glMultiTexCoord3iv) glMultiTexCoord3iv(UNIT, v); }
    WITH(T3s, glMultiTexCoord3s) glMultiTexCoord3s(UNIT, 29, -36, 2);
    { static const short v[] = {32, -39, 5}; WITH(T3sv, glMultiTexCoord3sv) glMultiTexCoord3sv(UNIT, v); }
    WITH(T4d, glMultiTexCoord4d) glMultiTexCoord4d(UNIT, 35.25, -1.25, 8.25, -15.25);
    { static const double v[] = {38.25, -4.25, 11.25, -18.25}; WITH(T4dv, glMultiTexCoord4dv) glMultiTexCoord4dv(UNIT, v); }
    WITH(T4f, glMultiTexCoord4f) glMultiTexCoord4f(UNIT, 41.25f, -7.25f, 14.25f, -21.25f);
    { static const float v[] = {3.25f, -10.25f, 17.25f, -24.25f}; WITH(T4fv, glMultiTexCoord4fv) glMultiTexCoord4fv(UNIT, v); }
    WITH(T4i, glMultiTexCoord4i) glMultiTexCoord4i(UNIT, 6, -13, 20, -27);
    { static const int v[] = {9, -16, 23, -30}; WITH(T4iv, glMultiTexCoord4iv) glMultiTexCoord4iv(UNIT, v); }
    WITH(T4s, glMultiTexCoord4s) glMultiTexCoord4s(UNIT, 12, -19, 26, -33);
    { static const short v[] = {15, -22, 29, -36}; WITH(T4sv, glMultiTexCoord4sv) glMultiTexCoord4sv(UNIT, v); }
    WITH(T1d, glMultiTexCoord1dARB) glMultiTexCoord1dARB(UNIT, 18.25);
    { static const double v[] = {21.25}; WITH(T1dv, glMultiTexCoord1dvARB) glMultiTexCoord1dvARB(UNIT, v); }
    WITH(T1f, glMultiTexCoord1fARB) glMultiTexCoord1fARB(UNIT, 24.25f);
    { static const float v[] = {27.25f}; WITH(T1fv, glMultiTexCoord1fvARB) glMultiTexCoord1fvARB(UNIT, v); }
    WITH(T1i, glMultiTexCoord1iARB) glMultiTexCoord1iARB(UNIT, 30);
    { static const int v[] = {33}; WITH(T1iv, glMultiTexCoord1ivARB) glMultiTexCoord1ivARB(UNIT, v); }
    WITH(T1s, glMultiTexCoord1sARB) glMultiTexCoord1sARB(UNIT, 36);
    { static const short v[] = {39}; WITH(T1sv, glMultiTexCoord1svARB) glMultiTexCoord1svARB(UNIT, v); }
    WITH(T2d, glMultiTexCoord2dARB) glMultiTexCoord2dARB(UNIT, 1.25, -8.25);
    { static const double v[] = {4.25, -11.25}; WITH(T2dv, glMultiTexCoord2dvARB) glMultiTexCoord2dvARB(UNIT, v); }
    WITH(T2f, glMultiTexCoord2fARB) glMultiTexCoord2fARB(UNIT, 7.25f, -14.25f);
    { static const float v[] = {10.25f, -17.25f}; WITH(T2fv, glMultiTexCoord2fvARB) glMultiTexCoord2fvARB(UNIT, v); }
    WITH(T2i, glMultiTexCoord2iARB) glMultiTexCoord2iARB(UNIT, 13, -20);
    { static const int v[] = {16, -23}; WITH(T2iv, glMultiTexCoord2ivARB) glMultiTexCoord2ivARB(UNIT, v); }
    WITH(T2s, glMultiTexCoord2sARB) glMultiTexCoord2sARB(UNIT, 19, -26);
    { static const short v[] = {22, -29}; WITH(T2sv, glMultiTexCoord2svARB) glMultiTexCoord2svARB(UNIT, v); }
    WITH(T3d, glMultiTexCoord3dARB) glMultiTexCoord3dARB(UNIT, 25.25, -32.25, 39.25);
    { static const double v[] = {28.25, -35.25, 1.25}; WITH(T3dv, glMultiTexCoord3dvARB) glMultiTexCoord3dvARB(UNIT, v); }
    WITH(T3f, glMultiTexCoord3fARB) glMultiTexCoord3fARB(UNIT, 31.25f, -38.25f, 4.25f);
    { static const float v[] = {34.25f, -41.25f, 7.25f}; WITH(T3fv, glMultiTexCoord3fvARB) glMultiTexCoord3fvARB(UNIT, v); }
    WITH(T3i, glMultiTexCoord3iARB) glMultiTexCoord3iARB(UNIT, 37, -3, 10);
    { static const int v[] = {40, -6, 13}; WITH(T3iv, glMultiTexCoord3ivARB) glMultiTexCoord3ivARB(UNIT, v); }
    WITH(T3s, glMultiTexCoord3sARB) glMultiTexCoord3sARB(UNIT, 2, -9, 16);
    { static const short v[] = {5, -12, 19}; WITH(T3sv, glMultiTexCoord3svARB) glMultiTexCoord3svARB(UNIT, v); }
    WITH(T4d, glMultiTexCoord4dARB) glMultiTexCoord4dARB(UNIT, 8.25, -15.25, 22.25, -29.25);
    { static const double v[] = {11.25, -18.25, 25.25, -32.25}; WITH(T4dv, glMultiTexCoord4dvARB) glMultiTexCoord4dvARB(UNIT, v); }
    WITH(T4f, glMultiTexCoord4fARB) glMultiTexCoord4fARB(UNIT, 14.25f, -21.25f, 28.25f, -35.25f);
    { static const float v[] = {17.25f, -24.25f, 31.25f, -38.25f}; WITH(T4fv, glMultiTexCoord4fvARB) glMultiTexCoord4fvARB(UNIT, v); }
}

static void calls1(void) {
    WITH(T4i, glMultiTexCoord4iARB) glMultiTexCoord4iARB(UNIT, 20, -27, 34, -41);
    { static const int v[] = {23, -30, 37, -3}; WITH(T4iv, glMultiTexCoord4ivARB) glMultiTexCoord4ivARB(UNIT, v); }
    WITH(T4s, glMultiTexCoord4sARB) glMultiTexCoord4sARB(UNIT, 26, -33, 40, -6);
    { static const short v[] = {29, -36, 2, -9}; WITH(T4sv, glMultiTexCoord4svARB) glMultiTexCoord4svARB(UNIT, v); }
}

void entry(void) {
    open_gl("gl2callcoord");
    WITH(Unit, glActiveTexture) glActiveTexture(UNIT);
    WITH(Unit, glActiveTextureARB) glActiveTextureARB(UNIT);
    WITH(Unit, glClientActiveTexture) glClientActiveTexture(UNIT);
    WITH(Unit, glClientActiveTextureARB) glClientActiveTextureARB(UNIT);
    calls0();
    calls1();
    put("gl2callcoord: exit\r\n");
    ExitProcess(42);
}
