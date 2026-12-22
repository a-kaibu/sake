/*
 * sake の quartz.dll: フィルタグラフ (CLSID_FilterGraph) と標本の入れ物 (CLSID_MemoryAllocator)。ゲストの中で動く。
 *
 * グラフはゲームの持つフィルタ (C++ のオブジェクト) の方法を、自分のスレッドから呼び、その中から呼び返される。それは Windows の
 * quartz.dll と同じ形なので、互換層ではなくゲストの中の普通のコードで書く。MPEG-1 の分けと復号 (画素と標本の計算) と、MIDI の音楽の
 * グラフは互換層に任せる。
 */
#include "quartz/internal.h"
#include "quartz/graph.h"
#include "quartz/movie.h"

/* 浮動小数点を使う像の印と、clang が呼ぶ写し。 */
int _fltused = 1;
void *__cdecl memset(void *at, int value, DWORD size) {
    volatile BYTE *to = at;
    DWORD word = (BYTE)value * 0x01010101u;
    /* 音の輪の一秒の無音を書くので、4 バイトずつ。 */
    for (; size >= sizeof word; size -= sizeof word, to += sizeof word) { *(volatile DWORD *)to = word; }
    while (size-- != 0) { *to++ = (BYTE)value; }
    return at;
}
void *__cdecl memcpy(void *to, const void *from, DWORD size) {
    copy_bytes(to, from, size);
    return to;
}

typedef struct POOL POOL;
typedef struct SAMPLE SAMPLE;
static void take_back(POOL *pool, SAMPLE *sample);
static POOL *make_pool(void);
static void halt(GRAPH *graph, BOOL gently);
static void set_clock(GRAPH *graph, void *clock);
static void choose_clock(GRAPH *graph);
static void unplug(void *filter);
static void unplug_pin(void *pin);
static BOOL renders(void *filter);
static BOOL has_song(GRAPH *graph);
static BOOL each_open_input(GRAPH *graph, BOOL (*visit)(void *context, void *pin), void *context);
static MOVIE *open_movie(GRAPH *graph);
static void *movie_input(MOVIE *movie);
static HRESULT render_movie(MOVIE *movie);
static void close_movie(MOVIE *movie);
static void leave_source(MOVIE *movie);
static TIME end_of(const MOVIE *movie);

#include "quartz/palette.c"
#include "quartz/media.c"
#include "quartz/clock.c"
#include "quartz/pool.c"
#include "quartz/events.c"
#include "quartz/part.c"
#include "quartz/read.c"
#include "quartz/splitter.c"
#include "quartz/sound.c"
#include "quartz/picture.c"
#include "quartz/position.c"
#include "quartz/movie.c"
#include "quartz/control.c"
#include "quartz/seeking.c"
#include "quartz/audio.c"
#include "quartz/graph.c"

/* 互換層の CoCreateInstance が呼ぶ口: `kind` (0 はグラフ、1 は標本の入れ物) の新しいオブジェクトの `iid` の面。 */
HRESULT WINAPI CreateObject(DWORD kind, const GUID *iid, void **out) {
    HRESULT hr;
    if (kind == 0) { hr = make_graph(iid, out); } else {
        POOL *pool = make_pool();
        *out = NULL;
        if (pool == NULL) { return E_OUTOFMEMORY; }
        hr = pool_query(pool, iid, out);
        pool_release(pool);
    }
    SetLastError(0);
    return hr;
}
