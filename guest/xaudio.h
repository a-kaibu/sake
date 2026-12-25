/* XAudio2 のゲスト (guest/xaudio*.c) の共通の型と、方法を呼ぶ形。 */
#ifndef SAKE_GUEST_XAUDIO_H
#define SAKE_GUEST_XAUDIO_H

#include "winmm.h"
#include "out.h"

IMPORT LONG WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI Sleep(DWORD ms);

/* 小数を使う翻訳の単位が求める印。 */
int _fltused = 1;

typedef struct { void *const *v; } Object;
typedef unsigned long long QUAD;
#pragma pack(push, 1)
typedef struct { WORD tag, channels; DWORD rate, average; WORD align, bits, extra; } WAVE;
typedef struct { UINT flags, bytes; const BYTE *data; UINT begin, length, loop_begin, loop_length, loops; void *context; } BUFFER;
typedef struct { void *context; UINT queued; QUAD played; } STATE;
typedef struct { UINT flags; Object *voice; } SEND;
typedef struct { UINT count; SEND *sends; } SENDS;
typedef struct { UINT creation, active, channels, rate; } DETAILS;
typedef struct { UINT kind; float frequency, one_over_q; } FILTER;
typedef struct { QUAD audio, total; UINT minimum, maximum, memory, latency, glitches, active, all, submix, resamplers, matrices, sources, xma; } PERFORMANCE;
#pragma pack(pop)
#define CALL(object, at, type) ((type)(object)->v[at])
typedef LONG(WINAPI *F0)(Object *);
typedef LONG(WINAPI *F1)(Object *, DWORD);
typedef LONG(WINAPI *F2)(Object *, DWORD, DWORD);
typedef LONG(WINAPI *F3)(Object *, DWORD, DWORD, DWORD);
typedef LONG(WINAPI *F4)(Object *, DWORD, DWORD, DWORD, DWORD);
typedef LONG(WINAPI *F5)(Object *, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef LONG(WINAPI *F7)(Object *, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);

static Object *engine;
static Object *master;

static inline DWORD bits_of(float number) {
    union { float number; DWORD bits; } both;
    both.number = number;
    return both.bits;
}

static inline void value(const char *name, DWORD number) {
    put(name);
    put("=");
    put_hex(number);
}

#endif
