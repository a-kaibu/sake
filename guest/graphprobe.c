/* DirectShow のグラフが、自分の源のフィルタと自分の映像の描き手をどう呼ぶかの調べ (体験版 47d8 の作り)。 */
#include "dsgraph.h"

IMPORT HRESULT WINAPI CoInitialize(LPVOID reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **object);
IMPORT void *WINAPI CoTaskMemAlloc(DWORD size);
IMPORT void WINAPI CoTaskMemFree(void *memory);
IMPORT HANDLE WINAPI FindResourceA(HANDLE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI LoadResource(HANDLE module, HANDLE resource);
IMPORT LPVOID WINAPI LockResource(HANDLE data);
IMPORT DWORD WINAPI SizeofResource(HANDLE module, HANDLE resource);
IMPORT DWORD WINAPI GetCurrentThreadId(void);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL signalled, LPCSTR name);
IMPORT BOOL WINAPI SetEvent(HANDLE event);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT DWORD WINAPI WaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD milliseconds);
IMPORT void WINAPI EnterCriticalSection(void *section);
IMPORT void WINAPI LeaveCriticalSection(void *section);
IMPORT void WINAPI InitializeCriticalSection(void *section);

int _fltused = 1;
void *__cdecl memset(void *at, int value, unsigned int size) { BYTE *b = at; while (size--) { *b++ = (BYTE)value; } return at; }
void *__cdecl memcpy(void *to, const void *from, unsigned int size) { BYTE *a = to; const BYTE *b = from; while (size--) { *a++ = *b++; } return to; }

/* ---- 記録 ---- */
static char text[4 << 20];
static DWORD used;
static DWORD lock[6];
static DWORD threads[64];
static DWORD thread_count;
static DWORD started;
static void t(const char *s) { while (*s != 0 && used < sizeof text - 1) { text[used++] = *s++; } }
static void x(DWORD v) {
    int i = 28;
    while (i > 0 && (v >> i) == 0) { i -= 4; }
    for (; i >= 0; i -= 4) { char d[2] = {"0123456789abcdef"[(v >> i) & 15], 0}; t(d); }
}
static void num(DWORD v) { char b[12]; int i = 11; b[11] = 0; do { b[--i] = (char)('0' + v % 10); v /= 10; } while (v != 0); t(b + i); }
static void begin(const char *name) {
    DWORD me = GetCurrentThreadId();
    DWORD i;
    EnterCriticalSection(lock);
    for (i = 0; i < thread_count && threads[i] != me; i++) { }
    if (i == thread_count) { threads[thread_count++] = me; }
    num(GetTickCount() - started);
    t(" T"); num(i); t(" "); t(name);
}
static void end(void) { t("\r\n"); LeaveCriticalSection(lock); }
static void f(const char *name, DWORD v) { t(" "); t(name); t("="); x(v); }
static void f64(const char *name, TIME64 v) { t(" "); t(name); t("="); x((DWORD)v.high); t(":"); x(v.low); }
static void say(const char *name) { begin(name); end(); }
static void res(const char *name, HRESULT hr) { begin(name); f("=", (DWORD)hr); end(); }

static BOOL same(const GUID *a, const GUID *b) {
    const DWORD *p = (const DWORD *)a, *q = (const DWORD *)b;
    return p[0] == q[0] && p[1] == q[1] && p[2] == q[2] && p[3] == q[3];
}
static void g(const GUID *id) {
    const DWORD *p = (const DWORD *)id;
    x(p[0]); t("."); x(p[1]); t("."); x(p[2]); t("."); x(p[3]);
}

static const GUID CLSID_GRAPH = STREAM_ID(0xe436ebb3);
static const GUID CLSID_ALLOCATOR = {0x1e651cc0, 0xb199, 0x11d0, {0x82, 0x12, 0x00, 0xc0, 0x4f, 0xc3, 0x2c, 0x45}};
static const GUID IID_UNKNOWN = {0, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID IID_PERSIST = {0x10c, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID IID_MEDIA_FILTER = STREAM_IID(0x56a86899);
static const GUID IID_BASE_FILTER = STREAM_IID(0x56a86895);
static const GUID IID_PIN = STREAM_IID(0x56a86891);
static const GUID IID_MEM_INPUT = STREAM_IID(0x56a8689d);
static const GUID IID_ALLOCATOR = STREAM_IID(0x56a8689c);
static const GUID IID_READER = STREAM_IID(0x56a868aa);
static const GUID IID_QUALITY = STREAM_IID(0x56a868a5);
static const GUID IID_SINK = STREAM_IID(0x56a868a2);
static const GUID IID_BUILDER = STREAM_IID(0x56a868a9);
static const GUID IID_CONTROL = STREAM_IID(0x56a868b1);
static const GUID IID_EVENTEX = STREAM_IID(0x56a868c0);
static const GUID IID_AUDIO = STREAM_IID(0x56a868b3);
static const GUID IID_POSITION = STREAM_IID(0x56a868b2);
static const GUID IID_SAMPLE2 = {0x36b73884, 0xc2c8, 0x11cf, {0x8b, 0x46, 0x00, 0x80, 0x5f, 0x6c, 0xef, 0x60}};
static const GUID IID_SEEKING = {0x36b73880, 0xc2c8, 0x11cf, {0x8b, 0x46, 0x00, 0x80, 0x5f, 0x6c, 0xef, 0x60}};
static const GUID TIME_FORMAT = {0x7b785574, 0x8c82, 0x11cf, {0xbc, 0x0c, 0x00, 0xaa, 0x00, 0xac, 0x74, 0xf6}};
static const GUID TYPE_STREAM = STREAM_ID(0xe436eb83);
static const GUID SUB_SYSTEM = STREAM_ID(0xe436eb84);
static const GUID TYPE_VIDEO = MEDIA_ID(0x73646976);
static const GUID SUB_RGB32 = STREAM_ID(0xe436eb7e);
static const GUID SUB_RGB24 = STREAM_ID(0xe436eb7d);
static const GUID SUB_RGB555 = STREAM_ID(0xe436eb7c);
static const GUID SUB_RGB565 = STREAM_ID(0xe436eb7b);
static const GUID MY_SOURCE = {0x11111111, 1, 1, {1, 1, 1, 1, 1, 1, 1, 1}};
static const GUID MY_RENDER = {0x22222222, 2, 2, {2, 2, 2, 2, 2, 2, 2, 2}};

static void media(const MEDIA *m) {
    DWORD i;
    if (m == NULL) { t(" mt=null"); return; }
    t(" mt="); g(&m->major); t("/"); g(&m->sub);
    f("fixed", (DWORD)m->fixed); f("temporal", (DWORD)m->temporal); f("size", m->size);
    t(" fmt="); g(&m->format); f("len", m->length); t(" data=");
    for (i = 0; i + 4 <= m->length && i < 140; i += 4) { x(*(DWORD *)(m->data + i)); t(","); }
}

/* ---- 部品 ---- */
typedef struct PART PART;
typedef struct { void *const *table; PART *part; int kind; } FACE;
enum { FILTER, PIN, INPUT, READER, QUALITY, SEEKING, FACES };
struct PART {
    const char *name;
    int source; /* 1 は源、0 は描き手。 */
    FACE face[FACES];
    void *graph;
    void *clock;
    void *peer;
    void *allocator;
    void *sink;
    MEDIA type;
    DWORD state;
    BOOL asked;
    TIME64 start;
    LONG refs;
};
static PART source, render;
static const BYTE *movie;
static DWORD movie_size;
static HANDLE go, stop, flushed, have;
static BOOL eos;
static BOOL flushing;
static WCH pin_name_out[] = L"Output";
static WCH pin_name_in[] = L"In";
static int only; /* 描き手の受ける型 (0 は全て)。 */
static BOOL refuse_seek;

#define P(self) (((FACE *)(self))->part)
static void who(void *self, const char *method) {
    static const char *const names[] = {".filter.", ".pin.", ".input.", ".reader.", ".quality.", ".seeking."};
    begin(P(self)->name); t(names[((FACE *)self)->kind]); t(method);
}

static HRESULT WINAPI query(void *self, const GUID *iid, void **object) {
    PART *part = P(self);
    int kind = ((FACE *)self)->kind;
    int got = -1;
    BOOL filter = kind == FILTER || kind == SEEKING;
    if (same(iid, &IID_UNKNOWN)) { got = filter ? FILTER : PIN; }
    if (filter && (same(iid, &IID_BASE_FILTER) || same(iid, &IID_MEDIA_FILTER) || same(iid, &IID_PERSIST))) { got = FILTER; }
    if (filter && !part->source && same(iid, &IID_SEEKING) && !refuse_seek) { got = SEEKING; }
    if (!filter && same(iid, &IID_PIN)) { got = PIN; }
    if (!filter && !part->source && same(iid, &IID_MEM_INPUT)) { got = INPUT; }
    if (!filter && same(iid, &IID_QUALITY)) { got = QUALITY; }
    if (!filter && part->source && same(iid, &IID_READER)) { got = READER; part->asked = TRUE; }
    who(self, "QueryInterface "); g(iid); f("got", (DWORD)got); end();
    *object = got < 0 ? NULL : &part->face[got];
    if (got >= 0) { part->refs++; }
    return got < 0 ? E_NOINTERFACE : S_OK;
}
static DWORD WINAPI addref(void *self) { return (DWORD)++P(self)->refs; }
static DWORD WINAPI release(void *self) {
    LONG left = --P(self)->refs;
    if (left == 0) { who(self, "Release last"); end(); }
    return (DWORD)left;
}

/* IBaseFilter */
static HRESULT WINAPI class_id(void *self, GUID *id) { who(self, "GetClassID"); end(); *id = P(self)->source ? MY_SOURCE : MY_RENDER; return S_OK; }
static HRESULT WINAPI filter_stop(void *self) {
    who(self, "Stop"); end();
    P(self)->state = 0;
    if (!P(self)->source) { SetEvent(stop); ResetEvent(go); ResetEvent(have); eos = FALSE;
        if (P(self)->allocator != NULL) { ((F1)SLOT(P(self)->allocator, 6))(P(self)->allocator); say("render decommitted"); } }
    return S_OK;
}
static HRESULT WINAPI filter_pause(void *self) {
    DWORD old = P(self)->state;
    who(self, "Pause"); end();
    P(self)->state = 1;
    if (P(self)->source) { return S_OK; }
    ResetEvent(go);
    if (old == 0) { ResetEvent(stop); if (P(self)->allocator != NULL) { HRESULT hr = ((F1)SLOT(P(self)->allocator, 5))(P(self)->allocator); res("render commit", hr); } }
    return WaitForSingleObject(have, 0) == 0 ? S_OK : 1;
}
static HRESULT WINAPI filter_run(void *self, TIME64 start) {
    who(self, "Run"); f("start_nonzero", (start.low | (DWORD)start.high) != 0); 
    P(self)->start = start;
    if (P(self)->clock != NULL) {
        TIME64 now; long long d;
        ((F2)SLOT(P(self)->clock, 3))(P(self)->clock, &now);
        d = *(long long *)&start - *(long long *)&now;
        t(" ahead="); if (d < 0) { t("-"); d = -d; } num((DWORD)d / 10000);
    }
    end();
    P(self)->state = 2;
    if (!P(self)->source) {
        SetEvent(go);
        if (P(self)->peer == NULL) { }
        if (eos) { HRESULT hr = P(self)->sink ? ((F4)SLOT(P(self)->sink, 3))(P(self)->sink, (void *)1, (void *)0, &P(self)->face[FILTER]) : 0; res("render notify complete in run", hr); }
    }
    return S_OK;
}
static HRESULT WINAPI filter_state(void *self, DWORD wait, DWORD *state) {
    DWORD hr = 0;
    {
        static DWORD seen[2][8]; DWORD key = P(self)->state | (wait == 0 ? 8 : 16), me = GetCurrentThreadId(), i;
        for (i = 0; i < 3 && threads[i] != me; i++) { }
        if (seen[P(self)->source][i] != key) { seen[P(self)->source][i] = key; who(self, "GetState"); f("wait", wait); f("state", P(self)->state); end(); }
    }
    *state = P(self)->state;
    if (!P(self)->source && P(self)->state == 1 && WaitForSingleObject(have, wait) != 0) { hr = 0x40237; }
    return (HRESULT)hr;
}
static HRESULT WINAPI set_clock(void *self, void *clock) {
    who(self, "SetSyncSource"); f("null", clock == NULL); end();
    if (clock != NULL) { ((F1)SLOT(clock, 1))(clock); }
    if (P(self)->clock != NULL) { ((F1)SLOT(P(self)->clock, 2))(P(self)->clock); }
    P(self)->clock = clock;
    return S_OK;
}
static HRESULT WINAPI get_clock(void *self, void **clock) {
    who(self, "GetSyncSource"); end();
    *clock = P(self)->clock;
    if (*clock != NULL) { ((F1)SLOT(*clock, 1))(*clock); }
    return S_OK;
}
static HRESULT WINAPI enum_pins(void *self, void **out_pins);
static HRESULT WINAPI find_pin(void *self, const WCH *id, void **pin) { (void)id; who(self, "FindPin"); end(); *pin = &P(self)->face[PIN]; P(self)->refs++; return S_OK; }
static WCH names[2][128];
static HRESULT WINAPI filter_info(void *self, void *info) {
    DWORD i;
    who(self, "QueryFilterInfo"); end();
    for (i = 0; i < 128; i++) { ((WCH *)info)[i] = names[P(self)->source][i]; }
    ((void **)((BYTE *)info + 256))[0] = P(self)->graph;
    if (P(self)->graph != NULL) { ((F1)SLOT(P(self)->graph, 1))(P(self)->graph); }
    return S_OK;
}
static HRESULT WINAPI join(void *self, void *graph, const WCH *name) {
    DWORD i;
    who(self, "JoinFilterGraph"); f("null", graph == NULL); t(" name=");
    if (name == NULL) { t("null"); } else { for (i = 0; name[i] != 0; i++) { char c[2] = {(char)name[i], 0}; t(c); } }
    end();
    for (i = 0; i < 127 && name != NULL && name[i] != 0; i++) { names[P(self)->source][i] = name[i]; }
    names[P(self)->source][i] = 0;
    P(self)->graph = graph;
    if (graph != NULL) {
        HRESULT hr = ((F3)SLOT(graph, 0))(graph, &IID_SINK, &P(self)->sink);
        res("sink", hr);
        if (hr == 0) { ((F1)SLOT(P(self)->sink, 2))(P(self)->sink); }
    } else { P(self)->sink = NULL; }
    return S_OK;
}
static HRESULT WINAPI vendor(void *self, void **info) { who(self, "QueryVendorInfo"); end(); *info = NULL; return E_NOTIMPL; }
static void *const filter_table[] = {(void *)query, (void *)addref, (void *)release, (void *)class_id, (void *)filter_stop, (void *)filter_pause, (void *)filter_run, (void *)filter_state, (void *)set_clock, (void *)get_clock, (void *)enum_pins, (void *)find_pin, (void *)filter_info, (void *)join, (void *)vendor};

/* 列挙 (ピンと型)。 */
typedef struct { void *const *table; PART *part; BOOL types; DWORD at; LONG refs; } WALK;
static WALK walks[4096];
static DWORD walk_count;
static MEDIA *copy(const MEDIA *m) { MEDIA *n = CoTaskMemAlloc(sizeof *n); *n = *m; if (m->length != 0) { n->data = CoTaskMemAlloc(m->length); memcpy(n->data, m->data, m->length); } return n; }
static HRESULT WINAPI walk_query(void *self, const GUID *iid, void **object) { begin("walk.QueryInterface "); g(iid); end(); *object = self; ((WALK *)self)->refs++; return S_OK; }
static DWORD WINAPI walk_add(void *self) { return (DWORD)++((WALK *)self)->refs; }
static DWORD WINAPI walk_release(void *self) { return (DWORD)--((WALK *)self)->refs; }
static HRESULT WINAPI walk_next(void *self, DWORD count, void **items, DWORD *got) {
    WALK *w = self;
    DWORD have_one = w->at == 0 && (!w->types || w->part->source);
    begin(w->part->name); t(w->types ? ".types.Next" : ".pins.Next"); f("count", count); f("got", have_one); end();
    if (have_one) {
        w->at = 1;
        if (w->types) { items[0] = copy(&w->part->type); } else { items[0] = &w->part->face[PIN]; w->part->refs++; }
    }
    if (got != NULL) { *got = have_one; }
    return have_one == count ? S_OK : 1;
}
static HRESULT WINAPI walk_skip(void *self, DWORD n) { begin("walk.Skip"); f("n", n); end(); ((WALK *)self)->at += n; return ((WALK *)self)->at > 1 ? 1 : 0; }
static HRESULT WINAPI walk_reset(void *self) { say("walk.Reset"); ((WALK *)self)->at = 0; return S_OK; }
static HRESULT WINAPI walk_clone(void *self, void **out_walk);
static void *const walk_table[] = {(void *)walk_query, (void *)walk_add, (void *)walk_release, (void *)walk_next, (void *)walk_skip, (void *)walk_reset, (void *)walk_clone};
static void *walk(PART *part, BOOL types) { WALK *w = &walks[walk_count++]; w->table = walk_table; w->part = part; w->types = types; w->refs = 1; return w; }
static HRESULT WINAPI walk_clone(void *self, void **out_walk) { say("walk.Clone"); *out_walk = walk(((WALK *)self)->part, ((WALK *)self)->types); return S_OK; }
static HRESULT WINAPI enum_pins(void *self, void **out_pins) { who(self, "EnumPins"); end(); *out_pins = walk(P(self), FALSE); return S_OK; }

/* IPin */
static HRESULT check(const MEDIA *m) {
    if (!same(&m->major, &TYPE_VIDEO)) { return (HRESULT)0x80040200u; }
    if ((only == 0 || only == 32) && same(&m->sub, &SUB_RGB32)) { return S_OK; }
    if ((only == 0 || only == 24) && same(&m->sub, &SUB_RGB24)) { return S_OK; }
    if ((only == 0 || only == 15) && same(&m->sub, &SUB_RGB555)) { return S_OK; }
    if ((only == 0 || only == 16) && same(&m->sub, &SUB_RGB565)) { return S_OK; }
    return (HRESULT)0x80040201u;
}
static HRESULT WINAPI pin_connect(void *self, void *to, const MEDIA *m) {
    HRESULT hr;
    who(self, "Connect"); media(m); end();
    if (!P(self)->source) { return (HRESULT)0x80040208u; }
    if (m != NULL && !(same(&m->major, &P(self)->type.major))) { say(" refused"); return (HRESULT)0x80040207u; }
    P(self)->asked = FALSE;
    hr = ((F3)SLOT(to, 4))(to, self, &P(self)->type);
    res(" ReceiveConnection", hr);
    if (hr < 0) { return (HRESULT)0x80040207u; }
    f("", 0);
    if (!P(self)->asked) { say(" not asked for the reader"); ((F1)SLOT(to, 5))(to); return (HRESULT)0x80040266u; }
    P(self)->peer = to;
    ((F1)SLOT(to, 1))(to);
    return S_OK;
}
static HRESULT WINAPI pin_receive_connection(void *self, void *from, const MEDIA *m) {
    HRESULT hr = P(self)->source ? (HRESULT)0x80040200u : check(m);
    who(self, "ReceiveConnection"); media(m); f("hr", (DWORD)hr); end();
    if (P(self)->peer != NULL) { return (HRESULT)0x80040204u; }
    if (hr == 0) { P(self)->type = *copy(m); P(self)->peer = from; ((F1)SLOT(from, 1))(from); }
    return hr < 0 ? hr : S_OK;
}
static HRESULT WINAPI pin_disconnect(void *self) {
    who(self, "Disconnect"); f("connected", P(self)->peer != NULL); end();
    if (P(self)->peer == NULL) { return 1; }
    if (!P(self)->source && P(self)->allocator != NULL) { ((F1)SLOT(P(self)->allocator, 6))(P(self)->allocator); ((F1)SLOT(P(self)->allocator, 2))(P(self)->allocator); P(self)->allocator = NULL; }
    ((F1)SLOT(P(self)->peer, 2))(P(self)->peer);
    P(self)->peer = NULL;
    return S_OK;
}
static HRESULT WINAPI pin_connected(void *self, void **to) {
    who(self, "ConnectedTo"); f("connected", P(self)->peer != NULL); end();
    *to = P(self)->peer;
    if (*to == NULL) { return (HRESULT)0x80040209u; }
    ((F1)SLOT(*to, 1))(*to);
    return S_OK;
}
static HRESULT WINAPI pin_type(void *self, MEDIA *m) {
    MEDIA *c;
    who(self, "ConnectionMediaType"); end();
    if (P(self)->peer == NULL) { memset(m, 0, sizeof *m); return (HRESULT)0x80040209u; }
    c = copy(&P(self)->type); *m = *c; CoTaskMemFree(c);
    return S_OK;
}
static HRESULT WINAPI pin_info(void *self, void *info) {
    const WCH *name = P(self)->source ? pin_name_out : pin_name_in;
    DWORD i;
    who(self, "QueryPinInfo"); end();
    ((void **)info)[0] = &P(self)->face[FILTER];
    P(self)->refs++;
    ((DWORD *)info)[1] = (DWORD)P(self)->source;
    for (i = 0; name[i] != 0; i++) { ((WCH *)info)[4 + i] = name[i]; }
    ((WCH *)info)[4 + i] = 0;
    return S_OK;
}
static HRESULT WINAPI pin_direction(void *self, DWORD *way) { who(self, "QueryDirection"); end(); *way = (DWORD)P(self)->source; return S_OK; }
static HRESULT WINAPI pin_id(void *self, WCH **id) {
    who(self, "QueryId"); end();
    *id = CoTaskMemAlloc(16);
    memcpy(*id, P(self)->source ? pin_name_out : pin_name_in, P(self)->source ? 14 : 6);
    return S_OK;
}
static HRESULT WINAPI pin_accept(void *self, const MEDIA *m) {
    HRESULT hr = P(self)->source ? S_OK : check(m) == 0 ? S_OK : 1;
    who(self, "QueryAccept"); media(m); f("hr", (DWORD)hr); end();
    return hr;
}
static HRESULT WINAPI pin_types(void *self, void **types) { who(self, "EnumMediaTypes"); end(); *types = walk(P(self), TRUE); return S_OK; }
static HRESULT WINAPI pin_internal(void *self, void **pins, DWORD *count) { who(self, "QueryInternalConnections"); f("count", count ? *count : 0); f("null", pins == NULL); end(); return E_NOTIMPL; }
static HRESULT WINAPI pin_eos(void *self) {
    who(self, "EndOfStream"); f("state", P(self)->state); end();
    eos = TRUE;
    SetEvent(have);
    if (P(self)->state == 2 && P(self)->sink != NULL) { HRESULT hr = ((F4)SLOT(P(self)->sink, 3))(P(self)->sink, (void *)1, (void *)0, &P(self)->face[FILTER]); res("render notify complete", hr); }
    return S_OK;
}
static HRESULT WINAPI pin_begin_flush(void *self) { who(self, "BeginFlush"); end(); flushing = TRUE; SetEvent(flushed); ResetEvent(have); eos = FALSE; return S_OK; }
static HRESULT WINAPI pin_end_flush(void *self) { who(self, "EndFlush"); end(); flushing = FALSE; ResetEvent(flushed); return S_OK; }
static HRESULT WINAPI pin_segment(void *self, TIME64 from, TIME64 to, double rate) { who(self, "NewSegment"); f64("from", from); f64("to", to); f("rate", ((DWORD *)&rate)[1]); end(); return S_OK; }
static void *const pin_table[] = {(void *)query, (void *)addref, (void *)release, (void *)pin_connect, (void *)pin_receive_connection, (void *)pin_disconnect, (void *)pin_connected, (void *)pin_type, (void *)pin_info, (void *)pin_direction, (void *)pin_id, (void *)pin_accept, (void *)pin_types, (void *)pin_internal, (void *)pin_eos, (void *)pin_begin_flush, (void *)pin_end_flush, (void *)pin_segment};

/* IMemInputPin */
static int allocator_mode; /* 0 は自分の CLSID_MemoryAllocator (基底のクラスと同じ)、1 は無い。 */
static HRESULT WINAPI input_get(void *self, void **allocator) {
    HRESULT hr;
    who(self, "GetAllocator"); end();
    if (allocator_mode == 1) { *allocator = NULL; return (HRESULT)0x8004020au; }
    if (P(self)->allocator == NULL) {
        hr = CoCreateInstance(&CLSID_ALLOCATOR, NULL, 1, &IID_ALLOCATOR, &P(self)->allocator);
        res(" CoCreateInstance(MemoryAllocator)", hr);
        if (hr < 0) { return hr; }
    }
    *allocator = P(self)->allocator;
    ((F1)SLOT(*allocator, 1))(*allocator);
    return S_OK;
}
static HRESULT WINAPI input_notify(void *self, void *allocator, BOOL readonly) {
    DWORD p[4] = {0, 0, 0, 0};
    HRESULT hr = ((F2)SLOT(allocator, 4))(allocator, p);
    who(self, "NotifyAllocator"); f("mine", allocator == P(self)->allocator); f("readonly", (DWORD)readonly); f("hr", (DWORD)hr); f("count", p[0]); f("bytes", p[1]); f("align", p[2]); f("prefix", p[3]); end();
    ((F1)SLOT(allocator, 1))(allocator);
    if (P(self)->allocator != NULL) { ((F1)SLOT(P(self)->allocator, 2))(P(self)->allocator); }
    P(self)->allocator = allocator;
    return S_OK;
}
static HRESULT WINAPI input_needs(void *self, void *needs) { (void)needs; who(self, "GetAllocatorRequirements"); end(); return E_NOTIMPL; }
static HRESULT WINAPI input_receive(void *self, void *sample) {
    PART *part = P(self);
    TIME64 from = {0, 0}, to = {0, 0};
    BYTE *data = NULL;
    DWORD hash = 0x811c9dc5u, props[12] = {48, 0}, size, i;
    HRESULT hr = ((F3)SLOT(sample, 5))(sample, &from, &to), hr2, hr3;
    void *two = NULL, *changed = NULL;
    ((F2)SLOT(sample, 3))(sample, &data);
    size = (DWORD)((F1)SLOT(sample, 11))(sample);
    for (i = 0; i < size; i++) { hash = (hash ^ data[i]) * 0x01000193u; }
    hr2 = ((F3)SLOT(sample, 0))(sample, &IID_SAMPLE2, &two);
    if (hr2 == 0) { hr2 = ((F3)SLOT(two, 19))(two, (void *)48, props); ((F1)SLOT(two, 2))(two); }
    hr3 = ((F2)SLOT(sample, 13))(sample, &changed);
    who(self, "Receive"); f("state", part->state); f("time", (DWORD)hr); f64("from", from); f64("to", to); f("room", (DWORD)((F1)SLOT(sample, 4))(sample)); f("bytes", size); f("hash", hash);
    f("sync", (DWORD)((F1)SLOT(sample, 7))(sample)); f("preroll", (DWORD)((F1)SLOT(sample, 9))(sample)); f("disc", (DWORD)((F1)SLOT(sample, 15))(sample)); f("type", (DWORD)hr3);
    f("props", (DWORD)hr2); for (i = 0; i < 12; i++) { t(i ? "," : ":"); x(i == 9 || i == 10 ? props[i] != 0 : props[i]); }
    end();
    if (flushing) { return 1; }
    SetEvent(have);
    { HANDLE w[3]; DWORD at; w[0] = stop; w[1] = flushed; w[2] = go;
      at = WaitForMultipleObjects(3, w, FALSE, 20000);
      if (at != 2) { res("render left", (HRESULT)at); return at == 0 ? (HRESULT)0x80040227u : 1; } }
    if (part->clock != NULL && hr >= 0) {
        HANDLE w[3]; DWORD cookie = 0, at; TIME64 now;
        w[0] = stop; w[1] = flushed; w[2] = CreateEventA(NULL, FALSE, FALSE, NULL);
        ((F2)SLOT(part->clock, 3))(part->clock, &now);
        hr2 = ((HRESULT(WINAPI *)(void *, TIME64, TIME64, HANDLE, DWORD *))SLOT(part->clock, 4))(part->clock, part->start, from, w[2], &cookie);
        at = WaitForMultipleObjects(3, w, FALSE, 20000);
        ((F2)SLOT(part->clock, 6))(part->clock, (void *)cookie);
        begin("render shown"); f("advise", (DWORD)hr2); f("at", at); end();
        CloseHandle(w[2]);
        if (at != 2) { return at == 0 ? (HRESULT)0x80040227u : 1; }
    }
    return S_OK;
}
static HRESULT WINAPI input_many(void *self, void **samples, LONG count, LONG *done) {
    LONG i; HRESULT hr = S_OK;
    who(self, "ReceiveMultiple"); f("count", (DWORD)count); end();
    for (i = 0; i < count && hr == S_OK; i++) { hr = input_receive(self, samples[i]); }
    *done = i;
    return hr;
}
static HRESULT WINAPI input_block(void *self) { who(self, "ReceiveCanBlock"); end(); return S_OK; }
static void *const input_table[] = {(void *)query, (void *)addref, (void *)release, (void *)input_get, (void *)input_notify, (void *)input_needs, (void *)input_receive, (void *)input_many, (void *)input_block};

/* IAsyncReader */
typedef struct { void *sample; DWORD user; } WAITING;
static WAITING waiting[256];
static DWORD first, last;
static HANDLE queued;
static DWORD over(TIME64 v, DWORD by) { DWORD q, r = (DWORD)v.high % by; __asm__("divl %4" : "=a"(q), "=d"(r) : "0"(v.low), "1"(r), "r"(by)); return q; }
static HRESULT fill(void *sample, const char *name) {
    TIME64 from, to; BYTE *data = NULL; DWORD n, pos;
    HRESULT hr = ((F3)SLOT(sample, 5))(sample, &from, &to);
    ((F2)SLOT(sample, 3))(sample, &data);
    pos = over(from, 10000000); n = over(to, 10000000) - pos;
    begin(name); f("time", (DWORD)hr); f("pos", pos); f("len", n); f("room", (DWORD)((F1)SLOT(sample, 4))(sample)); end();
    if (pos + n > movie_size) { DWORD keep = pos < movie_size ? movie_size - pos : 0; memcpy(data, movie + pos, keep); ((F2)SLOT(sample, 12))(sample, (void *)keep); return 1; }
    memcpy(data, movie + pos, n);
    ((F2)SLOT(sample, 12))(sample, (void *)n);
    return S_OK;
}
static HRESULT WINAPI reader_allocator(void *self, void *preferred, DWORD *props, void **actual) {
    HRESULT hr; DWORD got[4] = {0, 0, 0, 0};
    P(self)->asked = TRUE;
    who(self, "RequestAllocator"); f("preferred", preferred != NULL); f("count", props[0]); f("bytes", props[1]); f("align", props[2]); f("prefix", props[3]); end();
    if (props[2] == 0) { props[2] = 1; }
    if (preferred != NULL) {
        hr = ((F3)SLOT(preferred, 3))(preferred, props, got);
        res(" preferred SetProperties", hr);
        if (hr >= 0) { *actual = preferred; ((F1)SLOT(preferred, 1))(preferred); return S_OK; }
    }
    hr = CoCreateInstance(&CLSID_ALLOCATOR, NULL, 1, &IID_ALLOCATOR, actual);
    if (hr >= 0) { hr = ((F3)SLOT(*actual, 3))(*actual, props, got); }
    res(" own allocator", hr);
    return hr;
}
static HRESULT WINAPI reader_request(void *self, void *sample, DWORD user) {
    who(self, "Request"); f("user", user != 0); end();
    EnterCriticalSection(lock);
    if (flushing) { LeaveCriticalSection(lock); return (HRESULT)0x80040223u; }
    waiting[last % 256].sample = sample; waiting[last % 256].user = user; last++;
    LeaveCriticalSection(lock);
    SetEvent(queued);
    return S_OK;
}
static BOOL reading_flush;
static HRESULT WINAPI reader_next(void *self, DWORD wait, void **sample, DWORD *user) {
    HRESULT hr;
    who(self, "WaitForNext"); f("wait", wait); end();
    for (;;) {
        EnterCriticalSection(lock);
        if (first != last) { *sample = waiting[first % 256].sample; *user = waiting[first % 256].user; first++; LeaveCriticalSection(lock); break; }
        LeaveCriticalSection(lock);
        if (reading_flush || WaitForSingleObject(queued, wait) != 0) { *sample = NULL; *user = 0; return (HRESULT)(reading_flush ? 0x80040223u : 0x8004022eu); }
    }
    if (reading_flush) { return (HRESULT)0x80040223u; }
    hr = fill(*sample, "source read");
    return hr;
}
static HRESULT WINAPI reader_aligned(void *self, void *sample) { who(self, "SyncReadAligned"); end(); return fill(sample, "source sync"); }
static HRESULT WINAPI reader_read(void *self, TIME64 at, LONG size, BYTE *data) {
    DWORD keep = (DWORD)size;
    who(self, "SyncRead"); f64("at", at); f("size", (DWORD)size); end();
    if (at.low >= movie_size) { return 1; }
    if (at.low + keep > movie_size) { keep = movie_size - at.low; }
    memcpy(data, movie + at.low, keep);
    return keep == (DWORD)size ? S_OK : 1;
}
static HRESULT WINAPI reader_length(void *self, TIME64 *total, TIME64 *available) { who(self, "Length"); end(); total->low = available->low = movie_size; total->high = available->high = 0; return S_OK; }
static HRESULT WINAPI reader_begin(void *self) { who(self, "BeginFlush"); end(); reading_flush = TRUE; SetEvent(queued); return S_OK; }
static HRESULT WINAPI reader_end(void *self) { who(self, "EndFlush"); end(); reading_flush = FALSE; ResetEvent(queued); return S_OK; }
static void *const reader_table[] = {(void *)query, (void *)addref, (void *)release, (void *)reader_allocator, (void *)reader_request, (void *)reader_next, (void *)reader_aligned, (void *)reader_read, (void *)reader_length, (void *)reader_begin, (void *)reader_end};

/* IQualityControl */
static HRESULT WINAPI quality_notify(void *self, void *from, DWORD type, LONG proportion, TIME64 late, TIME64 stamp) { (void)from; who(self, "Notify"); f("type", type); f("proportion", (DWORD)proportion); f64("late", late); f64("stamp", stamp); end(); return E_NOTIMPL; }
static HRESULT WINAPI quality_sink(void *self, void *to) { who(self, "SetSink"); f("null", to == NULL); end(); return S_OK; }
static void *const quality_table[] = {(void *)query, (void *)addref, (void *)release, (void *)quality_notify, (void *)quality_sink};

/* IMediaSeeking: 基底のクラス CPosPassThru と同じく、つないだピンの IMediaSeeking へ渡す。 */
static void *up(void *self) {
    void *seeking = NULL;
    if (P(self)->peer == NULL) { return NULL; }
    ((F3)SLOT(P(self)->peer, 0))(P(self)->peer, &IID_SEEKING, &seeking);
    return seeking;
}
#define PASS(name, slot, args, call) static HRESULT WINAPI name args { void *u = up(self); HRESULT hr; if (u == NULL) { who(self, #name " no upstream"); end(); return E_NOTIMPL; } hr = call; ((F1)SLOT(u, 2))(u); who(self, #name); f("hr", (DWORD)hr);
PASS(seek_caps, 3, (void *self, DWORD *caps), ((F2)SLOT(u, 3))(u, caps)) f("caps", *caps); end(); return hr; }
PASS(seek_check, 4, (void *self, DWORD *caps), ((F2)SLOT(u, 4))(u, caps)) f("caps", *caps); end(); return hr; }
PASS(seek_supports, 5, (void *self, const GUID *id), ((F2)SLOT(u, 5))(u, id)) t(" "); g(id); end(); return hr; }
PASS(seek_preferred, 6, (void *self, GUID *id), ((F2)SLOT(u, 6))(u, id)) t(" "); g(id); end(); return hr; }
PASS(seek_format, 7, (void *self, GUID *id), ((F2)SLOT(u, 7))(u, id)) t(" "); g(id); end(); return hr; }
PASS(seek_using, 8, (void *self, const GUID *id), ((F2)SLOT(u, 8))(u, id)) t(" "); g(id); end(); return hr; }
PASS(seek_set_format, 9, (void *self, const GUID *id), ((F2)SLOT(u, 9))(u, id)) t(" "); g(id); end(); return hr; }
PASS(seek_duration, 10, (void *self, TIME64 *v), ((F2)SLOT(u, 10))(u, v)) f64("v", *v); end(); return hr; }
PASS(seek_stop, 11, (void *self, TIME64 *v), ((F2)SLOT(u, 11))(u, v)) f64("v", *v); end(); return hr; }
PASS(seek_current, 12, (void *self, TIME64 *v), ((F2)SLOT(u, 12))(u, v)) f64("v", *v); end(); return hr; }
PASS(seek_convert, 13, (void *self, TIME64 *to, const GUID *tf, TIME64 from, const GUID *ff), ((HRESULT(WINAPI *)(void *, TIME64 *, const GUID *, TIME64, const GUID *))SLOT(u, 13))(u, to, tf, from, ff)) f64("to", *to); end(); return hr; }
PASS(seek_set, 14, (void *self, TIME64 *now, DWORD nf, TIME64 *stop_at, DWORD sf), ((HRESULT(WINAPI *)(void *, TIME64 *, DWORD, TIME64 *, DWORD))SLOT(u, 14))(u, now, nf, stop_at, sf)) if (now) { f64("now", *now); } f("nf", nf); if (stop_at) { f64("stop", *stop_at); } f("sf", sf); end(); return hr; }
PASS(seek_positions, 15, (void *self, TIME64 *now, TIME64 *stop_at), ((F3)SLOT(u, 15))(u, now, stop_at)) if (now) { f64("now", *now); } if (stop_at) { f64("stop", *stop_at); } end(); return hr; }
PASS(seek_available, 16, (void *self, TIME64 *a, TIME64 *b), ((F3)SLOT(u, 16))(u, a, b)) end(); return hr; }
PASS(seek_set_rate, 17, (void *self, double rate), ((HRESULT(WINAPI *)(void *, double))SLOT(u, 17))(u, rate)) f("rate", ((DWORD *)&rate)[1]); end(); return hr; }
PASS(seek_rate, 18, (void *self, double *rate), ((F2)SLOT(u, 18))(u, rate)) end(); return hr; }
PASS(seek_preroll, 19, (void *self, TIME64 *v), ((F2)SLOT(u, 19))(u, v)) f64("v", *v); end(); return hr; }
static void *const seeking_table[] = {(void *)query, (void *)addref, (void *)release, (void *)seek_caps, (void *)seek_check, (void *)seek_supports, (void *)seek_preferred, (void *)seek_format, (void *)seek_using, (void *)seek_set_format, (void *)seek_duration, (void *)seek_stop, (void *)seek_current, (void *)seek_convert, (void *)seek_set, (void *)seek_positions, (void *)seek_available, (void *)seek_set_rate, (void *)seek_rate, (void *)seek_preroll};

static void prepare(PART *part, const char *name, int is_source) {
    static void *const *const tables[FACES] = {filter_table, pin_table, input_table, reader_table, quality_table, seeking_table};
    int i;
    memset(part, 0, sizeof *part);
    part->name = name; part->source = is_source; part->refs = 1;
    for (i = 0; i < FACES; i++) { part->face[i].table = tables[i]; part->face[i].part = part; part->face[i].kind = i; }
}

/* ---- 筋書き ---- */
static void *graph, *control, *event, *seeking, *audio;
static void list(void) {
    void *filters = NULL, *filter = NULL, *pins = NULL, *pin = NULL, *to = NULL; WORD info[130]; DWORD i; GUID id; MEDIA m; DWORD pi[70];
    ((F2)SLOT(graph, 5))(graph, &filters);
    while (((F4)SLOT(filters, 3))(filters, (void *)1, &filter, NULL) == 0) {
        ((F2)SLOT(filter, 12))(filter, info);
        if (*(void **)((BYTE *)info + 256) != NULL) { void *owner = *(void **)((BYTE *)info + 256); ((F1)SLOT(owner, 2))(owner); }
        ((F2)SLOT(filter, 3))(filter, &id);
        begin(" FILTER "); for (i = 0; info[i]; i++) { char c[2] = {(char)info[i], 0}; t(c); } t(" class="); g(&id); end();
        ((F2)SLOT(filter, 10))(filter, &pins);
        while (((F4)SLOT(pins, 3))(pins, (void *)1, &pin, NULL) == 0) {
            HRESULT hr = ((F2)SLOT(pin, 6))(pin, &to), hr2;
            ((F2)SLOT(pin, 8))(pin, pi);
            begin("  PIN "); for (i = 0; ((WORD *)pi)[4 + i]; i++) { char c[2] = {(char)((WORD *)pi)[4 + i], 0}; t(c); } f("dir", pi[1]); f("connected", (DWORD)hr); end();
            if (hr == 0) { hr2 = ((F2)SLOT(pin, 7))(pin, &m); begin("  TYPE"); f("hr", (DWORD)hr2); if (hr2 == 0) { media(&m); CoTaskMemFree(m.data); } end(); ((F1)SLOT(to, 2))(to); }
            if (*(void **)pi != NULL) { ((F1)SLOT(*(void **)pi, 2))(*(void **)pi); }
            ((F1)SLOT(pin, 2))(pin);
        }
        ((F1)SLOT(pins, 2))(pins);
        ((F1)SLOT(filter, 2))(filter);
    }
    ((F1)SLOT(filters, 2))(filters);
}
static void positions(const char *name) {
    TIME64 now = {0x55555555, 0}, end_at = {0x55555555, 0}; DWORD st = 0x55555555;
    HRESULT hr = ((F3)SLOT(seeking, 15))(seeking, &now, &end_at), hr2;
    hr2 = ((F3)SLOT(control, 10))(control, (void *)1000, &st);
    begin(name); f("hr", (DWORD)hr); f64("now", now); f64("stop", end_at); f("state_hr", (DWORD)hr2); f("state", st); end();
}
static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == 0x8001) {
        LONG code; LONG a, b; HRESULT hr;
        begin("NOTIFY"); f("wp", wp); f("lp", (DWORD)lp); end();
        for (;;) {
            code = a = b = 0x55555555;
            hr = ((F5)SLOT(event, 8))(event, &code, &a, &b, (void *)0);
            begin(" EVENT"); f("hr", (DWORD)hr); f("code", (DWORD)code); f("a", (DWORD)a); f("b", code == 1 || code == 0x55555555 ? 9 : (DWORD)b); end();
            if (hr < 0) { break; }
            hr = ((F4)SLOT(event, 12))(event, (void *)code, (void *)a, (void *)b);
        }
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wp, lp);
}
static HWND hwnd;
static void pump(DWORD span) {
    DWORD from = GetTickCount(); MSG msg;
    while (GetTickCount() - from < span) { while (PeekMessageA(&msg, NULL, 0, 0, 1)) { DispatchMessageA(&msg); } Sleep(5); }
}
static void play(const char *name, int which, BOOL with_seek, int mode, int kind) {
    HRESULT hr; double one = 1.0; TIME64 zero = {0, 0};
    say(name);
    only = which; refuse_seek = !with_seek; allocator_mode = mode; eos = FALSE; flushing = FALSE; reading_flush = FALSE; first = last = 0;
    ResetEvent(go); ResetEvent(stop); ResetEvent(flushed); ResetEvent(have); ResetEvent(queued);
    prepare(&render, "render", 0); prepare(&source, "source", 1);
    source.type.major = TYPE_STREAM; source.type.sub = SUB_SYSTEM; source.type.fixed = TRUE; source.type.size = 1;
    res("CREATE", CoCreateInstance(&CLSID_GRAPH, NULL, 1, &IID_BUILDER, &graph));
    res("ADD render", ((F3)SLOT(graph, 3))(graph, &render.face[FILTER], L"Sake Movie"));
    ((F3)SLOT(graph, 0))(graph, &IID_CONTROL, &control);
    ((F3)SLOT(graph, 0))(graph, &IID_EVENTEX, &event);
    ((F3)SLOT(graph, 0))(graph, &IID_SEEKING, &seeking);
    ((F3)SLOT(graph, 0))(graph, &IID_AUDIO, &audio);
    res("ADD source", ((F3)SLOT(graph, 3))(graph, &source.face[FILTER], NULL));
    res("RENDER", ((F2)SLOT(graph, 12))(graph, &source.face[PIN]));
    list();
    res("RATE", ((HRESULT(WINAPI *)(void *, double))SLOT(seeking, 17))(seeking, one));
    hr = ((F2)SLOT(audio, 7))(audio, (void *)(LONG)-10000);
    res("VOLUME", hr);
    res("NOTIFYWINDOW", ((F4)SLOT(event, 13))(event, hwnd, (void *)0x8001, (void *)0x77));
    positions("POSITIONS");
    if (kind == 1) { res("PAUSE", ((F1)SLOT(control, 8))(control)); positions("POSITIONS"); pump(300); positions("POSITIONS"); }
    res("RUN", ((F1)SLOT(control, 7))(control));
    positions("POSITIONS");
    pump(500);
    positions("POSITIONS");
    if (kind == 2) {
        res("SEEK", ((F5)SLOT(seeking, 14))(seeking, &zero, (void *)1, NULL, (void *)0));
        positions("POSITIONS");
        pump(300);
        res("PAUSE", ((F1)SLOT(control, 8))(control)); positions("POSITIONS"); pump(200); positions("POSITIONS");
        res("RUN", ((F1)SLOT(control, 7))(control));
    }
    if (kind != 3) { pump(2500); positions("POSITIONS"); }
    if (kind == 1) {
        res("SEEK", ((F5)SLOT(seeking, 14))(seeking, &zero, (void *)1, NULL, (void *)0));
        res("RUN", ((F1)SLOT(control, 7))(control));
        positions("POSITIONS");
        pump(2500); positions("POSITIONS");
    }
    if (kind == 2) { res("STOP", ((F1)SLOT(control, 9))(control)); positions("POSITIONS"); }
    say("RELEASE");
    ((F1)SLOT(audio, 2))(audio); ((F1)SLOT(seeking, 2))(seeking); ((F1)SLOT(event, 2))(event); ((F1)SLOT(control, 2))(control);
    hr = ((F1)SLOT(graph, 2))(graph);
    res("RELEASED", hr);
    begin("REFS"); f("render", (DWORD)render.refs); f("source", (DWORD)source.refs); end();
    pump(100);
}

void entry(void) {
    HANDLE resource = FindResourceA(NULL, (LPCSTR)1, (LPCSTR)10);
    WNDCLASSA wc = {0, proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeGraphProbe"};
    DWORD written, done;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    InitializeCriticalSection(lock);
    started = GetTickCount();
    movie = LockResource(LoadResource(NULL, resource)); movie_size = SizeofResource(NULL, resource);
    go = CreateEventA(NULL, TRUE, FALSE, NULL); stop = CreateEventA(NULL, TRUE, FALSE, NULL); flushed = CreateEventA(NULL, TRUE, FALSE, NULL); have = CreateEventA(NULL, TRUE, FALSE, NULL); queued = CreateEventA(NULL, FALSE, FALSE, NULL);
    RegisterClassA(&wc);
    hwnd = CreateWindowExA(0, "SakeGraphProbe", NULL, 0x80000000u, 0, 0, 10, 10, NULL, NULL, NULL, NULL);
    res("INIT", CoInitialize(NULL));
    play("==== all types", 0, TRUE, 0, 0);
    play("==== rgb24 pause seek", 24, TRUE, 0, 1);
    play("==== rgb555 no seeking, seek in the middle", 15, FALSE, 0, 2);
    play("==== rgb565 no allocator, release while running", 16, TRUE, 1, 3);
    CoUninitialize();
    say("END");
    for (done = 0; done < used; done += written) { WriteFile(out, text + done, used - done > 60000 ? 60000 : used - done, &written, NULL); }
    ExitProcess(42);
}
