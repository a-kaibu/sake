/*
 * glVertexAttrib の全ての型の形 (コアと ARB の名前)。値の受け渡しを、その属性の今の値で確かめる。
 */
#include "glcallsetup.h"
typedef void(WINAPI *A1d)(DWORD index, double x);
typedef void(WINAPI *A1dv)(DWORD index, const double *v);
typedef void(WINAPI *A1f)(DWORD index, float x);
typedef void(WINAPI *A1fv)(DWORD index, const float *v);
typedef void(WINAPI *A1s)(DWORD index, short x);
typedef void(WINAPI *A1sv)(DWORD index, const short *v);
typedef void(WINAPI *A2d)(DWORD index, double x, double y);
typedef void(WINAPI *A2dv)(DWORD index, const double *v);
typedef void(WINAPI *A2f)(DWORD index, float x, float y);
typedef void(WINAPI *A2fv)(DWORD index, const float *v);
typedef void(WINAPI *A2s)(DWORD index, short x, short y);
typedef void(WINAPI *A2sv)(DWORD index, const short *v);
typedef void(WINAPI *A3d)(DWORD index, double x, double y, double z);
typedef void(WINAPI *A3dv)(DWORD index, const double *v);
typedef void(WINAPI *A3f)(DWORD index, float x, float y, float z);
typedef void(WINAPI *A3fv)(DWORD index, const float *v);
typedef void(WINAPI *A3s)(DWORD index, short x, short y, short z);
typedef void(WINAPI *A3sv)(DWORD index, const short *v);
typedef void(WINAPI *A4d)(DWORD index, double x, double y, double z, double w);
typedef void(WINAPI *A4dv)(DWORD index, const double *v);
typedef void(WINAPI *A4f)(DWORD index, float x, float y, float z, float w);
typedef void(WINAPI *A4fv)(DWORD index, const float *v);
typedef void(WINAPI *A4s)(DWORD index, short x, short y, short z, short w);
typedef void(WINAPI *A4sv)(DWORD index, const short *v);
typedef void(WINAPI *A4bv)(DWORD index, const signed char *v);
typedef void(WINAPI *A4iv)(DWORD index, const int *v);
typedef void(WINAPI *A4ubv)(DWORD index, const unsigned char *v);
typedef void(WINAPI *A4usv)(DWORD index, const unsigned short *v);
typedef void(WINAPI *A4uiv)(DWORD index, const unsigned int *v);
typedef void(WINAPI *A4Nbv)(DWORD index, const signed char *v);
typedef void(WINAPI *A4Nsv)(DWORD index, const short *v);
typedef void(WINAPI *A4Niv)(DWORD index, const int *v);
typedef void(WINAPI *A4Nubv)(DWORD index, const unsigned char *v);
typedef void(WINAPI *A4Nusv)(DWORD index, const unsigned short *v);
typedef void(WINAPI *A4Nuiv)(DWORD index, const unsigned int *v);
typedef void(WINAPI *A4Nub)(DWORD index, unsigned char x, unsigned char y, unsigned char z, unsigned char w);

#define INDEX 5u
typedef void(WINAPI *Held)(DWORD index, DWORD which, float *out);
static Held held_of;

static void shown(const char *name) {
    float held[4] = {0, 0, 0, 0};
    held_of(INDEX, 0x8626, held);
    floats(name, held, 4);
}

static void calls0(void) {
    WITH(A1d, glVertexAttrib1d) glVertexAttrib1d(INDEX, 4.25);
    { static const double v[] = {7.25}; WITH(A1dv, glVertexAttrib1dv) glVertexAttrib1dv(INDEX, v); }
    WITH(A1f, glVertexAttrib1f) glVertexAttrib1f(INDEX, 10.25f);
    { static const float v[] = {13.25f}; WITH(A1fv, glVertexAttrib1fv) glVertexAttrib1fv(INDEX, v); }
    WITH(A1s, glVertexAttrib1s) glVertexAttrib1s(INDEX, 16);
    { static const short v[] = {19}; WITH(A1sv, glVertexAttrib1sv) glVertexAttrib1sv(INDEX, v); }
    WITH(A2d, glVertexAttrib2d) glVertexAttrib2d(INDEX, 22.25, -29.25);
    { static const double v[] = {25.25, -32.25}; WITH(A2dv, glVertexAttrib2dv) glVertexAttrib2dv(INDEX, v); }
    WITH(A2f, glVertexAttrib2f) glVertexAttrib2f(INDEX, 28.25f, -35.25f);
    { static const float v[] = {31.25f, -38.25f}; WITH(A2fv, glVertexAttrib2fv) glVertexAttrib2fv(INDEX, v); }
    WITH(A2s, glVertexAttrib2s) glVertexAttrib2s(INDEX, 34, -41);
    { static const short v[] = {37, -3}; WITH(A2sv, glVertexAttrib2sv) glVertexAttrib2sv(INDEX, v); }
    WITH(A3d, glVertexAttrib3d) glVertexAttrib3d(INDEX, 40.25, -6.25, 13.25);
    { static const double v[] = {2.25, -9.25, 16.25}; WITH(A3dv, glVertexAttrib3dv) glVertexAttrib3dv(INDEX, v); }
    WITH(A3f, glVertexAttrib3f) glVertexAttrib3f(INDEX, 5.25f, -12.25f, 19.25f);
    { static const float v[] = {8.25f, -15.25f, 22.25f}; WITH(A3fv, glVertexAttrib3fv) glVertexAttrib3fv(INDEX, v); }
    WITH(A3s, glVertexAttrib3s) glVertexAttrib3s(INDEX, 11, -18, 25);
    { static const short v[] = {14, -21, 28}; WITH(A3sv, glVertexAttrib3sv) glVertexAttrib3sv(INDEX, v); }
    WITH(A4d, glVertexAttrib4d) glVertexAttrib4d(INDEX, 17.25, -24.25, 31.25, -38.25);
    { static const double v[] = {20.25, -27.25, 34.25, -41.25}; WITH(A4dv, glVertexAttrib4dv) glVertexAttrib4dv(INDEX, v); }
    WITH(A4f, glVertexAttrib4f) glVertexAttrib4f(INDEX, 23.25f, -30.25f, 37.25f, -3.25f);
    { static const float v[] = {26.25f, -33.25f, 40.25f, -6.25f}; WITH(A4fv, glVertexAttrib4fv) glVertexAttrib4fv(INDEX, v); }
    WITH(A4s, glVertexAttrib4s) glVertexAttrib4s(INDEX, 29, -36, 2, -9);
    { static const short v[] = {32, -39, 5, -12}; WITH(A4sv, glVertexAttrib4sv) glVertexAttrib4sv(INDEX, v); }
    { static const signed char v[] = {35, -1, 8, -15}; WITH(A4bv, glVertexAttrib4bv) glVertexAttrib4bv(INDEX, v); }
    { static const int v[] = {38, -4, 11, -18}; WITH(A4iv, glVertexAttrib4iv) glVertexAttrib4iv(INDEX, v); }
    { static const unsigned char v[] = {205, 35, 70, 105}; WITH(A4ubv, glVertexAttrib4ubv) glVertexAttrib4ubv(INDEX, v); }
    { static const unsigned short v[] = {15, 50, 85, 120}; WITH(A4usv, glVertexAttrib4usv) glVertexAttrib4usv(INDEX, v); }
    { static const unsigned int v[] = {30, 65, 100, 135}; WITH(A4uiv, glVertexAttrib4uiv) glVertexAttrib4uiv(INDEX, v); }
    { static const signed char v[] = {9, -16, 23, -30}; WITH(A4Nbv, glVertexAttrib4Nbv) glVertexAttrib4Nbv(INDEX, v); }
    { static const short v[] = {12, -19, 26, -33}; WITH(A4Nsv, glVertexAttrib4Nsv) glVertexAttrib4Nsv(INDEX, v); }
    { static const int v[] = {15, -22, 29, -36}; WITH(A4Niv, glVertexAttrib4Niv) glVertexAttrib4Niv(INDEX, v); }
    { static const unsigned char v[] = {90, 125, 160, 195}; WITH(A4Nubv, glVertexAttrib4Nubv) glVertexAttrib4Nubv(INDEX, v); }
    { static const unsigned short v[] = {105, 140, 175, 5}; WITH(A4Nusv, glVertexAttrib4Nusv) glVertexAttrib4Nusv(INDEX, v); }
    { static const unsigned int v[] = {120, 155, 190, 20}; WITH(A4Nuiv, glVertexAttrib4Nuiv) glVertexAttrib4Nuiv(INDEX, v); }
    WITH(A4Nub, glVertexAttrib4Nub) glVertexAttrib4Nub(INDEX, 10, 60, 130, 250);
    WITH(A1d, glVertexAttrib1dARB) glVertexAttrib1dARB(INDEX, 30.25);
    { static const double v[] = {33.25}; WITH(A1dv, glVertexAttrib1dvARB) glVertexAttrib1dvARB(INDEX, v); }
    WITH(A1f, glVertexAttrib1fARB) glVertexAttrib1fARB(INDEX, 36.25f);
    { static const float v[] = {39.25f}; WITH(A1fv, glVertexAttrib1fvARB) glVertexAttrib1fvARB(INDEX, v); }
    WITH(A1s, glVertexAttrib1sARB) glVertexAttrib1sARB(INDEX, 1);
    { static const short v[] = {4}; WITH(A1sv, glVertexAttrib1svARB) glVertexAttrib1svARB(INDEX, v); }
    WITH(A2d, glVertexAttrib2dARB) glVertexAttrib2dARB(INDEX, 7.25, -14.25);
    { static const double v[] = {10.25, -17.25}; WITH(A2dv, glVertexAttrib2dvARB) glVertexAttrib2dvARB(INDEX, v); }
    WITH(A2f, glVertexAttrib2fARB) glVertexAttrib2fARB(INDEX, 13.25f, -20.25f);
    { static const float v[] = {16.25f, -23.25f}; WITH(A2fv, glVertexAttrib2fvARB) glVertexAttrib2fvARB(INDEX, v); }
    WITH(A2s, glVertexAttrib2sARB) glVertexAttrib2sARB(INDEX, 19, -26);
    { static const short v[] = {22, -29}; WITH(A2sv, glVertexAttrib2svARB) glVertexAttrib2svARB(INDEX, v); }
    WITH(A3d, glVertexAttrib3dARB) glVertexAttrib3dARB(INDEX, 25.25, -32.25, 39.25);
    { static const double v[] = {28.25, -35.25, 1.25}; WITH(A3dv, glVertexAttrib3dvARB) glVertexAttrib3dvARB(INDEX, v); }
    WITH(A3f, glVertexAttrib3fARB) glVertexAttrib3fARB(INDEX, 31.25f, -38.25f, 4.25f);
    { static const float v[] = {34.25f, -41.25f, 7.25f}; WITH(A3fv, glVertexAttrib3fvARB) glVertexAttrib3fvARB(INDEX, v); }
    WITH(A3s, glVertexAttrib3sARB) glVertexAttrib3sARB(INDEX, 37, -3, 10);
    { static const short v[] = {40, -6, 13}; WITH(A3sv, glVertexAttrib3svARB) glVertexAttrib3svARB(INDEX, v); }
    WITH(A4d, glVertexAttrib4dARB) glVertexAttrib4dARB(INDEX, 2.25, -9.25, 16.25, -23.25);
    { static const double v[] = {5.25, -12.25, 19.25, -26.25}; WITH(A4dv, glVertexAttrib4dvARB) glVertexAttrib4dvARB(INDEX, v); }
    WITH(A4f, glVertexAttrib4fARB) glVertexAttrib4fARB(INDEX, 8.25f, -15.25f, 22.25f, -29.25f);
    { static const float v[] = {11.25f, -18.25f, 25.25f, -32.25f}; WITH(A4fv, glVertexAttrib4fvARB) glVertexAttrib4fvARB(INDEX, v); }
    WITH(A4s, glVertexAttrib4sARB) glVertexAttrib4sARB(INDEX, 14, -21, 28, -35);
    { static const short v[] = {17, -24, 31, -38}; WITH(A4sv, glVertexAttrib4svARB) glVertexAttrib4svARB(INDEX, v); }
}

static void calls1(void) {
    { static const signed char v[] = {20, -27, 34, -41}; WITH(A4bv, glVertexAttrib4bvARB) glVertexAttrib4bvARB(INDEX, v); }
    { static const int v[] = {23, -30, 37, -3}; WITH(A4iv, glVertexAttrib4ivARB) glVertexAttrib4ivARB(INDEX, v); }
    { static const unsigned char v[] = {130, 165, 200, 30}; WITH(A4ubv, glVertexAttrib4ubvARB) glVertexAttrib4ubvARB(INDEX, v); }
    { static const unsigned short v[] = {145, 180, 10, 45}; WITH(A4usv, glVertexAttrib4usvARB) glVertexAttrib4usvARB(INDEX, v); }
    { static const unsigned int v[] = {160, 195, 25, 60}; WITH(A4uiv, glVertexAttrib4uivARB) glVertexAttrib4uivARB(INDEX, v); }
    { static const signed char v[] = {35, -1, 8, -15}; WITH(A4Nbv, glVertexAttrib4NbvARB) glVertexAttrib4NbvARB(INDEX, v); }
    { static const short v[] = {38, -4, 11, -18}; WITH(A4Nsv, glVertexAttrib4NsvARB) glVertexAttrib4NsvARB(INDEX, v); }
    { static const int v[] = {41, -7, 14, -21}; WITH(A4Niv, glVertexAttrib4NivARB) glVertexAttrib4NivARB(INDEX, v); }
    { static const unsigned char v[] = {15, 50, 85, 120}; WITH(A4Nubv, glVertexAttrib4NubvARB) glVertexAttrib4NubvARB(INDEX, v); }
    { static const unsigned short v[] = {30, 65, 100, 135}; WITH(A4Nusv, glVertexAttrib4NusvARB) glVertexAttrib4NusvARB(INDEX, v); }
    { static const unsigned int v[] = {45, 80, 115, 150}; WITH(A4Nuiv, glVertexAttrib4NuivARB) glVertexAttrib4NuivARB(INDEX, v); }
    WITH(A4Nub, glVertexAttrib4NubARB) glVertexAttrib4NubARB(INDEX, 10, 60, 130, 250);
}

/* 大きな値で、倍率を掛ける前と後のどこで丸めるかを確かめる。 */
static void edges(void) {
    { static const signed char v[] = {127, -128, 1, -1}; WITH(A4Nbv, glVertexAttrib4Nbv) glVertexAttrib4Nbv(INDEX, v); }
    { static const int v[] = {2147483647, 123456789, -2000000001, -2147483647 - 1}; WITH(A4Niv, glVertexAttrib4Niv) glVertexAttrib4Niv(INDEX, v); }
    { static const int v[] = {16777217, 33554433, -16777219, 8388609}; WITH(A4Niv, glVertexAttrib4Niv) glVertexAttrib4Niv(INDEX, v); }
    { static const unsigned int v[] = {4294967295u, 3000000001u, 2147483777u, 16777217u}; WITH(A4Nuiv, glVertexAttrib4Nuiv) glVertexAttrib4Nuiv(INDEX, v); }
}

void entry(void) {
    open_gl("gl2callattrib");
    held_of = (Held)load("glGetVertexAttribfv");
    if (held_of == NULL) {
        ExitProcess(1);
    }
    calls0();
    calls1();
    edges();
    put("gl2callattrib: exit\r\n");
    ExitProcess(42);
}
