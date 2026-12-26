/* Direct3D 8 の画素を測るゲスト (guest/d3d8scene.c など) が共に使う装置・描く先・乱数・書き出し。
 *
 * SCENE_DUMP を定義して作ると、picture が全ての画素も書く (違う場面の調べ物に使う)。 */
#ifndef SAKE_GUEST_D3D8DEV_H
#define SAKE_GUEST_D3D8DEV_H

#include "out.h"
#include "d3d8.h"

/* clang が浮動小数点を使う翻訳単位に付ける印。 */
int _fltused = 0;

#define ONE 0x3F800000u
#define SIDE 24u
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

static void *dev;
static void *target;
static DWORD seed = 0x2545F491u;

static inline DWORD call0(DWORD slot) {
    return SLOT(CALL0, dev, slot)(dev);
}

static inline DWORD call1(DWORD slot, DWORD a) {
    return SLOT(CALL1, dev, slot)(dev, a);
}

static inline DWORD call2(DWORD slot, DWORD a, DWORD b) {
    return SLOT(CALL2, dev, slot)(dev, a, b);
}

static inline DWORD call3(DWORD slot, DWORD a, DWORD b, DWORD c) {
    return SLOT(CALL3, dev, slot)(dev, a, b, c);
}

static inline DWORD word(void) {
    seed ^= seed << 13;
    seed ^= seed >> 17;
    seed ^= seed << 5;
    return seed;
}

static inline DWORD below(DWORD count) {
    return (word() >> 8) % count;
}

/* `odds` 回に一回だけ真。 */
static inline int rare(DWORD odds) {
    return below(odds) == 0;
}

/* -8 から 8 の、1/64 の刻みの値。 */
static inline float real(float scale) {
    return ((float)(int)below(1025) - 512.0f) * scale / 512.0f;
}

static inline DWORD bits(float value) {
    union {
        float value;
        DWORD bits;
    } both;
    both.value = value;
    return both.bits;
}

static inline void render(DWORD state, DWORD value) {
    call2(DEVICE8_SET_RENDER_STATE, state, value);
}

static inline void stage(DWORD index, DWORD state, DWORD value) {
    call3(DEVICE8_SET_TEXTURE_STAGE_STATE, index, state, value);
}

/* FNV-1a の初めの値。 */
#define FNV_BASIS 0x811C9DC5u

/* `count` 個の語 `words` を、`hash` に続けて掛けた語ごとの FNV-1a。 */
static inline DWORD digest(DWORD hash, const DWORD *words, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        hash = (hash ^ words[i]) * 0x01000193u;
    }
    return hash;
}

/* 描く先の語ごとの FNV-1a と、0 でない語の数。 */
static inline void picture(const char *name, DWORD number, DWORD hr) {
    DWORD locked[2] = {0, 0};
    DWORD form[8];
    DWORD got[3];
    DWORD hash = FNV_BASIS;
    DWORD y, x, bytes;
    DWORD lit = 0;
    SLOT(CALL1, target, SURFACE8_GET_DESC)(target, (DWORD)form);
    bytes = form[0] == 21 || form[0] == 22 ? 4 : 2;
    if (SLOT(CALL3, target, SURFACE8_LOCK_RECT)(target, (DWORD)locked, 0, 0x10) != 0) {
        line("unread", number);
        return;
    }
    for (y = 0; y < SIDE; y++) {
        const DWORD *row = (const DWORD *)(locked[1] + y * locked[0]);
        {
            static const DWORD asked[] = {65, 76, 82, 110, 123, 153, 162, 172, 182, 189, 193, 222, 223, 229, 265};
            DWORD a;
            for (a = 0; a < sizeof(asked) / sizeof(asked[0]); a++) {
                if (asked[a] == number && name[0] != 'f') {
                    d3d_words(" row", y, row, SIDE * bytes / 4);
                }
            }
        }
        for (x = 0; x < SIDE * bytes / 4; x++) {
            lit += row[x] != 0;
        }
        hash = digest(hash, row, SIDE * bytes / 4);
    }
    SLOT(CALL0, target, SURFACE8_UNLOCK_RECT)(target);
    got[0] = number;
    got[1] = lit;
    got[2] = hash;
    d3d_words(name, hr, got, 3);
}

/* 一辺 SIDE の、CPU が読める描く先を作って据える。深度の面は `depth` (0 なら無し)。 */
static inline DWORD aim(DWORD format, void *depth) {
    DWORD hr = SLOT(CALL6, dev, DEVICE8_CREATE_RENDER_TARGET)(dev, SIDE, SIDE, format, 0, 1, (DWORD)&target);
    return hr | call2(DEVICE8_SET_RENDER_TARGET, (DWORD)target, (DWORD)depth);
}

static inline DWORD clear(DWORD flags, DWORD color, DWORD z, DWORD stencil) {
    return SLOT(CALL6, dev, DEVICE8_CLEAR)(dev, 0, 0, flags, color, z, stencil);
}

static inline DWORD draw_up(DWORD kind, DWORD count, const void *list, DWORD words) {
    return SLOT(CALL4, dev, DEVICE8_DRAW_PRIMITIVE_UP)(dev, kind, count, (DWORD)list, 4 * words);
}

/* 窓と、旗 0x20 の装置を作る。 */
static inline void start(const char *name) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc = {0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, name};
    DWORD words[PRESENT8_WORDS];
    void *d3d;
    HWND window;
    wc.instance = instance;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, name, name, 0x00CA0000u, 26, 26, 336, 279, NULL, NULL, instance, NULL);
    d3d = Direct3DCreate8(220);
    if (d3d == NULL) {
        ExitProcess(1);
    }
    d3d_fill(words, PRESENT8_WORDS, 0);
    words[0] = 320;
    words[1] = 240;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = 1;
    words[5] = 1;
    words[6] = (DWORD)window;
    words[7] = 1;
    if (SLOT(CALL6, d3d, D3D8_CREATE_DEVICE)(d3d, 0, 1, (DWORD)window, 0x20, (DWORD)words, (DWORD)&dev) != 0) {
        ExitProcess(3);
    }
}

#endif
