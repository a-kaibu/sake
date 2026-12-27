/*
 * XAudio2 (2.9) の効果の列を付けた声を残したまま、エンジンを解放したときの効果の呼ばれ方を書き出す。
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
} XAPO;

static DWORD first_thread;
static XAPO one, two, three, four, five, six;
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
    for (i = 0; i < 8; i++) {
        self->seen[i] = 0xFFFFFFFFu;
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

static void fresh(XAPO *x, char name, DWORD plain) {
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

/* 一つか二つの効果の列。 */
static CHAIN *effects(XAPO *first, XAPO *second) {
    return list(first, second, 1);
}

static void refs(void) {
    value("refs", one.refs);
    value(" ", two.refs);
    value(" ", three.refs);
    value(" ", four.refs);
    value(" ", five.refs);
    value(" ", six.refs);
    put("\r\n");
}

static BUFFER buffer;

static void play(Object *source) {
    buffer.bytes = sizeof pcm;
    buffer.data = pcm;
    buffer.loops = 255;
    CALL(source, 21, F2)(source, (DWORD)&buffer, 0);
    code("start", (DWORD)CALL(source, 19, F2)(source, 0, 0));
}

/* order: 0 は主、混ぜる、ソース、ソースの順に作る。1 はソースを混ぜる声より先に作る。 */
static void scene(const char *name, DWORD order, DWORD playing, DWORD halted, DWORD held) {
    static WAVE wave = {1, 2, 48000, 192000, 4, 16, 0};
    static SEND send;
    SENDS sends = {1, &send};
    Object *first = NULL, *second = NULL, *submix = NULL;
    fresh(&one, '1', 0);
    fresh(&two, '2', 1);
    fresh(&three, '3', 0);
    fresh(&four, '4', 0);
    put("== ");
    put(name);
    put("\r\n");
    XAudio2Create((void **)&engine, 0, 1);
    code("master.create", (DWORD)CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 48000, 0, 0, (DWORD)effects(&one, NULL), 6));
    if (order == 1) {
        code("first.create", (DWORD)CALL(engine, 5, F7)(engine, (DWORD)&first, (DWORD)&wave, 0, bits_of(2.0f), 0, 0, (DWORD)effects(&three, NULL)));
    }
    code("submix.create", (DWORD)CALL(engine, 6, F7)(engine, (DWORD)&submix, 2, 48000, 0, 0, 0, (DWORD)effects(&two, NULL)));
    send.voice = submix;
    if (order == 0) {
        code("first.create", (DWORD)CALL(engine, 5, F7)(engine, (DWORD)&first, (DWORD)&wave, 0, bits_of(2.0f), 0, (DWORD)&sends, (DWORD)effects(&three, NULL)));
    }
    code("second.create", (DWORD)CALL(engine, 5, F7)(engine, (DWORD)&second, (DWORD)&wave, 0, bits_of(2.0f), 0, order == 0 ? 0 : (DWORD)&sends, (DWORD)effects(&four, NULL)));
    if (playing) {
        play(first);
        play(second);
    }
    if (halted) {
        CALL(engine, 9, F0)(engine);
        code("halted", 0);
    }
    if (held) {
        value("addref", (DWORD)CALL(engine, 1, F0)(engine));
        put("\r\n");
        code("release.held", (DWORD)CALL(engine, 2, F0)(engine));
    }
    put("-- release\r\n");
    code("release", (DWORD)CALL(engine, 2, F0)(engine));
    refs();
}

/* 混ぜる声を二つ (処理の段階 first と second)、ソース声を三つ持つエンジン。 */
static void many(const char *name, DWORD first, DWORD second) {
    static WAVE wave = {1, 2, 48000, 192000, 4, 16, 0};
    static XAPO *const all[] = {&one, &two, &three, &four, &five, &six};
    Object *made[3] = {NULL, NULL, NULL}, *early = NULL, *late = NULL;
    DWORD i;
    for (i = 0; i < 6; i++) {
        fresh(all[i], (char)('1' + i), 1);
    }
    put("== ");
    put(name);
    put("\r\n");
    XAudio2Create((void **)&engine, 0, 1);
    code("master.create", (DWORD)CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 48000, 0, 0, (DWORD)effects(&one, NULL), 6));
    code("submix.create", (DWORD)CALL(engine, 6, F7)(engine, (DWORD)&early, 2, 48000, 0, first, 0, (DWORD)effects(&two, NULL)));
    code("submix.create", (DWORD)CALL(engine, 6, F7)(engine, (DWORD)&late, 2, 48000, 0, second, 0, (DWORD)effects(&three, NULL)));
    for (i = 0; i < 3; i++) {
        code("source.create", (DWORD)CALL(engine, 5, F7)(engine, (DWORD)&made[i], (DWORD)&wave, 0, bits_of(2.0f), 0, 0, (DWORD)effects(all[3 + i], NULL)));
    }
    /* 二つ目のソース声を壊して作り直すと、後から作った順になる。 */
    if (first == second) {
        CALL(made[0], 18, F0)(made[0]);
        fresh(&four, '4', 1);
        code("source.again", (DWORD)CALL(engine, 5, F7)(engine, (DWORD)&made[0], (DWORD)&wave, 0, bits_of(2.0f), 0, 0, (DWORD)effects(&four, NULL)));
    }
    put("-- release\r\n");
    code("release", (DWORD)CALL(engine, 2, F0)(engine));
    refs();
}

/* 一つの声に二つの効果を付けたもの。 */
static void pair(const char *name, DWORD where) {
    static WAVE wave = {1, 2, 48000, 192000, 4, 16, 0};
    Object *source = NULL;
    fresh(&one, '1', 0);
    fresh(&two, '2', 1);
    fresh(&three, '3', 0);
    fresh(&four, '4', 0);
    put("== ");
    put(name);
    put("\r\n");
    XAudio2Create((void **)&engine, 0, 1);
    code("master.create", (DWORD)CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 48000, 0, 0, where == 1 ? (DWORD)effects(&one, &two) : 0, 6));
    code("source.create", (DWORD)CALL(engine, 5, F7)(engine, (DWORD)&source, (DWORD)&wave, 0, bits_of(2.0f), 0, 0, where == 0 ? (DWORD)effects(&one, &two) : 0));
    put("-- release\r\n");
    code("release", (DWORD)CALL(engine, 2, F0)(engine));
    refs();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CoInitialize(NULL);
    first_thread = GetCurrentThreadId();
    scene("idle", 0, 0, 0, 0);
    scene("playing", 0, 1, 0, 0);
    scene("source.first", 1, 0, 0, 0);
    scene("halted", 0, 1, 1, 0);
    scene("held", 0, 0, 0, 1);
    pair("pair.source", 0);
    pair("pair.master", 1);
    many("stages.up", 0, 5);
    many("stages.down", 5, 0);
    many("stages.same", 2, 2);
    put("xaudiorel: end\r\n");
    ExitProcess(42);
}
