/*
 * D3DX 9 (d3dx9_35.dll) の計算の関数 (D3DXMatrix*・D3DXVec*・D3DXPlane*・D3DXQuaternion*・D3DXColor*) のうち、逆数と平方根の
 * 逆数の近似の命令を使わないものの測定。答えは CPU によらないので、行ごとに答えの全ての語を書く。近似を使うものは dxnear.c。
 *
 * x87 の制御語の精度の欄が倍精度 (Windows の既定) と単精度 (Direct3D 9 の装置を作った後) の両方で問い、答えが同じなら一行、
 * 違えば単精度の行も書く。
 */
#include "dxmath.h"

#ifndef ROUNDS
#define ROUNDS 20
#endif

static const FUNCTION functions[] = {
    {"D3DXMatrixMultiply", "OMM", 16},
    {"D3DXMatrixMultiplyTranspose", "OMM", 16},
    {"D3DXMatrixTranspose", "OM", 16},
    {"D3DXMatrixDeterminant", "M", 0},
    {"D3DXMatrixTranslation", "Offf", 16},
    {"D3DXMatrixScaling", "Offf", 16},
    {"D3DXMatrixRotationX", "Oa", 16},
    {"D3DXMatrixRotationY", "Oa", 16},
    {"D3DXMatrixRotationZ", "Oa", 16},
    {"D3DXMatrixRotationYawPitchRoll", "Offf", 16},
    {"D3DXMatrixRotationQuaternion", "O4", 16},
    {"D3DXMatrixPerspectiveLH", "Offff", 16},
    {"D3DXMatrixPerspectiveRH", "Offff", 16},
    {"D3DXMatrixPerspectiveFovLH", "Offff", 16},
    {"D3DXMatrixPerspectiveFovRH", "Offff", 16},
    {"D3DXMatrixPerspectiveOffCenterLH", "Offffff", 16},
    {"D3DXMatrixPerspectiveOffCenterRH", "Offffff", 16},
    {"D3DXMatrixOrthoLH", "Offff", 16},
    {"D3DXMatrixOrthoRH", "Offff", 16},
    {"D3DXMatrixOrthoOffCenterLH", "Offffff", 16},
    {"D3DXMatrixOrthoOffCenterRH", "Offffff", 16},
    {"D3DXMatrixTransformation2D", "O2f22f2", 16},
    {"D3DXMatrixTransformation2D", "Onf2nf2", 16},
    {"D3DXMatrixTransformation2D", "Onfnnfn", 16},
    {"D3DXMatrixAffineTransformation2D", "Of2f2", 16},
    {"D3DXPlaneFromPointNormal", "O33", 4},
    {"D3DXPlaneTransform", "O4M", 4},
    {"D3DXPlaneTransformArray", "OS4SMT", 4},
    {"D3DXQuaternionRotationYawPitchRoll", "Offf", 4},
    {"D3DXQuaternionRotationYawPitchRoll", "Oazz", 4},
    {"D3DXQuaternionRotationYawPitchRoll", "Ozaz", 4},
    {"D3DXQuaternionRotationYawPitchRoll", "Ozza", 4},
    {"D3DXQuaternionMultiply", "O44", 4},
    {"D3DXVec2Transform", "O2M", 4},
    {"D3DXVec2TransformNormal", "O2M", 2},
    {"D3DXVec2TransformArray", "OS2SMT", 4},
    {"D3DXVec2TransformNormalArray", "OS2SMT", 2},
    {"D3DXVec3Transform", "O3M", 4},
    {"D3DXVec3TransformNormal", "O3M", 3},
    {"D3DXVec3TransformArray", "OS3SMT", 4},
    {"D3DXVec3TransformNormalArray", "OS3SMT", 3},
    {"D3DXVec4Transform", "O4M", 4},
    {"D3DXVec4TransformArray", "OS4SMT", 4},
    {"D3DXColorAdjustSaturation", "O4f", 4},
    {"D3DXColorAdjustContrast", "O4f", 4},
    {"D3DXMatrixTransformation2D", "O2fn2f2", 16},
    {"D3DXMatrixTransformation2D", "O2z22f2", 16},
    {"D3DXMatrixTransformation2D", "O2f22z2", 16},
    {"D3DXMatrixTransformation2D", "Onznnzn", 16},
    {"D3DXMatrixAffineTransformation2D", "Of2z2", 16},
    {"D3DXMatrixAffineTransformation2D", "Ofnfn", 16},
};

static void row(DWORD single) {
    DWORD i;
    say(single ? "  single" : "  double");
    say_word(returned[single][0]);
    if (count == 1) {
        say_word(returned[single][1]);
    }
    say(" /");
    say_word(flags[single]);
    say(" :");
    for (i = 0; i < wanted; i++) {
        say_word(answer[single][i]);
    }
    if (answer[single][wanted] != UNTOUCHED) {
        say(" over");
    }
    say("\r\n");
}

static int same(void) {
    DWORD i;
    if (returned[0][0] != returned[1][0] || returned[0][1] != returned[1][1] || flags[0] != flags[1]) {
        return 0;
    }
    for (i = 0; i <= wanted; i++) {
        if (answer[0][i] != answer[1][i]) {
            return 0;
        }
    }
    return 1;
}

__declspec(noreturn) void entry(void) {
    HANDLE module;
    DWORD f;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    module = LoadLibraryA("d3dx9_35.dll");
    for (f = 0; f < sizeof(functions) / sizeof(functions[0]); f++) {
        void *function = GetProcAddress(module, functions[f].name);
        DWORD round;
        DWORD error = 0;
        say(functions[f].name);
        say(" ");
        say(functions[f].takes);
        say("\r\n");
        for (round = 0; round < ROUNDS; round++) {
            seed = seed_of(f, round);
            prepare(&functions[f], round);
            SetLastError(1234);
            ask(function, 0);
            ask(function, 1);
            error |= GetLastError() ^ 1234u;
            row(0);
            if (!same()) {
                row(1);
            }
            if (used > sizeof(text) / 2) {
                flush();
            }
        }
        say("  error");
        say_word(error);
        say("\r\n");
    }
    flush();
    ExitProcess(42);
}
