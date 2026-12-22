/*
 * Windows の MPEG-1 の復号器 (quartz の MPEG Video Decoder と MPEG Audio Decoder) が出す標本を写す。
 *
 * 資源のストリーム (guest/mpegdec.rc) を DirectShow のグラフ (ファイル → 復号器 → Sample Grabber → Null Renderer) に流し、
 * 渡された標本ごとに 大きさ・FNV-1a 32・時刻 (マイクロ秒) を書く。映像は YUY2・RGB32・RGB24 の三つの形、音は PCM で測る。
 * グラフに入った部品の名前も書く (どの復号器で測ったか)。
 */
#include "out.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI CoInitialize(LPVOID reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **object);
IMPORT HANDLE WINAPI FindResourceA(HANDLE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI LoadResource(HANDLE module, HANDLE resource);
IMPORT LPVOID WINAPI LockResource(HANDLE data);
IMPORT DWORD WINAPI SizeofResource(HANDLE module, HANDLE resource);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);

/* 浮動小数点を使う像の印 (clang が参照する)。 */
int _fltused = 1;

typedef HRESULT(WINAPI *F1)(void *);
typedef HRESULT(WINAPI *F2)(void *, void *);
typedef HRESULT(WINAPI *F3)(void *, void *, void *);
typedef HRESULT(WINAPI *F4)(void *, void *, void *, void *);
#define SLOT(object, at) ((*(void ***)(object))[at])

/* 56a868xx-0ad4-11ce-b03a-0020af0ba770 の形の IID。 */
#define STREAM_IID(first) {first, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}}
/* e436ebxx-524f-11ce-9f53-0020af0ba770 の形の識別子。 */
#define STREAM_ID(first) {first, 0x524f, 0x11ce, {0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}}
/* c1f400ax-3f08-11d3-9f0b-006008039e37 の形の CLSID。 */
#define GRAB_ID(first) {first, 0x3f08, 0x11d3, {0x9f, 0x0b, 0x00, 0x60, 0x08, 0x03, 0x9e, 0x37}}
/* 32 ビットの符号で決まる媒体の型。 */
#define MEDIA_ID(first) {first, 0x0000, 0x0010, {0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71}}

static const GUID CLSID_GRAPH = STREAM_ID(0xe436ebb3);
static const GUID IID_BUILDER = STREAM_IID(0x56a868a9);
static const GUID IID_CONTROL = STREAM_IID(0x56a868b1);
static const GUID IID_EVENT = STREAM_IID(0x56a868b6);
static const GUID IID_MEDIA_FILTER = STREAM_IID(0x56a86899);
static const GUID IID_BASE_FILTER = STREAM_IID(0x56a86895);
static const GUID CLSID_GRABBER = GRAB_ID(0xc1f400a0);
static const GUID CLSID_NULL_RENDERER = GRAB_ID(0xc1f400a4);
static const GUID IID_GRABBER = {0x6b652fff, 0x11fe, 0x4fce, {0x92, 0xad, 0x02, 0x66, 0xb5, 0xd7, 0xc7, 0x8f}};
static const GUID TYPE_VIDEO = MEDIA_ID(0x73646976);
static const GUID TYPE_AUDIO = MEDIA_ID(0x73647561);
static const GUID SUB_PCM = MEDIA_ID(0x00000001);
static const GUID SUB_YUY2 = MEDIA_ID(0x32595559);
static const GUID SUB_RGB32 = STREAM_ID(0xe436eb7e);
static const GUID SUB_RGB24 = STREAM_ID(0xe436eb7d);

typedef struct {
    GUID major, sub;
    BOOL fixed, temporal;
    DWORD size;
    GUID format;
    void *unknown;
    DWORD length;
    BYTE *data;
} MEDIA;

/* 渡された標本の記録。 */
#define MOST 100
static struct {
    DWORD size, hash;
    int time;
} seen[MOST];
static DWORD count, total;

static HRESULT WINAPI on_query(void *self, const GUID *iid, void **object) {
    (void)iid;
    *object = self;
    return 0;
}

static DWORD WINAPI on_reference(void *self) {
    (void)self;
    return 2;
}

static HRESULT WINAPI on_sample(void *self, double time, void *sample) {
    (void)self, (void)time, (void)sample;
    return 0;
}

static HRESULT WINAPI on_buffer(void *self, double time, const BYTE *data, LONG size) {
    DWORD hash = 0x811c9dc5u;
    LONG i;
    (void)self;
    for (i = 0; i < size; i++) {
        hash = (hash ^ data[i]) * 0x01000193u;
    }
    if (count < MOST) {
        seen[count].size = (DWORD)size;
        seen[count].hash = hash;
        seen[count].time = (int)(time * 1000000.0);
    }
    count++;
    total += (DWORD)size;
    return 0;
}

static void *const callback_table[5] = {(void *)on_query, (void *)on_reference, (void *)on_reference, (void *)on_sample, (void *)on_buffer};
static const void *const callback = callback_table;

/* 部品 `filter` の、向き `direction` (0 は入り、1 は出) の最初のピン。 */
static void *pin(void *filter, DWORD direction) {
    void *pins = NULL, *found;
    DWORD way;
    ((F2)SLOT(filter, 10))(filter, &pins);
    while (((F4)SLOT(pins, 3))(pins, (void *)1, &found, NULL) == 0) {
        ((F2)SLOT(found, 9))(found, &way);
        if (way == direction) {
            return found;
        }
    }
    return NULL;
}

/* グラフに入った部品の名前。 */
static void names(void *graph) {
    void *filters, *filter;
    WORD info[128 + 2];
    char text[129];
    int i;
    ((F2)SLOT(graph, 5))(graph, &filters);
    while (((F4)SLOT(filters, 3))(filters, (void *)1, &filter, NULL) == 0) {
        ((F2)SLOT(filter, 12))(filter, info);
        for (i = 0; i < 128 && info[i] != 0; i++) {
            text[i] = (char)info[i];
        }
        text[i] = 0;
        put(" filter ");
        put(text);
        put("\r\n");
    }
}

static void decode(const WORD *file, const char *name, const GUID *major, const GUID *sub) {
    void *graph, *grabber, *renderer, *samples, *source, *control, *event, *clock;
    MEDIA media = {0};
    DWORD i, code = 0;
    count = 0;
    total = 0;
    put(name);
    put("\r\n");
    line(" graph", (DWORD)CoCreateInstance(&CLSID_GRAPH, NULL, 1, &IID_BUILDER, &graph));
    line(" grabber", (DWORD)CoCreateInstance(&CLSID_GRABBER, NULL, 1, &IID_BASE_FILTER, &grabber));
    line(" renderer", (DWORD)CoCreateInstance(&CLSID_NULL_RENDERER, NULL, 1, &IID_BASE_FILTER, &renderer));
    ((F3)SLOT(grabber, 0))(grabber, (void *)&IID_GRABBER, &samples);
    media.major = *major;
    media.sub = *sub;
    line(" type", (DWORD)((F2)SLOT(samples, 4))(samples, &media));
    ((F3)SLOT(graph, 3))(graph, grabber, L"grabber");
    ((F3)SLOT(graph, 3))(graph, renderer, L"renderer");
    line(" source", (DWORD)((F4)SLOT(graph, 14))(graph, (void *)file, L"source", &source));
    line(" connect", (DWORD)((F3)SLOT(graph, 11))(graph, pin(source, 1), pin(grabber, 0)));
    line(" render", (DWORD)((F3)SLOT(graph, 11))(graph, pin(grabber, 1), pin(renderer, 0)));
    names(graph);
    ((HRESULT(WINAPI *)(void *, const void *, LONG))SLOT(samples, 9))(samples, &callback, 1);
    ((F3)SLOT(graph, 0))(graph, (void *)&IID_CONTROL, &control);
    ((F3)SLOT(graph, 0))(graph, (void *)&IID_EVENT, &event);
    ((F3)SLOT(graph, 0))(graph, (void *)&IID_MEDIA_FILTER, &clock);
    /* 時計を外し、標本を待たせずに流す。 */
    ((F2)SLOT(clock, 8))(clock, NULL);
    ((F1)SLOT(control, 7))(control);
    line(" wait", (DWORD)((HRESULT(WINAPI *)(void *, LONG, DWORD *))SLOT(event, 9))(event, 60000, &code));
    line(" code", code);
    ((F1)SLOT(control, 9))(control);
    line(" count", count);
    line(" total", total);
    for (i = 0; i < count && i < MOST; i++) {
        put("  ");
        put_hex(seen[i].size);
        put(" ");
        put_hex(seen[i].hash);
        put(" ");
        put_hex((DWORD)seen[i].time);
        put("\r\n");
    }
    ((F1)SLOT(clock, 2))(clock);
    ((F1)SLOT(event, 2))(event);
    ((F1)SLOT(control, 2))(control);
    ((F1)SLOT(source, 2))(source);
    ((F1)SLOT(samples, 2))(samples);
    ((F1)SLOT(renderer, 2))(renderer);
    ((F1)SLOT(grabber, 2))(grabber);
    ((F1)SLOT(graph, 2))(graph);
}

/* 資源 `id` をファイル `name` に書く。 */
static void unpack(DWORD id, const char *name) {
    HANDLE resource = FindResourceA(NULL, (LPCSTR)id, (LPCSTR)10);
    HANDLE file = CreateFileA(name, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    DWORD written = 0;
    line("unpack", (DWORD)WriteFile(file, LockResource(LoadResource(NULL, resource)), SizeofResource(NULL, resource), &written, NULL));
    CloseHandle(file);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    unpack(1, "mpegdec1.mpg");
    unpack(2, "mpegdec2.mpg");
    unpack(3, "mpegdec3.mpg");
    line("init", (DWORD)CoInitialize(NULL));
    decode(L"mpegdec1.mpg", "clip yuy2", &TYPE_VIDEO, &SUB_YUY2);
    decode(L"mpegdec1.mpg", "clip rgb32", &TYPE_VIDEO, &SUB_RGB32);
    decode(L"mpegdec1.mpg", "clip rgb24", &TYPE_VIDEO, &SUB_RGB24);
    decode(L"mpegdec1.mpg", "clip pcm", &TYPE_AUDIO, &SUB_PCM);
    decode(L"mpegdec2.mpg", "coefficients yuy2", &TYPE_VIDEO, &SUB_YUY2);
    decode(L"mpegdec3.mpg", "colours yuy2", &TYPE_VIDEO, &SUB_YUY2);
    decode(L"mpegdec3.mpg", "colours rgb32", &TYPE_VIDEO, &SUB_RGB32);
    CoUninitialize();
    DeleteFileA("mpegdec1.mpg");
    DeleteFileA("mpegdec2.mpg");
    DeleteFileA("mpegdec3.mpg");
    ExitProcess(42);
}
