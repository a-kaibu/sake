/* 測定だけの道具: MPEG-1 の動画を (1) MCI で窓に映して画素を取り、(2) SampleGrabber で復号器の出力を取る。 */
#include "out.h"
#include "user.h"
#include "ddraw.h"
IMPORT DWORD WINAPI mciSendCommandA(DWORD id, UINT msg, DWORD flags, DWORD param);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT command);
IMPORT DWORD WINAPI GetPixel(HANDLE dc, int x, int y);
IMPORT DWORD WINAPI GetTickCount(void);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HRESULT WINAPI CoInitialize(LPVOID r);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **object);

typedef HRESULT(WINAPI *F1)(void *);
typedef HRESULT(WINAPI *F2)(void *, void *);
typedef HRESULT(WINAPI *F3)(void *, void *, void *);
typedef HRESULT(WINAPI *F4)(void *, void *, void *, void *);
#define VT(o, n) ((*(void ***)(o))[n])
static const GUID C_GRAPH = {0xe436ebb3, 0x524f, 0x11ce, {0x9f, 0x53, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID I_BUILD = {0x56a868a9, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID I_CONTROL = {0x56a868b1, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID I_EVENT = {0x56a868b6, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID I_MF = {0x56a86899, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID I_BASE = {0x56a86895, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID C_GRAB = {0xc1f400a0, 0x3f08, 0x11d3, {0x9f, 0x0b, 0, 0x60, 0x08, 0x03, 0x9e, 0x37}};
static const GUID C_NULL = {0xc1f400a4, 0x3f08, 0x11d3, {0x9f, 0x0b, 0, 0x60, 0x08, 0x03, 0x9e, 0x37}};
static const GUID I_GRAB = {0x6b652fff, 0x11fe, 0x4fce, {0x92, 0xad, 0x02, 0x66, 0xb5, 0xd7, 0xc7, 0x8f}};
static const GUID T_VIDEO = {0x73646976, 0, 0x10, {0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71}};
static const GUID T_AUDIO = {0x73647561, 0, 0x10, {0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71}};
static const GUID T_PCM = {0x00000001, 0, 0x10, {0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71}};
typedef struct { GUID major, sub; BOOL fixed, temporal; DWORD size; GUID format; void *unk; DWORD cb; BYTE *data; } MT;
typedef struct { DWORD callback, device; LPCSTR type, element, alias; } OPEN;
int _fltused = 1;
static HWND top, child;
static int notified;
static HANDLE bin;
static void dump(const void *p, DWORD n) { DWORD w; WriteFile(bin, p, n, &w, NULL); }
static DWORD fnv(const BYTE *p, DWORD n) { DWORD h = 0x811c9dc5u, i; for (i = 0; i < n; i++) h = (h ^ p[i]) * 0x01000193u; return h; }
static LRESULT CALLBACK proc(HWND h, UINT m, WPARAM w, LPARAM l) { if (m == 0x3B9) notified++; return DefWindowProcA(h, m, w, l); }
static void pump(DWORD span) { DWORD s = GetTickCount(); MSG m; do { while (PeekMessageA(&m, NULL, 0, 0, 1)) DispatchMessageA(&m); Sleep(1); } while (GetTickCount() - s < span); }
static BYTE *shot;
static void screen(const char *file, int w, int h, int mode) {
    OPEN o; DWORD win[4], area[5], from[3], p = 0, r, s, id; HWND v; HANDLE dc; int x, y; DWORD n = 0;
    o.callback = (DWORD)child; o.device = 0; o.type = "mpegvideo"; o.element = file; o.alias = NULL;
    r = mciSendCommandA(0, 0x803, 0x2200, (DWORD)&o); put(file); line(" mci open", r); if (r) return; id = o.device;
    win[0] = win[1] = (DWORD)child; win[2] = win[3] = 0; mciSendCommandA(id, 0x841, 0x150000, (DWORD)win);
    area[0] = area[1] = area[2] = 0; area[3] = w; area[4] = h; mciSendCommandA(id, 0x842, 0x50000, (DWORD)area);
    from[0] = (DWORD)child; from[1] = from[2] = 0; notified = 0; s = GetTickCount();
    line("play", mciSendCommandA(id, 0x806, 5, (DWORD)from));
    while (!notified && GetTickCount() - s < 8000) pump(50);
    line("notified", notified); pump(200);
    v = GetWindow(child, 5); dc = GetDC(v);
    for (y = 0; y < h; y++) for (x = 0; x < w; x++) { DWORD c = GetPixel(dc, x, y); shot[n++] = (BYTE)c; shot[n++] = (BYTE)(c >> 8); shot[n++] = (BYTE)(c >> 16); }
    ReleaseDC(v, dc); line("screen fnv", fnv(shot, n));
    if (mode == 0) { for (y = 4; y < h; y += 8) for (x = 4; x < w; x += 8) dump(shot + 3 * (y * w + x), 3); for (y = 22; y < 26; y++) dump(shot + 3 * y * w, 3 * w); }
    else { DWORD gray = 1; for (r = 0; r < n; r += 3) if (shot[r] != shot[r + 1] || shot[r] != shot[r + 2]) gray = 0; line("gray", gray);
        for (y = 0; y < 64; y++) { BYTE row[640]; for (x = 0; x < w; x++) row[x] = shot[3 * (y * w + x)]; dump(row, w); } }
    mciSendCommandA(id, 0x808, 2, (DWORD)&p); mciSendCommandA(id, 0x804, 0, (DWORD)&p); pump(100);
}
/* ISampleGrabberCB */
static int count; static DWORD total; static int want_mode, wide, high; static BYTE *keep; static DWORD kept;
static HRESULT WINAPI cb_qi(void *s, const void *i, void **o) { *o = s; return 0; }
static DWORD WINAPI cb_ref(void *s) { return 2; }
static HRESULT WINAPI cb_sample(void *s, double t, void *x) { return 0; }
static DWORD sizes[400], hashes[400]; static int times[400];
static HRESULT WINAPI cb_buffer(void *s, double t, BYTE *b, LONG n) {
    if (count < 400) { sizes[count] = n; hashes[count] = fnv(b, n); times[count] = (int)(t * 1000000.0); }
    if (want_mode == 2) { DWORD i; for (i = 0; i < (DWORD)n && kept < 400000; i++) keep[kept++] = b[i]; }
    else if (count == 5) { DWORD i; for (i = 0; i < (DWORD)n; i++) keep[i] = b[i]; kept = n; }
    count++; total += n; return 0; }
static void *cb_table[5] = {cb_qi, cb_ref, cb_ref, cb_sample, cb_buffer};
static void *cb = cb_table;
static void *pin(void *filter, int out_dir) { void *e = NULL, *p; DWORD d; ((F2)VT(filter, 10))(filter, &e); while (((F4)VT(e, 3))(e, (void *)1, &p, NULL) == 0) { ((F2)VT(p, 9))(p, &d); if ((int)d == out_dir) return p; } return NULL; }
static void grab(const char *file, int mode, int w, int h) {
    static WORD name[64]; void *g, *f, *n, *s, *src, *e, *ctl, *ev, *mf; MT mt; DWORD i, code = 0; HRESULT hr; BYTE info[600];
    for (i = 0; file[i]; i++) name[i] = file[i]; name[i] = 0;
    count = 0; total = 0; kept = 0; want_mode = mode; wide = w; high = h;
    put(file); put(mode == 2 ? " audio\r\n" : " video\r\n");
    line("graph", CoCreateInstance(&C_GRAPH, NULL, 1, &I_BUILD, &g));
    hr = CoCreateInstance(&C_GRAB, NULL, 1, &I_BASE, &f); line("grabber", hr); if (hr) return;
    CoCreateInstance(&C_NULL, NULL, 1, &I_BASE, &n);
    ((F3)VT(f, 0))(f, (void *)&I_GRAB, &s);
    for (i = 0; i < sizeof mt; i++) ((BYTE *)&mt)[i] = 0;
    mt.major = mode == 2 ? T_AUDIO : T_VIDEO; if (mode == 2) mt.sub = T_PCM;
    if (mode != 2) { static const GUID yuy2 = {0x32595559, 0, 0x10, {0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71}}, yv12 = {0x32315659, 0, 0x10, {0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71}}, rgb32 = {0xe436eb7e, 0x524f, 0x11ce, {0x9f, 0x53, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70}}, rgb24 = {0xe436eb7d, 0x524f, 0x11ce, {0x9f, 0x53, 0, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
        if (mode == 3) mt.sub = yuy2; if (mode == 4) mt.sub = yv12; if (mode == 5) mt.sub = rgb32; if (mode == 6) mt.sub = rgb24; }
    line("setmt", ((F2)VT(s, 4))(s, &mt));
    ((F3)VT(g, 3))(g, f, L"grab"); ((F3)VT(g, 3))(g, n, L"null");
    line("source", ((F4)VT(g, 14))(g, name, L"src", &src));
    hr = ((F3)VT(g, 11))(g, pin(src, 1), pin(f, 0)); line("connect", hr); if (hr < 0) return;
    line("null", ((F3)VT(g, 11))(g, pin(f, 1), pin(n, 0)));
    ((F2)VT(g, 5))(g, &e); { void *x; while (((F4)VT(e, 3))(e, (void *)1, &x, NULL) == 0) { ((F2)VT(x, 12))(x, info); put("  filter "); for (i = 0; ((WORD *)info)[i]; i++) { char c[2] = {(char)((WORD *)info)[i], 0}; put(c); } put("\r\n"); } }
    ((F2)VT(s, 5))(s, &mt); line("sub", mt.sub.data1); line("cb", mt.cb); for (i = 0; i < mt.cb && i < 120; i += 4) { put_hex(*(DWORD *)(mt.data + i)); put(" "); } put("\r\n");
    ((HRESULT(WINAPI *)(void *, void *, LONG))VT(s, 9))(s, &cb, 1); ((HRESULT(WINAPI *)(void *, BOOL))VT(s, 6))(s, 0);
    ((F3)VT(g, 0))(g, (void *)&I_CONTROL, &ctl); ((F3)VT(g, 0))(g, (void *)&I_EVENT, &ev); ((F3)VT(g, 0))(g, (void *)&I_MF, &mf); ((F2)VT(mf, 8))(mf, NULL);
    line("run", ((F1)VT(ctl, 7))(ctl)); line("done", ((HRESULT(WINAPI *)(void *, LONG, DWORD *))VT(ev, 9))(ev, 10000, &code)); line("code", code);
    line("count", count); line("total", total);
    for (i = 0; i < (DWORD)count && i < 60; i++) { put_hex(sizes[i]); put(","); put_hex(hashes[i]); put(","); put_hex(times[i]); put(i % 4 == 3 ? "\r\n" : " "); } put("\r\n");
    ((F1)VT(ctl, 9))(ctl);
    line("kept", kept);
    if (mode == 0) dump(keep, kept > 24000 ? 24000 : kept);
    if (mode == 2) { dump(keep, 1152 * 4 * 4); }
    ((F1)VT(ctl, 2))(ctl); ((F1)VT(ev, 2))(ev); ((F1)VT(mf, 2))(mf);
}
void entry(void) {
    WNDCLASSA wc = {0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    bin = CreateFileA("dump.bin", 0x40000000u, 0, NULL, 2, 0x80, NULL);
    shot = VirtualAlloc(NULL, 1 << 20, 0x3000, 4); keep = VirtualAlloc(NULL, 1 << 21, 0x3000, 4);
    wc.proc = proc; wc.instance = GetModuleHandleA(NULL); wc.class_name = "SakeMciDump"; RegisterClassA(&wc);
    CoInitialize(NULL);
    top = CreateWindowExA(0, "SakeMciDump", "mcidump", 0x82CA0000u, 60, 40, 336, 279, NULL, NULL, wc.instance, NULL);
    child = CreateWindowExA(0, "SakeMciDump", "m", 0x52000020u, 0, 0, 320, 240, top, NULL, wc.instance, NULL);
    ShowWindow(top, 5); pump(300);
    screen("colourv.mpg", 320, 240, 0);
    screen("idctv.mpg", 160, 112, 1);
    grab("idctv.mpg", 0, 160, 112);
    grab("mciclip.mpg", 1, 160, 120);
    grab("mciclip.mpg", 3, 160, 120);
    grab("mciclip.mpg", 4, 160, 120);
    grab("mciclip.mpg", 5, 160, 120);
    grab("mciclip.mpg", 6, 160, 120);
    grab("mciclip.mpg", 2, 0, 0);
    CloseHandle(bin); put("end\r\n"); ExitProcess(42);
}
