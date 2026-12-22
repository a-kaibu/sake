/*
 * D3DX 9 (d3dx9_35.dll) の計算の関数 (D3DXMatrix*・D3DXVec*・D3DXPlane*・D3DXQuaternion*・D3DXColor*) の測定。
 *
 * 入力は関数の番号と回の番号から整数の計算だけで作る (小さい整数・有効桁の短い数・乱数・広い指数・特別な値)。行ごとに、
 * 答えの全ての語を書く。x87 の制御語の精度の欄が倍精度 (Windows の既定) と単精度 (Direct3D 9 の装置を作った後) の両方で問い、
 * 答えが同じなら一行、違えば単精度の行も書く。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

#ifndef ROUNDS
#define ROUNDS 16
#endif

typedef DWORD(WINAPI *CALL1)(DWORD);
typedef DWORD(WINAPI *CALL2)(DWORD, DWORD);
typedef DWORD(WINAPI *CALL3)(DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *CALL4)(DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *CALL5)(DWORD, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *CALL6)(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *CALL7)(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);

/*
 * takes の字は引数の並び: O は答え、M は行列、2・3・4 は成分の数だけのベクトル、f は値で渡す float、V は D3DVIEWPORT9、
 * D は行列式の出力先、n は NULL、z は 0、a は値で渡す角 (広い指数)、S は幅 (後の数字の成分から 5 語まで)、T は要素の数。
 * words は答えの語の数 (配列は一つの要素の答えの語の数)。
 */
typedef struct {
    const char *name;
    const char *takes;
    DWORD words;
} FUNCTION;

static const FUNCTION functions[] = {
    {"D3DXMatrixMultiply", "OMM", 16},
    {"D3DXMatrixMultiplyTranspose", "OMM", 16},
    {"D3DXMatrixTranspose", "OM", 16},
    {"D3DXMatrixInverse", "ODM", 16},
    {"D3DXMatrixInverse", "OnM", 16},
    {"D3DXMatrixDeterminant", "M", 0},
    {"D3DXMatrixTranslation", "Offf", 16},
    {"D3DXMatrixScaling", "Offf", 16},
    {"D3DXMatrixRotationX", "Oa", 16},
    {"D3DXMatrixRotationY", "Oa", 16},
    {"D3DXMatrixRotationZ", "Oa", 16},
    {"D3DXMatrixRotationYawPitchRoll", "Offf", 16},
    {"D3DXMatrixRotationQuaternion", "O4", 16},
    {"D3DXMatrixRotationAxis", "O3f", 16},
    {"D3DXMatrixLookAtLH", "O333", 16},
    {"D3DXMatrixLookAtRH", "O333", 16},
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
    {"D3DXPlaneFromPoints", "O333", 4},
    {"D3DXPlaneNormalize", "O4", 4},
    {"D3DXPlaneTransform", "O4M", 4},
    {"D3DXPlaneTransformArray", "OS4SMT", 4},
    {"D3DXPlaneIntersectLine", "O433", 3},
    {"D3DXQuaternionRotationAxis", "O3f", 4},
    {"D3DXQuaternionRotationMatrix", "OM", 4},
    {"D3DXQuaternionRotationYawPitchRoll", "Offf", 4},
    {"D3DXQuaternionRotationYawPitchRoll", "Oazz", 4},
    {"D3DXQuaternionRotationYawPitchRoll", "Ozaz", 4},
    {"D3DXQuaternionRotationYawPitchRoll", "Ozza", 4},
    {"D3DXQuaternionMultiply", "O44", 4},
    {"D3DXQuaternionNormalize", "O4", 4},
    {"D3DXQuaternionInverse", "O4", 4},
    {"D3DXQuaternionSlerp", "O44f", 4},
    {"D3DXVec2Normalize", "O2", 2},
    {"D3DXVec2Transform", "O2M", 4},
    {"D3DXVec2TransformCoord", "O2M", 2},
    {"D3DXVec2TransformNormal", "O2M", 2},
    {"D3DXVec2TransformArray", "OS2SMT", 4},
    {"D3DXVec2TransformCoordArray", "OS2SMT", 2},
    {"D3DXVec2TransformNormalArray", "OS2SMT", 2},
    {"D3DXVec3Normalize", "O3", 3},
    {"D3DXVec3Transform", "O3M", 4},
    {"D3DXVec3TransformCoord", "O3M", 3},
    {"D3DXVec3TransformNormal", "O3M", 3},
    {"D3DXVec3TransformArray", "OS3SMT", 4},
    {"D3DXVec3TransformCoordArray", "OS3SMT", 3},
    {"D3DXVec3TransformNormalArray", "OS3SMT", 3},
    {"D3DXVec3Project", "O3VMMM", 3},
    {"D3DXVec3Project", "O3VMnn", 3},
    {"D3DXVec3Project", "O3nMnM", 3},
    {"D3DXVec3Project", "O3nnnn", 3},
    {"D3DXVec3Project", "O3VnMM", 3},
    {"D3DXVec3Unproject", "O3nnnn", 3},
    {"D3DXVec3Unproject", "O3VMMn", 3},
    {"D3DXVec3Unproject", "O3VMMM", 3},
    {"D3DXVec3Unproject", "O3VMnn", 3},
    {"D3DXVec3Unproject", "O3nMnM", 3},
    {"D3DXVec4Normalize", "O4", 4},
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

#define ELEMENTS 11
#define ELEMENT_WORDS 5
#define UNTOUCHED 0xCCCCCCCCu

static const DWORD integers[] = {0xC0400000u, 0xC0000000u, 0xBF800000u, 0xBF000000u, 0x00000000u, 0x3F000000u, 0x3F800000u, 0x40000000u};
static const DWORD specials[] = {0x00000000u, 0x80000000u, 0x7F800000u, 0xFF800000u, 0x7FC00000u, 0x00000001u, 0x7F7FFFFFu, 0x00800000u};

static DWORD seed;
static DWORD pool[512] __attribute__((aligned(16)));
static DWORD answer[2][ELEMENTS * ELEMENT_WORDS + 1] __attribute__((aligned(16)));
static DWORD determinant[2];
static DWORD returned[2][2];
static DWORD flags[2];
static DWORD step;
static char text[65536];
static DWORD used;

static void flush(void) {
    DWORD written = 0;
    WriteFile(out, text, used, &written, NULL);
    used = 0;
}

static void say(const char *what) {
    while (*what != 0) {
        text[used++] = *what++;
    }
}

static void say_word(DWORD value) {
    int shift;
    text[used++] = ' ';
    for (shift = 28; shift >= 0; shift -= 4) {
        text[used++] = "0123456789abcdef"[(value >> shift) & 15u];
    }
}

static DWORD next(void) {
    seed ^= seed << 13;
    seed ^= seed >> 17;
    seed ^= seed << 5;
    return seed;
}

/* 回の番号 round の種類の float の語。 */
static DWORD number(DWORD round) {
    DWORD bits = next();
    DWORD pick = next();
    switch (round % 10u) {
    case 8:
        if (pick % 3u == 0) {
            return bits | 0x7F800001u;
        }
        break;
    case 9:
        return (bits & 0x807FFFFFu) | ((40u + pick % 50u) << 23);
    case 0:
        return integers[pick & 7u];
    case 5:
        return (bits & 0x807FFFFFu) | ((100u + pick % 55u) << 23);
    case 6:
        return (bits & 0x807C0000u) | ((125u + pick % 5u) << 23);
    case 7:
        if ((pick & 3u) == 0) {
            return specials[(pick >> 8) & 7u];
        }
        break;
    default:
        break;
    }
    return (bits & 0x807FFFFFu) | ((124u + pick % 7u) << 23);
}

/* 回の番号 round の種類の角 (2^63 を超えるものを含む)。 */
static DWORD angle(DWORD round) {
    DWORD bits = number(round);
    return round % 10u == 5 ? (bits & 0x807FFFFFu) | ((100u + next() % 100u) << 23) : bits;
}

static void precision(DWORD single) {
    unsigned short control = single ? 0x007F : 0x027F;
    __asm__ volatile("fldcw %0" : : "m"(control));
}

static void ask(void *function, const FUNCTION *about, DWORD round, DWORD single) {
    DWORD a[7];
    DWORD count = 0;
    DWORD at = 0;
    DWORD i;
    DWORD width = 0;
    DWORD array = 0;
    DWORD state = 0;
    DWORD mxcsr = 0x1F80;
    const char *takes;
    for (i = 0; i < ELEMENTS * ELEMENT_WORDS + 1; i++) {
        answer[single][i] = UNTOUCHED;
    }
    determinant[single] = UNTOUCHED;
    for (takes = about->takes; *takes != 0; takes++) {
        DWORD words = 0;
        switch (*takes) {
        case 'O':
            a[count++] = (DWORD)answer[single];
            break;
        case 'D':
            a[count++] = (DWORD)&determinant[single];
            break;
        case 'n':
            a[count++] = 0;
            break;
        case 'S':
            /* 一つ目は答え、二つ目は入力の幅。 */
            width = count == 1 ? about->words : (DWORD)(takes[-1] - '0');
            width += next() % (ELEMENT_WORDS + 1u - width);
            step = count == 1 ? width : step;
            array = 1;
            a[count++] = width * 4;
            break;
        case 'T':
            a[count++] = round % (ELEMENTS + 1);
            break;
        case 'f':
            a[count++] = number(round);
            break;
        case 'a':
            a[count++] = angle(round);
            break;
        case 'z':
            a[count++] = 0;
            break;
        case 'V':
            a[count++] = (DWORD)&pool[at];
            for (i = 0; i < 4; i++) {
                pool[at++] = next() % 2048u;
            }
            pool[at++] = round & 1u ? number(round) : 0u;
            pool[at++] = round & 1u ? number(round) : 0x3F800000u;
            at += 2;
            break;
        case 'M':
            words = 16;
            break;
        default:
            words = array && *takes != 'M' ? ELEMENTS * ELEMENT_WORDS : (DWORD)(*takes - '0');
            break;
        }
        if (words != 0) {
            /* 番地の揃いで道が分かれても答えの規則は同じかを見る。 */
            at += round >= 10 ? next() & 3u : 0;
            a[count++] = (DWORD)&pool[at];
            for (i = 0; i < words; i++) {
                pool[at++] = number(round);
            }
            at = (at + 3u) & ~3u;
        }
    }
    precision(single);
    __asm__ volatile("fnclex");
    __asm__ volatile("ldmxcsr %0" : : "m"(mxcsr));
    returned[single][0] = 0;
    returned[single][1] = 0;
    switch (count) {
    case 1: {
        DWORD value[2];
        ((CALL1)function)(a[0]);
        __asm__ volatile("fstpl %0" : "=m"(value));
        returned[single][0] = value[1];
        returned[single][1] = value[0];
        break;
    }
    case 2:
        returned[single][0] = ((CALL2)function)(a[0], a[1]);
        break;
    case 3:
        returned[single][0] = ((CALL3)function)(a[0], a[1], a[2]);
        break;
    case 4:
        returned[single][0] = ((CALL4)function)(a[0], a[1], a[2], a[3]);
        break;
    case 5:
        returned[single][0] = ((CALL5)function)(a[0], a[1], a[2], a[3], a[4]);
        break;
    case 6:
        returned[single][0] = ((CALL6)function)(a[0], a[1], a[2], a[3], a[4], a[5]);
        break;
    default:
        returned[single][0] = ((CALL7)function)(a[0], a[1], a[2], a[3], a[4], a[5], a[6]);
        break;
    }
    __asm__ volatile("fnstsw %0" : "=m"(state));
    __asm__ volatile("stmxcsr %0" : "=m"(mxcsr));
    flags[single] = (state & 0x3FFFu) << 8 | (mxcsr & 0x3Fu);
    precision(0);
    if (returned[single][0] == (DWORD)answer[single]) {
        returned[single][0] = 1;
    }
}

static void row(const FUNCTION *about, DWORD round, DWORD single) {
    DWORD i;
    DWORD words = about->words;
    say(single ? "  single" : "  double");
    say_word(returned[single][0]);
    if (about->takes[1] == 0) {
        say_word(returned[single][1]);
    }
    if (about->takes[1] == 'D') {
        say_word(determinant[single]);
    }
    say(" /");
    say_word(flags[single]);
    say(" :");
    if (about->takes[1] == 'S') {
        words = round % (ELEMENTS + 1) * step;
    }
    for (i = 0; i < words; i++) {
        say_word(answer[single][i]);
    }
    if (answer[single][words] != UNTOUCHED) {
        say(" over");
    }
    say("\r\n");
}

static int same(void) {
    DWORD i;
    if (returned[0][0] != returned[1][0] || returned[0][1] != returned[1][1] || flags[0] != flags[1] || determinant[0] != determinant[1]) {
        return 0;
    }
    for (i = 0; i < ELEMENTS * ELEMENT_WORDS + 1; i++) {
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
        if (function == NULL) {
            say(" none\r\n");
            continue;
        }
        say("\r\n");
        for (round = 0; round < ROUNDS; round++) {
            DWORD start = (f + 1u) * 0x9E3779B9u ^ (round + 1u) * 0x85EBCA6Bu;
            seed = start;
            SetLastError(1234);
            ask(function, &functions[f], round, 0);
            error |= GetLastError() ^ 1234u;
            seed = start;
            ask(function, &functions[f], round, 1);
            row(&functions[f], round, 0);
            if (!same()) {
                row(&functions[f], round, 1);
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
