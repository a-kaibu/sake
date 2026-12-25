/* DirectWrite のレイアウトの、下線と取り消し線だけを詳しく書く描き手。効果は番号で書く。 */
#ifndef SAKE_GUEST_DWLINED_H
#define SAKE_GUEST_DWLINED_H

#include "dwrender.h"

static const WCHAR PROPORTIONAL[] = {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR JAPANESE[] = {'j', 'a', '-', 'j', 'p', 0};

typedef HRESULT(WINAPI *SPACINGFN)(void *self, DWORD method, DWORD height, DWORD baseline);

/* 描く効果。AddRef と Release だけを呼ばれる。 */
static HRESULT WINAPI effect_query(void *self, const GUID *iid, void **got) {
    (void)self;
    (void)iid;
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI effect_count(void *self) {
    (void)self;
    return 1;
}
static const void *const EFFECT_METHODS[] = {(const void *)effect_query, (const void *)effect_count, (const void *)effect_count};
static const void *const *effects[2] = {EFFECT_METHODS, EFFECT_METHODS};

/* 線だけを書く描き手。効果は番号で書く。 */
static HRESULT WINAPI silent_run(void *self, void *context, DWORD x, DWORD y, DWORD measuring, const GlyphRun *run, const RunDescription *about, void *effect) {
    (void)self;
    (void)context;
    (void)measuring;
    (void)effect;
    add("  run at=");
    add_hex(x, 8);
    add(",");
    add_hex(y, 8);
    add_field(" position=", about->position);
    add_field(" length=", about->length);
    add_field(" offsets=", run->offsets != NULL);
    flush();
    return 0;
}
static DWORD effect_number(void *effect) { return effect == NULL ? 0 : effect == (void *)&effects[0] ? 1 : 2; }
static HRESULT WINAPI numbered_under(void *self, void *context, DWORD x, DWORD y, const DWORD *words, void *effect) {
    return on_underline(self, context, x, y, words, (void *)effect_number(effect));
}
static HRESULT WINAPI numbered_strike(void *self, void *context, DWORD x, DWORD y, const DWORD *words, void *effect) {
    return on_strike(self, context, x, y, words, (void *)effect_number(effect));
}
static const void *const LINED[] = {(const void *)on_query, (const void *)on_add_ref, (const void *)on_release, (const void *)on_snapping, (const void *)on_transform, (const void *)on_pixels, (const void *)silent_run, (const void *)numbered_under, (const void *)numbered_strike, (const void *)on_inline};

static inline void *lined_layout(const Sample *sample, DWORD width, DWORD first, DWORD length) {
    void *layout = laid(sample, width, 0x41800000u);
    SLOT(layout, 36, RANGEDFN)(layout, 1, first, length);
    SLOT(layout, 37, RANGEDFN)(layout, 1, first, length);
    return layout;
}
static inline void drop(const char *name, void *layout) {
    draw(name, layout, 0, 0);
    release(layout);
}

#endif
