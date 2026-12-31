/* X3DAudio (x3daudio1_7.dll と xaudio2_9.dll) を二つとも呼んで答えを書く、guest/x3dplace.c と guest/x3dscene.c の共通の部分。 */
#ifndef SAKE_GUEST_X3D_H
#define SAKE_GUEST_X3D_H

#include "winmm.h"

int _fltused = 1;
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

static HANDLE out;
static char store[32768];
static DWORD filled;
static void flush(void) {
    DWORD written;
    WriteFile(out, store, filled, &written, NULL);
    filled = 0;
}
static void put(const char *text) {
    while (*text != 0) {
        if (filled == sizeof store) {
            flush();
        }
        store[filled++] = *text;
        /* 途中で落ちても、そこまでの行が残るように、行ごとに書き出す。 */
        if (*text++ == '\n') {
            flush();
        }
    }
}
static void hex(DWORD value) {
    char digits[10];
    int i;
    digits[0] = ' ';
    for (i = 0; i < 8; i++) {
        DWORD nibble = (value >> (28 - 4 * i)) & 0xFu;
        digits[1 + i] = (char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10));
    }
    digits[9] = 0;
    put(digits);
}
static void number(int value) {
    char text[14];
    int at = 13;
    DWORD rest = value < 0 ? (DWORD)-value : (DWORD)value;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + rest % 10);
        rest /= 10;
    } while (rest != 0);
    if (value < 0) {
        text[--at] = '-';
    }
    text[--at] = ' ';
    put(text + at);
}

typedef struct { float x, y, z; } V;
typedef struct { float inner, outer, inner_volume, outer_volume, inner_lpf, outer_lpf, inner_reverb, outer_reverb; } CONE;
#pragma pack(push, 1)
typedef struct { float distance, setting; } POINT_;
typedef struct { const POINT_ *points; DWORD count; } CURVE;
typedef struct { V front, top, position, velocity; const CONE *cone; } LISTENER;
typedef struct {
    const CONE *cone;
    V front, top, position, velocity;
    float inner_radius, inner_angle;
    DWORD channels;
    float channel_radius;
    const float *azimuths;
    const CURVE *volume, *lfe, *lpf_direct, *lpf_reverb, *reverb;
    float scaler, doppler;
} EMITTER;
typedef struct { DWORD *matrix, *delays; DWORD from, to; DWORD rest[8]; } SETTINGS;
#pragma pack(pop)
typedef int(__cdecl *INITIALIZE)(DWORD mask, float speed, DWORD *handle);
typedef void(__cdecl *CALCULATE)(const DWORD *handle, const LISTENER *listener, const EMITTER *emitter, DWORD flags, SETTINGS *settings);

static INITIALIZE initialize[2];
static CALCULATE calculate[2];
static DWORD handles[2][8];
static LISTENER listener;
static EMITTER emitter;
static DWORD outputs;
static DWORD delays;
/* 0 でなければ、行を書かずに二つの版の答えのハッシュだけを取る。 */
static DWORD digest;
static DWORD sums[2];

static void reset(void) {
    static const V zero = {0, 0, 0};
    static const V ahead = {0, 0, 1};
    static const V above = {0, 1, 0};
    listener.front = ahead;
    listener.top = above;
    listener.position = zero;
    listener.velocity = zero;
    listener.cone = NULL;
    emitter.cone = NULL;
    emitter.front = ahead;
    emitter.top = above;
    emitter.position = zero;
    emitter.velocity = zero;
    emitter.inner_radius = 0;
    emitter.inner_angle = 0;
    emitter.channels = 1;
    emitter.channel_radius = 1;
    emitter.azimuths = NULL;
    emitter.volume = emitter.lfe = emitter.lpf_direct = emitter.lpf_reverb = emitter.reverb = NULL;
    emitter.scaler = 1;
    emitter.doppler = 1;
}

static void speakers(DWORD mask, float speed) {
    DWORD bit;
    int k;
    outputs = 0;
    for (bit = 0; bit < 32; bit++) {
        outputs += mask >> bit & 1;
    }
    for (k = 0; k < 2; k++) {
        initialize[k](mask, speed, handles[k]);
    }
}

#define CELLS 64
/* 行列の前の欄。低音の話者の無い配置に REDIRECT_TO_LFE を渡すと、行列の前に書く。 */
#define BEFORE 8

/* 使う所までを印の値で埋める。 */
static void fill(DWORD *words, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        words[i] = 0x55555555;
    }
}

static void words_of(const char *name, const DWORD *words, DWORD count, DWORD *sum) {
    DWORD i;
    if (!digest) {
        put(name);
    }
    for (i = 0; i < count; i++) {
        if (digest) {
            *sum = (*sum ^ words[i]) * 16777619u;
        } else {
            hex(words[i]);
        }
    }
}

/* 二つの版で計算し、行列と遅れとほかの答えを書く。二つ目の版は一つ目と違うときだけ書く。行列の後ろの一つは、はみ出して書かないことを見る。 */
static void ask(DWORD flags) {
    static DWORD room[2][BEFORE + CELLS];
    DWORD *matrix[2];
    static DWORD late[2][CELLS];
    SETTINGS settings[2];
    DWORD cells = outputs * emitter.channels + 1;
    int same = 1;
    DWORD i;
    int k;
    for (k = 0; k < 2; k++) {
        fill((DWORD *)(void *)&settings[k], sizeof settings[k] / 4);
        fill(room[k], BEFORE + cells);
        matrix[k] = &room[k][BEFORE];
        fill(late[k], outputs + 1);
        settings[k].matrix = matrix[k];
        settings[k].delays = delays ? late[k] : NULL;
        settings[k].from = emitter.channels;
        settings[k].to = outputs;
        calculate[k](handles[k], &listener, &emitter, flags, &settings[k]);
    }
    for (i = 0; i < BEFORE + cells; i++) {
        same &= room[0][i] == room[1][i];
    }
    for (i = 0; delays && i < outputs + 1; i++) {
        same &= late[0][i] == late[1][i];
    }
    for (i = 0; i < 8; i++) {
        same &= settings[0].rest[i] == settings[1].rest[i];
    }
    for (k = 0; k < 2; k++) {
        if (k == 1 && !digest) {
            if (same) {
                break;
            }
            put(" | other");
        }
        for (i = 0; i < BEFORE && room[k][i] == 0x55555555; i++) {
        }
        if (i < BEFORE) {
            words_of(" before", room[k], BEFORE, &sums[k]);
        }
        if (flags & 1) {
            words_of(" m", matrix[k], cells - (matrix[k][cells - 1] == 0x55555555), &sums[k]);
        }
        if (delays) {
            words_of(" d", late[k], outputs + (late[k][outputs] != 0x55555555), &sums[k]);
        }
        if (flags != 1) {
            words_of(" r", settings[k].rest, 8, &sums[k]);
        }
    }
    if (!digest) {
        put("\r\n");
    }
}

static void place(float x, float y, float z) {
    emitter.position.x = x;
    emitter.position.y = y;
    emitter.position.z = z;
}

static void at(const char *name, float x, float y, float z, DWORD flags) {
    place(x, y, z);
    put(name);
    number((int)(x * 16));
    number((int)(y * 16));
    number((int)(z * 16));
    ask(flags);
}

/* 平らな格子の全ての点。 */
static void grid(const char *name, int reach, float step, float y, DWORD flags) {
    int x;
    int z;
    for (z = -reach; z <= reach; z++) {
        for (x = -reach; x <= reach; x++) {
            at(name, (float)x * step, y, (float)z * step, flags);
        }
    }
}

static void digests(void) {
    hex(sums[0]);
    if (sums[1] == sums[0]) {
        put(" same");
    } else {
        hex(sums[1]);
    }
    put("\r\n");
}

static void digest_begin(void) {
    digest = 1;
    sums[0] = sums[1] = 2166136261u;
}

/* 格子の横の並びごとに、二つの版の答えのハッシュを書く。 */
static void sums_of(const char *name, int reach, float step, float y, DWORD flags) {
    int x;
    int z;
    for (z = -reach; z <= reach; z++) {
        digest_begin();
        for (x = -reach; x <= reach; x++) {
            place((float)x * step, y, (float)z * step);
            ask(flags);
        }
        digest = 0;
        put(name);
        number(z);
        digests();
    }
}

static void begin(const char *name) {
    static const char *const names[] = {"x3daudio1_7.dll", "xaudio2_9.dll"};
    int k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(name);
    put(": start\r\n");
    for (k = 0; k < 2; k++) {
        HANDLE module = LoadLibraryA(names[k]);
        initialize[k] = (INITIALIZE)GetProcAddress(module, "X3DAudioInitialize");
        calculate[k] = (CALCULATE)GetProcAddress(module, "X3DAudioCalculate");
    }
}

__attribute__((noreturn)) static void finish(const char *name) {
    put(name);
    put(": end\r\n");
    flush();
    ExitProcess(42);
}

#define PI 3.141592654f

#endif
