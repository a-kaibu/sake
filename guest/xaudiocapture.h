/*
 * 主の声に置いて、混ぜた後の標本を取り出す自作の効果 (XAPO)。xaudiomix と xaudiofmix が使う。
 */
#ifndef SAKE_GUEST_XAUDIOCAPTURE_H
#define SAKE_GUEST_XAUDIOCAPTURE_H

#include "xaudiomix.h"

IMPORT void *WINAPI CoTaskMemAlloc(DWORD size);

#pragma pack(push, 1)
typedef struct { Object *effect; int initial; UINT channels; } EFFECT;
typedef struct { UINT count; EFFECT *effects; } CHAIN;
typedef struct { float *data; UINT flags, frames; } PIECE;
#pragma pack(pop)

#define FRAMES (2000 * PASSES)
static float heard[FRAMES * 2];
static volatile DWORD kept;

static LONG WINAPI query(void *self, const DWORD *iid, void **to) {
    (void)iid;
    *to = self;
    return 0;
}
static DWORD WINAPI hold(void *self) {
    (void)self;
    return 2;
}
static LONG WINAPI properties(void *self, void **to) {
    static const DWORD tail[] = {1, 0, 0x3F, 1, 1, 1, 1};
    BYTE *made = CoTaskMemAlloc(16 + 1024 + 28);
    DWORD i;
    (void)self;
    for (i = 0; i < 1040; i++) {
        made[i] = 0;
    }
    for (i = 0; i < 7; i++) {
        ((DWORD *)(void *)(made + 1040))[i] = tail[i];
    }
    *to = made;
    return 0;
}
static LONG WINAPI supported(void *self, const void *other, const void *asked, void **near) {
    (void)self;
    (void)other;
    (void)asked;
    if (near != NULL) {
        *near = NULL;
    }
    return 0;
}
static LONG WINAPI start_with(void *self, const void *data, UINT size) {
    (void)self;
    (void)data;
    (void)size;
    return 0;
}
static void WINAPI reset(void *self) {
    (void)self;
}
static LONG WINAPI lock(void *self, UINT from_count, const void *from, UINT to_count, const void *to) {
    (void)self;
    (void)from_count;
    (void)from;
    (void)to_count;
    (void)to;
    return 0;
}
static void WINAPI unlock(void *self) {
    (void)self;
}
static void WINAPI process(void *self, UINT from_count, const PIECE *from, UINT to_count, PIECE *to, int enabled) {
    UINT i;
    (void)self;
    (void)from_count;
    (void)to_count;
    (void)enabled;
    to->flags = from->flags;
    to->frames = from->frames;
    if (left == 0 || !opened) {
        return;
    }
    for (i = 0; i < from->frames && kept < FRAMES; i++) {
        heard[2 * kept] = from->flags == 0 ? 0 : from->data[2 * i];
        heard[2 * kept + 1] = from->flags == 0 ? 0 : from->data[2 * i + 1];
        kept++;
    }
}
static UINT WINAPI frames_of(void *self, UINT frames) {
    (void)self;
    return frames;
}
static void *const effect_table[] = {(void *)query, (void *)hold, (void *)hold, (void *)properties, (void *)supported, (void *)supported, (void *)start_with, (void *)reset, (void *)lock, (void *)unlock, (void *)process, (void *)frames_of, (void *)frames_of};
static Object effect = {effect_table};

/* 主の声に置く効果の列。 */
static CHAIN *capture_chain(void) {
    static EFFECT effects[1];
    static CHAIN chain;
    effects[0].effect = &effect;
    effects[0].initial = 1;
    effects[0].channels = 2;
    chain.count = 1;
    chain.effects = effects;
    return &chain;
}

#endif
