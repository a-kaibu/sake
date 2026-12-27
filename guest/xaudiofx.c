/*
 * XAudio2 (2.9) の効果の列を、ソース声、混ぜる声、主の声に置いて、効果の呼ばれ方を書き出す。拍の数は時間で変わるので、
 * Process は、直前と違う呼ばれ方だけを書く。
 */
#include "xaudio.h"

IMPORT LONG WINAPI XAudio2Create(void **out, UINT flags, UINT processor);
IMPORT void *WINAPI CoTaskMemAlloc(DWORD size);
IMPORT DWORD WINAPI GetCurrentThreadId(void);

#pragma pack(push, 1)
typedef struct { Object *effect; int initial; UINT channels; } EFFECT;
typedef struct { UINT count; EFFECT *effects; } CHAIN;
typedef struct { float *data; UINT flags, frames; } PIECE;
typedef struct { const WAVE *format; UINT frames; } LOCKING;
#pragma pack(pop)

typedef struct {
    void *const *v;
    void *const *extra;
    char name;
    DWORD refs, plain;
    DWORD seen[8];
    DWORD parameter;
    DWORD forced;
    /* 再び lock しても、同じ Process の列の直前の値を残す。エンジンを作る前に決める。 */
    DWORD keep_seen;
} XAPO;

static DWORD first_thread;
static XAPO one, two;
static BYTE pcm[192000 * 4];

/* 鳴らすスレッドの呼び出しは、書く順が時間で混ざらないように溜めて、決まった所で書く。 */
typedef struct {
    char name;
    const char *what;
    DWORD count, numbers[24];
} EVENT;

static EVENT events[512];
static volatile DWORD kept;
static DWORD written;

static void write_event(char thread, const EVENT *e) {
    char tag[4];
    DWORD i;
    tag[0] = thread;
    tag[1] = ' ';
    tag[2] = e->name;
    tag[3] = 0;
    put(tag);
    put(e->what);
    for (i = 0; i < e->count; i++) {
        value("", e->numbers[i]);
    }
    put("\r\n");
}

static void event(const XAPO *x, const char *what, const DWORD *numbers, DWORD count) {
    static EVENT now;
    int main_thread = GetCurrentThreadId() == first_thread;
    EVENT *e = main_thread ? &now : kept < 512 ? &events[kept] : NULL;
    DWORD i;
    if (e == NULL) {
        return;
    }
    e->name = x->name;
    e->what = what;
    e->count = count;
    for (i = 0; i < count; i++) {
        ((volatile DWORD *)e->numbers)[i] = numbers[i];
    }
    if (main_thread) {
        write_event('a', e);
    } else {
        kept++;
    }
}

static void flush(void) {
    while (written < kept) {
        write_event('s', &events[written]);
        written++;
    }
}

static LONG WINAPI query(XAPO *self, const DWORD *iid, void **to) {
    event(self, " query", iid, 1);
    if (iid[0] == 0x26d95c66u) {
        if (self->plain) {
            *to = NULL;
            return (LONG)0x80004002u;
        }
        *to = &self->extra;
    } else {
        *to = self;
    }
    self->refs++;
    return 0;
}
static DWORD WINAPI hold(XAPO *self) { return ++self->refs; }
static DWORD WINAPI release(XAPO *self) {
    DWORD left = --self->refs;
    event(self, " release", &left, 1);
    return left;
}
static LONG WINAPI properties(XAPO *self, void **to) {
    static const DWORD tail[] = {1, 0, 0x3F, 1, 1, 1, 1};
    volatile BYTE *made = CoTaskMemAlloc(16 + 1024 + 28);
    DWORD i;
    for (i = 0; i < 1040; i++) {
        made[i] = 0;
    }
    for (i = 0; i < 7; i++) {
        ((volatile DWORD *)(volatile void *)(made + 1040))[i] = tail[i];
    }
    *to = (void *)made;
    event(self, " properties", NULL, 0);
    return 0;
}
static LONG WINAPI supported(void *self, const void *other, const void *asked, void **near) {
    (void)self; (void)other; (void)asked;
    if (near != NULL) {
        *near = NULL;
    }
    return 0;
}
static LONG WINAPI start_with(void *self, const void *data, UINT size) { (void)self; (void)data; (void)size; return 0; }
static void WINAPI reset(XAPO *self) {
    event(self, " reset", NULL, 0);
}
static void format(DWORD *to, const LOCKING *of) {
    const BYTE *bytes = (const BYTE *)of->format;
    to[0] = of->format->tag;
    to[1] = of->format->channels;
    to[2] = of->format->rate;
    to[3] = of->format->bits;
    to[4] = of->format->align;
    to[5] = of->format->extra;
    to[6] = of->frames;
    to[7] = *(const WORD *)(const void *)(bytes + 18);
    to[8] = *(const DWORD *)(const void *)(bytes + 20);
    to[9] = *(const DWORD *)(const void *)(bytes + 24);
}
static LONG WINAPI lock(XAPO *self, UINT from_count, const LOCKING *from, UINT to_count, const LOCKING *to) {
    static DWORD numbers[22];
    DWORD i;
    if (!self->keep_seen) {
        for (i = 0; i < 8; i++) {
            self->seen[i] = 0xFFFFFFFFu;
        }
    }
    numbers[0] = from_count;
    numbers[1] = to_count;
    format(numbers + 2, from);
    format(numbers + 12, to);
    event(self, " lock", numbers, 22);
    return 0;
}
static void WINAPI unlock(void *self) {
    event(self, " unlock", NULL, 0);
}
static void WINAPI process(XAPO *self, UINT from_count, const PIECE *from, UINT to_count, PIECE *to, int enabled) {
    DWORD now[8], i, differs = 0, channels = 2;
    float first = from->flags == 0 ? 0.0f : from->data[0];
    now[0] = from_count * 16 + to_count;
    now[1] = from->flags;
    now[2] = from->frames;
    now[3] = to->flags;
    now[4] = (DWORD)enabled;
    now[5] = from->data == to->data;
    now[6] = bits_of(first);
    now[7] = to->frames;
    for (i = 0; i < 8; i++) {
        differs |= now[i] != self->seen[i];
        self->seen[i] = now[i];
    }
    if (enabled && from->flags != 0) {
        for (i = 0; i < from->frames * channels; i++) {
            to->data[i] = from->data[i] + 0.125f;
        }
    } else if (from->data != to->data && from->flags != 0) {
        for (i = 0; i < from->frames * channels; i++) {
            to->data[i] = from->data[i];
        }
    }
    to->flags = from->flags;
    to->frames = from->frames;
    if (self->forced && from->flags == 0) {
        for (i = 0; i < from->frames * channels; i++) {
            to->data[i] = 0.25f;
        }
        to->flags = 1;
    }
    if (differs) {
        event(self, " process", now, 8);
    }
}
static UINT WINAPI frames_of(void *self, UINT frames) { (void)self; return frames; }
static void *const table[] = {(void *)query, (void *)hold, (void *)release, (void *)properties, (void *)supported, (void *)supported, (void *)start_with, (void *)reset, (void *)lock, (void *)unlock, (void *)process, (void *)frames_of, (void *)frames_of};

/* IXAPOParameters は、XAPO の二つ目の表。 */
static XAPO *outer(void *extra) {
    return (XAPO *)(void *)((BYTE *)extra - sizeof(void *));
}
static LONG WINAPI extra_query(void *self, const DWORD *iid, void **to) { return query(outer(self), iid, to); }
static DWORD WINAPI extra_hold(void *self) { return hold(outer(self)); }
static DWORD WINAPI extra_release(void *self) { return release(outer(self)); }
static void WINAPI set(void *self, const void *from, UINT size) {
    XAPO *x = outer(self);
    DWORD numbers[2];
    x->parameter = *(const DWORD *)from;
    numbers[0] = size;
    numbers[1] = x->parameter;
    event(x, " set", numbers, 2);
}
static void WINAPI get(void *self, void *to, UINT size) {
    XAPO *x = outer(self);
    DWORD numbers = size;
    *(DWORD *)to = x->parameter;
    event(x, " get", &numbers, 1);
}
static void *const extra_table[] = {(void *)extra_query, (void *)extra_hold, (void *)extra_release, (void *)set, (void *)get};

static void fresh(XAPO *x, char name, DWORD plain, DWORD keep_seen) {
    volatile BYTE *to = (BYTE *)x;
    DWORD i;
    for (i = 0; i < sizeof *x; i++) {
        to[i] = 0;
    }
    x->v = table;
    x->extra = extra_table;
    x->name = name;
    x->plain = plain;
    x->refs = 1;
    x->keep_seen = keep_seen;
    for (i = 0; i < 8; i++) {
        x->seen[i] = 0xFFFFFFFFu;
    }
}

static EFFECT slots[2];
static CHAIN chain;

static CHAIN *list(XAPO *first, XAPO *second, int on) {
    slots[0].effect = (Object *)first;
    slots[0].initial = on;
    slots[0].channels = 2;
    slots[1].effect = (Object *)second;
    slots[1].initial = 1;
    slots[1].channels = 2;
    chain.effects = slots;
    chain.count = second == NULL ? 1u : 2u;
    return &chain;
}

static void code(const char *name, DWORD result) {
    Sleep(150);
    flush();
    value(name, result);
    put("\r\n");
}

static void states(Object *voice, DWORD index) {
    DWORD on = 7;
    CALL(voice, 5, F2)(voice, index, (DWORD)&on);
    code("state", on);
}

/* scene: 0 ソース声の効果、1 混ぜる声の効果、2 主の声の効果。 */
static void scene(const char *name, DWORD where, DWORD rate) {
    static WAVE wave = {1, 2, 48000, 192000, 4, 16, 0};
    static SEND send;
    SENDS sends = {1, &send};
    static BUFFER buffer;
    Object *source = NULL, *submix = NULL, *voice;
    DWORD i, word = 1234, back = 0x55555555u;
    wave.rate = rate;
    wave.average = rate * 4;
    fresh(&one, '1', 0, 0);
    /* swap では前の列の two と新しい列の two は同じもの。再 lock で前の列の拍をもう一度書かない。
     * 新しい列では先頭の標本が変わるので、その Process は必ず書く。主の声の場面は swap をしない。 */
    fresh(&two, '2', 1, where != 2);
    put("== ");
    put(name);
    put("\r\n");
    XAudio2Create((void **)&engine, 0, 1);
    CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 48000, 0, 0, where == 2 ? (DWORD)list(&one, &two, 1) : 0, 6);
    if (where == 1) {
        code("submix.create", (DWORD)CALL(engine, 6, F7)(engine, (DWORD)&submix, 2, 48000, 0, 0, 0, (DWORD)list(&one, &two, 1)));
        send.voice = submix;
    }
    code("source.create", (DWORD)CALL(engine, 5, F7)(engine, (DWORD)&source, (DWORD)&wave, 0, bits_of(2.0f), 0, where == 1 ? (DWORD)&sends : 0, where == 0 ? (DWORD)list(&one, &two, 1) : 0));
    voice = where == 0 ? source : where == 1 ? submix : master;
    for (i = 0; i < sizeof pcm / 4; i++) {
        ((DWORD *)(void *)pcm)[i] = 0x20004000u;
    }
    buffer.bytes = sizeof pcm;
    buffer.data = pcm;
    /* 遅い環境でも、場面の間に鳴り終わらないように繰り返す。 */
    buffer.loops = 255;
    CALL(source, 21, F2)(source, (DWORD)&buffer, 0);
    put("-- start\r\n");
    code("start", (DWORD)CALL(source, 19, F2)(source, 0, 0));
    states(voice, 0);
    if (where == 2) {
        static float half[2] = {0.5f, 0.25f};
        put("-- volume\r\n");
        code("volume", (DWORD)CALL(voice, 12, F2)(voice, bits_of(0.5f), 0));
        code("channels", (DWORD)CALL(voice, 14, F3)(voice, 2, (DWORD)half, 0));
        code("volume", (DWORD)CALL(voice, 12, F2)(voice, bits_of(1.0f), 0));
    }
    put("-- parameters\r\n");
    code("set", (DWORD)CALL(voice, 6, F4)(voice, 0, (DWORD)&word, 4, 0));
    {
        DWORD result = (DWORD)CALL(voice, 7, F3)(voice, 0, (DWORD)&back, 4);
        value("at.once", back);
        put("\r\n");
        code("get", result);
    }
    value("value", back);
    put("\r\n");
    code("set.plain", (DWORD)CALL(voice, 6, F4)(voice, 1, (DWORD)&word, 4, 0));
    back = 0x55555555u;
    code("get.plain", (DWORD)CALL(voice, 7, F3)(voice, 1, (DWORD)&back, 4));
    value("value", back);
    put("\r\n");
    code("set.outside", (DWORD)CALL(voice, 6, F4)(voice, 2, (DWORD)&word, 4, 0));
    code("get.outside", (DWORD)CALL(voice, 7, F3)(voice, 2, (DWORD)&back, 4));
    put("-- disable\r\n");
    code("disable", (DWORD)CALL(voice, 4, F2)(voice, 0, 0));
    states(voice, 0);
    code("enable", (DWORD)CALL(voice, 3, F2)(voice, 0, 0));
    states(voice, 0);
    code("enable.outside", (DWORD)CALL(voice, 3, F2)(voice, 2, 0));
    states(voice, 2);
    put("-- stop\r\n");
    code("stop", (DWORD)CALL(source, 20, F2)(source, 0, 0));
    put("-- again\r\n");
    code("start", (DWORD)CALL(source, 19, F2)(source, 0, 0));
    /* 主の声は入力が無くても毎拍効果を通すので、同じ効果を続けて使う入れ替えは、前の列の呼び出しが混ざる回数が時間で変わる。 */
    if (where != 2) {
        put("-- swap\r\n");
        code("chain", (DWORD)CALL(voice, 2, F1)(voice, (DWORD)list(&two, NULL, 1)));
    }
    put("-- off\r\n");
    code("chain", (DWORD)CALL(voice, 2, F1)(voice, (DWORD)list(&one, NULL, 0)));
    states(voice, 0);
    put("-- none\r\n");
    code("chain", (DWORD)CALL(voice, 2, F1)(voice, 0));
    put("-- destroy\r\n");
    code("chain", (DWORD)CALL(voice, 2, F1)(voice, (DWORD)list(&one, &two, 1)));
    CALL(source, 18, F0)(source);
    Sleep(150);
    flush();
    if (submix != NULL) {
        CALL(submix, 18, F0)(submix);
    }
    Sleep(150);
    flush();
    put("destroyed\r\n");
    CALL(master, 18, F0)(master);
    CALL(engine, 2, F0)(engine);
    flush();
    value("refs", one.refs);
    value(" ", two.refs);
    put("\r\n");
}

/* 混ぜる声の効果から主の声の効果へ、無音の印がどう渡るか。 */
static void both(const char *name, DWORD forced) {
    static WAVE wave = {1, 2, 48000, 192000, 4, 16, 0};
    static SEND send;
    SENDS sends = {1, &send};
    static BUFFER buffer;
    Object *source = NULL, *submix = NULL;
    fresh(&one, '1', 0, 0);
    fresh(&two, '2', 1, 0);
    two.forced = forced;
    put("== ");
    put(name);
    put("\r\n");
    XAudio2Create((void **)&engine, 0, 1);
    /* 主の声の初めの拍が、混ぜる声を作る前に済むようにする。 */
    code("master.create", (DWORD)CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 48000, 0, 0, (DWORD)list(&one, NULL, 1), 6));
    code("submix.create", (DWORD)CALL(engine, 6, F7)(engine, (DWORD)&submix, 2, 48000, 0, 0, 0, (DWORD)list(&two, NULL, 1)));
    send.voice = submix;
    code("source.create", (DWORD)CALL(engine, 5, F7)(engine, (DWORD)&source, (DWORD)&wave, 0, bits_of(2.0f), 0, (DWORD)&sends, 0));
    buffer.bytes = sizeof pcm;
    buffer.data = pcm;
    buffer.loops = 255;
    CALL(source, 21, F2)(source, (DWORD)&buffer, 0);
    put("-- start\r\n");
    code("start", (DWORD)CALL(source, 19, F2)(source, 0, 0));
    put("-- stop\r\n");
    code("stop", (DWORD)CALL(source, 20, F2)(source, 0, 0));
    put("-- off\r\n");
    code("disable", (DWORD)CALL(submix, 4, F2)(submix, 0, 0));
    put("-- destroy\r\n");
    CALL(source, 18, F0)(source);
    Sleep(150);
    flush();
    CALL(submix, 18, F0)(submix);
    Sleep(150);
    flush();
    CALL(master, 18, F0)(master);
    CALL(engine, 2, F0)(engine);
    flush();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CoInitialize(NULL);
    first_thread = GetCurrentThreadId();
    scene("source", 0, 48000);
    scene("submix", 1, 48000);
    scene("master", 2, 48000);
    both("both", 0);
    both("forced", 1);
    scene("converted", 0, 44100);
    put("xaudiofx: end\r\n");
    ExitProcess(42);
}
