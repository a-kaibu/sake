/*
 * quartz.dll の中で共に使う宣言: COM の呼び方、媒体の型、互換層と kernel32・user32・dsound の口。
 *
 * どのオブジェクトも、面 (FACE) の並びを頭に持つ。面は仮想関数の表と持ち主を指し、一つのインターフェイスに一つある。
 * 相手 (ゲームのフィルタ・ピン・入れ物) の方法は、表の何番目かと引数の型を持つマクロで呼ぶ。
 */
#ifndef SAKE_QUARTZ_INTERNAL_H
#define SAKE_QUARTZ_INTERNAL_H

typedef unsigned char BYTE;
typedef unsigned short WORD;
typedef unsigned short WCHAR;
typedef unsigned int DWORD;
typedef unsigned int UINT;
typedef int BOOL;
typedef long LONG;
typedef long HRESULT;
typedef void *HANDLE;
typedef void *HWND;
typedef long long TIME; /* REFERENCE_TIME と LONGLONG: 100 ナノ秒か、バイトの 10,000,000 倍。 */

#define WINAPI __stdcall
#define IMPORT __declspec(dllimport)
#define TRUE 1
#define FALSE 0
#define NULL ((void *)0)
#define INFINITE 0xFFFFFFFFu

typedef struct { DWORD data1; WORD data2, data3; BYTE data4[8]; } GUID;
typedef struct { DWORD words[6]; } CRITICAL_SECTION;

/* AM_MEDIA_TYPE。 */
typedef struct {
    GUID major, sub;
    BOOL fixed, temporal;
    DWORD size;
    GUID format;
    void *unknown;
    DWORD length;
    BYTE *data;
} MEDIA;

/* ALLOCATOR_PROPERTIES。 */
typedef struct { LONG buffers, bytes, align, prefix; } PROPS;

/* ---- 互換層 (guest/sake.def) ---- */
IMPORT void WINAPI CrtUnsupported(const char *api, const char *what);
/* MIDI の音楽だけを鳴らす互換層のフィルタグラフの IGraphBuilder (guest/sakequartz.def、crates/sake-quartz/)。 */
/* 出来事が列にある間 `noticed` を立てる形。 */
IMPORT void *WINAPI MusicGraphOn(HANDLE noticed);

/* ---- kernel32・user32・ole32 ---- */
IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT void *WINAPI HeapAlloc(HANDLE heap, DWORD flags, DWORD size);
IMPORT BOOL WINAPI HeapFree(HANDLE heap, DWORD flags, void *block);
IMPORT void *WINAPI VirtualAlloc(void *at, DWORD size, DWORD kind, DWORD protect);
IMPORT BOOL WINAPI VirtualFree(void *at, DWORD size, DWORD kind);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI InitializeCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI DeleteCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI EnterCriticalSection(CRITICAL_SECTION *section);
IMPORT void WINAPI LeaveCriticalSection(CRITICAL_SECTION *section);
IMPORT LONG WINAPI InterlockedIncrement(volatile LONG *value);
IMPORT LONG WINAPI InterlockedDecrement(volatile LONG *value);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL signalled, const char *name);
IMPORT BOOL WINAPI SetEvent(HANDLE event);
IMPORT BOOL WINAPI ResetEvent(HANDLE event);
IMPORT BOOL WINAPI ReleaseSemaphore(HANDLE semaphore, LONG count, LONG *before);
IMPORT HANDLE WINAPI CreateThread(void *security, DWORD stack, DWORD(WINAPI *start)(void *), void *parameter, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT DWORD WINAPI WaitForMultipleObjects(DWORD count, const HANDLE *handles, BOOL all, DWORD milliseconds);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT BOOL WINAPI QueryPerformanceCounter(TIME *count);
IMPORT BOOL WINAPI PostMessageA(HWND window, UINT message, DWORD wparam, LONG lparam);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT void *WINAPI CoTaskMemAlloc(DWORD size);
IMPORT void WINAPI CoTaskMemFree(void *block);

/* ---- 答え ---- */
#define HR(value) ((HRESULT)(value))
#define S_OK 0
#define S_FALSE 1
#define E_NOTIMPL HR(0x80004001u)
#define E_NOINTERFACE HR(0x80004002u)
#define E_POINTER HR(0x80004003u)
#define E_ABORT HR(0x80004004u)
#define E_FAIL HR(0x80004005u)
#define E_OUTOFMEMORY HR(0x8007000Eu)
#define E_INVALIDARG HR(0x80070057u)

/* ---- COM の呼び方 ---- */
#define SLOT(object, at) ((*(void ***)(object))[at])
#define QUERY(object, iid, out) (((HRESULT(WINAPI *)(void *, const GUID *, void **))SLOT(object, 0))(object, iid, out))
#define ADDREF(object) (((DWORD(WINAPI *)(void *))SLOT(object, 1))(object))
#define RELEASE(object) (((DWORD(WINAPI *)(void *))SLOT(object, 2))(object))
/* 引数の無い方法。 */
#define PLAIN(object, at) (((HRESULT(WINAPI *)(void *))SLOT(object, at))(object))

/* IBaseFilter (頭は IMediaFilter)。 */
#define FILTER_CLASS(filter, id) (((HRESULT(WINAPI *)(void *, GUID *))SLOT(filter, 3))(filter, id))
#define FILTER_STOP(filter) PLAIN(filter, 4)
#define FILTER_PAUSE(filter) PLAIN(filter, 5)
#define FILTER_RUN(filter, start) (((HRESULT(WINAPI *)(void *, TIME))SLOT(filter, 6))(filter, start))
#define FILTER_STATE(filter, wait, state) (((HRESULT(WINAPI *)(void *, DWORD, DWORD *))SLOT(filter, 7))(filter, wait, state))
#define FILTER_CLOCK(filter, clock) (((HRESULT(WINAPI *)(void *, void *))SLOT(filter, 8))(filter, clock))
#define FILTER_PINS(filter, out) (((HRESULT(WINAPI *)(void *, void **))SLOT(filter, 10))(filter, out))
#define FILTER_JOIN(filter, graph, name) (((HRESULT(WINAPI *)(void *, void *, const WCHAR *))SLOT(filter, 13))(filter, graph, name))
/* IEnumPins。 */
#define PINS_NEXT(walk, out) (((HRESULT(WINAPI *)(void *, DWORD, void **, DWORD *))SLOT(walk, 3))(walk, 1, out, NULL))
/* IPin。 */
#define PIN_CONNECT(pin, to, type) (((HRESULT(WINAPI *)(void *, void *, const MEDIA *))SLOT(pin, 3))(pin, to, type))
#define PIN_RECEIVE_CONNECTION(pin, from, type) (((HRESULT(WINAPI *)(void *, void *, const MEDIA *))SLOT(pin, 4))(pin, from, type))
#define PIN_DISCONNECT(pin) PLAIN(pin, 5)
#define PIN_CONNECTED(pin, out) (((HRESULT(WINAPI *)(void *, void **))SLOT(pin, 6))(pin, out))
#define PIN_INFO(pin, info) (((HRESULT(WINAPI *)(void *, void *))SLOT(pin, 8))(pin, info))
#define PIN_DIRECTION(pin, out) (((HRESULT(WINAPI *)(void *, DWORD *))SLOT(pin, 9))(pin, out))
#define PIN_END_OF_STREAM(pin) PLAIN(pin, 14)
#define PIN_BEGIN_FLUSH(pin) PLAIN(pin, 15)
#define PIN_END_FLUSH(pin) PLAIN(pin, 16)
#define PIN_NEW_SEGMENT(pin, from, to, rate) (((HRESULT(WINAPI *)(void *, TIME, TIME, double))SLOT(pin, 17))(pin, from, to, rate))
/* IMemInputPin。 */
#define INPUT_ALLOCATOR(input, out) (((HRESULT(WINAPI *)(void *, void **))SLOT(input, 3))(input, out))
#define INPUT_NOTIFY(input, allocator, readonly) (((HRESULT(WINAPI *)(void *, void *, BOOL))SLOT(input, 4))(input, allocator, readonly))
#define INPUT_NEEDS(input, props) (((HRESULT(WINAPI *)(void *, PROPS *))SLOT(input, 5))(input, props))
#define INPUT_RECEIVE(input, sample) (((HRESULT(WINAPI *)(void *, void *))SLOT(input, 6))(input, sample))
/* IMemAllocator。 */
#define POOL_SET(pool, want, got) (((HRESULT(WINAPI *)(void *, const PROPS *, PROPS *))SLOT(pool, 3))(pool, want, got))
#define POOL_COMMIT(pool) PLAIN(pool, 5)
#define POOL_DECOMMIT(pool) PLAIN(pool, 6)
#define POOL_BUFFER(pool, out) (((HRESULT(WINAPI *)(void *, void **, const TIME *, const TIME *, DWORD))SLOT(pool, 7))(pool, out, NULL, NULL, 0))
/* IMediaSample。 */
#define SAMPLE_POINTER(sample, out) (((HRESULT(WINAPI *)(void *, BYTE **))SLOT(sample, 3))(sample, out))
#define SAMPLE_SIZE(sample) PLAIN(sample, 4)
#define SAMPLE_SET_TIME(sample, from, to) (((HRESULT(WINAPI *)(void *, const TIME *, const TIME *))SLOT(sample, 6))(sample, from, to))
#define SAMPLE_SET_SYNC(sample, on) (((HRESULT(WINAPI *)(void *, BOOL))SLOT(sample, 8))(sample, on))
#define SAMPLE_LENGTH(sample) PLAIN(sample, 11)
#define SAMPLE_SET_LENGTH(sample, length) (((HRESULT(WINAPI *)(void *, LONG))SLOT(sample, 12))(sample, length))
#define SAMPLE_SET_GAP(sample, on) (((HRESULT(WINAPI *)(void *, BOOL))SLOT(sample, 16))(sample, on))
/* IAsyncReader。 */
#define READER_ALLOCATOR(reader, pool, props, out) (((HRESULT(WINAPI *)(void *, void *, PROPS *, void **))SLOT(reader, 3))(reader, pool, props, out))
#define READER_NEXT(reader, wait, sample, user) (((HRESULT(WINAPI *)(void *, DWORD, void **, DWORD *))SLOT(reader, 5))(reader, wait, sample, user))
#define READER_ALIGNED(reader, sample) (((HRESULT(WINAPI *)(void *, void *))SLOT(reader, 6))(reader, sample))
#define READER_READ(reader, at, size, out) (((HRESULT(WINAPI *)(void *, TIME, LONG, BYTE *))SLOT(reader, 7))(reader, at, size, out))
#define READER_LENGTH(reader, total, ready) (((HRESULT(WINAPI *)(void *, TIME *, TIME *))SLOT(reader, 8))(reader, total, ready))
#define READER_BEGIN_FLUSH(reader) PLAIN(reader, 9)
#define READER_END_FLUSH(reader) PLAIN(reader, 10)

/* ---- 識別子 ---- */
/* 56a868xx-0ad4-11ce-b03a-0020af0ba770 の形。 */
#define STREAM_IID(first) {first, 0x0AD4, 0x11CE, {0xB0, 0x3A, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70}}
/* e436ebxx-524f-11ce-9f53-0020af0ba770 の形。 */
#define STREAM_ID(first) {first, 0x524F, 0x11CE, {0x9F, 0x53, 0x00, 0x20, 0xAF, 0x0B, 0xA7, 0x70}}
/* 32 ビットの符号で決まる媒体の型。 */
#define MEDIA_ID(first) {first, 0x0000, 0x0010, {0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71}}
/* 36b738xx-c2c8-11cf-8b46-00805f6cef60 の形。 */
#define SEEK_IID(first) {first, 0xC2C8, 0x11CF, {0x8B, 0x46, 0x00, 0x80, 0x5F, 0x6C, 0xEF, 0x60}}

static const GUID IID_IUnknown = {0, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID GUID_NULL_FORMAT = {0, 0, 0, {0, 0, 0, 0, 0, 0, 0, 0}};

static void copy_bytes(void *to, const void *from, DWORD size) {
    volatile BYTE *a = to;
    const BYTE *b = from;
    while (size-- != 0) { *a++ = *b++; }
}
static BOOL same(const GUID *a, const GUID *b) {
    const DWORD *p = (const DWORD *)a, *q = (const DWORD *)b;
    return p[0] == q[0] && p[1] == q[1] && p[2] == q[2] && p[3] == q[3];
}
/* `size` バイトの 0 の塊。 */
static void *take(DWORD size) { return HeapAlloc(GetProcessHeap(), 8, size); }
static void give(void *block) { HeapFree(GetProcessHeap(), 0, block); }

#endif
