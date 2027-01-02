/* Windows の API と描画の速さを測る。本物と sake で同じ実行ファイルを動かす。CRT もヘッダーも使わない
 * (clang + lld-link でも MSVC の cl でも作れる)。各項目は 0.5 秒以上になる回数を探してから 5 回測り、
 * 「名前 1回のナノ秒の中央値 最小 最大」を標準出力へ書く。 */
typedef unsigned int UINT;
typedef unsigned long DWORD;
typedef void *HANDLE;
typedef __int64 LONGLONG;
typedef UINT (__stdcall *WNDPROC_)(HANDLE, UINT, UINT, long);
#define IMPORT __declspec(dllimport)
#define API __stdcall
typedef struct { LONGLONG QuadPart; } LARGE_INTEGER;
typedef struct { void *a; long b, c; HANDLE d, e; DWORD f; } CRITICAL_SECTION;
typedef struct { UINT style; WNDPROC_ proc; int extra, wndextra; HANDLE instance, icon, cursor, brush; const char *menu, *name; } WNDCLASSA;
typedef struct { HANDLE window; UINT message, wparam; long lparam; DWORD time; long x, y; } MSG;
typedef struct { long left, top, right, bottom; } RECT;
IMPORT HANDLE API GetStdHandle(DWORD);
IMPORT int API WriteFile(HANDLE, const void *, DWORD, DWORD *, void *);
IMPORT int API ReadFile(HANDLE, void *, DWORD, DWORD *, void *);
IMPORT void API ExitProcess(UINT);
IMPORT int API QueryPerformanceCounter(LARGE_INTEGER *);
IMPORT int API QueryPerformanceFrequency(LARGE_INTEGER *);
IMPORT DWORD API GetTickCount(void);
IMPORT DWORD API GetLastError(void);
IMPORT void API SetLastError(DWORD);
IMPORT void API InitializeCriticalSection(CRITICAL_SECTION *);
IMPORT void API EnterCriticalSection(CRITICAL_SECTION *);
IMPORT void API LeaveCriticalSection(CRITICAL_SECTION *);
IMPORT HANDLE API CreateEventA(void *, int, int, const char *);
IMPORT int API SetEvent(HANDLE);
IMPORT DWORD API WaitForSingleObject(HANDLE, DWORD);
IMPORT HANDLE API GetProcessHeap(void);
IMPORT void *API HeapAlloc(HANDLE, DWORD, UINT);
IMPORT int API HeapFree(HANDLE, DWORD, void *);
IMPORT int API MultiByteToWideChar(UINT, DWORD, const char *, int, unsigned short *, int);
IMPORT HANDLE API CreateFileA(const char *, DWORD, DWORD, void *, DWORD, DWORD, HANDLE);
IMPORT DWORD API SetFilePointer(HANDLE, long, long *, DWORD);
IMPORT int API CloseHandle(HANDLE);
IMPORT int API DeleteFileA(const char *);
IMPORT unsigned short API RegisterClassA(const WNDCLASSA *);
IMPORT HANDLE API CreateWindowExA(DWORD, const char *, const char *, DWORD, int, int, int, int, HANDLE, HANDLE, HANDLE, void *);
IMPORT UINT API DefWindowProcA(HANDLE, UINT, UINT, long);
IMPORT UINT API SendMessageA(HANDLE, UINT, UINT, long);
IMPORT int API PeekMessageA(MSG *, HANDLE, UINT, UINT, UINT);
IMPORT HANDLE API GetDC(HANDLE);
IMPORT int API FillRect(HANDLE, const RECT *, HANDLE);
IMPORT HANDLE API CreateCompatibleDC(HANDLE);
IMPORT HANDLE API CreateCompatibleBitmap(HANDLE, int, int);
IMPORT HANDLE API SelectObject(HANDLE, HANDLE);
IMPORT HANDLE API GetStockObject(int);
IMPORT int API BitBlt(HANDLE, int, int, int, int, HANDLE, int, int, DWORD);
IMPORT int API StretchBlt(HANDLE, int, int, int, int, HANDLE, int, int, int, int, DWORD);
IMPORT int API TextOutA(HANDLE, int, int, const char *, int);
IMPORT int API GdiFlush(void);

int _fltused = 1;
static CRITICAL_SECTION section;
static HANDLE event_, heap, window, from, to, brush;
static unsigned char data[65536];
static volatile unsigned int sink;

static void empty(unsigned int n) { while (n--) sink += n; }
static void tick(unsigned int n) { while (n--) sink += GetTickCount(); }
static void counter(unsigned int n) { LARGE_INTEGER at; while (n--) { QueryPerformanceCounter(&at); sink += (unsigned int)at.QuadPart; } }
static void lasterror(unsigned int n) { while (n--) { SetLastError(n); sink += GetLastError(); } }
static void critical(unsigned int n) { while (n--) { EnterCriticalSection(&section); LeaveCriticalSection(&section); } }
static void event(unsigned int n) { while (n--) { SetEvent(event_); sink += WaitForSingleObject(event_, 0); } }
static void allocation(unsigned int n) { while (n--) { void *p = HeapAlloc(heap, 0, 16 + n % 2000); *(char *)p = 1; HeapFree(heap, 0, p); } }
static void convert(unsigned int n) { unsigned short wide[64]; while (n--) sink += MultiByteToWideChar(932, 0, "sake speed \x93\xfa\x96{\x8c\xea", -1, wide, 64); }
static void peek(unsigned int n) { MSG message; while (n--) sink += PeekMessageA(&message, 0, 0, 0, 1); }
static void send(unsigned int n) { while (n--) sink += SendMessageA(window, 0x400, n, 0); }
static void file(unsigned int n) {
    DWORD done;
    while (n--) {
        HANDLE f = CreateFileA("winspeed.tmp", 0xc0000000u, 0, 0, 2, 0x80, 0);
        WriteFile(f, data, sizeof data, &done, 0);
        SetFilePointer(f, 0, 0, 0);
        ReadFile(f, data, sizeof data, &done, 0);
        sink += done;
        CloseHandle(f);
    }
}
static void blt(unsigned int n) { while (n--) BitBlt(to, n & 3, 0, 256, 256, from, 0, 0, 0x00cc0020u); GdiFlush(); }
static void stretch(unsigned int n) { while (n--) StretchBlt(to, 0, 0, 512, 512, from, 0, 0, 256, 256, 0x00cc0020u); GdiFlush(); }
static void fill(unsigned int n) { RECT r = {0, 0, 256, 256}; while (n--) FillRect(to, &r, brush); GdiFlush(); }
static void text(unsigned int n) { while (n--) TextOutA(to, n & 7, n & 63, "The quick brown fox", 19); GdiFlush(); }
static void compute(unsigned int n) {
    unsigned int table[256], i, k, c;
    for (i = 0; i < 256; i++) { c = i; for (k = 0; k < 8; k++) c = c & 1 ? 0xedb88320u ^ (c >> 1) : c >> 1; table[i] = c; }
    while (n--) { c = ~0u; for (i = 0; i < 16384; i++) c = table[(c ^ data[i]) & 255] ^ (c >> 8); sink += c; data[c & 16383]++; }
}

static const struct { const char *name; void (*run)(unsigned int); } kernels[] = {
    {"empty_loop", empty}, {"compute_16k", compute}, {"GetTickCount", tick}, {"QueryPerformanceCounter", counter},
    {"Set+GetLastError", lasterror}, {"Enter+LeaveCriticalSection", critical}, {"SetEvent+Wait", event},
    {"HeapAlloc+Free", allocation}, {"MultiByteToWideChar", convert}, {"PeekMessage_empty", peek},
    {"SendMessage", send}, {"file_64k_write_read", file}, {"BitBlt_256", blt}, {"StretchBlt_512", stretch},
    {"FillRect_256", fill}, {"TextOut_19", text},
};

static LONGLONG rate;
static LONGLONG now(void) { LARGE_INTEGER at; QueryPerformanceCounter(&at); return at.QuadPart; }
/* 64 ビットの割り算を CRT に頼らずに、浮動小数点で行う。 */
static double once(unsigned int kernel, unsigned int n) { LONGLONG start = now(); kernels[kernel].run(n); return (double)(now() - start) / (double)rate; }

static char line[256];
static unsigned int used;
static void put(const char *s) { while (*s) line[used++] = *s++; }
static void number(unsigned int v) { char d[12]; int n = 0; do d[n++] = (char)('0' + v % 10); while (v /= 10); while (n) line[used++] = d[--n]; }
static void report(double ns) { unsigned int whole; if (ns > 4e9) ns = 4e9; whole = (unsigned int)ns; number(whole); put("."); number((unsigned int)((ns - whole) * 10)); }

static UINT __stdcall proc(HANDLE w, UINT m, UINT wp, long lp) { return DefWindowProcA(w, m, wp, lp); }

void entry(void) {
    HANDLE out = GetStdHandle((DWORD)-11), screen;
    WNDCLASSA class_;
    LARGE_INTEGER frequency;
    DWORD done;
    unsigned int i, k;
    unsigned char *clear = (unsigned char *)&class_;
    for (i = 0; i < sizeof class_; i++) ((volatile unsigned char *)clear)[i] = 0;
    QueryPerformanceFrequency(&frequency);
    rate = frequency.QuadPart;
    InitializeCriticalSection(&section);
    event_ = CreateEventA(0, 0, 0, 0);
    heap = GetProcessHeap();
    class_.proc = proc;
    class_.name = "winspeed";
    RegisterClassA(&class_);
    window = CreateWindowExA(0, "winspeed", "winspeed", 0, 0, 0, 100, 100, 0, 0, 0, 0);
    screen = GetDC(0);
    from = CreateCompatibleDC(screen);
    to = CreateCompatibleDC(screen);
    SelectObject(from, CreateCompatibleBitmap(screen, 256, 256));
    SelectObject(to, CreateCompatibleBitmap(screen, 512, 512));
    brush = GetStockObject(2);
    for (k = 0; k < sizeof kernels / sizeof *kernels; k++) {
        unsigned int n = 1, a, b;
        double times[5], took;
        for (;;) {
            took = once(k, n);
            if (took >= 0.5 || n >= 0x20000000u) break;
            n = took < 0.05 ? n * 4 : (unsigned int)(n * (0.7 / took)) + 1;
        }
        for (a = 0; a < 5; a++) times[a] = once(k, n) * 1e9 / n;
        for (a = 0; a < 5; a++) for (b = a + 1; b < 5; b++) if (times[b] < times[a]) { double t = times[a]; times[a] = times[b]; times[b] = t; }
        used = 0;
        put(kernels[k].name); put(" "); report(times[2]); put(" "); report(times[0]); put(" "); report(times[4]); put(" n="); number(n); put("\r\n");
        WriteFile(out, line, used, &done, 0);
    }
    DeleteFileA("winspeed.tmp");
    ExitProcess(0);
}
