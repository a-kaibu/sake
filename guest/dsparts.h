/*
 * DirectShow のグラフへ足す自作のフィルタ: メモリの中のストリームを読ませる源 (IAsyncReader) と、映像か音を受ける描き手
 * (IMemInputPin)。体験版 47d8 の BGI.exe が静的に持つ基底のクラスと同じ約束で答え、呼ばれた順と引数を記録する。
 */
#ifndef SAKE_GUEST_DSPARTS_H
#define SAKE_GUEST_DSPARTS_H
#include "dsgraph.h"

static const GUID MY_SOURCE = {0x11111111, 1, 1, {1, 1, 1, 1, 1, 1, 1, 1}};
static const GUID MY_RENDER = {0x22222222, 2, 2, {2, 2, 2, 2, 2, 2, 2, 2}};

typedef struct PART PART;
typedef enum { FILTER, PIN, INPUT, READER, SEEKING, FACES } KIND;
typedef struct { void *const *table; PART *part; KIND kind; } FACE;
typedef enum { SOURCE, VIDEO, AUDIO } ROLE;
struct PART {
    const char *name;
    ROLE role;
    CHANNEL channel;       /* 流れてくる標本の記録。 */
    BOOL paced;            /* 標本を時計の時刻まで待って見せるか。 */
    BOOL (*accepts)(const MEDIA *type);
    void (*shown)(PART *part, void *sample, TIME from);
    FACE face[FACES];
    void *graph, *sink, *clock, *peer, *allocator;
    MEDIA type;
    WCH label[128];
    DWORD state;
    TIME start;
    DWORD count, bytes, hash;
    LONG refs;
    HANDLE go, stop, have; /* 再生中・停止中・標本か終わりを持つ。 */
    BOOL ended;
};
static const BYTE *movie;
static DWORD movie_size;
static BOOL reader_asked;
static void (*offered)(void *pin); /* 源のピンが、つなぐ前の相手を見せる所。NULL は見せない。 */
static BOOL hashed;        /* 絵の中身のハッシュ (4 バイトずつの FNV-1a) を取るか。 */
static BOOL only_accepted; /* 断った型を書かないか。 */

#define P(self) (((FACE *)(self))->part)
static void who(CHANNEL to, void *self, const char *method) { t(to, P(self)->name); t(to, "."); t(to, method); }

static HRESULT WINAPI query(void *self, const GUID *iid, void **object) {
    PART *part = P(self);
    BOOL filter = ((FACE *)self)->kind == FILTER || ((FACE *)self)->kind == SEEKING;
    KIND got = FACES;
    if (same(iid, &IID_UNKNOWN)) { got = filter ? FILTER : PIN; }
    if (filter && (same(iid, &IID_BASE_FILTER) || same(iid, &IID_MEDIA_FILTER) || same(iid, &IID_PERSIST))) { got = FILTER; }
    if (filter && part->role != SOURCE && same(iid, &IID_SEEKING)) { got = SEEKING; }
    if (!filter && same(iid, &IID_PIN)) { got = PIN; }
    if (!filter && part->role != SOURCE && same(iid, &IID_MEM_INPUT)) { got = INPUT; }
    if (!filter && part->role == SOURCE && same(iid, &IID_READER)) { got = READER; reader_asked = TRUE; }
    *object = got == FACES ? NULL : &part->face[got];
    if (got == FACES) { return E_NOINTERFACE; }
    InterlockedIncrement(&part->refs);
    return S_OK;
}
static DWORD WINAPI addref(void *self) { return (DWORD)InterlockedIncrement(&P(self)->refs); }
static DWORD WINAPI release(void *self) { return (DWORD)InterlockedDecrement(&P(self)->refs); }

/* ---- IBaseFilter ---- */
static HRESULT WINAPI enum_pins(void *self, void **pins);
static HRESULT WINAPI class_id(void *self, GUID *id) { *id = P(self)->role == SOURCE ? MY_SOURCE : MY_RENDER; return S_OK; }
static void complete(PART *part) {
    if (part->sink != NULL) { t(RUNNING, part->name); f(RUNNING, ".complete hr", (DWORD)CALL4(part->sink, 3, 1, 0, &part->face[FILTER])); end(RUNNING); }
}
static HRESULT WINAPI filter_stop(void *self) {
    who(MAIN, self, "Stop"); end(MAIN);
    P(self)->state = 0;
    P(self)->ended = FALSE;
    SetEvent(P(self)->stop);
    ResetEvent(P(self)->go);
    ResetEvent(P(self)->have);
    if (P(self)->allocator != NULL) { res(" decommit", CALL1(P(self)->allocator, 6)); }
    return S_OK;
}
static HRESULT WINAPI filter_pause(void *self) {
    who(MAIN, self, "Pause"); f(MAIN, "from", P(self)->state); end(MAIN);
    if (P(self)->state == 0) {
        ResetEvent(P(self)->stop);
        if (P(self)->allocator != NULL) { res(" commit", CALL1(P(self)->allocator, 5)); }
    }
    P(self)->state = 1;
    ResetEvent(P(self)->go);
    return P(self)->role == SOURCE || P(self)->peer == NULL || WaitForSingleObject(P(self)->have, 0) == 0 ? S_OK : S_FALSE;
}
static HRESULT WINAPI filter_run(void *self, TIME start) {
    PART *part = P(self);
    EnterCriticalSection(&guard);
    who(RUNNING, self, "Run"); f(RUNNING, "from", part->state); f(RUNNING, "start_set", start != 0); end(RUNNING);
    LeaveCriticalSection(&guard);
    part->start = start;
    part->state = 2;
    if (part->role != SOURCE) { if (part->ended) { complete(part); } SetEvent(part->go); }
    return S_OK;
}
static HRESULT WINAPI filter_state(void *self, DWORD wait, DWORD *state) {
    PART *part = P(self);
    *state = part->state;
    return part->role != SOURCE && part->state == 1 && WaitForSingleObject(part->have, wait) != 0 ? VFW_S_INTERMEDIATE : S_OK;
}
static HRESULT WINAPI set_clock(void *self, void *clock) {
    who(MAIN, self, "SetSyncSource"); f(MAIN, "null", clock == NULL); end(MAIN);
    if (clock != NULL) { ADDREF(clock); }
    if (P(self)->clock != NULL) { RELEASE(P(self)->clock); }
    P(self)->clock = clock;
    return S_OK;
}
static HRESULT WINAPI get_clock(void *self, void **clock) {
    *clock = P(self)->clock;
    if (*clock != NULL) { ADDREF(*clock); }
    return S_OK;
}
static HRESULT WINAPI find_pin(void *self, const WCH *id, void **pin) { (void)self; (void)id; *pin = NULL; return HR(0x80040216u); }
static HRESULT WINAPI filter_info(void *self, void *info) {
    memcpy(info, P(self)->label, sizeof P(self)->label);
    *(void **)((BYTE *)info + 256) = P(self)->graph;
    if (P(self)->graph != NULL) { ADDREF(P(self)->graph); }
    return S_OK;
}
static HRESULT WINAPI join(void *self, void *graph, const WCH *name) {
    PART *part = P(self);
    DWORD i;
    who(MAIN, self, "JoinFilterGraph"); f(MAIN, "null", graph == NULL); t(MAIN, " name=");
    if (name != NULL) { wide(MAIN, name); }
    end(MAIN);
    for (i = 0; i < 127 && name != NULL && name[i] != 0; i++) { part->label[i] = name[i]; }
    part->label[i] = 0;
    part->graph = graph;
    part->sink = NULL;
    if (graph != NULL) {
        res(" IMediaEventSink", CALL3(graph, 0, &IID_SINK, &part->sink));
        if (part->sink != NULL) { RELEASE(part->sink); }
    }
    return S_OK;
}
static HRESULT WINAPI vendor(void *self, void **info) { (void)self; *info = NULL; return E_NOTIMPL; }
static void *const filter_table[] = {(void *)query, (void *)addref, (void *)release, (void *)class_id, (void *)filter_stop, (void *)filter_pause, (void *)filter_run, (void *)filter_state, (void *)set_clock, (void *)get_clock, (void *)enum_pins, (void *)find_pin, (void *)filter_info, (void *)join, (void *)vendor};

/* ---- ピンと型の列挙 ---- */
typedef struct { void *const *table; PART *part; BOOL types; DWORD at; LONG refs; } WALK;
static HRESULT WINAPI walk_query(void *self, const GUID *iid, void **object) { (void)iid; *object = self; InterlockedIncrement(&((WALK *)self)->refs); return S_OK; }
static DWORD WINAPI walk_add(void *self) { return (DWORD)InterlockedIncrement(&((WALK *)self)->refs); }
static DWORD WINAPI walk_release(void *self) {
    LONG left = InterlockedDecrement(&((WALK *)self)->refs);
    if (left == 0) { CoTaskMemFree(self); }
    return (DWORD)left;
}
static HRESULT WINAPI walk_next(void *self, DWORD count, void **items, DWORD *got) {
    WALK *w = self;
    DWORD one = count != 0 && w->at == 0 && (!w->types || w->part->role == SOURCE);
    if (one) {
        w->at = 1;
        if (w->types) { items[0] = copy(&w->part->type); } else { items[0] = &w->part->face[PIN]; InterlockedIncrement(&w->part->refs); }
    }
    if (got != NULL) { *got = one; }
    return one == count ? S_OK : S_FALSE;
}
static HRESULT WINAPI walk_skip(void *self, DWORD n) { ((WALK *)self)->at += n; return ((WALK *)self)->at > 1 ? S_FALSE : S_OK; }
static HRESULT WINAPI walk_reset(void *self) { ((WALK *)self)->at = 0; return S_OK; }
static HRESULT WINAPI walk_clone(void *self, void **made);
static void *const walk_table[] = {(void *)walk_query, (void *)walk_add, (void *)walk_release, (void *)walk_next, (void *)walk_skip, (void *)walk_reset, (void *)walk_clone};
static void *walk(PART *part, BOOL types, DWORD at) {
    WALK *w = CoTaskMemAlloc(sizeof *w);
    w->table = walk_table; w->part = part; w->types = types; w->at = at; w->refs = 1;
    return w;
}
static HRESULT WINAPI walk_clone(void *self, void **made) { *made = walk(((WALK *)self)->part, ((WALK *)self)->types, ((WALK *)self)->at); return S_OK; }
static HRESULT WINAPI enum_pins(void *self, void **pins) { *pins = walk(P(self), FALSE, 0); return S_OK; }

/* ---- IPin ---- */
static HRESULT WINAPI pin_connect(void *self, void *to, const MEDIA *type) {
    PART *part = P(self);
    HRESULT hr;
    if (part->role != SOURCE) { return HR(0x80040208u); }
    if (type != NULL && !same(&type->major, &part->type.major)) { return HR(0x80040207u); }
    if (offered != NULL) { offered(to); }
    reader_asked = FALSE;
    hr = CALL3(to, 4, self, &part->type);
    if (hr < 0) { return HR(0x80040207u); }
    if (!reader_asked) { CALL1(to, 5); return HR(0x80040266u); }
    part->peer = to;
    ADDREF(to);
    return S_OK;
}
static HRESULT WINAPI pin_receive_connection(void *self, void *from, const MEDIA *type) {
    PART *part = P(self);
    BOOL good = part->role != SOURCE && part->accepts(type);
    if (good || !only_accepted) { who(MAIN, self, "ReceiveConnection"); media(MAIN, type); f(MAIN, "accepted", (DWORD)good); end(MAIN); }
    if (part->peer != NULL) { return HR(0x80040204u); }
    if (!good) { return HR(0x80040200u); }
    part->type = *copy(type);
    part->peer = from;
    ADDREF(from);
    return S_OK;
}
static HRESULT WINAPI pin_disconnect(void *self) {
    PART *part = P(self);
    who(MAIN, self, "Disconnect"); f(MAIN, "connected", part->peer != NULL); end(MAIN);
    if (part->peer == NULL) { return S_FALSE; }
    if (part->allocator != NULL) { CALL1(part->allocator, 6); RELEASE(part->allocator); part->allocator = NULL; }
    RELEASE(part->peer);
    part->peer = NULL;
    return S_OK;
}
static HRESULT WINAPI pin_connected(void *self, void **to) {
    *to = P(self)->peer;
    if (*to == NULL) { return VFW_E_NOT_CONNECTED; }
    ADDREF(*to);
    return S_OK;
}
static HRESULT WINAPI pin_type(void *self, MEDIA *type) {
    MEDIA *c;
    if (P(self)->peer == NULL) { memset(type, 0, sizeof *type); return VFW_E_NOT_CONNECTED; }
    c = copy(&P(self)->type);
    *type = *c;
    CoTaskMemFree(c);
    return S_OK;
}
static const WCH pin_name[] = L"Pin";
static HRESULT WINAPI pin_info(void *self, void *info) {
    memset(info, 0, 8 + 256);
    *(void **)info = &P(self)->face[FILTER];
    InterlockedIncrement(&P(self)->refs);
    ((DWORD *)info)[1] = P(self)->role == SOURCE;
    memcpy((DWORD *)info + 2, pin_name, sizeof pin_name);
    return S_OK;
}
static HRESULT WINAPI pin_direction(void *self, DWORD *way) { *way = P(self)->role == SOURCE; return S_OK; }
static HRESULT WINAPI pin_id(void *self, WCH **id) { (void)self; *id = CoTaskMemAlloc(sizeof pin_name); memcpy(*id, pin_name, sizeof pin_name); return S_OK; }
static HRESULT WINAPI pin_accept(void *self, const MEDIA *type) { return P(self)->role == SOURCE || P(self)->accepts(type) ? S_OK : S_FALSE; }
static HRESULT WINAPI pin_types(void *self, void **types) { *types = walk(P(self), TRUE, 0); return S_OK; }
static HRESULT WINAPI pin_internal(void *self, void **pins, DWORD *count) { (void)self; (void)pins; (void)count; return E_NOTIMPL; }
static HRESULT WINAPI pin_eos(void *self) {
    PART *part = P(self);
    who(part->channel, self, "EndOfStream"); f(part->channel, "count", part->count); f(part->channel, "bytes", part->bytes); f(part->channel, "hash", part->hash); end(part->channel);
    part->ended = TRUE;
    SetEvent(part->have);
    if (part->state == 2) { complete(part); }
    return S_OK;
}
static HRESULT WINAPI pin_begin_flush(void *self) {
    who(MAIN, self, "BeginFlush"); end(MAIN);
    SetEvent(P(self)->stop);
    ResetEvent(P(self)->have);
    P(self)->ended = FALSE;
    return S_OK;
}
static HRESULT WINAPI pin_end_flush(void *self) { who(MAIN, self, "EndFlush"); end(MAIN); ResetEvent(P(self)->stop); return S_OK; }
static HRESULT WINAPI pin_segment(void *self, TIME from, TIME to, double rate) {
    CHANNEL c = P(self)->channel;
    who(c, self, "NewSegment"); f64(c, "from", from); f64(c, "to", to); f(c, "rate", ((DWORD *)&rate)[1]); end(c);
    P(self)->count = 0; P(self)->bytes = 0; P(self)->hash = 0x811c9dc5u;
    return S_OK;
}
static void *const pin_table[] = {(void *)query, (void *)addref, (void *)release, (void *)pin_connect, (void *)pin_receive_connection, (void *)pin_disconnect, (void *)pin_connected, (void *)pin_type, (void *)pin_info, (void *)pin_direction, (void *)pin_id, (void *)pin_accept, (void *)pin_types, (void *)pin_internal, (void *)pin_eos, (void *)pin_begin_flush, (void *)pin_end_flush, (void *)pin_segment};

/* ---- IMemInputPin ---- */
static HRESULT WINAPI input_get(void *self, void **allocator) {
    PART *part = P(self);
    if (part->allocator == NULL) {
        res(" CoCreateInstance(MemoryAllocator)", CoCreateInstance(&CLSID_ALLOCATOR, NULL, 1, &IID_ALLOCATOR, &part->allocator));
        if (part->allocator == NULL) { return E_NOINTERFACE; }
    }
    *allocator = part->allocator;
    ADDREF(*allocator);
    return S_OK;
}
static HRESULT WINAPI input_notify(void *self, void *allocator, BOOL readonly) {
    PART *part = P(self);
    DWORD p[4] = {0, 0, 0, 0};
    HRESULT hr = CALL2(allocator, 4, p);
    who(MAIN, self, "NotifyAllocator"); f(MAIN, "own", allocator == part->allocator); f(MAIN, "readonly", (DWORD)readonly); f(MAIN, "hr", (DWORD)hr); f(MAIN, "count", p[0]); f(MAIN, "bytes", p[1]); f(MAIN, "align", p[2]); f(MAIN, "prefix", p[3]); end(MAIN);
    ADDREF(allocator);
    if (part->allocator != NULL) { RELEASE(part->allocator); }
    part->allocator = allocator;
    return S_OK;
}
static HRESULT WINAPI input_needs(void *self, void *needs) { (void)self; (void)needs; return E_NOTIMPL; }
static HRESULT WINAPI input_receive(void *self, void *sample) {
    PART *part = P(self);
    HANDLE ways[2] = {part->stop, part->go};
    TIME from = 0, to = 0;
    HRESULT hr = CALL3(sample, 5, &from, &to);
    BYTE *data = NULL;
    DWORD size = (DWORD)CALL1(sample, 11), i;
    CALL2(sample, 3, &data);
    for (i = 0; hashed && i < size / 4; i++) { part->hash = (part->hash ^ ((const DWORD *)data)[i]) * 0x01000193u; }
    part->bytes += size;
    part->count++;
    if (part->shown != NULL) { part->shown(part, sample, from); }
    SetEvent(part->have);
    if (WaitForMultipleObjects(2, ways, FALSE, INFINITE) == 0) { return S_FALSE; }
    if (part->paced && part->clock != NULL && hr >= 0) {
        DWORD cookie = 0;
        ways[1] = CreateEventA(NULL, FALSE, FALSE, NULL);
        hr = ((HRESULT(WINAPI *)(void *, TIME, TIME, HANDLE, DWORD *))SLOT(part->clock, 4))(part->clock, part->start, from, ways[1], &cookie);
        i = WaitForMultipleObjects(2, ways, FALSE, INFINITE);
        CALL2(part->clock, 6, cookie);
        CloseHandle(ways[1]);
        if (hr != S_OK) { t(part->channel, " advise"); f(part->channel, "hr", (DWORD)hr); end(part->channel); }
        if (i == 0) { return S_FALSE; }
    }
    return S_OK;
}
static HRESULT WINAPI input_many(void *self, void **samples, LONG count, LONG *done) {
    LONG i;
    HRESULT hr = S_OK;
    for (i = 0; i < count && hr == S_OK; i++) { hr = input_receive(self, samples[i]); }
    *done = i;
    return hr;
}
static HRESULT WINAPI input_block(void *self) { (void)self; return S_OK; }
static void *const input_table[] = {(void *)query, (void *)addref, (void *)release, (void *)input_get, (void *)input_notify, (void *)input_needs, (void *)input_receive, (void *)input_many, (void *)input_block};

/* ---- IAsyncReader ---- */
static HRESULT WINAPI reader_allocator(void *self, void *preferred, DWORD *props, void **actual) {
    DWORD got[4] = {0, 0, 0, 0};
    HRESULT hr;
    reader_asked = TRUE;
    who(MAIN, self, "RequestAllocator"); f(MAIN, "preferred", preferred != NULL); f(MAIN, "count", props[0]); f(MAIN, "bytes", props[1]); f(MAIN, "align", props[2]); f(MAIN, "prefix", props[3]); end(MAIN);
    if (props[2] == 0) { props[2] = 1; }
    hr = CALL3(preferred, 3, props, got);
    if (hr < 0) { return hr; }
    *actual = preferred;
    ADDREF(preferred);
    return S_OK;
}
static HRESULT WINAPI reader_request(void *self, void *sample, DWORD user) { (void)self; (void)sample; (void)user; return E_NOTIMPL; }
static HRESULT WINAPI reader_next(void *self, DWORD wait, void **sample, DWORD *user) { (void)self; (void)wait; *sample = NULL; *user = 0; return HR(0x8004022eu); }
static HRESULT WINAPI reader_read(void *self, TIME at, LONG size, BYTE *data) {
    DWORD keep = (DWORD)size;
    who(MAIN, self, "SyncRead"); f64(MAIN, "at", at); f(MAIN, "size", (DWORD)size); end(MAIN);
    if (at >= movie_size) { return S_FALSE; }
    if ((DWORD)at + keep > movie_size) { keep = movie_size - (DWORD)at; }
    memcpy(data, movie + (DWORD)at, keep);
    return keep == (DWORD)size ? S_OK : S_FALSE;
}
/* 標本の時刻は 1 バイトを 10,000,000 とした位置。32 ビットの位置に収まるので、上の語から割る。 */
static DWORD place(TIME time) {
    DWORD low = (DWORD)time, high = (DWORD)((unsigned long long)time >> 32), at;
    __asm__("divl %3" : "=a"(at), "+d"(high) : "0"(low), "r"(10000000u));
    return at;
}
static HRESULT WINAPI reader_aligned(void *self, void *sample) {
    TIME from = 0, to = 0;
    BYTE *data = NULL;
    DWORD at, size, keep;
    CALL3(sample, 5, &from, &to);
    CALL2(sample, 3, &data);
    at = place(from); size = place(to) - at;
    who(READING, self, "SyncReadAligned"); f(READING, "at", at); f(READING, "size", size); f(READING, "room", (DWORD)CALL1(sample, 4)); end(READING);
    keep = at >= movie_size ? 0 : at + size > movie_size ? movie_size - at : size;
    memcpy(data, movie + at, keep);
    CALL2(sample, 12, keep);
    return keep == size ? S_OK : S_FALSE;
}
static HRESULT WINAPI reader_length(void *self, TIME *total, TIME *available) { (void)self; *total = *available = movie_size; return S_OK; }
static HRESULT WINAPI reader_begin(void *self) { (void)self; return S_OK; }
static HRESULT WINAPI reader_end(void *self) { (void)self; return S_OK; }
static void *const reader_table[] = {(void *)query, (void *)addref, (void *)release, (void *)reader_allocator, (void *)reader_request, (void *)reader_next, (void *)reader_aligned, (void *)reader_read, (void *)reader_length, (void *)reader_begin, (void *)reader_end};

/* ---- IMediaSeeking: 基底のクラス CPosPassThru と同じく、つないだ相手のピンの IMediaSeeking へ渡す。 ---- */
#define PASS(name, slot, args, ...) static HRESULT WINAPI name args { \
    void *up = NULL; HRESULT hr = E_NOTIMPL; \
    if (P(self)->peer != NULL) { CALL3(P(self)->peer, 0, &IID_SEEKING, &up); } \
    if (up != NULL) { hr = ((HRESULT(WINAPI *)args)SLOT(up, slot))(up, __VA_ARGS__); RELEASE(up); } \
    return hr; }
#define self_only void *self
PASS(seek_caps, 3, (self_only, DWORD *a), a)
PASS(seek_check, 4, (self_only, DWORD *a), a)
PASS(seek_supports, 5, (self_only, const GUID *a), a)
PASS(seek_preferred, 6, (self_only, GUID *a), a)
PASS(seek_format, 7, (self_only, GUID *a), a)
PASS(seek_using, 8, (self_only, const GUID *a), a)
PASS(seek_set_format, 9, (self_only, const GUID *a), a)
PASS(seek_duration, 10, (self_only, TIME *a), a)
PASS(seek_stop, 11, (self_only, TIME *a), a)
PASS(seek_current, 12, (self_only, TIME *a), a)
PASS(seek_convert, 13, (self_only, TIME *a, const GUID *b, TIME c, const GUID *d), a, b, c, d)
PASS(seek_set, 14, (self_only, TIME *a, DWORD b, TIME *c, DWORD d), a, b, c, d)
PASS(seek_positions, 15, (self_only, TIME *a, TIME *b), a, b)
PASS(seek_available, 16, (self_only, TIME *a, TIME *b), a, b)
PASS(seek_set_rate, 17, (self_only, double a), a)
PASS(seek_rate, 18, (self_only, double *a), a)
PASS(seek_preroll, 19, (self_only, TIME *a), a)
static void *const seeking_table[] = {(void *)query, (void *)addref, (void *)release, (void *)seek_caps, (void *)seek_check, (void *)seek_supports, (void *)seek_preferred, (void *)seek_format, (void *)seek_using, (void *)seek_set_format, (void *)seek_duration, (void *)seek_stop, (void *)seek_current, (void *)seek_convert, (void *)seek_set, (void *)seek_positions, (void *)seek_available, (void *)seek_set_rate, (void *)seek_rate, (void *)seek_preroll};

static void prepare(PART *part, const char *name, ROLE role) {
    static void *const *const tables[FACES] = {filter_table, pin_table, input_table, reader_table, seeking_table};
    int i;
    memset(part, 0, sizeof *part);
    part->name = name;
    part->role = role;
    part->channel = role == AUDIO ? SOUNDS : PICTURES;
    part->refs = 1;
    part->go = CreateEventA(NULL, TRUE, FALSE, NULL);
    part->stop = CreateEventA(NULL, TRUE, FALSE, NULL);
    part->have = CreateEventA(NULL, TRUE, FALSE, NULL);
    for (i = 0; i < FACES; i++) { part->face[i].table = tables[i]; part->face[i].part = part; part->face[i].kind = (KIND)i; }
    if (role == SOURCE) { part->type.major = TYPE_STREAM; part->type.sub = SUB_SYSTEM; part->type.fixed = TRUE; part->type.size = 1; }
}
/* 使い終えた部品の残りの参照を書き、合図を閉じる。 */
static void retire(PART *part) {
    t(MAIN, part->name); f(MAIN, "refs", (DWORD)part->refs); end(MAIN);
    CloseHandle(part->go);
    CloseHandle(part->stop);
    CloseHandle(part->have);
}
#endif
