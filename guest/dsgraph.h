/*
 * DirectShow の宣言 (strmif.h・control.h の並び) と、スレッドごとの記録。SDK のヘッダには依存しない。
 *
 * グラフは自分のスレッドから部品を呼ぶ。スレッドをまたぐ順は実行のたびに変わるので、行を仕事ごとの記録 (CHANNEL) に分けて
 * 覚え、グラフが静かになってから記録ごとにまとめて書く。
 */
#ifndef SAKE_GUEST_DSGRAPH_H
#define SAKE_GUEST_DSGRAPH_H
#include "out.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI CoInitialize(LPVOID reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **object);
IMPORT void *WINAPI CoTaskMemAlloc(DWORD size);
IMPORT void WINAPI CoTaskMemFree(void *memory);
IMPORT HANDLE WINAPI FindResourceA(HANDLE module, LPCSTR name, LPCSTR type);
IMPORT HANDLE WINAPI LoadResource(HANDLE module, HANDLE resource);
IMPORT LPVOID WINAPI LockResource(HANDLE data);
IMPORT DWORD WINAPI SizeofResource(HANDLE module, HANDLE resource);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT BOOL WINAPI SetEvent(HANDLE event);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT DWORD WINAPI WaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD milliseconds);
IMPORT LONG WINAPI InterlockedIncrement(volatile LONG *value);
IMPORT LONG WINAPI InterlockedDecrement(volatile LONG *value);
typedef struct { DWORD words[6]; } CRITICAL_SECTION;
IMPORT void WINAPI InitializeCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI EnterCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI LeaveCriticalSection(CRITICAL_SECTION *section);

typedef unsigned short WCH;
typedef long long TIME;

/* 56a868xx-0ad4-11ce-b03a-0020af0ba770 の形。 */
#define STREAM_IID(first) {first, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}}
/* e436ebxx-524f-11ce-9f53-0020af0ba770 の形。 */
#define STREAM_ID(first) {first, 0x524f, 0x11ce, {0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}}
/* 32 ビットの符号で決まる媒体の型。 */
#define MEDIA_ID(first) {first, 0x0000, 0x0010, {0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71}}
/* 36b738xx-c2c8-11cf-8b46-00805f6cef60 の形。 */
#define SEEK_IID(first) {first, 0xc2c8, 0x11cf, {0x8b, 0x46, 0x00, 0x80, 0x5f, 0x6c, 0xef, 0x60}}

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
static const GUID IID_SAMPLE2 = SEEK_IID(0x36b73884);
static const GUID IID_SEEKING = SEEK_IID(0x36b73880);
static const GUID TIME_FORMAT = {0x7b785574, 0x8c82, 0x11cf, {0xbc, 0x0c, 0x00, 0xaa, 0x00, 0xac, 0x74, 0xf6}};
static const GUID TYPE_STREAM = STREAM_ID(0xe436eb83);
static const GUID SUB_SYSTEM = STREAM_ID(0xe436eb84);
static const GUID TYPE_VIDEO = MEDIA_ID(0x73646976);
static const GUID TYPE_AUDIO = MEDIA_ID(0x73647561);
static const GUID SUB_PCM = MEDIA_ID(1);
static const GUID SUB_RGB24 = STREAM_ID(0xe436eb7d);
static const GUID SUB_RGB32 = STREAM_ID(0xe436eb7e);
static const GUID FORMAT_VIDEO = {0x05589f80, 0xc356, 0x11ce, {0xbf, 0x01, 0x00, 0xaa, 0x00, 0x55, 0x59, 0x5a}};

typedef struct {
    GUID major, sub;
    BOOL fixed, temporal;
    DWORD size;
    GUID format;
    void *unknown;
    DWORD length;
    BYTE *data;
} MEDIA;

typedef HRESULT(WINAPI *F1)(void *);
typedef HRESULT(WINAPI *F2)(void *, const void *);
typedef HRESULT(WINAPI *F3)(void *, const void *, const void *);
typedef HRESULT(WINAPI *F4)(void *, const void *, const void *, const void *);
typedef HRESULT(WINAPI *F5)(void *, const void *, const void *, const void *, const void *);
#define SLOT(object, at) ((*(void ***)(object))[at])
#define CALL1(object, at) (((F1)SLOT(object, at))(object))
#define CALL2(object, at, a) (((F2)SLOT(object, at))(object, (const void *)(a)))
#define CALL3(object, at, a, b) (((F3)SLOT(object, at))(object, (const void *)(a), (const void *)(b)))
#define CALL4(object, at, a, b, c) (((F4)SLOT(object, at))(object, (const void *)(a), (const void *)(b), (const void *)(c)))
#define CALL5(object, at, a, b, c, d) (((F5)SLOT(object, at))(object, (const void *)(a), (const void *)(b), (const void *)(c), (const void *)(d)))
#define ADDREF(object) CALL1(object, 1)
#define RELEASE(object) CALL1(object, 2)
#define S_OK 0
#define S_FALSE 1
#define HR(value) ((HRESULT)(value))
#define E_NOINTERFACE HR(0x80004002u)
#define E_NOTIMPL HR(0x80004001u)
#define VFW_E_NOT_CONNECTED HR(0x80040209u)
#define VFW_S_INTERMEDIATE 0x40237

/* 浮動小数点を使う像の印と、clang が呼ぶ写し。 */
int _fltused = 1;
void *__cdecl memset(void *at, int value, unsigned int size) { BYTE *b = at; while (size--) { *b++ = (BYTE)value; } return at; }
void *__cdecl memcpy(void *to, const void *from, unsigned int size) { BYTE *a = to; const BYTE *b = from; while (size--) { *a++ = *b++; } return to; }

/* 仕事ごとの記録: 主のスレッドの順、流れの始まり (Run)、源の読み、映像、音。 */
typedef enum { MAIN, RUNNING, READING, PICTURES, SOUNDS, CHANNELS } CHANNEL;
typedef struct { char text[1 << 17]; DWORD used; } LOG;
static LOG logs[CHANNELS];
static BOOL muted; /* MAIN へ書かないか。 */
static CRITICAL_SECTION guard;

static void t(CHANNEL to, const char *s) {
    LOG *log = &logs[to];
    if (muted && to == MAIN) { return; }
    while (*s != 0 && log->used < sizeof log->text - 1) { log->text[log->used++] = *s++; }
}
static void x(CHANNEL to, DWORD v) {
    int i = 28;
    while (i > 0 && (v >> i) == 0) { i -= 4; }
    for (; i >= 0; i -= 4) { char d[2] = {"0123456789abcdef"[(v >> i) & 15], 0}; t(to, d); }
}
static void f(CHANNEL to, const char *name, DWORD v) { t(to, " "); t(to, name); t(to, "="); x(to, v); }
static void f64(CHANNEL to, const char *name, TIME v) { f(to, name, (DWORD)((unsigned long long)v >> 32)); t(to, ":"); x(to, (DWORD)v); }
static void end(CHANNEL to) { t(to, "\r\n"); }
static inline void say(const char *name) { t(MAIN, name); end(MAIN); }
static void res(const char *name, HRESULT hr) { t(MAIN, name); f(MAIN, "hr", (DWORD)hr); end(MAIN); }

/* 記録 `from` を見出しをつけて書き、空にする。 */
static void flush(CHANNEL from) {
    static const char *const titles[CHANNELS] = {"main:\r\n", "running:\r\n", "reading:\r\n", "pictures:\r\n", "sounds:\r\n"};
    LOG *log = &logs[from];
    EnterCriticalSection(&guard);
    log->text[log->used] = 0;
    if (log->used != 0) { put(titles[from]); put(log->text); }
    log->used = 0;
    LeaveCriticalSection(&guard);
}
static void flush_all(void) {
    int i;
    for (i = 0; i < CHANNELS; i++) { flush((CHANNEL)i); }
}

static inline BOOL same(const GUID *a, const GUID *b) {
    const DWORD *p = (const DWORD *)a, *q = (const DWORD *)b;
    return p[0] == q[0] && p[1] == q[1] && p[2] == q[2] && p[3] == q[3];
}
static void g(CHANNEL to, const GUID *id) {
    const DWORD *p = (const DWORD *)id;
    x(to, p[0]); t(to, "."); x(to, p[1]); t(to, "."); x(to, p[2]); t(to, "."); x(to, p[3]);
}
static inline void wide(CHANNEL to, const WCH *s) {
    for (; *s != 0; s++) { char c[2] = {(char)*s, 0}; t(to, c); }
}
static inline void media(CHANNEL to, const MEDIA *m) {
    DWORD i;
    t(to, " type="); g(to, &m->major); t(to, "/"); g(to, &m->sub);
    f(to, "fixed", (DWORD)m->fixed); f(to, "temporal", (DWORD)m->temporal); f(to, "size", m->size);
    t(to, " format="); g(to, &m->format); f(to, "length", m->length); t(to, " data=");
    /* 140 バイトまでと、色の表を持つ形は全て。 */
    for (i = 0; i + 4 <= m->length && (i < 140 || m->length > 0x400); i += 4) { x(to, *(DWORD *)(m->data + i)); t(to, ","); }
}
static inline MEDIA *copy(const MEDIA *m) {
    MEDIA *n = CoTaskMemAlloc(sizeof *n);
    *n = *m;
    if (m->length != 0) { n->data = CoTaskMemAlloc(m->length); memcpy(n->data, m->data, m->length); }
    return n;
}
#endif
