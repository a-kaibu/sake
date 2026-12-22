/*
 * D3DX 9 (d3dx9_35.dll) の計算の関数の測定の共通の部分: 入力を作り、呼び、答えと旗を残す。dxmath.c と dxnear.c が使う。
 *
 * 入力は関数の番号と回の番号から整数の計算だけで作る (小さい整数・有効桁の短い数・乱数・広い指数・特別な値)。
 */
#ifndef SAKE_GUEST_DXMATH_H
#define SAKE_GUEST_DXMATH_H

#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *CALL1)(DWORD);
typedef DWORD(WINAPI *CALL2)(DWORD, DWORD);
typedef DWORD(WINAPI *CALL3)(DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *CALL4)(DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *CALL5)(DWORD, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *CALL6)(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *CALL7)(DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);

/*
 * takes の字は引数の並び: O は答え、M は行列、2・3・4 は成分の数だけのベクトル、f は値で渡す float、V は D3DVIEWPORT9、! は前の入力を答えと同じ場所にしない印、
 * D は行列式の出力先、n は NULL、z は 0、a は値で渡す角 (広い指数)、S は幅 (後の数字の成分から 8 語まで)、T は要素の数。
 * words は答えの語の数 (配列は一つの要素の答えの語の数)。
 */
typedef struct {
    const char *name;
    const char *takes;
    DWORD words;
} FUNCTION;

#define ELEMENTS 13
#define ELEMENT_WORDS 8
#define UNTOUCHED 0xCCCCCCCCu

static const DWORD integers[] = {0xC0400000u, 0xC0000000u, 0xBF800000u, 0xBF000000u, 0x00000000u, 0x3F000000u, 0x3F800000u, 0x40000000u};
static const DWORD specials[] = {0x00000000u, 0x80000000u, 0x7F800000u, 0xFF800000u, 0x7FC00000u, 0x00000001u, 0x7F7FFFFFu, 0x00800000u};

static DWORD seed;
/* 引数。呼ぶ間は a が指す pool に入力が並び、asked に呼ぶ前の写しが残る。 */
static DWORD a[7];
static DWORD count;
static DWORD pool[512] __attribute__((aligned(16)));
static DWORD asked[512];
static DWORD filled;
static DWORD outside[ELEMENTS * ELEMENT_WORDS + 1] __attribute__((aligned(16)));
static DWORD determined;
/* 答えの語の数 (配列は要素の間の触れない語も含む) と、その次に触れない語が在るか。 */
static DWORD wanted;
static DWORD guarded;
/* 引数が並びか・次に作る数の番号・NaN にする二つの数の番号。 */
static DWORD arrayed;
static DWORD ordinal;
static DWORD nans[2];
/* 精度の欄ごとの答え・行列式・戻り値・旗。 */
static DWORD answer[2][ELEMENTS * ELEMENT_WORDS + 1];
static DWORD determinant[2];
static DWORD returned[2][2];
static DWORD flags[2];
/* 呼ぶ前に、xmm の登録の全ての欄に残しておく値。 */
static DWORD leftover;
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
        /* 並びは三つに一つ、他は決めた二つを NaN にする (二つの NaN のどちらが残るかは、計算の順と命令の向きで決まる)。 */
        if (arrayed ? pick % 3u == 0 : ordinal == nans[0] || ordinal == nans[1]) {
            bits |= 0x7F800001u;
            ordinal++;
            return bits;
        }
        ordinal++;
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

/* 旗と x87 の積み重ねを初めの状態に戻す。 */
static void clear(void) {
    DWORD mxcsr = 0x1F80;
    __asm__ volatile("fninit");
    __asm__ volatile("ldmxcsr %0" : : "m"(mxcsr));
}

/* x87 の例外と積み重ねの誤りの旗・積み重ねの頭と、MXCSR の旗。 */
static DWORD raised(void) {
    DWORD state = 0;
    DWORD mxcsr = 0;
    __asm__ volatile("fnstsw %0" : "=m"(state));
    __asm__ volatile("stmxcsr %0" : "=m"(mxcsr));
    return (state & 0x387Fu) << 8 | (mxcsr & 0x3Fu);
}

/* 関数 about の回 round の引数と入力を作る。四回に一回は、答えの場所をどれかの入力と同じにする。 */
static void prepare(const FUNCTION *about, DWORD round) {
    DWORD at = 0;
    DWORD array = 0;
    DWORD elements = 0;
    DWORD inputs[6];
    DWORD given = 0;
    DWORD i;
    const char *takes;
    count = 0;
    arrayed = 0;
    for (takes = about->takes; *takes != 0; takes++) {
        arrayed |= *takes == 'S';
        at += *takes == 'M' ? 16u : *takes >= '2' && *takes <= '4' ? (DWORD)(*takes - '0') : *takes == 'f' || *takes == 'a';
    }
    ordinal = 0;
    nans[0] = next() % (at == 0 ? 1u : at);
    nans[1] = next() % (at == 0 ? 1u : at);
    at = 0;
    for (takes = about->takes; *takes != 0; takes++) {
        DWORD words = 0;
        DWORD width = 0;
        switch (*takes) {
        case 'O':
            a[count++] = (DWORD)outside;
            break;
        case 'D':
            a[count++] = (DWORD)&determined;
            break;
        case '!':
            /* 前の入力は、答えと同じ場所にしない。 */
            given--;
            break;
        case 'n':
        case 'z':
            a[count++] = 0;
            break;
        case 'S':
            /* 一つ目は答え、二つ目は入力の幅。 */
            width = count == 1 ? about->words : (DWORD)(takes[-1] - '0');
            width += next() % (ELEMENT_WORDS + 1u - width);
            array = 1;
            a[count++] = width * 4;
            break;
        case 'T':
            /* 周ごとに一つずらし、入力の種類と要素の数の組を全て通る。 */
            elements = (round + round / (ELEMENTS + 1)) % (ELEMENTS + 1);
            a[count++] = elements;
            break;
        case 'f':
            a[count++] = number(round);
            break;
        case 'a':
            a[count++] = angle(round);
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
            words = array ? ELEMENTS * ELEMENT_WORDS : (DWORD)(*takes - '0');
            break;
        }
        if (words != 0) {
            /* 行列の番地が 16 の倍数かで、二つの NaN のどちらが残るかが変わる。 */
            at += round >= 10 ? next() & 3u : 0;
            inputs[given++] = (DWORD)&pool[at];
            a[count++] = (DWORD)&pool[at];
            for (i = 0; i < words; i++) {
                pool[at++] = number(round);
            }
            /* 答えを同じ場所に書いても次の入力に触れないように、行列の分を空ける。 */
            for (i = 0; i < 16; i++) {
                pool[at++] = UNTOUCHED;
            }
            at = (at + 3u) & ~3u;
        }
    }
    guarded = 1;
    if (round % 4u == 3 && given != 0 && about->takes[0] == 'O') {
        a[0] = inputs[round / 4u % given];
        guarded = 0;
        if (array) {
            a[1] = a[1] > a[3] ? a[1] : a[3];
            a[3] = a[1];
        }
    }
    if (array && round % 4u == 1 && about->words + (DWORD)(about->takes[2] - '0') <= ELEMENT_WORDS) {
        /* 答えと入力を、一つの構造体の別の欄にする。 */
        a[1] = ELEMENT_WORDS * 4;
        a[3] = a[1];
        a[0] = a[2] + (DWORD)(about->takes[2] - '0') * 4;
        guarded = 0;
    }
    wanted = array ? elements * (a[1] / 4) : about->words;
    filled = at;
    for (i = 0; i < filled; i++) {
        asked[i] = pool[i];
    }
}

/* xmm の登録の全ての欄を leftover にする。 */
static void fill(void) {
    static DWORD lanes[4] __attribute__((aligned(16)));
    lanes[0] = lanes[1] = lanes[2] = lanes[3] = leftover;
    __asm__ volatile("movaps %0, %%xmm0\n movaps %%xmm0, %%xmm1\n movaps %%xmm0, %%xmm2\n movaps %%xmm0, %%xmm3\n movaps %%xmm0, %%xmm4\n movaps %%xmm0, %%xmm5\n movaps %%xmm0, %%xmm6\n movaps %%xmm0, %%xmm7" : : "m"(lanes));
}

/* prepare が作った引数で呼び、答えを精度の欄 single の場所へ残す。 */
static void ask(void *function, DWORD single) {
    const DWORD *place;
    DWORD i;
    for (i = 0; i < filled; i++) {
        pool[i] = asked[i];
    }
    for (i = 0; i <= wanted; i++) {
        outside[i] = UNTOUCHED;
    }
    determined = UNTOUCHED;
    returned[single][0] = 0;
    returned[single][1] = 0;
    clear();
    precision(single);
    fill();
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
    flags[single] = raised();
    precision(0);
    if (count > 1 && returned[single][0] == a[0]) {
        returned[single][0] = 1;
    }
    determinant[single] = determined;
    place = count > 1 ? (const DWORD *)a[0] : outside;
    for (i = 0; i <= wanted; i++) {
        answer[single][i] = i < wanted || guarded ? place[i] : UNTOUCHED;
    }
}

/* 関数の番号 function と回の番号 round の入力の種。 */
static DWORD seed_of(DWORD function, DWORD round) {
    return (function + 1u) * 0x9E3779B9u ^ (round + 1u) * 0x85EBCA6Bu;
}

#endif
