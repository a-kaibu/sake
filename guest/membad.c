/*
 * 悪いポインタを API に渡したときの実機の挙動 (docs/apis.toml の 読めない*・書けない* の測定)。
 *
 * 測る型:
 * - NULL (0) と小さい番地 (1) と解放済みの番地 (読めない・書けない)
 * - ページの縁: 有効なページの末尾に置いて、次のページは NOACCESS — 部分的に読める入力と
 *   部分的に書ける出力。API が縁をまたいで読み書きするか、弾くか、例外にするかを見る
 *
 * 各々の組は SEH の登録の中で呼び、例外 (0xC0000005 など) なら caught に番号を残して抜け出す。
 * 抜け出さなければ戻り値と最後のエラーを書く。
 */
#include "seh.h"

int _fltused = 0;

static long WINAPI probe_wndproc(void *wnd, DWORD msg, DWORD wp, long lp);
static DWORD xhwnd;
static void *xready;

IMPORT LPVOID WINAPI VirtualAlloc(LPVOID address, SIZE_T size, DWORD type, DWORD protect);
IMPORT BOOL WINAPI VirtualFree(LPVOID address, SIZE_T size, DWORD type);
IMPORT BOOL WINAPI VirtualProtect(LPVOID address, DWORD size, DWORD protect, DWORD *old);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT DWORD WINAPI timeGetDevCaps(void *caps, DWORD size);
IMPORT int WINAPI SHGetSpecialFolderPathA(void *wnd, char *out, int csidl, int create);
IMPORT DWORD WINAPI CopyAcceleratorTableA(void *accel, void *out, int count);
IMPORT HANDLE WINAPI LoadAcceleratorsA(void *inst, const char *name);
IMPORT DWORD WINAPI GetModuleFileNameA(void *mod, char *out, DWORD size);
IMPORT DWORD WINAPI GetFileVersionInfoSizeA(LPCSTR name, DWORD *handle);
IMPORT BOOL WINAPI GetFileVersionInfoA(LPCSTR name, DWORD handle, DWORD size, void *data);
IMPORT BOOL WINAPI VerQueryValueA(const void *block, LPCSTR sub, void *value, DWORD *len);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char * out);
IMPORT int WINAPI SetCurrentDirectoryA(LPCSTR dir);
IMPORT DWORD WINAPI GetFullPathNameA(LPCSTR name, DWORD size, char * out, char **part);
IMPORT int WINAPI CombineTransform(void *out, const void *a, const void *b);
IMPORT int WINAPI GetViewportExtEx(HANDLE dc, void *out);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateCompatibleBitmap(HANDLE dc, int w, int h);
IMPORT int WINAPI FillRgn(HANDLE dc, HANDLE rgn, HANDLE brush);
IMPORT HANDLE WINAPI CombineRgn(HANDLE dst, HANDLE s1, HANDLE s2, int mode);
IMPORT int WINAPI GetRgnBox(HANDLE rgn, void *out);
IMPORT int WINAPI OffsetRgn(HANDLE rgn, int x, int y);
IMPORT int WINAPI FillRect(HANDLE dc, const void *rect, HANDLE brush);
IMPORT DWORD WINAPI SetDIBColorTable(HANDLE dc, DWORD first, DWORD count, const void *colors);
IMPORT int WINAPI StretchDIBits(HANDLE dc, int x, int y, int w, int h, int sx, int sy, int sw, int sh, const void *bits, const void *info, DWORD usage, DWORD rop);
IMPORT int WINAPI SetDIBitsToDevice(HANDLE dc, int x, int y, int w, int h, int sx, int sy, DWORD start, DWORD lines, const void *bits, const void *info, DWORD usage);
IMPORT int WINAPI GdiGradientFill(HANDLE dc, void *verts, DWORD nverts, void *mesh, DWORD nmesh, DWORD mode);
IMPORT int WINAPI EnumFontFamiliesExA(HANDLE dc, void *logfont, void *proc, DWORD param, DWORD flags);
static int WINAPI enumfont_cb(void *a, void *b, DWORD c, DWORD param) { (void)a; (void)b; (void)c; (void)param; return 1; }
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE obj);
IMPORT int WINAPI AdjustWindowRect(void *rect, DWORD style, int menu);
IMPORT int WINAPI AdjustWindowRectEx(void *rect, DWORD style, int menu, DWORD exstyle);
IMPORT int WINAPI lstrlenA(LPCSTR text);
IMPORT int WINAPI CopyRect(void *dst, const void *src);
IMPORT int WINAPI InflateRect(void *rect, int dx, int dy);
IMPORT int WINAPI SetRect(void *rect, int l, int t, int r, int b);
IMPORT int WINAPI IsRectEmpty(const void *rect);
IMPORT int WINAPI EqualRect(const void *a, const void *b);
IMPORT int WINAPI FillRect(HANDLE dc, const void *rect, HANDLE brush);
IMPORT int WINAPI FrameRect(HANDLE dc, const void *rect, HANDLE brush);
IMPORT int WINAPI GetClientRect(HANDLE wnd, void *rect);
IMPORT HANDLE WINAPI GetStockObject(int which);
IMPORT DWORD WINAPI GetObjectType(HANDLE h);
IMPORT int WINAPI GetTextExtentPoint32A(HANDLE dc, LPCSTR text, int len, void *out);
IMPORT int WINAPI GetTextMetricsA(HANDLE dc, void *out);
IMPORT int WINAPI TextOutA(HANDLE dc, int x, int y, LPCSTR text, int len);
IMPORT int WINAPI GetObjectA(HANDLE obj, int size, void *out);
IMPORT int WINAPI DeleteObject(HANDLE obj);
IMPORT HANDLE WINAPI CreateSolidBrush(DWORD color);
IMPORT HANDLE WINAPI CreateHatchBrush(int style, DWORD color);
IMPORT HANDLE WINAPI CreateBitmap(int w, int h, unsigned int planes, unsigned int bpp, const void *bits);
IMPORT DWORD WINAPI SetBkColor(HANDLE dc, DWORD color);
IMPORT HANDLE WINAPI CreateRectRgn(int l, int t, int r, int b);
IMPORT DWORD WINAPI GetPixel(HANDLE dc, int x, int y);
IMPORT HANDLE WINAPI MoveToEx(HANDLE dc, int x, int y, void *out);
IMPORT int WINAPI Rectangle(HANDLE dc, int l, int t, int r, int b);
IMPORT DWORD WINAPI GetPaletteEntries(HANDLE pal, DWORD first, DWORD count, void *out);
IMPORT HANDLE WINAPI CreatePalette(const void *plpal);
IMPORT int WINAPI GetCharWidth32A(HANDLE dc, DWORD first, DWORD last, void *out);
IMPORT DWORD WINAPI CharLowerA(char * text);
IMPORT int WINAPI GetKeyboardState(void *out);
IMPORT int WINAPI Polygon(HANDLE dc, const void *points, int count);
IMPORT int WINAPI Polyline(HANDLE dc, const void *points, int count);
IMPORT int WINAPI FillRgn(HANDLE dc, HANDLE rgn, HANDLE brush);
IMPORT HANDLE WINAPI CreateRectRgn(int l, int t, int r, int b);
IMPORT DWORD WINAPI GetPixel(HANDLE dc, int x, int y);
IMPORT HANDLE WINAPI MoveToEx(HANDLE dc, int x, int y, void *out);
IMPORT int WINAPI Rectangle(HANDLE dc, int l, int t, int r, int b);
IMPORT int WINAPI GetClipBox(HANDLE dc, void *rect);
IMPORT DWORD WINAPI GetBkColor(HANDLE dc);
IMPORT int WINAPI Rectangle(HANDLE dc, int l, int t, int r, int b);
IMPORT int WINAPI FrameRect(HANDLE dc, const void *rect, HANDLE brush);
IMPORT int WINAPI InvertRect(HANDLE dc, const void *rect);
IMPORT HANDLE WINAPI CreateRectRgnIndirect(const void *rect);
IMPORT int WINAPI GetRgnBox(HANDLE rgn, void *rect);
IMPORT int WINAPI RectVisible(HANDLE dc, const void *rect);
IMPORT int WINAPI ExcludeClipRect(HANDLE dc, int l, int t, int r, int b);
IMPORT int WINAPI PtVisible(HANDLE dc, int x, int y);
IMPORT int WINAPI OffsetClipRgn(HANDLE dc, int x, int y);
IMPORT HANDLE WINAPI ExtCreateRegion(const void *xform, DWORD count, const void *data);
IMPORT int WINAPI RectInRegion(HANDLE rgn, const void *rect);
IMPORT int WINAPI MultiByteToWideChar(DWORD cp, DWORD flags, LPCSTR in, int inlen, void *out, int outlen);
IMPORT int WINAPI WideCharToMultiByte(DWORD cp, DWORD flags, const void *in, int inlen, void *out, int outlen, void *defc, void *used);
IMPORT char * WINAPI CharNextA(LPCSTR text);
IMPORT DWORD WINAPI CharLowerBuffA(char *text, DWORD len);
IMPORT int WINAPI GetCPInfo(DWORD cp, void *out);
IMPORT int WINAPI GetMapMode(HANDLE dc);
IMPORT int WINAPI GetGraphicsMode(HANDLE dc);
IMPORT int WINAPI GetTextColor(HANDLE dc);
IMPORT int WINAPI SetTextColor(HANDLE dc, DWORD color);
IMPORT int WINAPI GetBkMode(HANDLE dc);
IMPORT int WINAPI GetTextAlign(HANDLE dc);
IMPORT int WINAPI GetStretchBltMode(HANDLE dc);
IMPORT int WINAPI GetPolyFillMode(HANDLE dc);
IMPORT int WINAPI SetTextAlign(HANDLE dc, unsigned int mode);
IMPORT int WINAPI GetROP2(HANDLE dc);
IMPORT int WINAPI LineTo(HANDLE dc, int x, int y);
IMPORT int WINAPI GetCurrentPositionEx(HANDLE dc, void *out);
IMPORT int WINAPI GetClipRgn(HANDLE dc, HANDLE rgn);
IMPORT int WINAPI SelectClipRgn(HANDLE dc, HANDLE rgn);
IMPORT int WINAPI GetViewportOrgEx(HANDLE dc, void *out);
IMPORT int WINAPI GetWindowOrgEx(HANDLE dc, void *out);
IMPORT int WINAPI DPtoLP(HANDLE dc, void *points, int count);
IMPORT int WINAPI LPtoDP(HANDLE dc, void *points, int count);
IMPORT int WINAPI SetMapMode(HANDLE dc, int mode);
IMPORT int WINAPI OffsetViewportOrgEx(HANDLE dc, int x, int y, void *out);
IMPORT int WINAPI GetBrushOrgEx(HANDLE dc, void *out);
IMPORT int WINAPI PatBlt(HANDLE dc, int x, int y, int w, int h, DWORD rop);
IMPORT HANDLE WINAPI CreatePen(int style, int width, DWORD color);
IMPORT int WINAPI BitBlt(HANDLE dc, int x, int y, int w, int h, HANDLE src, int sx, int sy, DWORD rop);
IMPORT int WINAPI GetPixelFormat(HANDLE dc);
IMPORT int WINAPI Arc(HANDLE dc, int l, int t, int r, int b, int x1, int y1, int x2, int y2);
IMPORT int WINAPI Chord(HANDLE dc, int l, int t, int r, int b, int x1, int y1, int x2, int y2);
IMPORT int WINAPI GetTextFaceA(HANDLE dc, int size, char *out);
IMPORT int WINAPI Ellipse(HANDLE dc, int l, int t, int r, int b);
IMPORT int WINAPI StretchBlt(HANDLE dc, int x, int y, int w, int h, HANDLE src, int sx, int sy, int sw, int sh, DWORD rop);
IMPORT int WINAPI Polyline(HANDLE dc, const void *points, int count);
IMPORT HANDLE WINAPI SaveDC(HANDLE dc);
IMPORT int WINAPI RestoreDC(HANDLE dc, int level);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT int WINAPI DeleteDC(HANDLE dc);
IMPORT int WINAPI GetViewportOrgEx(HANDLE dc, void *out);
IMPORT int WINAPI SetViewportOrgEx(HANDLE dc, int x, int y, void *out);
IMPORT int WINAPI ScaleViewportExtEx(HANDLE dc, int xn, int xd, int yn, int yd, void *out);
IMPORT int WINAPI OffsetViewportOrgEx(HANDLE dc, int x, int y, void *out);
IMPORT int WINAPI GetWorldTransform(HANDLE dc, void *out);
IMPORT int WINAPI SetWorldTransform(HANDLE dc, const void *xform);
IMPORT int WINAPI IntersectClipRect(HANDLE dc, int l, int t, int r, int b);
IMPORT int WINAPI GetArcDirection(HANDLE dc);
IMPORT int WINAPI SetArcDirection(HANDLE dc, int dir);
IMPORT int WINAPI SetPixel(HANDLE dc, int x, int y, DWORD color);
IMPORT int WINAPI RealizePalette(HANDLE dc);
IMPORT HANDLE WINAPI SelectPalette(HANDLE dc, HANDLE pal, int force);
IMPORT int WINAPI InvertRect(HANDLE dc, const void *rect);
IMPORT int WINAPI RoundRect(HANDLE dc, int l, int t, int r, int b, int w, int h);
IMPORT int WINAPI MaskBlt(HANDLE dc, int x, int y, int w, int h, HANDLE src, int sx, int sy, HANDLE mask, int mx, int my, DWORD rop);
IMPORT int WINAPI PlgBlt(HANDLE dc, const void *points, HANDLE src, int sx, int sy, int sw, int sh, HANDLE mask, int mx, int my);
IMPORT int WINAPI PolyPolygon(HANDLE dc, const void *points, const void *counts, int count);
IMPORT int WINAPI PolyBezier(HANDLE dc, const void *points, DWORD count);
IMPORT int WINAPI SetTextCharacterExtra(HANDLE dc, int extra);
IMPORT int WINAPI GetTextCharacterExtra(HANDLE dc);
IMPORT HANDLE WINAPI GetCurrentObject(HANDLE dc, DWORD type);
IMPORT HANDLE WINAPI CreateMutexA(void *sec, int owner, LPCSTR name);
IMPORT short WINAPI GetKeyState(int vk);
IMPORT void WINAPI keybd_event(unsigned char vk, unsigned char scan, DWORD flags, DWORD extra);
IMPORT short WINAPI GetAsyncKeyState(int vk);
IMPORT HANDLE WINAPI OpenMutexA(DWORD access, int inherit, LPCSTR name);
IMPORT LONG WINAPI RegOpenKeyExA(DWORD key, LPCSTR sub, DWORD opts, DWORD access, void *out);
IMPORT LONG WINAPI RegQueryValueExA(DWORD key, LPCSTR name, void *res, void *type, void *data, void *size);
IMPORT LONG WINAPI RegCloseKey(DWORD key);
IMPORT LONG WINAPI RegSetValueExA(DWORD key, LPCSTR name, DWORD res, DWORD type, const void *data, DWORD len);
IMPORT LONG WINAPI RegEnumKeyExA(DWORD key, DWORD index, void *out, void *size, void *res, void *cls, void *clssz, void *time);
IMPORT LONG WINAPI RegCreateKeyExA(DWORD key, LPCSTR sub, DWORD res, void *cls, DWORD opts, DWORD access, void *sec, void *out, void *disp);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *data, DWORD len, void *res, DWORD *count);
IMPORT HANDLE WINAPI GlobalAlloc(DWORD flags, DWORD size);
IMPORT void *WINAPI GlobalLock(HANDLE h);
IMPORT int WINAPI GlobalUnlock(HANDLE h);
IMPORT DWORD WINAPI GlobalSize(HANDLE h);
IMPORT HANDLE WINAPI GlobalFree(HANDLE h);
IMPORT int WINAPI ShowWindow(void *wnd, int how);
IMPORT int WINAPI SetWindowPos(void *wnd, void *after, int x, int y, int cx, int cy, DWORD flags);
IMPORT int WINAPI InvalidateRect(void *wnd, const void *rect, int erase);
IMPORT int WINAPI UpdateWindow(void *wnd);
IMPORT int WINAPI SetMenu(void *wnd, void *menu);
IMPORT int WINAPI DrawMenuBar(void *wnd);
IMPORT int WINAPI ReleaseMutex(HANDLE h);
IMPORT int WINAPI IsWindowVisible(void *wnd);
IMPORT DWORD WINAPI GetWindowTextLengthA(void *wnd);
IMPORT void *WINAPI GetDC(void *wnd);
IMPORT int WINAPI GetTextFaceA(HANDLE dc, int len, char *out);
IMPORT DWORD WINAPI GlobalGetAtomNameA(unsigned short atom, char *out, int len);
IMPORT unsigned short WINAPI GlobalAddAtomA(LPCSTR name);
IMPORT void *WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI FindResourceA(void *module, LPCSTR name, LPCSTR type);
IMPORT int WINAPI GetClassInfoA(void *inst, LPCSTR name, void *wndclass);
IMPORT int WINAPI LoadStringA(void *inst, unsigned int id, char *buffer, int size);
IMPORT void WINAPI EnterCriticalSection(void *cs);
IMPORT void WINAPI DeleteCriticalSection(void *cs);
IMPORT void WINAPI LeaveCriticalSection(void *cs);
IMPORT void *WINAPI GetProcessHeap(void);
IMPORT void *WINAPI HeapAlloc(void *heap, DWORD flags, DWORD size);
IMPORT int WINAPI HeapFree(void *heap, DWORD flags, void *mem);
IMPORT void *WINAPI HeapCreate(DWORD flags, DWORD initial, DWORD max);
IMPORT void *WINAPI CreateWindowExA(DWORD exstyle, LPCSTR cls, LPCSTR title, DWORD style, int x, int y, int w, int h, void *parent, void *menu, void *inst, void *param);
IMPORT void *WINAPI LoadCursorA(void *inst, LPCSTR name);
IMPORT unsigned int WINAPI mixerGetDevCapsA(unsigned int id, void *caps, unsigned int size);
IMPORT unsigned int WINAPI mixerOpen(void **hmx, unsigned int id, unsigned int cb, unsigned int inst, unsigned int flags);
IMPORT unsigned int WINAPI mixerGetLineInfoA(void *hmx, void *info, unsigned int flags);
IMPORT int WINAPI GetMenuState(void *menu, unsigned int id, unsigned int flags);
IMPORT DWORD WINAPI CharLowerA(char *text);
IMPORT int WINAPI GetStringTypeW(DWORD kind, const void *text, int len, void *types);
IMPORT int WINAPI LCMapStringW(DWORD locale, DWORD flags, const void *text, int len, void *dest, int room);
IMPORT long WINAPI CreateStreamOnHGlobal(void *global, int freeonrelease, void **out);
IMPORT long WINAPI OleLoadPicture(void *stream, long size, int runmode, void *iid, void **out);
IMPORT int WINAPI AppendMenuA(HANDLE menu, unsigned flags, unsigned id, LPCSTR name);
IMPORT int WINAPI InsertMenuA(HANDLE menu, unsigned pos, unsigned flags, unsigned id, LPCSTR name);
IMPORT HANDLE WINAPI CreateMenu(void);
IMPORT int WINAPI PolylineTo(HANDLE dc, void *points, DWORD count);
IMPORT int WINAPI GetProcessAffinityMask(DWORD proc, void *out1, void *out2);
IMPORT LONG WINAPI GetBitmapBits(HANDLE bmp, LONG len, void *out);
IMPORT int WINAPI GetTextExtentExPointA(HANDLE dc, LPCSTR text, int len, int maxwidth, void *fit, void *partial, void *size);
IMPORT int WINAPI CompareStringA(DWORD locale, DWORD flags, LPCSTR a, int alen, LPCSTR b, int blen);
IMPORT int WINAPI lstrcpynA(char *out, LPCSTR in, int len);
IMPORT int WINAPI GetKeyboardLayoutNameA(char *out);
IMPORT int WINAPI GetLocaleInfoA(DWORD locale, DWORD type, char *out, int len);
IMPORT int WINAPI GetVersionExA(void *out);
IMPORT HANDLE WINAPI CreateEventA(void *sec, int manual, int initial, LPCSTR name);
IMPORT HANDLE WINAPI CreateThread(void *sec, DWORD stack, DWORD(WINAPI *start)(void *), void *param, DWORD flags, DWORD *id);
IMPORT int WINAPI SetEvent(HANDLE event);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD ms);
IMPORT int WINAPI GetMessageA(void *msg, void *wnd, DWORD lo, DWORD hi);
IMPORT int WINAPI DispatchMessageA(const void *msg);
IMPORT int WINAPI SetWindowTextA(void *wnd, LPCSTR text);
IMPORT int WINAPI GetWindowTextA(void *wnd, char *out, int size);
IMPORT void *WINAPI SetCapture(void *wnd);
IMPORT DWORD WINAPI SetTimer(void *wnd, DWORD id, DWORD ms, void *fn);
IMPORT long WINAPI SendMessageA(void *wnd, DWORD msg, DWORD wp, long lp);
IMPORT int WINAPI ReleaseCapture(void);
IMPORT DWORD WINAPI CoCreateGuid(void *out);
IMPORT DWORD WINAPI GetRegionData(HANDLE rgn, DWORD count, void *out);
IMPORT HANDLE WINAPI FindFirstFileA(LPCSTR pattern, void *out);
IMPORT int WINAPI CreateDirectoryA(LPCSTR path, void *sec);
IMPORT int WINAPI RemoveDirectoryA(LPCSTR path);
IMPORT int WINAPI DeleteFileA(LPCSTR path);
IMPORT HANDLE WINAPI CreateFileA(LPCSTR path, DWORD access, DWORD share, void *sec, DWORD create, DWORD attr, void *tmpl);
IMPORT int WINAPI CloseHandle(HANDLE h);

IMPORT int WINAPI FindClose(HANDLE h);
IMPORT int WINAPI SystemParametersInfoA(DWORD action, DWORD param, void *out, DWORD winini);

IMPORT HANDLE WINAPI CreateDIBSection(HANDLE dc, const void *info, DWORD usage, void **bits, HANDLE section, DWORD offset);
IMPORT int WINAPI SetDIBits(HANDLE dc, HANDLE bmp, DWORD start, DWORD lines, const void *bits, const void *info, DWORD usage);
IMPORT HANDLE WINAPI CreateDIBPatternBrushPt(const void *packed, DWORD usage);
IMPORT int WINAPI GetDIBits(HANDLE dc, HANDLE bmp, DWORD start, DWORD lines, void *bits, void *info, DWORD usage);
IMPORT DWORD WINAPI GetDIBColorTable(HANDLE dc, DWORD first, DWORD count, void *out);
IMPORT int WINAPI Polyline(HANDLE dc, const void *points, int count);
IMPORT int WINAPI PolyBezierTo(HANDLE dc, const void *points, int count);
IMPORT int WINAPI GdiAlphaBlend(HANDLE dc, int x, int y, int w, int h, HANDLE src, int sx, int sy, int sw, int sh, DWORD blend);
IMPORT int WINAPI GdiTransparentBlt(HANDLE dc, int x, int y, int w, int h, HANDLE src, int sx, int sy, int sw, int sh, DWORD key);
IMPORT int WINAPI GetCharWidth32A(HANDLE dc, DWORD first, DWORD last, void *out);
IMPORT int WINAPI GetCharABCWidthsA(HANDLE dc, DWORD first, DWORD last, void *out);
IMPORT int WINAPI GetTextMetricsA(HANDLE dc, void *out);
IMPORT int WINAPI GetTextExtentPoint32A(HANDLE dc, LPCSTR s, int len, void *out);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE obj);
IMPORT int WINAPI SetBrushOrgEx(HANDLE dc, int x, int y, void *out);
IMPORT int WINAPI SetGraphicsMode(HANDLE dc, int mode);
IMPORT int WINAPI GetDeviceGammaRamp(HANDLE dc, void *out);

IMPORT int WINAPI OemToCharA(LPCSTR in, char *out);
IMPORT int WINAPI OemToCharBuffA(LPCSTR in, char *out, DWORD len);

static char *pages;
static char *pages2;
static char *guarded_page_end;
static char *guarded_page_end2;
static void *bmp;
static void *dibsec;
static void *colordc;
static void *colordc2;
static void *screendc;
static void *screenbmp;
static void *freshdc;
static void *hpal;
static void *dc;
static void *brush;
static void *rgn;
static void *brush2;
static void *rgn2;
static DWORD regkey;
static DWORD hmself;
static DWORD hkernel32;
static DWORD mainhwnd;
static void *gmove;
static void *gptr;
static void *dd7;
static void *hmixer;
static void *d3d7;
static void *surf;
static DWORD ddvt[31];
static DWORD dsvt[12];
static void *ds8;
static DWORD surfvt[40];


IMPORT int WINAPI ExtTextOutA(HANDLE dc, int x, int y, DWORD options, const void *rect, LPCSTR text, DWORD len, const void *dx);
IMPORT int WINAPI DrawTextA(HANDLE dc, LPCSTR text, int len, void *rect, DWORD format);
IMPORT int WINAPI GetWindowRect(HANDLE wnd, void *rect);
IMPORT int WINAPI GetDeviceGammaRamp(HANDLE dc, void *ramp);
IMPORT DWORD WINAPI CreateFontA(int h, int w, int esc, int ori, int weight, DWORD it, DWORD ul, DWORD so, DWORD cs, DWORD op, DWORD cp, DWORD q, DWORD pf, LPCSTR face);
IMPORT DWORD WINAPI LoadKeyboardLayoutA(LPCSTR name, DWORD flags);
IMPORT int WINAPI GetKeyboardState(void *out);
IMPORT int WINAPI ToAsciiEx(DWORD vk, DWORD scan, const void *state, void *buf, DWORD flags, DWORD hkl);
IMPORT DWORD WINAPI MapVirtualKeyExA(DWORD code, DWORD kind, DWORD hkl);
IMPORT int WINAPI TranslateMessage(const void *msg);
IMPORT HANDLE WINAPI GetForegroundWindow(void);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT long WINAPI DirectDrawCreateEx(void *guid, void **out, const void *iid, void *outer);
IMPORT long WINAPI DirectSoundCreate(const void *guid, void **out, void *outer);
IMPORT DWORD WINAPI GetRegionData(void *rgn, DWORD size, void *data);
IMPORT void *WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI CreateMutexA(void *sec, int own, LPCSTR name);
IMPORT DWORD WINAPI RegisterWindowMessageA(LPCSTR name);
IMPORT DWORD WINAPI RegisterClassA(const void *wc);
IMPORT long WINAPI DefWindowProcA(void *wnd, DWORD msg, DWORD wp, long lp);

#define MEM_COMMIT 0x1000u
#define MEM_RESERVE 0x2000u
#define MEM_RELEASE 0x8000u
#define PAGE_READWRITE 0x04u
#define PAGE_NOACCESS 0x01u

DWORD __cdecl unwind_to(Registration *target, ExceptionRecord *record, DWORD value);
__asm__(".text\n"
        ".globl _unwind_to\n"
        "_unwind_to:\n\t"
        "pushl %ebp\n\t"
        "pushl %ebx\n\t"
        "pushl %esi\n\t"
        "pushl %edi\n\t"
        "pushl 28(%esp)\n\t"
        "pushl 28(%esp)\n\t"
        "pushl $0\n\t"
        "pushl 32(%esp)\n\t"
        "call *\"__imp__RtlUnwind@16\"\n\t"
        "popl %edi\n\t"
        "popl %esi\n\t"
        "popl %ebx\n\t"
        "popl %ebp\n\t"
        "ret\n");

/* 捕まえた例外の番号 (0 なら例外は無かった)。 */
/* 自分の exe の道筋 (版の情報の測定用) */
static void own_path(char *out) {
    DWORD n = GetModuleFileNameA(NULL, out, 260);
    out[n] = 0;
}

static DWORD caught_code;
static DWORD caught_where;
static DWORD caught_mem;
static DWORD call_args[4];
static DWORD call_kind;
static DWORD call_result;

static int __cdecl on_bad(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    caught_code = record->code;
    caught_where = (DWORD)record->address;
    if (record->params >= 2) {
        caught_mem = (DWORD)record->info[1];
    }
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void body(void) {
    switch (call_kind) {
    case 1: call_result = GetFileAttributesA((LPCSTR)call_args[0]); break;
    case 2: call_result = GetCurrentDirectoryA(260, (char *)call_args[0]); break;
    case 3: call_result = lstrlenA((LPCSTR)call_args[0]); break;
    case 4: call_result = (DWORD)CombineTransform((void *)call_args[0], (const void *)call_args[1], (const void *)call_args[2]); break;
    case 5: call_result = (DWORD)GetViewportExtEx((HANDLE)call_args[0], (void *)call_args[1]); break;
    case 6: call_result = (DWORD)AdjustWindowRect((void *)call_args[0], call_args[1], 0); break;
    case 7: call_result = (DWORD)GetFullPathNameA((LPCSTR)call_args[0], call_args[1], (char *)call_args[2], NULL); break;
    case 8: call_result = (DWORD)CopyRect((void *)call_args[0], (const void *)call_args[1]); break;
    case 9: call_result = (DWORD)InflateRect((void *)call_args[0], 1, 1); break;
    case 10: call_result = (DWORD)SetRect((void *)call_args[0], 1, 1, 2, 2); break;
    case 11: call_result = (DWORD)IsRectEmpty((const void *)call_args[0]); break;
    case 12: call_result = (DWORD)EqualRect((const void *)call_args[0], (const void *)call_args[1]); break;
    case 13: call_result = (DWORD)FillRect((HANDLE)call_args[0], (const void *)call_args[1], (HANDLE)call_args[2]); break;
    case 14: call_result = (DWORD)GetClientRect((HANDLE)call_args[0], (void *)call_args[1]); break;
    case 15: call_result = (DWORD)GetTextExtentPoint32A((HANDLE)call_args[0], (LPCSTR)call_args[1], 2, (void *)call_args[2]); break;
    case 419: call_result = (DWORD)GetTextExtentPoint32A((HANDLE)call_args[0], (LPCSTR)call_args[1], (int)call_args[2], (void *)(pages + 0x20)); break;
    case 16: call_result = (DWORD)GetTextMetricsA((HANDLE)call_args[0], (void *)call_args[1]); break;
    case 17: call_result = (DWORD)TextOutA((HANDLE)call_args[0], 0, 0, (LPCSTR)call_args[1], 2); break;
    case 18: call_result = (DWORD)GetObjectA((HANDLE)call_args[0], 24, (void *)call_args[1]); break;
    case 19: call_result = (DWORD)GetPaletteEntries((HANDLE)call_args[0], 0, 1, (void *)call_args[1]); break;
    case 20: call_result = (DWORD)GetCharWidth32A((HANDLE)call_args[0], 0x41, 0x41, (void *)call_args[1]); break;
    case 21: call_result = (DWORD)CharLowerA((char *)call_args[0]); break;
    case 22: call_result = (DWORD)GetKeyboardState((void *)call_args[0]); break;
    case 23: call_result = (DWORD)Polygon((HANDLE)call_args[0], (const void *)call_args[1], 3); break;
    case 24: call_result = (DWORD)FillRgn((HANDLE)call_args[0], (HANDLE)call_args[1], (HANDLE)call_args[2]); break;
    case 25: call_result = (DWORD)GetClipBox((HANDLE)call_args[0], (void *)call_args[1]); break;
    case 26: call_result = (DWORD)ExtTextOutA((HANDLE)call_args[0], 0, 0, 0, NULL, (LPCSTR)call_args[1], 2, NULL); break;
    case 27: call_result = (DWORD)DrawTextA((HANDLE)call_args[0], (LPCSTR)call_args[1], 2, (void *)call_args[2], 0); break;
    case 28: call_result = (DWORD)GetWindowRect((HANDLE)call_args[0], (void *)call_args[1]); break;
    case 29: call_result = (DWORD)FrameRect((HANDLE)call_args[0], (const void *)call_args[1], (HANDLE)call_args[2]); break;
    case 30: call_result = (DWORD)InvertRect((HANDLE)call_args[0], (const void *)call_args[1]); break;
    case 31: call_result = (DWORD)CreateRectRgnIndirect((const void *)call_args[0]); break;
    case 32: call_result = (DWORD)GetRgnBox((HANDLE)call_args[0], (void *)call_args[1]); break;
    case 33: call_result = (DWORD)RectVisible((HANDLE)call_args[0], (const void *)call_args[1]); break;
    case 34: call_result = (DWORD)ExtCreateRegion(NULL, 0, (const void *)call_args[0]); break;
    case 35: call_result = (DWORD)RectInRegion((HANDLE)call_args[0], (const void *)call_args[1]); break;
    case 36: call_result = (DWORD)CharNextA((LPCSTR)call_args[0]); break;
    case 37: call_result = (DWORD)CharLowerBuffA((char *)call_args[0], 2); break;
    case 38: call_result = (DWORD)GetCPInfo(0, (void *)call_args[0]); break;
    case 39: call_result = (DWORD)CreateMutexA(NULL, 0, (LPCSTR)call_args[0]); break;
    case 40: call_result = (DWORD)RegOpenKeyExA(0x80000001u, (LPCSTR)call_args[0], 0, 0x20019, (void *)(pages + 0x900)); break;
    case 41: call_result = (DWORD)GetTextFaceA((HANDLE)call_args[0], 32, (char *)call_args[1]); break;
    case 42: call_result = (DWORD)GlobalGetAtomNameA((unsigned short)call_args[0], (char *)call_args[1], 32); break;
    case 43: call_result = (DWORD)GetProcessAffinityMask((DWORD)-1, (void *)call_args[0], (void *)call_args[1]); break;
    case 44: call_result = (LONG)GetBitmapBits((HANDLE)call_args[0], 16, (void *)call_args[1]); break;
    case 45: call_result = (DWORD)GetTextExtentExPointA((HANDLE)call_args[0], (LPCSTR)call_args[1], 2, 100, (void *)call_args[2], NULL, (void *)(pages + 0x20)); break;
    case 73: {
        /* DC のはずの所に別のハンドル — GetObjectA の大きさ照会で型を見る */
        call_result = (DWORD)GetObjectA((HANDLE)call_args[0], 0, NULL);
        break;
    }
    case 74: {
        /* TextOutA — DC の検証 */
        call_result = (DWORD)TextOutA((HANDLE)call_args[0], 0, 0, "a", 1);
        break;
    }
    case 75: {
        /* SelectObject — DC とオブジェクトの組み合わせ */
        call_result = (DWORD)SelectObject((HANDLE)call_args[0], (HANDLE)call_args[1]);
        break;
    }
    case 76: {
        /* DeleteObject — 型を問わないはず */
        call_result = (DWORD)DeleteObject((HANDLE)call_args[0]);
        break;
    }
    case 77: call_result = GetPixel((HANDLE)call_args[0], 0, 0); break;
    case 78: call_result = (DWORD)MoveToEx((HANDLE)call_args[0], 0, 0, NULL); break;
    case 79: call_result = (DWORD)Rectangle((HANDLE)call_args[0], 0, 0, 4, 4); break;
    case 80: call_result = (DWORD)CreateRectRgnIndirect((const void *)(pages + 0x40)) && 0 ? 0 : (DWORD)SelectObject((HANDLE)call_args[0], (HANDLE)call_args[1]); break;
    case 81: call_result = (DWORD)DeleteObject((HANDLE)call_args[0]); break;
    case 82: {
        /* add_ref — vtable[1] */
        DWORD(WINAPI *fn)(void *) = (DWORD(WINAPI *)(void *))ddvt[1];
        call_result = fn((void *)call_args[0]);
        break;
    }
    case 83: {
        /* query_interface — vtable[0] */
        DWORD(WINAPI *fn)(void *, const void *, void **) = (DWORD(WINAPI *)(void *, const void *, void **))ddvt[0];
        call_result = (DWORD)fn((void *)call_args[0], (const void *)(pages + 0xc00), (void **)(pages + 0xc10));
        break;
    }
    case 177: {
        /* query_interface — this は dd7・iid=args1・出力は有効 */
        DWORD(WINAPI *fn)(void *, const void *, void *) = (DWORD(WINAPI *)(void *, const void *, void *))ddvt[0];
        call_result = (DWORD)fn(dd7, (const void *)call_args[1], (void *)(pages + 0xc30));
        break;
    }
    case 178: {
        /* create_palette — vtable[5] (IDirectDraw7) — flags=4 (8bpp 256 色)・色入力=args1 */
        DWORD(WINAPI *fn)(void *, DWORD, const void *, void *, void *) = (DWORD(WINAPI *)(void *, DWORD, const void *, void *, void *))ddvt[5];
        call_result = (DWORD)fn(dd7, 4, (const void *)call_args[1], (void *)(pages + 0xc30), NULL);
        break;
    }
    case 214: {
        /* create_palette — outer=args0 (集約の検証) */
        DWORD(WINAPI *fn)(void *, DWORD, const void *, void *, void *) = (DWORD(WINAPI *)(void *, DWORD, const void *, void *, void *))ddvt[5];
        call_result = (DWORD)fn(dd7, 4, NULL, (void *)(pages + 0xc30), (void *)call_args[0]);
        break;
    }
    case 215: {
        /* create_surface — vtable[6] — outer=args0 */
        DWORD(WINAPI *fn)(void *, const void *, void *, void *) = (DWORD(WINAPI *)(void *, const void *, void *, void *))ddvt[6];
        static unsigned char desc[0x6c];
        desc[0] = 0x6c;
        desc[4] = 7;
        *(DWORD *)(desc + 8) = 64;
        *(DWORD *)(desc + 12) = 64;
        call_result = (DWORD)fn(dd7, desc, (void *)(pages + 0xc30), (void *)call_args[0]);
        break;
    }
    case 199: call_result = (DWORD)CloseHandle((HANDLE)call_args[0]); break;
    case 200: call_result = (DWORD)ReleaseMutex((HANDLE)call_args[0]); break;
    case 218: {
        /* RegisterWindowMessageA with name at args0 */
        call_result = RegisterWindowMessageA((LPCSTR)call_args[0]);
        break;
    }
    case 219: {
        /* RegisterClassA — 最小のクラス構造体・名前は args0 */
        unsigned char wc[40];
        int wi;
        for (wi = 0; wi < 40; wi = wi + 1) wc[wi] = 0;
        *(DWORD *)(wc + 4) = (DWORD)probe_wndproc;
        *(void **)(wc + 36) = (void *)call_args[0];
        call_result = (DWORD)RegisterClassA((void *)wc);
        break;
    }
    case 216: {
        /* GetModuleHandleA with name at args0 */
        call_result = (DWORD)GetModuleHandleA((LPCSTR)call_args[0]);
        break;
    }
    case 217: {
        /* CreateMutexA with name at args0 */
        call_result = (DWORD)CreateMutexA(NULL, 0, (LPCSTR)call_args[0]);
        break;
    }
    case 220: {
        /* Compact — vtable[3] — this=args0 (野良の this の検証) */
        DWORD(WINAPI *fn)(void *) = (DWORD(WINAPI *)(void *))ddvt[3];
        call_result = (DWORD)fn((void *)call_args[0]);
        break;
    }
    case 221: {
        /* CreatePalette — vtable[5] — this=args0・他は有効 */
        DWORD(WINAPI *fn)(void *, DWORD, const void *, void *, void *) = (DWORD(WINAPI *)(void *, DWORD, const void *, void *, void *))ddvt[5];
        static unsigned char colors[1024];
        colors[0] = 255;
        call_result = (DWORD)fn((void *)call_args[0], 4, colors, (void *)(pages + 0xc30), NULL);
        break;
    }
    case 222: {
        /* 面の IsLost — vtable[24] — this=args0 */
        DWORD(WINAPI *fn)(void *) = (DWORD(WINAPI *)(void *))surfvt[24];
        call_result = (DWORD)fn((void *)call_args[0]);
        break;
    }
    case 223: {
        /* DirectSound の GetCaps — vtable[4] — this=args0・出力は有効 */
        DWORD(WINAPI *fn)(void *, void *) = (DWORD(WINAPI *)(void *, void *))dsvt[4];
        *(DWORD *)(pages + 0xc60) = 0x60;
        call_result = (DWORD)fn((void *)call_args[0], (void *)(pages + 0xc60));
        break;
    }
    case 224: {
        /* 本体の vtable[call_args[0]] を this=NULL で */
        DWORD(WINAPI *fn)(void *, DWORD, DWORD, DWORD, DWORD, DWORD) = (DWORD(WINAPI *)(void *, DWORD, DWORD, DWORD, DWORD, DWORD))ddvt[call_args[0]];
        call_result = fn(NULL, 0, 0, 0, 0, 0);
        break;
    }
    case 225: {
        /* DirectSound の vtable[call_args[0]] を this=NULL で */
        DWORD(WINAPI *fn)(void *, DWORD, DWORD, DWORD, DWORD, DWORD) = (DWORD(WINAPI *)(void *, DWORD, DWORD, DWORD, DWORD, DWORD))dsvt[call_args[0]];
        call_result = fn(NULL, 0, 0, 0, 0, 0);
        break;
    }
    case 226: {
        /* 面の AddAttachedSurface — vtable[3] — this=args0・付ける面は有効 */
        DWORD(WINAPI *fn)(void *, void *) = (DWORD(WINAPI *)(void *, void *))surfvt[3];
        call_result = (DWORD)fn((void *)call_args[0], surf);
        break;
    }
    case 227: {
        /* 面の GetCaps — vtable[14] — this=args0・出力は有効 */
        DWORD(WINAPI *fn)(void *, void *, void *) = (DWORD(WINAPI *)(void *, void *, void *))surfvt[14];
        call_result = (DWORD)fn((void *)call_args[0], (void *)(pages + 0xc80), NULL);
        break;
    }
    case 228: {
        /* 本体の GetDisplayMode — vtable[12] — this=args0・出力は有効 */
        DWORD(WINAPI *fn)(void *, void *) = (DWORD(WINAPI *)(void *, void *))ddvt[12];
        call_result = (DWORD)fn((void *)call_args[0], (void *)(pages + 0xc20));
        break;
    }
    case 229: {
        /* 面の AddAttachedSurface — this は有効・付ける面は args0 */
        DWORD(WINAPI *fn)(void *, void *) = (DWORD(WINAPI *)(void *, void *))surfvt[3];
        call_result = (DWORD)fn(surf, (void *)call_args[0]);
        break;
    }
    case 230: {
        /* 面の Flip — this は有効・対象は args0・flags 0 */
        DWORD(WINAPI *fn)(void *, void *, DWORD) = (DWORD(WINAPI *)(void *, void *, DWORD))surfvt[11];
        call_result = (DWORD)fn(surf, (void *)call_args[0], 0);
        break;
    }
    case 231: call_result = (DWORD)PtVisible((HANDLE)dc, 1, 1); break;
    case 232: call_result = (DWORD)OffsetClipRgn((HANDLE)dc, 1, 1); break;
    case 233: {
        /* ExtCreateRegion — xform NULL・count 16・data=args0 */
        call_result = (DWORD)ExtCreateRegion(NULL, 48, (void *)call_args[0]);
        break;
    }
    case 234: {
        /* ExtTextOutA — 矩形は args0・文字列は有効な静的のもの */
        call_result = (DWORD)ExtTextOutA((HANDLE)dc, 0, 0, 6, (const void *)call_args[0], "ab", 2, NULL);
        break;
    }
    case 235: {
        /* SetDIBits — info=args1・ビットは有効な場所 */
        call_result = (DWORD)SetDIBits((HANDLE)dc, (HANDLE)bmp, 0, 1, (const void *)(pages + 0x300), (const void *)call_args[1], 0);
        break;
    }
    case 236: {
        /* StretchDIBits — info=args1 */
        call_result = (DWORD)StretchDIBits((HANDLE)dc, 0, 0, 2, 2, 0, 0, 2, 2, (const void *)(pages + 0x300), (const void *)call_args[1], 0, 0xcc0020);
        break;
    }
    case 277: {
        /* SetDIBits — usage=args2 */
        call_result = (DWORD)SetDIBits((HANDLE)dc, (HANDLE)dibsec, 0, 1, (const void *)(pages + 0x300), (const void *)call_args[1], (unsigned int)call_args[2]);
        break;
    }
    case 278: {
        /* StretchDIBits — usage=args2 */
        call_result = (DWORD)StretchDIBits((HANDLE)colordc, 0, 0, 2, 2, 0, 0, 2, 2, (const void *)(pages + 0x300), (const void *)call_args[1], (unsigned int)call_args[2], 0xcc0020);
        break;
    }
    case 279: {
        /* CreateDIBSection — info=args1・usage=args2 */
        void *bits_out[1];
        bits_out[0] = 0;
        call_result = (DWORD)CreateDIBSection((HANDLE)colordc, (const void *)call_args[1], (unsigned int)call_args[2], bits_out, 0, 0);
        break;
    }
    case 238: call_result = (DWORD)(short)GetKeyState((int)call_args[0]); break;
    case 239: {
        /* セキュリティ属性つきの CreateMutexA — args0 は SECURITY_ATTRIBUTES (中身は 0) */
        call_result = (DWORD)CreateMutexA((void *)call_args[0], 0, NULL);
        break;
    }
    case 240: {
        /* Blt — 転送元は args0 */
        DWORD(WINAPI *fn)(void *, void *, void *, void *, DWORD, void *) = (DWORD(WINAPI *)(void *, void *, void *, void *, DWORD, void *))surfvt[5];
        call_result = (DWORD)fn(surf, NULL, (void *)call_args[0], NULL, 0, NULL);
        break;
    }
    case 241: {
        /* BltFast — 転送元は args0。矩形は static の pages に 1x1 で置く */
        DWORD(WINAPI *fn)(void *, DWORD, DWORD, void *, void *, DWORD) = (DWORD(WINAPI *)(void *, DWORD, DWORD, void *, void *, DWORD))surfvt[7];
        DWORD *rc = (DWORD *)(void *)(pages + 0x700);
        rc[0] = 0; rc[1] = 0; rc[2] = 1; rc[3] = 1;
        call_result = (DWORD)fn(surf, 0, 0, (void *)call_args[0], (void *)(pages + 0x700), 0);
        break;
    }
    case 271: {
        /* DeleteAttachedSurface — 外す面は args1 */
        DWORD(WINAPI *fn)(void *, DWORD, void *) = (DWORD(WINAPI *)(void *, DWORD, void *))surfvt[8];
        call_result = (DWORD)fn(surf, 0, (void *)call_args[1]);
        break;
    }
    case 272: {
        /* SetClipper — args0 */
        DWORD(WINAPI *fn)(void *, void *) = (DWORD(WINAPI *)(void *, void *))surfvt[28];
        call_result = (DWORD)fn(surf, (void *)call_args[0]);
        break;
    }
    case 273: {
        /* SetPalette — args0 */
        DWORD(WINAPI *fn)(void *, void *) = (DWORD(WINAPI *)(void *, void *))surfvt[31];
        call_result = (DWORD)fn(surf, (void *)call_args[0]);
        break;
    }
    case 242: {
        /* CreateFileA — 新規作成で成功か失敗かだけ見る。後始末はいらない (ffdir は使い捨て) */
        HANDLE hf = CreateFileA((LPCSTR)call_args[0], 0x40000000, 0, NULL, 2, 0x80, NULL);
        if (hf != (HANDLE)-1) {
            CloseHandle(hf);
            call_result = 1;
        } else {
            call_result = 0;
        }
        break;
    }
    case 243: call_result = (DWORD)GlobalAddAtomA((LPCSTR)call_args[0]); break;
    case 244: {
        /* GetTextExtentPoint32A — 長さは args1 (負の計測用)。出力は pages */
        call_result = (DWORD)GetTextExtentPoint32A((HANDLE)dc, "ab", (int)call_args[1], (void *)(pages + 0x20));
        break;
    }
    case 245: call_result = (DWORD)LoadLibraryA((LPCSTR)call_args[0]); break;
    case 246: call_result = (DWORD)MultiByteToWideChar(call_args[1], 0, (LPCSTR)(pages + 0x9b0), 1, (void *)(pages + 0x30), 4); break;
    case 248: {
        /* InsertMenuA — メニューはケースの中で作る。名前は args1 */
        HANDLE imenu = CreateMenu();
        call_result = (DWORD)InsertMenuA(imenu, 0, 0, 100, (LPCSTR)call_args[1]);
        break;
    }
    case 249: {
        /* PolylineTo — 点は args0・数は args1 */
        static const int pts[4] = {0, 0, 10, 10};
        if (call_args[0] == 1) { call_result = (DWORD)PolylineTo((HANDLE)dc, (void *)pts, 2); }
        else { call_result = (DWORD)PolylineTo((HANDLE)dc, (void *)call_args[0], 2); }
        break;
    }
    case 250: {
        /* RegQueryValueExA — hkcr の Environment に対して、出力は args0・大きさは pages+0x38 */
        *(DWORD *)(pages + 0x38) = 8;
        call_result = (DWORD)RegQueryValueExA(0x80000000u, "OS", NULL, NULL, (void *)call_args[0], (DWORD *)(pages + 0x38));
        break;
    }
    case 252: call_result = (DWORD)FindResourceA((void *)call_args[0], "x", "y"); break;
    case 258: call_result = (DWORD)HeapAlloc((void *)call_args[0], 0, 16); break;
    case 259: {
        void *mem = HeapAlloc(GetProcessHeap(), 0, 16);
        call_result = (DWORD)HeapFree((void *)call_args[0], 0, mem);
        break;
    }
    case 262: call_result = mixerGetDevCapsA((unsigned int)call_args[0], (void *)(pages + 0x700), 48); break;
    case 263: {
        void *menu = CreateMenu();
        call_result = (DWORD)GetMenuState(menu, (unsigned int)call_args[0], 0);
        break;
    }
    case 276: {
        /* CreateStreamOnHGlobal — out は args0 */
        void *g = (void *)GlobalAlloc(0x42, 16);
        call_result = (DWORD)CreateStreamOnHGlobal(g, 0, (void **)call_args[0]);
        break;
    }
    case 274: {
        /* IPicture::get_Width (vtable[6]) — this=args0 (1 なら本物) ・out=args1 */
        static void **picvt = NULL;
        static void *pic = NULL;
        static const unsigned char jpeg[685] = {
            0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00,
            0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0xff, 0xdb, 0x00, 0x43, 0x00, 0x08, 0x06, 0x06,
            0x07, 0x06, 0x05, 0x08, 0x07, 0x07, 0x07, 0x09, 0x09, 0x08, 0x0a, 0x0c, 0x14, 0x0d,
            0x0c, 0x0b, 0x0b, 0x0c, 0x19, 0x12, 0x13, 0x0f, 0x14, 0x1d, 0x1a, 0x1f, 0x1e, 0x1d,
            0x1a, 0x1c, 0x1c, 0x20, 0x24, 0x2e, 0x27, 0x20, 0x22, 0x2c, 0x23, 0x1c, 0x1c, 0x28,
            0x37, 0x29, 0x2c, 0x30, 0x31, 0x34, 0x34, 0x34, 0x1f, 0x27, 0x39, 0x3d, 0x38, 0x32,
            0x3c, 0x2e, 0x33, 0x34, 0x32, 0xff, 0xdb, 0x00, 0x43, 0x01, 0x09, 0x09, 0x09, 0x0c,
            0x0b, 0x0c, 0x18, 0x0d, 0x0d, 0x18, 0x32, 0x21, 0x1c, 0x21, 0x32, 0x32, 0x32, 0x32,
            0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32,
            0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32,
            0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32, 0x32,
            0x32, 0x32, 0x32, 0x32, 0xff, 0xc0, 0x00, 0x11, 0x08, 0x00, 0x10, 0x00, 0x10, 0x03,
            0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xff, 0xc4, 0x00, 0x1f, 0x00,
            0x00, 0x01, 0x05, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b,
            0xff, 0xc4, 0x00, 0xb5, 0x10, 0x00, 0x02, 0x01, 0x03, 0x03, 0x02, 0x04, 0x03, 0x05,
            0x05, 0x04, 0x04, 0x00, 0x00, 0x01, 0x7d, 0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05,
            0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81,
            0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1, 0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62,
            0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x25, 0x26, 0x27, 0x28, 0x29,
            0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
            0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66,
            0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x83, 0x84,
            0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99,
            0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5,
            0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca,
            0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5,
            0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9,
            0xfa, 0xff, 0xc4, 0x00, 0x1f, 0x01, 0x00, 0x03, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01,
            0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05,
            0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0xff, 0xc4, 0x00, 0xb5, 0x11, 0x00, 0x02, 0x01,
            0x02, 0x04, 0x04, 0x03, 0x04, 0x07, 0x05, 0x04, 0x04, 0x00, 0x01, 0x02, 0x77, 0x00,
            0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61,
            0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23,
            0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a, 0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1,
            0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x35, 0x36, 0x37, 0x38, 0x39,
            0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57,
            0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75,
            0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a,
            0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6,
            0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2,
            0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7,
            0xd8, 0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3,
            0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa, 0xff, 0xda, 0x00, 0x0c, 0x03, 0x01, 0x00,
            0x02, 0x11, 0x03, 0x11, 0x00, 0x3f, 0x00, 0xf3, 0x5d, 0x37, 0xc3, 0xfb, 0xb1, 0xf2,
            0x7e, 0x95, 0xd7, 0x58, 0x78, 0x69, 0x42, 0x86, 0x75, 0x00, 0x7b, 0xd7, 0x4b, 0xa4,
            0x68, 0x41, 0x50, 0x3b, 0x27, 0x00, 0x66, 0xba, 0x8b, 0x0d, 0x0b, 0x38, 0x92, 0x44,
            0xcb, 0x1e, 0x8b, 0x5c, 0x71, 0xc4, 0xd1, 0x8d, 0x18, 0xce, 0x6a, 0xed, 0xeb, 0xae,
            0xc9, 0x77, 0x7f, 0xa2, 0xea, 0x56, 0x43, 0x9e, 0xbb, 0xad, 0x4f, 0xff, 0xd9
        };
        if (!pic) {
            void *g = (void *)GlobalAlloc(0x42, 685);
            void *locked = GlobalLock(g);
            int bi;
            for (bi = 0; bi < 685; bi = bi + 1) ((unsigned char *)locked)[bi] = jpeg[bi];
            GlobalUnlock(g);
            {
                void **outp = (void **)(pages + 0x790);
                static const unsigned char iid_picture[16] = { 0x80, 0x09, 0xf8, 0x7b, 0x32, 0xbf, 0x1a, 0x10, 0x8b, 0xbb, 0x00, 0xaa, 0x00, 0x30, 0x0c, 0xab };
                CreateStreamOnHGlobal(g, 0, outp);
                if (OleLoadPicture(*outp, 0, 0, (void *)iid_picture, (void **)(pages + 0x7a0)) == 0) {
                    pic = *(void **)(pages + 0x7a0);
                    if (pic) picvt = *(void ***)pic;
                }
            }
        }
        if (!picvt) { call_result = 0xdead; break; }
        {
            DWORD(WINAPI *fn)(void *, void *) = (DWORD(WINAPI *)(void *, void *))picvt[6];
            void *self = call_args[0] == 1 ? pic : (void *)call_args[0];
            call_result = (DWORD)fn(self, (void *)call_args[1]);
        }
        break;
    }
    case 275: {
        /* OleLoadPicture — stream は args0 (0=NULL・1=画像でない流れ) ・out は args1 */
        void *stream = NULL;
        if (call_args[0] == 1) {
            void *g = (void *)GlobalAlloc(0x42, 16);
            void **outp = (void **)(pages + 0x7b0);
            CreateStreamOnHGlobal(g, 0, outp);
            stream = *outp;
        }
        {
            static const unsigned char iid_picture2[16] = { 0x80, 0x09, 0xf8, 0x7b, 0x32, 0xbf, 0x1a, 0x10, 0x8b, 0xbb, 0x00, 0xaa, 0x00, 0x30, 0x0c, 0xab };
            call_result = (DWORD)OleLoadPicture(stream, 0, 0, (void *)iid_picture2, (void **)call_args[1]);
        }
        break;
    }
    case 270: {
        /* IStream の Read (vtable[3]) — this=args0 (1 なら本物) ・buf・大きさ 1・&got */
        static void **streamvt = NULL;
        static void *stream = NULL;
        if (!stream) {
            void *g = (void *)GlobalAlloc(0x42, 16);
            void **outp = (void **)(pages + 0x780);
            CreateStreamOnHGlobal(g, 0, outp);
            stream = *outp;
            streamvt = *(void ***)stream;
        }
        DWORD(WINAPI *fn)(void *, void *, DWORD, void *) = (DWORD(WINAPI *)(void *, void *, DWORD, void *))streamvt[3];
        void *self = call_args[0] == 1 ? stream : (void *)call_args[0];
        call_result = (DWORD)fn(self, (void *)(pages + 0x500), 1, (void *)(pages + 0x600));
        break;
    }
    case 269: call_result = (DWORD)WideCharToMultiByte(0, 0, (const void *)(pages + 0x940), 2, (void *)(pages + 0x500), 4, (void *)call_args[0], NULL); break;
    case 267: call_result = (DWORD)GetStringTypeW(1, (const void *)call_args[0], -1, (void *)call_args[1]); break;
    case 268: call_result = (DWORD)LCMapStringW(0x411, 0x100, (const void *)call_args[0], 2, (void *)call_args[1], 40); break;
    case 266: call_result = (DWORD)FindResourceA(NULL, (LPCSTR)call_args[0], "y"); break;
    case 265: call_result = CharLowerA((char *)call_args[0]); break;
    case 264: call_result = (DWORD)HeapAlloc(GetProcessHeap(), (DWORD)call_args[0], 16); break;
    case 261: call_result = (DWORD)LoadCursorA(NULL, (LPCSTR)call_args[0]); break;
    case 260: call_result = (DWORD)HeapCreate(0, 0x1000, 0); break;
    case 255: EnterCriticalSection((void *)call_args[0]); call_result = 1; break;
    case 256: DeleteCriticalSection((void *)call_args[0]); call_result = 1; break;
    case 257: LeaveCriticalSection((void *)call_args[0]); call_result = 1; break;
    case 253: {
        /* GetClassInfoA — 自分で登録したクラスを問う (システムクラスは実装の対象外) */
        static unsigned char wc[40];
        int wi;
        for (wi = 0; wi < 40; wi = wi + 1) wc[wi] = 0;
        *(DWORD *)(wc + 4) = (DWORD)probe_wndproc;
        *(void **)(wc + 16) = (void *)GetModuleHandleA(NULL);
        *(void **)(wc + 36) = (void *)"gcicls";
        *(DWORD *)(pages + 0xaf0) = (DWORD)RegisterClassA((void *)wc);
        call_result = (DWORD)GetClassInfoA((void *)GetModuleHandleA(NULL), "gcicls", (void *)call_args[1]);
        break;
    }
    case 254: call_result = (DWORD)LoadStringA(NULL, 7, (char *)call_args[1], 8); break;
    case 251: call_result = (DWORD)RegOpenKeyExA(0x80000001u, NULL, 0, 0x20019, (void *)call_args[1]); break;
    case 210: call_result = GetRegionData(rgn, call_args[0], (void *)call_args[1]); break;
    case 211: {
        /* DirectDrawCreateEx with outer */
        static const unsigned char iid7[16] = {0xc0, 0x5e, 0xe6, 0x15, 0x9c, 0x3b, 0xd2, 0x11, 0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b};
        void *outp = NULL;
        call_result = (DWORD)DirectDrawCreateEx(NULL, &outp, iid7, (void *)call_args[0]);
        break;
    }
    case 212: {
        /* RegOpenKeyExA with predefined key handle args1 */
        DWORD outk = 0;
        call_result = (DWORD)RegOpenKeyExA(call_args[0], "Environment", 0, 0x20019, &outk);
        break;
    }
    case 213: {
        /* RegQueryValueExA on handle args1 (closed key test) */
        DWORD type = 0, size = 0;
        call_result = (DWORD)RegQueryValueExA(call_args[0], "Path", NULL, &type, NULL, &size);
        break;
    }
    case 204: call_result = (DWORD)SetMenu((void *)call_args[0], NULL); break;
    case 205: call_result = (DWORD)DrawMenuBar((void *)call_args[0]); break;
    case 201: call_result = (DWORD)SetWindowPos((void *)call_args[0], NULL, 0, 0, 10, 10, 0x16); break;
    case 202: call_result = (DWORD)InvalidateRect((void *)call_args[0], NULL, 1); break;
    case 203: call_result = (DWORD)UpdateWindow((void *)call_args[0]); break;
    case 192: call_result = (DWORD)ShowWindow((void *)call_args[0], 1); break;
    case 193: call_result = (DWORD)IsWindowVisible((void *)call_args[0]); break;
    case 194: call_result = (DWORD)GetWindowTextLengthA((void *)call_args[0]); break;
    case 195: call_result = (DWORD)GetDC((void *)call_args[0]); break;
    case 196: call_result = (DWORD)GetFileSize((HANDLE)call_args[0], NULL); break;
    case 197: call_result = (DWORD)SetEvent((HANDLE)call_args[0]); break;
    case 198: call_result = (DWORD)WaitForSingleObject((HANDLE)call_args[0], 0); break;
    case 188: call_result = (DWORD)GlobalLock((HANDLE)call_args[0]); break;
    case 189: call_result = (DWORD)GlobalUnlock((HANDLE)call_args[0]); break;
    case 190: call_result = (DWORD)GlobalSize((HANDLE)call_args[0]); break;
    case 191: call_result = (DWORD)GlobalFree((HANDLE)call_args[0]); break;
    case 184: call_result = (DWORD)RegQueryValueExA(regkey, "x", NULL, NULL, (void *)call_args[0], (void *)(pages + 0xb10)); break;
    case 185: call_result = (DWORD)RegSetValueExA(regkey, "membadtmp", 0, 1, (const void *)call_args[0], 2); break;
    case 186: call_result = (DWORD)RegEnumKeyExA(regkey, 0, (void *)call_args[0], (void *)(pages + 0xb20), NULL, NULL, NULL, NULL); break;
    case 187: call_result = (DWORD)AddFontMemResourceEx((const void *)call_args[0], 100, NULL, (DWORD *)call_args[1]); break;
    case 179: call_result = (DWORD)FillRgn((HANDLE)dc, (HANDLE)call_args[0], (HANDLE)call_args[1]); break;
    case 180: call_result = (DWORD)CombineRgn((HANDLE)call_args[0], (HANDLE)rgn, (HANDLE)rgn2, 2); break;
    case 181: call_result = (DWORD)GetRgnBox((HANDLE)call_args[0], (void *)(pages + 0x20)); break;
    case 182: call_result = (DWORD)OffsetRgn((HANDLE)call_args[0], 1, 1); break;
    case 183: call_result = (DWORD)FillRect((HANDLE)dc, (const void *)(pages + 0x40), (HANDLE)call_args[0]); break;
    case 174: {
        /* get_display_mode — this=args0・出力=args1 */
        DWORD(WINAPI *fn)(void *, void *) = (DWORD(WINAPI *)(void *, void *))ddvt[12];
        call_result = (DWORD)fn((void *)call_args[0], (void *)call_args[1]);
        break;
    }
    case 175: {
        /* surface の get_caps — vtable[14]? — this=args0・出力=args1 */
        DWORD(WINAPI *fn)(void *, void *) = (DWORD(WINAPI *)(void *, void *))surfvt[call_args[2]];
        call_result = (DWORD)fn((void *)call_args[0], (void *)call_args[1]);
        break;
    }
    case 176: {
        /* query_interface — this=args0・出力=args1 (iid は DD7) */
        DWORD(WINAPI *fn)(void *, const void *, void *) = (DWORD(WINAPI *)(void *, const void *, void *))ddvt[0];
        call_result = (DWORD)fn((void *)call_args[0], (const void *)(pages + 0xc00), (void *)call_args[1]);
        break;
    }
    case 84: {
        /* get_display_mode — vtable[12] (IDirectDraw7) */
        DWORD(WINAPI *fn)(void *, void *) = (DWORD(WINAPI *)(void *, void *))ddvt[12];
        call_result = (DWORD)fn((void *)call_args[0], (void *)(pages + 0xc20));
        break;
    }
    case 85: {
        /* surface の add_ref — 面の vtable[1] */
        DWORD(WINAPI *fn)(void *) = (DWORD(WINAPI *)(void *))surfvt[1];
        call_result = fn((void *)call_args[0]);
        break;
    }
    case 86: {
        /* vtable[call_args[0]] を this=NULL・引数 0 で呼ぶ — HRESULT 系のスロット用 */
        DWORD(WINAPI *fn)(void *, DWORD, DWORD, DWORD, DWORD, DWORD) = (DWORD(WINAPI *)(void *, DWORD, DWORD, DWORD, DWORD, DWORD))ddvt[call_args[0]];
        call_result = fn(NULL, 0, 0, 0, 0, 0);
        break;
    }
    case 87: {
        /* 面の vtable[call_args[0]] を this=NULL で */
        DWORD(WINAPI *fn)(void *, DWORD, DWORD, DWORD, DWORD, DWORD) = (DWORD(WINAPI *)(void *, DWORD, DWORD, DWORD, DWORD, DWORD))surfvt[call_args[0]];
        call_result = fn(NULL, 0, 0, 0, 0, 0);
        break;
    }
    case 88: {
        /* release — vtable[2] — NULL は参照に触れないはず */
        DWORD(WINAPI *fn)(void *) = (DWORD(WINAPI *)(void *))ddvt[2];
        call_result = fn((void *)call_args[0]);
        break;
    }
    case 68: call_result = (DWORD)GetDeviceGammaRamp((HANDLE)dc, (void *)call_args[0]); break;
    case 69: call_result = (DWORD)CreateFontA(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, (LPCSTR)call_args[0]); break;
    case 105: call_result = (DWORD)GetMapMode((HANDLE)call_args[0]); break;
    case 106: call_result = (DWORD)GetGraphicsMode((HANDLE)call_args[0]); break;
    case 107: call_result = (DWORD)GetTextColor((HANDLE)call_args[0]); break;
    case 108: call_result = (DWORD)SetTextColor((HANDLE)call_args[0], 0); break;
    case 109: call_result = (DWORD)GetROP2((HANDLE)call_args[0]); break;
    case 110: call_result = (DWORD)LineTo((HANDLE)call_args[0], 5, 5); break;
    case 111: call_result = (DWORD)GetCurrentPositionEx((HANDLE)call_args[0], NULL); break;
    case 112: call_result = (DWORD)DPtoLP((HANDLE)call_args[0], (void *)(pages + 0x800), 1); break;
    case 113: call_result = (DWORD)SetMapMode((HANDLE)call_args[0], 1); break;
    case 114: call_result = (DWORD)PatBlt((HANDLE)call_args[0], 0, 0, 2, 2, 0xff0062u); break;
    case 115: call_result = (DWORD)BitBlt((HANDLE)call_args[0], 0, 0, 2, 2, (HANDLE)call_args[0], 0, 0, 0xcc0020u); break;
    case 116: call_result = (DWORD)GetBrushOrgEx((HANDLE)call_args[0], NULL); break;
    case 117: call_result = (DWORD)GetClipRgn((HANDLE)call_args[0], NULL); break;
    case 118: call_result = (DWORD)SelectClipRgn((HANDLE)call_args[0], NULL); break;
    case 119: call_result = (DWORD)GetTextFaceA((HANDLE)call_args[0], 0, NULL); break;
    case 120: call_result = (DWORD)Arc((HANDLE)call_args[0], 0, 0, 8, 8, 0, 0, 8, 8); break;
    case 121: call_result = (DWORD)FillRect((HANDLE)call_args[0], (const void *)(pages + 0x800), (HANDLE)brush); break;
    case 122: call_result = (DWORD)Ellipse((HANDLE)call_args[0], 0, 0, 4, 4); break;
    case 123: call_result = (DWORD)StretchBlt((HANDLE)call_args[0], 0, 0, 2, 2, (HANDLE)call_args[0], 0, 0, 2, 2, 0xcc0020u); break;
    case 124: call_result = (DWORD)Polygon((HANDLE)call_args[0], (const void *)(pages + 0x800), 3); break;
    case 125: call_result = (DWORD)SaveDC((HANDLE)call_args[0]); break;
    case 126: call_result = (DWORD)RestoreDC((HANDLE)call_args[0], 1); break;
    case 127: call_result = (DWORD)CreateCompatibleDC((HANDLE)call_args[0]); break;
    case 128: call_result = (DWORD)DeleteDC((HANDLE)call_args[0]); break;
    case 129: call_result = (DWORD)GetViewportOrgEx((HANDLE)call_args[0], (void *)(pages + 0x800)); break;
    case 130: call_result = (DWORD)SetViewportOrgEx((HANDLE)call_args[0], 0, 0, NULL); break;
    case 131: call_result = (DWORD)ScaleViewportExtEx((HANDLE)call_args[0], 1, 1, 1, 1, NULL); break;
    case 132: call_result = (DWORD)OffsetViewportOrgEx((HANDLE)call_args[0], 0, 0, NULL); break;
    case 133: call_result = (DWORD)GetWorldTransform((HANDLE)call_args[0], (void *)(pages + 0x800)); break;
    case 134: call_result = (DWORD)SetWorldTransform((HANDLE)call_args[0], (const void *)(pages + 0x800)); break;
    case 135: call_result = (DWORD)IntersectClipRect((HANDLE)call_args[0], 0, 0, 4, 4); break;
    case 136: call_result = (DWORD)GetArcDirection((HANDLE)call_args[0]); break;
    case 137: call_result = (DWORD)SetArcDirection((HANDLE)call_args[0], 1); break;
    case 138: call_result = (DWORD)SetPixel((HANDLE)call_args[0], 0, 0, 0); break;
    case 139: call_result = (DWORD)RealizePalette((HANDLE)call_args[0]); break;
    case 140: call_result = (DWORD)SelectPalette((HANDLE)call_args[0], NULL, 0); break;
    case 141: call_result = (DWORD)InvertRect((HANDLE)call_args[0], (const void *)(pages + 0x800)); break;
    case 142: call_result = (DWORD)RoundRect((HANDLE)call_args[0], 0, 0, 8, 8, 2, 2); break;
    case 143: call_result = (DWORD)MaskBlt((HANDLE)call_args[0], 0, 0, 2, 2, (HANDLE)call_args[0], 0, 0, NULL, 0, 0, 0xcc0020u); break;
    case 144: call_result = (DWORD)PlgBlt((HANDLE)call_args[0], (const void *)(pages + 0x800), (HANDLE)call_args[0], 0, 0, 2, 2, NULL, 0, 0); break;
    case 145: call_result = (DWORD)PolyPolygon((HANDLE)call_args[0], (const void *)(pages + 0x800), (const void *)(pages + 0x840), 1); break;
    case 146: call_result = (DWORD)PolyBezier((HANDLE)call_args[0], (const void *)(pages + 0x800), 4); break;
    case 147: call_result = (DWORD)SetTextCharacterExtra((HANDLE)call_args[0], 0); break;
    case 148: call_result = (DWORD)GetTextCharacterExtra((HANDLE)call_args[0]); break;
    case 149: call_result = (DWORD)GetCurrentObject((HANDLE)call_args[0], 1); break;
    case 280: call_result = (DWORD)GetBkColor((HANDLE)call_args[0]); break;
    case 281: call_result = (DWORD)GetBkMode((HANDLE)call_args[0]); break;
    case 282: call_result = (DWORD)GetTextAlign((HANDLE)call_args[0]); break;
    case 283: call_result = (DWORD)GetStretchBltMode((HANDLE)call_args[0]); break;
    case 284: call_result = (DWORD)GetPolyFillMode((HANDLE)call_args[0]); break;
    case 285: call_result = (DWORD)SetTextAlign((HANDLE)call_args[0], 0); break;
    case 286: call_result = (DWORD)ExcludeClipRect((HANDLE)call_args[0], 0, 0, 1, 1); break;
    case 287: call_result = (DWORD)PtVisible((HANDLE)call_args[0], 1, 1); break;
    case 288: call_result = (DWORD)OffsetClipRgn((HANDLE)call_args[0], 1, 1); break;
    case 294: call_result = (DWORD)SetPixel((HANDLE)call_args[0], 0, 0, 0x00ff0000); break;
    case 295: call_result = (DWORD)PatBlt((HANDLE)call_args[0], 0, 0, 1, 1, 0x00000042); break;
    case 296:
        {
            /* FillRect — 矩形は pages+0x900、ブラシは brush2 (黒) */
            *(DWORD *)(pages + 0x900) = 0;
            *(DWORD *)(pages + 0x904) = 0;
            *(DWORD *)(pages + 0x908) = 1;
            *(DWORD *)(pages + 0x90c) = 1;
            call_result = (DWORD)FillRect((HANDLE)call_args[0], (const void *)(pages + 0x900), (HANDLE)brush2);
        }
        break;
    case 297: call_result = (DWORD)BitBlt((HANDLE)call_args[0], 0, 0, 1, 1, (HANDLE)call_args[0], 0, 0, 0xcc0020); break;
    case 307: call_result = (DWORD)LoadStringA((void *)call_args[0], 7, (char *)(pages + 0x400), 8); break;
    case 308: call_result = (DWORD)LoadCursorA((void *)call_args[0], (LPCSTR)1); break;
    case 309: {
        /* AppendMenuA with id args0 — 成功したら GetMenuState で読み返す */
        void *menu = CreateMenu();
        DWORD r = (DWORD)AppendMenuA(menu, 0, (unsigned int)call_args[0], "x");
        call_result = r ? (DWORD)GetMenuState(menu, (unsigned int)call_args[0], 0) + 0x1000000u : r;
        break;
    }
    case 311: call_result = (DWORD)CreateDirectoryA((LPCSTR)(pages2 + call_args[0]), NULL); break;
    case 312: call_result = (DWORD)RemoveDirectoryA((LPCSTR)(pages2 + call_args[0])); break;
    case 313: call_result = (DWORD)DeleteFileA((LPCSTR)(pages2 + call_args[0])); break;
    case 315: {
        /* IDirect3D7::EvictManagedTextures (vtable[7]) — this=args0 */
        DWORD *vtbl = (DWORD *)call_args[0] ? *(DWORD **)call_args[0] : 0;
        long (WINAPI *fn)(void *) = vtbl ? (long (WINAPI *)(void *))vtbl[7] : 0;
        long hr = fn ? fn((void *)call_args[0]) : (long)0xdead0000;
        call_result = (DWORD)hr;
        break;
    }
    case 318: {
        /* TranslateMessage — wparam=args0。MSG は pages+0xc60: hwnd=0・msg=WM_KEYDOWN(0x100) */
        DWORD *msg = (DWORD *)(pages + 0xc60);
        msg[0] = mainhwnd; msg[1] = 0x100; msg[2] = call_args[0]; msg[3] = 0x1e0001; msg[4] = 0; msg[5] = 0; msg[6] = 0;
        call_result = (DWORD)TranslateMessage((const void *)(pages + 0xc60));
        break;
    }
    case 319: {
        /* mixerGetLineInfoA — hmx=args0。MIXERLINE は pages+0x400: cbStruct= 168・dwDestination=0 */
        DWORD *ml = (DWORD *)(pages + 0x400);
        int mi;
        for (mi = 0; mi < 42; mi = mi + 1) ml[mi] = 0;
        ml[0] = 168;
        call_result = mixerGetLineInfoA((void *)call_args[0], (void *)(pages + 0x400), 0);
        break;
    }
    case 320: {
        /* MapVirtualKeyExA — code=args0・kind=args1 */
        call_result = MapVirtualKeyExA(call_args[0], call_args[1], 0);
        break;
    }
    case 321: {
        /* RegOpenKeyExA — opts=args0。キーは regopen.valid と同じもの (pages+0x9d0) */
        void *outk = 0;
        call_result = (DWORD)RegOpenKeyExA(0x80000001u, (LPCSTR)(pages + 0x9d0), call_args[0], 0x20019, &outk);
        break;
    }
    case 322: {
        /* CompareStringA — flags=args0・alen=args1。文字列は固定 */
        call_result = (DWORD)CompareStringA(0x400, call_args[0], "abc", (int)call_args[1], "abc", 3);
        break;
    }
    case 323: {
        /* GetTextFaceA — size=args0 */
        call_result = (DWORD)GetTextFaceA((HANDLE)dc, (int)call_args[0], (char *)(pages + 0xc40));
        break;
    }
    case 317: {
        /* ToAsciiEx — vk=args0。state は pages+0xc80 の 256 バイトで、使う前にゼロにする */
        int zi;
        for (zi = 0; zi < 256; zi = zi + 1) pages[0xc80 + zi] = 0;
        call_result = (DWORD)ToAsciiEx(call_args[0], 0x1e, (const void *)(pages + 0xc80), (void *)(pages + 0xc40), 0, 0);
        break;
    }
    case 316: {
        /* CreateDIBPatternBrushPt — 見出し=args0 */
        call_result = (DWORD)CreateDIBPatternBrushPt((const void *)call_args[0], 0);
        break;
    }
    case 314: {
        /* IDirectDraw7::CreateClipper (vtable[4]) — flags=args0, outer=args1 */
        DWORD *vtbl = dd7 ? *(DWORD **)dd7 : 0;
        long (WINAPI *fn)(void *, DWORD, void **, void *) = vtbl ? (long (WINAPI *)(void *, DWORD, void **, void *))vtbl[4] : 0;
        void *outp = 0;
        long hr = fn ? fn(dd7, call_args[0], &outp, (void *)call_args[1]) : (long)0xdead0000;
        call_result = (DWORD)hr + (outp ? 0x1000000u : 0);
        break;
    }
    case 310: {
        /* IDirectDraw7::SetCooperativeLevel (vtable[20]) — hwnd=args0, flags=args1 */
        DWORD *vtbl = dd7 ? *(DWORD **)dd7 : 0;
        long (WINAPI *fn)(void *, void *, DWORD) = vtbl ? (long (WINAPI *)(void *, void *, DWORD))vtbl[20] : 0;
        call_result = fn ? (DWORD)fn(dd7, (void *)call_args[0], call_args[1]) : 0xdead0000u;
        break;
    }
    case 306: call_result = SetPixel((HANDLE)colordc, 0, 0, call_args[0]); break;
    case 328: {
        /* bkfill — 背景の色を args0 として HS_HORIZONTAL の緑のブラシで塗り、背景の行の画素を返す */
        void *hb = (void *)CreateHatchBrush(0, 0x0000ff00u);
        SetBkColor((HANDLE)colordc2, call_args[0]);
        SelectObject((HANDLE)colordc2, hb);
        PatBlt((HANDLE)colordc2, 0, 0, 16, 16, 0x00f00021u);
        call_result = GetPixel((HANDLE)colordc2, 0, 0);
        break;
    }
    case 329: {
        /* dibbits — args0=ビット数・args1=clrused の packed DIB で CreateDIBPatternBrushPt */
        static unsigned char h[2048];
        int bi;
        for (bi = 0; bi < 2048; bi = bi + 1) h[bi] = 0;
        h[0] = 40; h[4] = 2; h[8] = 2; h[12] = 1;
        h[14] = (unsigned char)call_args[0];
        h[15] = (unsigned char)(call_args[0] >> 8);
        h[32] = (unsigned char)call_args[1];
        h[33] = (unsigned char)(call_args[1] >> 8);
        h[34] = (unsigned char)(call_args[1] >> 16);
        h[35] = (unsigned char)(call_args[1] >> 24);
        call_result = (DWORD)CreateDIBPatternBrushPt((const void *)h, 0);
        break;
    }
    case 330: {
        /* dibset — args0=ビット数・args1=clrused の DIB で SetDIBits */
        static unsigned char h[2048];
        int bi;
        for (bi = 0; bi < 2048; bi = bi + 1) h[bi] = 0;
        h[0] = 40; h[4] = 2; h[8] = 2; h[12] = 1;
        h[14] = (unsigned char)call_args[0];
        h[15] = (unsigned char)(call_args[0] >> 8);
        h[32] = (unsigned char)call_args[1];
        h[33] = (unsigned char)(call_args[1] >> 8);
        h[34] = (unsigned char)(call_args[1] >> 16);
        h[35] = (unsigned char)(call_args[1] >> 24);
        call_result = (DWORD)SetDIBits((HANDLE)dc, (HANDLE)dibsec, 0, 1, (const void *)(h + 0x400), (const void *)h, 0);
        break;
    }
    case 331: {
        /* cdibused — args0=ビット数・args1=clrused の BITMAPINFO で CreateDIBSection */
        static unsigned char h[2048];
        void *bits_out2[1];
        int bi;
        for (bi = 0; bi < 2048; bi = bi + 1) h[bi] = 0;
        h[0] = 40; h[4] = 2; h[8] = 2; h[12] = 1;
        h[14] = (unsigned char)call_args[0];
        h[15] = (unsigned char)(call_args[0] >> 8);
        h[32] = (unsigned char)call_args[1];
        h[33] = (unsigned char)(call_args[1] >> 8);
        h[34] = (unsigned char)(call_args[1] >> 16);
        h[35] = (unsigned char)(call_args[1] >> 24);
        bits_out2[0] = 0;
        call_result = (DWORD)CreateDIBSection((HANDLE)colordc, (const void *)h, 0, bits_out2, 0, 0);
        break;
    }
    case 332: {
        /* strdibbit — args0=ビット数・args1=clrused の DIB で StretchDIBits */
        static unsigned char h[2048];
        int bi;
        for (bi = 0; bi < 2048; bi = bi + 1) h[bi] = 0;
        h[0] = 40; h[4] = 2; h[8] = 2; h[12] = 1;
        h[14] = (unsigned char)call_args[0];
        h[15] = (unsigned char)(call_args[0] >> 8);
        h[32] = (unsigned char)call_args[1];
        h[33] = (unsigned char)(call_args[1] >> 8);
        h[34] = (unsigned char)(call_args[1] >> 16);
        h[35] = (unsigned char)(call_args[1] >> 24);
        call_result = (DWORD)StretchDIBits((HANDLE)colordc, 0, 0, 2, 2, 0, 0, 2, 2, (const void *)(h + 0x400), (const void *)h, 0, 0xcc0020);
        break;
    }
    case 333: {
        /* pxout — 8 ビット・clrused=args1 の DIB で画素を全部 args2 にして SetDIBits し、(0,0) の色を返す。
           色表は項目 0=赤・1=緑・他は 0 */
        static unsigned char h[2048];
        int bi;
        for (bi = 0; bi < 2048; bi = bi + 1) h[bi] = 0;
        h[0] = 40; h[4] = 2; h[8] = 2; h[12] = 1; h[14] = 8;
        h[32] = (unsigned char)call_args[1];
        h[33] = (unsigned char)(call_args[1] >> 8);
        /* 色表: 項目 0 は赤 (0x000000ff = BGRA で ff,00,00,00)、項目 1 は緑 */
        h[40] = 0x00; h[41] = 0x00; h[42] = 0xff; h[43] = 0;
        h[44] = 0x00; h[45] = 0xff; h[46] = 0x00; h[47] = 0;
        /* clrused の外のメモリには青と白を仕込む — 実機が色表の外を読むか黒にするかの判別 */
        h[48] = 0xff; h[49] = 0x00; h[50] = 0x00; h[51] = 0;
        h[52] = 0xff; h[53] = 0xff; h[54] = 0xff; h[55] = 0;
        for (bi = 0; bi < 16; bi = bi + 1) h[0x400 + bi] = (unsigned char)call_args[2];
        SetDIBits((HANDLE)dc, (HANDLE)dibsec, 0, 2, (const void *)(h + 0x400), (const void *)h, 0);
        call_result = GetPixel((HANDLE)colordc, 0, 0);
        break;
    }
    case 334: {
        /* hollowbit — 白く塗ってから中空のブラシを選び BitBlt(args0) し、(0,0) の画素を返す */
        void *hb = GetStockObject(5);
        PatBlt((HANDLE)colordc2, 0, 0, 16, 16, 0x00ff0062u);
        SelectObject((HANDLE)colordc2, hb);
        BitBlt((HANDLE)colordc2, 0, 0, 16, 16, NULL, 0, 0, call_args[0]);
        call_result = GetPixel((HANDLE)colordc2, 0, 0);
        break;
    }
    case 335: {
        /* hollowfill — 白く塗ってから中空のブラシで FillRect し、(0,0) の画素を返す */
        static const unsigned char rectb[16] = { 0, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 0, 8, 0, 0, 0 };
        void *hb = GetStockObject(5);
        PatBlt((HANDLE)colordc2, 0, 0, 16, 16, 0x00ff0062u);
        FillRect((HANDLE)colordc2, (const void *)rectb, hb);
        call_result = GetPixel((HANDLE)colordc2, 0, 0);
        break;
    }
    case 336: {
        /* hollowpat — 白く塗ってから中空のブラシを選び PatBlt(args0) し、(0,0) の画素を返す */
        void *hb = GetStockObject(5);
        PatBlt((HANDLE)colordc2, 0, 0, 16, 16, 0x00ff0062u);
        SelectObject((HANDLE)colordc2, hb);
        PatBlt((HANDLE)colordc2, 0, 0, 16, 16, call_args[0]);
        call_result = GetPixel((HANDLE)colordc2, 0, 0);
        break;
    }
    case 337: {
        /* hollowstr — 白く塗ってから中空のブラシを選び、32 ビットの DIB を StretchDIBits(args0) し (0,0) の画素を返す */
        static unsigned char h[256];
        void *hb = GetStockObject(5);
        int bi;
        for (bi = 0; bi < 256; bi = bi + 1) h[bi] = 0;
        h[0] = 40; h[4] = 2; h[8] = 2; h[12] = 1; h[14] = 32;
        PatBlt((HANDLE)colordc2, 0, 0, 16, 16, 0x00ff0062u);
        SelectObject((HANDLE)colordc2, hb);
        StretchDIBits((HANDLE)colordc2, 0, 0, 2, 2, 0, 0, 2, 2, (const void *)(h + 0x80), (const void *)h, 0, call_args[0]);
        call_result = GetPixel((HANDLE)colordc2, 0, 0);
        break;
    }
    case 338: {
        /* bitfields — 16 ビット BI_BITFIELDS で args0 のマスクの組で CreateDIBSection:
           0=565 (対照)・1=555・2=野性・3=ゼロ */
        static unsigned char h[256];
        static const unsigned char masks[4][12] = {
            { 0x00, 0xf8, 0, 0, 0xe0, 0x07, 0, 0, 0x1f, 0x00, 0, 0 },
            { 0x00, 0x7c, 0, 0, 0xe0, 0x03, 0, 0, 0x1f, 0x00, 0, 0 },
            { 0x11, 0x11, 0, 0, 0x22, 0x22, 0, 0, 0x44, 0x44, 0, 0 },
            { 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 },
        };
        void *bits_out3[1];
        int bi;
        for (bi = 0; bi < 40; bi = bi + 1) h[bi] = 0;
        h[0] = 40; h[4] = 2; h[8] = 2; h[12] = 1; h[14] = 16; h[16] = 3;
        for (bi = 0; bi < 12; bi = bi + 1) h[40 + bi] = (char)masks[call_args[0] & 3][bi];
        bits_out3[0] = 0;
        call_result = (DWORD)CreateDIBSection((HANDLE)colordc, (const void *)h, 0, bits_out3, 0, 0);
        break;
    }
    case 339: {
        /* dashpen — 64x16 の面を白く塗って args0 の様式の幅 1 の黒いペンで (0,4) から (64,4) へ線を引き、
           行 4 の x=args2..args2+31 の画素をビット列で返す (黒=1)。args1 が 1 なら縦線 (4,0)-(4,64) */
        static void *widedc = 0;
        static const unsigned char bmihw[40] = { 40, 0, 0, 0, 64, 0, 0, 0, 64, 0, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 };
        void *pen2;
        void *old;
        DWORD bits = 0;
        int xi;
        if (!widedc) {
            void *bitsw[1];
            void *dibw;
            bitsw[0] = 0;
            dibw = (void *)CreateDIBSection(NULL, (const void *)bmihw, 0, bitsw, 0, 0);
            widedc = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)widedc, (HANDLE)dibw);
        }
        PatBlt((HANDLE)widedc, 0, 0, 64, 64, 0x00ff0062u);
        pen2 = (void *)CreatePen((int)call_args[0], 1, 0);
        old = (void *)SelectObject((HANDLE)widedc, (void *)pen2);
        if (call_args[1]) {
            MoveToEx((HANDLE)widedc, 4, 0, 0);
            LineTo((HANDLE)widedc, 4, 64);
            for (xi = 0; xi < 32; xi = xi + 1) {
                if (GetPixel((HANDLE)widedc, 4, (int)call_args[2] + xi) == 0) bits = bits | (1u << xi);
            }
        } else {
            MoveToEx((HANDLE)widedc, 0, 4, 0);
            LineTo((HANDLE)widedc, 64, 4);
            for (xi = 0; xi < 32; xi = xi + 1) {
                if (GetPixel((HANDLE)widedc, (int)call_args[2] + xi, 4) == 0) bits = bits | (1u << xi);
            }
        }
        SelectObject((HANDLE)widedc, (void *)old);
        DeleteObject((void *)pen2);
        call_result = bits;
        break;
    }
    case 340: {
        /* dashrect — 64x64 の面を白く塗って中空のブラシと args0 の様式のペンで Rectangle(2,2,40,20) —
           args1 の辺の画素をビット列で: 0=上辺の行 (x2-33)・1=右の列 (y2-33)・2=下辺の行・3=左の列 */
        static void *widedc2 = 0;
        static const unsigned char bmihw2[40] = { 40, 0, 0, 0, 64, 0, 0, 0, 64, 0, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 };
        void *pen2;
        void *old;
        DWORD bits = 0;
        int xi;
        if (!widedc2) {
            void *bitsw[1];
            void *dibw;
            bitsw[0] = 0;
            dibw = (void *)CreateDIBSection(NULL, (const void *)bmihw2, 0, bitsw, 0, 0);
            widedc2 = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)widedc2, (HANDLE)dibw);
        }
        PatBlt((HANDLE)widedc2, 0, 0, 64, 64, 0x00ff0062u);
        pen2 = (void *)CreatePen((int)call_args[0], 1, 0);
        old = (void *)SelectObject((HANDLE)widedc2, (void *)pen2);
        SelectObject((HANDLE)widedc2, GetStockObject(5));
        Rectangle((HANDLE)widedc2, 2, 2, 40, 20);
        for (xi = 0; xi < 32; xi = xi + 1) {
            int px = 0, py = 0;
            if (call_args[1] == 0) { px = 2 + xi; py = 2; }
            if (call_args[1] == 1) { px = 39; py = 2 + xi; }
            if (call_args[1] == 2) { px = 2 + xi; py = 19; }
            if (call_args[1] == 3) { px = 2; py = 2 + xi; }
            if (GetPixel((HANDLE)widedc2, px, py) == 0) bits = bits | (1u << xi);
        }
        SelectObject((HANDLE)widedc2, (void *)old);
        DeleteObject((void *)pen2);
        call_result = bits;
        break;
    }
    case 341: {
        /* emptytab — 8 ビットの DIB (色表は全部ゼロ) を作り、args0 の色で SetPixel して
           画素のメモリの生のバイトを返す。args1 が 1 なら先に色表の 1 番を赤にする */
        static void *tabdc = 0;
        static unsigned char *tabbits = 0;
        static unsigned char bmih8[40 + 1024];
        static int bmih8_ready = 0;        void *bits8[1];
        void *dib8;
        if (!bmih8_ready) {
            int bi;
            for (bi = 0; bi < 40 + 1024; bi = bi + 1) bmih8[bi] = 0;
            bmih8[0] = 40; bmih8[4] = 4; bmih8[8] = 4; bmih8[12] = 1; bmih8[14] = 8;
            bmih8[32] = 4;
            /* 項目 1=赤・2=緑・3=白 (BGRA) — 他は全部ゼロ (黒) */
            bmih8[40 + 4 + 2] = (char)0xff;
            bmih8[40 + 8 + 1] = (char)0xff;
            bmih8[40 + 12 + 0] = (char)0xff; bmih8[40 + 12 + 1] = (char)0xff; bmih8[40 + 12 + 2] = (char)0xff;
            bmih8_ready = 1;
        }
        if (!tabdc) {
            bits8[0] = 0;
            dib8 = (void *)CreateDIBSection(NULL, (const void *)bmih8, 0, bits8, 0, 0);
            tabdc = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)tabdc, (HANDLE)dib8);
            tabbits = (unsigned char *)bits8[0];
        }
        if (call_args[1]) {
            unsigned char redentry[4] = { 0, 0, (char)0xff, 0 };
            SetDIBColorTable((HANDLE)tabdc, 1, 1, (const void *)redentry);
        }
        SetPixel((HANDLE)tabdc, 0, 0, call_args[0]);
        /* bottom-up — (0,0) はメモリの行 3 の頭 */
        call_result = tabbits[12];
        break;
    }
    case 342: {
        /* frameadj — (0,0,0,0) の矩形を args0 の様式・args1 の拡張で調整し、
           左右上下の枠の幅をバイトに詰めて返す (l|t<<8|r<<16|b<<24)。戻り値の成否は上位に */
        DWORD rc[4];
        int ok2;
        DWORD l, t, r, b;
        rc[0] = 0; rc[1] = 0; rc[2] = 0; rc[3] = 0;
        ok2 = AdjustWindowRectEx((void *)rc, call_args[0], (int)call_args[2], call_args[1]);
        l = (DWORD)(0 - (int)rc[0]) & 0xff;
        t = (DWORD)(0 - (int)rc[1]) & 0xff;
        r = (DWORD)((int)rc[2]) & 0xff;
        b = (DWORD)((int)rc[3]) & 0xff;
        call_result = l | (t << 8) | (r << 16) | (b << 24) | (ok2 ? 0x80000000u : 0);
        break;
    }
    case 399: {
        /* dibpal — DIB_PAL_COLORS で作った 8 ビットの DIB の色表を GetDIBColorTable で読む。
           色表の項目は u16 の番号: [0,1,2,3,4,0x0100,0xffff,3]。パレットは 4 項目。
           args0 は読む項目の番号。返り値は RGBQUAD の b|g<<8|r<<16 */
        static void *paldc2 = 0;
        static unsigned char bmi_pal[40 + 512];
        unsigned char quad[4];
        if (!paldc2) {
            unsigned char plpal2[8 + 16];
            void *hp3;
            void *bits_p[1];
            void *dib_p;
            int pi;
            for (pi = 0; pi < 40 + 512; pi = pi + 1) bmi_pal[pi] = 0;
            plpal2[0] = 0x00; plpal2[1] = 0x03;
            plpal2[2] = 3; plpal2[3] = 0;
            /* entry0=(0x13,0x37,0x71) entry1=(0x24,0x48,0x82) entry2=(0x35,0x59,0x93) entry3=(0x46,0x6a,0xa4) — RGB 順 */
            plpal2[4] = 0x13; plpal2[5] = 0x37; plpal2[6] = 0x71; plpal2[7] = 0;
            plpal2[8] = 0x24; plpal2[9] = 0x48; plpal2[10] = (char)0x82; plpal2[11] = 0;
            plpal2[12] = 0x35; plpal2[13] = 0x59; plpal2[14] = (char)0x93; plpal2[15] = 0;
            plpal2[16] = 0x46; plpal2[17] = 0x6a; plpal2[18] = (char)0xa4; plpal2[19] = 0;
            hp3 = (void *)CreatePalette((void *)plpal2);
            paldc2 = (void *)CreateCompatibleDC(NULL);
            SelectPalette((HANDLE)paldc2, (HANDLE)hp3, 0);
            RealizePalette((HANDLE)paldc2);
            /* u16 の番号の表: 0,1,2,3,4,0x0100,0xffff,3 (残りはゼロ) */
            bmi_pal[0] = 40; bmi_pal[4] = 4; bmi_pal[8] = 4; bmi_pal[12] = 1; bmi_pal[14] = 8;
            bmi_pal[40 + 2] = 1;
            bmi_pal[40 + 4] = 2;
            bmi_pal[40 + 6] = 3;
            bmi_pal[40 + 8] = 4;
            bmi_pal[40 + 10] = 0; bmi_pal[40 + 11] = 1;   /* 0x0100 */
            bmi_pal[40 + 12] = (char)0xff; bmi_pal[40 + 13] = (char)0xff; /* 0xffff */
            bmi_pal[40 + 14] = 3;
            bits_p[0] = 0;
            dib_p = (void *)CreateDIBSection((HANDLE)paldc2, (const void *)bmi_pal, 1, bits_p, 0, 0);
            SelectObject((HANDLE)paldc2, (HANDLE)dib_p);
        }
        quad[0] = 0x78; quad[1] = 0x78; quad[2] = 0x78; quad[3] = 0x78;
        GetDIBColorTable((HANDLE)paldc2, call_args[0], 1, (void *)quad);
        call_result = (DWORD)quad[0] | ((DWORD)quad[1] << 8) | ((DWORD)quad[2] << 16);
        break;
    }
    case 401: {
        /* dashpoly — 破線のペンで折れ線を引く。8x8 の 32 ビットの面で、
           (0,0)-(7,0)-(7,7) の折れ線を PS_DASH (1) で引き、画素の並びを読む。
           args0 は読む行 (0-7)。返り値はその行の 8 画素のビット (灯いていれば 1) */
        static void *dashdc = 0;
        if (!dashdc) {
            void *bmp4 = (void *)CreateCompatibleBitmap((HANDLE)screendc, 8, 8);
            void *pen4;
            unsigned long pts[6];
            dashdc = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)dashdc, (HANDLE)bmp4);
            pen4 = (void *)CreatePen(1, 1, 0x00ffffff);
            SelectObject((HANDLE)dashdc, (HANDLE)pen4);
            pts[0] = 0; pts[1] = 0;
            pts[2] = 7; pts[3] = 0;
            pts[4] = 7; pts[5] = 7;
            Polyline((HANDLE)dashdc, (const void *)pts, 3);
        }
        {
            int dx;
            DWORD row4 = 0;
            for (dx = 0; dx < 8; dx = dx + 1) {
                if (GetPixel((HANDLE)dashdc, dx, (int)call_args[0])) row4 |= 1u << dx;
            }
            call_result = row4;
        }
        break;
    }
    case 402: {
        /* dasharc — 破線のペンで Arc を引く。args0 は読む位置の番号。
           0-15 は上辺の行 (y=0) の画素 x0-15、16-31 は右の列 (x=15) の画素 y0-15。
           返り値はその画素が灯いていれば 1 — 破線なら抜けがあるはず */
        static int arc_done = 0;
        static DWORD arc_ret = 0;
        static void *arcdc = 0;
        if (!arc_done) {
            void *bmp5 = (void *)CreateCompatibleBitmap((HANDLE)screendc, 64, 64);
            void *pen5;
            arcdc = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)arcdc, (HANDLE)bmp5);
            pen5 = (void *)CreatePen(1, 1, 0x00ffffff);
            SelectObject((HANDLE)arcdc, (HANDLE)pen5);
            arc_ret = (DWORD)Arc((HANDLE)arcdc, 0, 0, 63, 63, 0, 0, 63, 63);
            arc_done = 1;
        }
        if (call_args[0] == 99) {
            call_result = arc_ret;
        } else if (call_args[0] == 98) {
            /* 灯いた画素の総数 — 破線が効いていれば実線よりずっと少ないはず */
            int ax, ay, count8 = 0;
            for (ay = 0; ay < 64; ay = ay + 1) {
                for (ax = 0; ax < 64; ax = ax + 1) {
                    if (GetPixel((HANDLE)arcdc, ax, ay)) count8 = count8 + 1;
                }
            }
            call_result = (DWORD)count8;
        } else if (call_args[0] == 97) {
            /* 対照: 実線のペンでの総数 */
            void *bmp9 = (void *)CreateCompatibleBitmap((HANDLE)screendc, 64, 64);
            void *dc9 = (void *)CreateCompatibleDC(NULL);
            void *pen9;
            int ax, ay, count9 = 0;
            SelectObject((HANDLE)dc9, (HANDLE)bmp9);
            pen9 = (void *)CreatePen(0, 1, 0x00ffffff);
            SelectObject((HANDLE)dc9, (HANDLE)pen9);
            Arc((HANDLE)dc9, 0, 0, 63, 63, 0, 0, 63, 63);
            for (ay = 0; ay < 64; ay = ay + 1) {
                for (ax = 0; ax < 64; ax = ax + 1) {
                    if (GetPixel((HANDLE)dc9, ax, ay)) count9 = count9 + 1;
                }
            }
            DeleteObject((HANDLE)pen9);
            call_result = (DWORD)count9;
        } else {
            call_result = 0;
        }
        break;
    }
    case 403: {
        /* cbmpfmt — CreateBitmap の形式の受理: args0=ビット数・args1=planes。
           作れたら GetObject の BITMAP の bmBits/bmPlanes と SetPixel/GetPixel の丸めを返す */
        void *hb6 = (void *)CreateBitmap(8, 8, (unsigned int)call_args[1], (unsigned int)call_args[0], NULL);
        DWORD out6 = 0;
        if (hb6) {
            unsigned char bobj[24];
            void *cdc6 = (void *)CreateCompatibleDC(NULL);
            {
                int bi6;
                for (bi6 = 0; bi6 < 24; bi6 = bi6 + 1) bobj[bi6] = 0;
            }
            GetObjectA((HANDLE)hb6, 24, (void *)bobj);
            /* bmBitsPixel は offset 14 の u16、bmPlanes は 12 */
            out6 = 0x80000000u | ((DWORD)bobj[12]) | ((DWORD)bobj[14] << 8);
            if (SelectObject((HANDLE)cdc6, (HANDLE)hb6)) {
                DWORD sp;
                SetPixel((HANDLE)cdc6, 0, 0, 0x00112233);
                sp = (DWORD)GetPixel((HANDLE)cdc6, 0, 0);
                out6 = (out6 & 0xffff) | (sp << 16);
                /* 返りは GetPixel の下位 16 ビットだけ — 別途読む */
            }
            line("cbmpfmt.pixel", (DWORD)GetPixel((HANDLE)cdc6, 0, 0));
            DeleteObject((HANDLE)hb6);
        }
        call_result = out6;
        break;
    }
    case 404: {
        /* sdidepth — 色々な深さのメモリ DIB を 32 ビットの面へ StretchDIBits。
           args0 は深さ (1/4/8/16/24/32)、args1 は読む画素の x (0-1)。
           2x1 の画像で画素 0 は赤系・画素 1 は緑系のはず */
        static void *depdc = 0;
        static unsigned char depbmi[40 + 1024];
        static unsigned char deppix[16];
        DWORD di;
        if (!depdc) {
            void *dbmp = (void *)CreateCompatibleBitmap((HANDLE)screendc, 8, 8);
            depdc = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)depdc, (HANDLE)dbmp);
        }
        for (di = 0; di < 40 + 1024; di = di + 1) depbmi[di] = 0;
        for (di = 0; di < 16; di = di + 1) deppix[di] = 0;
        depbmi[0] = 40; depbmi[4] = 2; depbmi[8] = 1; depbmi[12] = 1;
        depbmi[14] = (unsigned char)call_args[0];
        /* 行は 4 バイト揃え — 2x1 でどの深さでも 1 行 4 か 8 バイト */
        if (call_args[0] == 32) {
            /* BGRA: 画素 0 = 赤 (0,0,255,0)、画素 1 = 緑 */
            deppix[2] = (char)0xff;
            deppix[5] = (char)0xff;
        } else if (call_args[0] == 24) {
            /* 1 行 6 バイトを 8 に揃える: 画素 0 = 赤、画素 1 = 緑 */
            deppix[2] = (char)0xff;
            deppix[4] = (char)0xff;
        } else if (call_args[0] == 16) {
            /* 555: 画素 0 = 赤 0x7c00、画素 1 = 緑 0x03e0 */
            deppix[0] = 0x00; deppix[1] = 0x7c;
            deppix[2] = (char)0xe0; deppix[3] = 0x03;
        } else if (call_args[0] == 8) {
            /* 表: 0=黒 1=赤 2=緑。画素 0 は番号 1、画素 1 は番号 2 */
            depbmi[40 + 4 + 2] = (char)0xff;  /* 項目 1 = 赤 */
            depbmi[40 + 8 + 1] = (char)0xff;  /* 項目 2 = 緑 */
            deppix[0] = 1; deppix[1] = 2;
        } else if (call_args[0] == 4) {
            depbmi[40 + 4 + 2] = (char)0xff;
            depbmi[40 + 8 + 1] = (char)0xff;
            deppix[0] = 0x12;  /* 画素 0 は上位ニブル 1、画素 1 は下位ニブル 2 */
        } else if (call_args[0] == 1) {
            depbmi[40 + 4 + 2] = (char)0xff;  /* 項目 1 = 赤 */
            deppix[0] = (char)0x80;  /* 画素 0 はビット 7 = 1、画素 1 はビット 6 = 0 */
        }
        PatBlt((HANDLE)depdc, 0, 0, 8, 8, 0x00000042);
        StretchDIBits((HANDLE)depdc, 0, 0, 2, 1, 0, 0, 2, 1,
            (const void *)deppix, (const void *)depbmi, 0, 0x00cc0020);
        call_result = (DWORD)GetPixel((HANDLE)depdc, (int)call_args[1], 0);
        break;
    }
    case 405: {
        /* dashchord — 破線のペンで Chord を引く。args0=0 は破線、1 は実線での総数 */
        int ax2, ay2, count10 = 0;
        void *bmp10 = (void *)CreateCompatibleBitmap((HANDLE)screendc, 64, 64);
        void *dc10 = (void *)CreateCompatibleDC(NULL);
        void *pen10;
        SelectObject((HANDLE)dc10, (HANDLE)bmp10);
        pen10 = (void *)CreatePen(call_args[0] ? 0 : 1, 1, 0x00ffffff);
        SelectObject((HANDLE)dc10, (HANDLE)pen10);
        Chord((HANDLE)dc10, 0, 0, 63, 63, 0, 0, 63, 63);
        for (ay2 = 0; ay2 < 64; ay2 = ay2 + 1) {
            for (ax2 = 0; ax2 < 64; ax2 = ax2 + 1) {
                if (GetPixel((HANDLE)dc10, ax2, ay2)) count10 = count10 + 1;
            }
        }
        DeleteObject((HANDLE)pen10);
        DeleteObject((HANDLE)bmp10);
        call_result = (DWORD)count10;
        break;
    }
    case 406: {
        /* tabrange — 8 ビットの DIB の色表の範囲の外。args0=最初・args1=数。
           SetDIBColorTable の戻り値を返す (書けた数) */
        static void *tabdc2 = 0;
        static unsigned char tbmi[40 + 1024];
        unsigned char ent[1200];
        int ti;
        if (!tabdc2) {
            void *tb[1];
            void *td;
            for (ti = 0; ti < 40 + 1024; ti = ti + 1) tbmi[ti] = 0;
            tbmi[0] = 40; tbmi[4] = 4; tbmi[8] = 4; tbmi[12] = 1; tbmi[14] = 8;
            tb[0] = 0;
            td = (void *)CreateDIBSection(NULL, (const void *)tbmi, 0, tb, 0, 0);
            tabdc2 = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)tabdc2, (HANDLE)td);
        }
        for (ti = 0; ti < 1200; ti = ti + 1) ent[ti] = 0;
        ent[2] = (char)0xff;
        call_result = (DWORD)SetDIBColorTable((HANDLE)tabdc2, call_args[0], call_args[1], (const void *)ent);
        break;
    }
    case 407: {
        /* tabrangeget — GetDIBColorTable の範囲の外。args0=最初・args1=数 */
        static void *tabdc3 = 0;
        static unsigned char tbmi2[40 + 1024];
        unsigned char ent2[1200];
        int ti2;
        if (!tabdc3) {
            void *tb2[1];
            void *td2;
            for (ti2 = 0; ti2 < 40 + 1024; ti2 = ti2 + 1) tbmi2[ti2] = 0;
            tbmi2[0] = 40; tbmi2[4] = 4; tbmi2[8] = 4; tbmi2[12] = 1; tbmi2[14] = 8;
            tb2[0] = 0;
            td2 = (void *)CreateDIBSection(NULL, (const void *)tbmi2, 0, tb2, 0, 0);
            tabdc3 = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)tabdc3, (HANDLE)td2);
        }
        for (ti2 = 0; ti2 < 1200; ti2 = ti2 + 1) ent2[ti2] = 0x77;
        call_result = (DWORD)GetDIBColorTable((HANDLE)tabdc3, call_args[0], call_args[1], (void *)ent2);
        break;
    }
    case 408: {
        /* setdibct — args0 の面への SetDIBColorTable。0=32bpp の DIB・1=白黒の装置ビットマップ */
        void *dc8;
        DWORD ret8;
        if (call_args[0] == 0) {
            dc8 = (void *)colordc;
        } else {
            static void *mondc8 = 0;
            if (!mondc8) {
                void *mb8 = (void *)CreateBitmap(8, 8, 1, 1, NULL);
                mondc8 = (void *)CreateCompatibleDC(NULL);
                SelectObject((HANDLE)mondc8, (HANDLE)mb8);
            }
            dc8 = (void *)mondc8;
        }
        {
            unsigned char e8[8];
            int ei8;
            for (ei8 = 0; ei8 < 8; ei8 = ei8 + 1) e8[ei8] = 0;
            e8[2] = (char)0xff;
            SetLastError(0x1234);
            ret8 = (DWORD)SetDIBColorTable((HANDLE)dc8, 0, 1, (const void *)e8);
            line("setdibct.err", (DWORD)GetLastError());
            call_result = ret8;
        }
        break;
    }
    case 409: {
        /* getpal — DIB_PAL_COLORS の GetDIBits。8 ビットの DIB (色表つき) から
           番号の形式で読む — 書かれた色表の項目 args0 (u16) を返す */
        static void *gpdc = 0;
        static void *gdib = 0;
        static unsigned char gpbmi[40 + 1024];
        unsigned char outb[40 + 1024];
        unsigned char pix[16];
        int gi;
        if (!gpdc) {
            unsigned char gpp[8 + 12];
            void *ghp;
            void *gtb[1];
            for (gi = 0; gi < 40 + 1024; gi = gi + 1) gpbmi[gi] = 0;
            /* パレット 3 項目 — 色は DIB の色表の最初の 2 つと同じ */
            gpp[0] = 0x00; gpp[1] = 0x03;
            gpp[2] = 3; gpp[3] = 0;
            gpp[4] = 0x10; gpp[5] = 0x20; gpp[6] = 0x30; gpp[7] = 0;
            gpp[8] = 0x40; gpp[9] = 0x50; gpp[10] = 0x60; gpp[11] = 0;
            gpp[12] = 0x70; gpp[13] = (char)0x80; gpp[14] = (char)0x90; gpp[15] = 0;
            ghp = (void *)CreatePalette((void *)gpp);
            gpdc = (void *)CreateCompatibleDC(NULL);
            SelectPalette((HANDLE)gpdc, (HANDLE)ghp, 0);
            /* DIB の色表: 項目 0=(B30 G20 R10)・項目 1=(B60 G50 R40) — パレットの 0・1 と同じ色 */
            gpbmi[0] = 40; gpbmi[4] = 2; gpbmi[8] = 2; gpbmi[12] = 1; gpbmi[14] = 8;
            /* 項目 0 はパレットの 1 の色 (B60 G50 R40)、項目 1 はパレットの 0 の色 (B30 G20 R10) — 逆転 */
            gpbmi[40] = 0x60; gpbmi[41] = 0x50; gpbmi[42] = 0x40; gpbmi[43] = 0;
            gpbmi[44] = 0x30; gpbmi[45] = 0x20; gpbmi[46] = 0x10; gpbmi[47] = 0;
            gtb[0] = 0;
            gdib = (void *)CreateDIBSection((HANDLE)gpdc, (const void *)gpbmi, 0, gtb, 0, 0);
            SelectObject((HANDLE)gpdc, (HANDLE)gdib);
        }
        for (gi = 0; gi < 40 + 1024; gi = gi + 1) outb[gi] = 0;
        for (gi = 0; gi < 40; gi = gi + 1) outb[gi] = gpbmi[gi];
        for (gi = 0; gi < 16; gi = gi + 1) pix[gi] = 0;
        pix[0] = 0; pix[1] = 1;
        {
            DWORD ret2 = (DWORD)GetDIBits((HANDLE)gpdc, (HANDLE)gdib, 0, 2, (void *)pix, (void *)outb, 1);
            line("getpal.ret", ret2);
        }
        {
            unsigned char *tb2 = outb + 40;
            call_result = (DWORD)tb2[call_args[0] * 2] | ((DWORD)tb2[call_args[0] * 2 + 1] << 8);
        }
        break;
    }
    case 410: {
        /* setdibpal — DIB_PAL_COLORS の SetDIBits。3 項目のパレットを選んだ DC で、
           番号 [3,4,0xffff] (剰余なら 0,1,0) の画素を 8 ビットの DIB に写し、
           色表経由の色を読む。args0 は読む画素 (0-2) */
        static void *sdpdc = 0;
        static void *sdpdib = 0;
        static unsigned char sdpbmi[40 + 1024];
        unsigned char mipix[8];
        unsigned char sdph[40 + 1024];
        int si2;
        if (!sdpdc) {
            unsigned char spal[8 + 12];
            void *shp2;
            void *stb[1];
            for (si2 = 0; si2 < 40 + 1024; si2 = si2 + 1) sdpbmi[si2] = 0;
            spal[0] = 0x00; spal[1] = 0x03;
            spal[2] = 3; spal[3] = 0;
            spal[4] = 0x11; spal[5] = 0x22; spal[6] = 0x33; spal[7] = 0;
            spal[8] = 0x44; spal[9] = 0x55; spal[10] = 0x66; spal[11] = 0;
            spal[12] = 0x77; spal[13] = (char)0x88; spal[14] = (char)0x99; spal[15] = 0;
            shp2 = (void *)CreatePalette((void *)spal);
            sdpdc = (void *)CreateCompatibleDC(NULL);
            SelectPalette((HANDLE)sdpdc, (HANDLE)shp2, 0);
            /* 8 ビットの DIB — 色表はパレットと同じ色 (項目 0-2) */
            sdpbmi[0] = 40; sdpbmi[4] = 4; sdpbmi[8] = 1; sdpbmi[12] = 1; sdpbmi[14] = 8;
            sdpbmi[40] = 0x33; sdpbmi[41] = 0x22; sdpbmi[42] = 0x11; sdpbmi[43] = 0;
            sdpbmi[44] = 0x66; sdpbmi[45] = 0x55; sdpbmi[46] = 0x44; sdpbmi[47] = 0;
            sdpbmi[48] = (char)0x99; sdpbmi[49] = (char)0x88; sdpbmi[50] = 0x77; sdpbmi[51] = 0;
            stb[0] = 0;
            sdpdib = (void *)CreateDIBSection((HANDLE)sdpdc, (const void *)sdpbmi, 0, stb, 0, 0);
            SelectObject((HANDLE)sdpdc, (HANDLE)sdpdib);
        }
        /* メモリ DIB — 番号の形式の色表 [3,4,0xffff] と画素 0,1,2 */
        for (si2 = 0; si2 < 40 + 1024; si2 = si2 + 1) sdph[si2] = 0;
        sdph[0] = 40; sdph[4] = 4; sdph[8] = 1; sdph[12] = 1; sdph[14] = 8;
        sdph[40] = 3; sdph[41] = 0;
        sdph[42] = 4; sdph[43] = 0;
        sdph[44] = (char)0xff; sdph[45] = (char)0xff;
        mipix[0] = 0; mipix[1] = 1; mipix[2] = 2; mipix[3] = 0;
        SetDIBits((HANDLE)sdpdc, (HANDLE)sdpdib, 0, 1, (const void *)mipix, (const void *)sdph, 1);
        /* 画素の生の番号ではなく色を読む — 24 ビットの面へ写して GetPixel は重いので
           GetDIBits で色を逆引きする代わりに、DIB の画素番号そのものを返す。
           番号が写っていれば剰余の検証になる: 画素 0 は表の項目 3%3=0 の色が乗るはず */
        {
            /* DIB セクションの画素を読む — bits の先頭 */
            void *bits3 = 0;
            unsigned char pb[8];
            GetDIBits((HANDLE)sdpdc, (HANDLE)sdpdib, 0, 1, (void *)pb, (void *)sdpbmi, 0);
            (void)bits3;
            call_result = (DWORD)pb[call_args[0]];
        }
        break;
    }
    case 411: {
        /* cdibpal — DIB_PAL_COLORS の CreateDIBPatternBrushPt。8 ビットの packed DIB
           (biClrUsed=2・色表は番号 [0,1]・画素は全部 1) でブラシを作り、32 ビットの面を塗って色を読む。
           画素は u16 読み (44) と RGBQUAD 読み (48) の両方の候補位置に 1 を敷く。
           番号 1 が既定のパレットの 1 (暗い赤) に解決されるなら赤み、黒なら解決なし */
        static unsigned char packed[40 + 1024 + 64];
        static void *targetdc = 0;
        void *hbr;
        void *old;
        int pi;
        if (!targetdc) {
            void *tb2[1];
            unsigned char th[48];
            for (pi = 0; pi < 48; pi = pi + 1) th[pi] = 0;
            th[0] = 40; th[4] = 8; th[8] = 8; th[12] = 1; th[14] = 32;
            tb2[0] = 0;
            targetdc = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)targetdc, (void *)CreateDIBSection((HANDLE)targetdc, (const void *)th, 0, tb2, 0, 0));
            for (pi = 0; pi < 40 + 1024 + 64; pi = pi + 1) packed[pi] = 0;
            packed[0] = 40; packed[4] = 8; packed[8] = 8; packed[12] = 1; packed[14] = 8;
            packed[32] = 2;  /* biClrUsed = 2 */
            /* 色表 — u16 なら [0, 1] が 40-43 に。項目 1 は測定ごとに書き換える */
            packed[40] = 0; packed[41] = 0;
            packed[42] = 1; packed[43] = 0;
            /* 画素 — 44 からも 48 からも読めば全部 1 になるよう広く敷く (行揃えで 8 バイト×8 行) */
            for (pi = 44; pi < 44 + 80; pi = pi + 1) packed[pi] = 1;
        }
        packed[42] = (unsigned char)(call_args[1] & 0xff);
        packed[43] = (unsigned char)((call_args[1] >> 8) & 0xff);
        SetLastError(0x1234);
        hbr = (void *)CreateDIBPatternBrushPt((const void *)packed, 1);
        line("cdibpal.err", (DWORD)GetLastError());
        if (!hbr) {
            call_result = 0;
            break;
        }
        line("cdibpal.brush", 1);
        old = SelectObject((HANDLE)targetdc, (HANDLE)hbr);
        PatBlt((HANDLE)targetdc, 0, 0, 8, 8, 0x00f00021);
        SelectObject((HANDLE)targetdc, old);
        DeleteObject((HANDLE)hbr);
        call_result = (DWORD)GetPixel((HANDLE)targetdc, (int)call_args[0], 0);
        break;
    }
    case 412: {
        /* cdibpaldc — パレットを選んだ DC での解決。番号 1 の画素を塗る。
           カスタムパレットの 1 は緑 (0x0000ff00 ではなく独自の 0x112233) —
           緑なら実現時に DC のパレットで解決、赤みなら既定のパレットで固定 */
        static unsigned char packed2[40 + 1024 + 64];
        static void *targetdc2 = 0;
        void *hbr2;
        void *old2;
        int pi2;
        if (!targetdc2) {
            void *tb3[1];
            unsigned char th3[48];
            unsigned char cpal[8 + 12];
            void *hp3;
            for (pi2 = 0; pi2 < 48; pi2 = pi2 + 1) th3[pi2] = 0;
            th3[0] = 40; th3[4] = 8; th3[8] = 8; th3[12] = 1; th3[14] = 32;
            tb3[0] = 0;
            targetdc2 = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)targetdc2, (void *)CreateDIBSection((HANDLE)targetdc2, (const void *)th3, 0, tb3, 0, 0));
            cpal[0] = 0x00; cpal[1] = 0x03;
            cpal[2] = 3; cpal[3] = 0;
            cpal[4] = 0x11; cpal[5] = 0x22; cpal[6] = 0x33; cpal[7] = 0;
            cpal[8] = 0x44; cpal[9] = 0x55; cpal[10] = 0x66; cpal[11] = 0;
            cpal[12] = 0x77; cpal[13] = (char)0x88; cpal[14] = (char)0x99; cpal[15] = 0;
            hp3 = (void *)CreatePalette((void *)cpal);
            SelectPalette((HANDLE)targetdc2, (HANDLE)hp3, 0);
            for (pi2 = 0; pi2 < 40 + 1024 + 64; pi2 = pi2 + 1) packed2[pi2] = 0;
            packed2[0] = 40; packed2[4] = 8; packed2[8] = 8; packed2[12] = 1; packed2[14] = 8;
            packed2[32] = 2;
            packed2[40] = 0; packed2[41] = 0;
            packed2[42] = 1; packed2[43] = 0;
            for (pi2 = 44; pi2 < 44 + 80; pi2 = pi2 + 1) packed2[pi2] = 1;
        }
        hbr2 = (void *)CreateDIBPatternBrushPt((const void *)packed2, 1);
        old2 = SelectObject((HANDLE)targetdc2, (HANDLE)hbr2);
        PatBlt((HANDLE)targetdc2, 0, 0, 8, 8, 0x00f00021);
        SelectObject((HANDLE)targetdc2, old2);
        DeleteObject((HANDLE)hbr2);
        call_result = (DWORD)GetPixel((HANDLE)targetdc2, 0, 0);
        break;
    }
    case 413: {
        /* dashpos — dashrect の構造判別。64x64 の面を白く塗って中空のブラシと PS_DASH のペンで
           Rectangle — args0/args1 は左と上、args2 は横幅。上辺の画素 (x は左から 32 個) をビット列で。
           位置や幅で上辺の位相が変わるかを測る */
        static void *dcp = 0;
        static const unsigned char bmip[40] = { 40, 0, 0, 0, 64, 0, 0, 0, 64, 0, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 };
        void *penp;
        void *oldp;
        DWORD bits = 0;
        int xi2;
        int left = (int)call_args[0];
        int top = (int)call_args[1];
        int wide = (int)(call_args[2] & 0xffff);
        int high = (int)(call_args[2] >> 16);
        if (high == 0) high = 18;
        if (!dcp) {
            void *bitsp[1];
            void *dibp;
            bitsp[0] = 0;
            dibp = (void *)CreateDIBSection(NULL, (const void *)bmip, 0, bitsp, 0, 0);
            dcp = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)dcp, (HANDLE)dibp);
        }
        PatBlt((HANDLE)dcp, 0, 0, 64, 64, 0x00ff0062u);
        penp = (void *)CreatePen(1, 1, 0);
        oldp = (void *)SelectObject((HANDLE)dcp, (void *)penp);
        SelectObject((HANDLE)dcp, GetStockObject(5));
        Rectangle((HANDLE)dcp, left, top, left + wide, top + high);
        for (xi2 = 0; xi2 < 32; xi2 = xi2 + 1) {
            if (GetPixel((HANDLE)dcp, left + xi2, top) == 0) bits = bits | (1u << xi2);
        }
        SelectObject((HANDLE)dcp, (void *)oldp);
        DeleteObject((void *)penp);
        call_result = bits;
        break;
    }
    case 414: {
        /* dashpoly2 — Polygon の破線。64x64 の面を白く、中空のブラシと PS_DASH のペンで
           三角形 (5,5)-(50,5)-(5,40)。args0: 0=上辺 (x5-36 y5)・1=左辺 (x5 y5-36) のビット列 */
        static void *dptc = 0;
        static const unsigned char bmip2[40] = { 40, 0, 0, 0, 64, 0, 0, 0, 64, 0, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 };
        void *penq;
        void *oldq;
        DWORD bits = 0;
        int xi3;
        long pts[6];
        if (!dptc) {
            void *bitsq[1];
            void *dibq;
            bitsq[0] = 0;
            dibq = (void *)CreateDIBSection(NULL, (const void *)bmip2, 0, bitsq, 0, 0);
            dptc = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)dptc, (HANDLE)dibq);
        }
        PatBlt((HANDLE)dptc, 0, 0, 64, 64, 0x00ff0062u);
        penq = (void *)CreatePen(1, 1, 0);
        oldq = (void *)SelectObject((HANDLE)dptc, (void *)penq);
        SelectObject((HANDLE)dptc, GetStockObject(0));
        pts[0] = 5; pts[1] = 5;
        pts[2] = 50; pts[3] = 5;
        pts[4] = 5; pts[5] = 40;
        Polygon((HANDLE)dptc, (const void *)pts, 3);
        for (xi3 = 0; xi3 < 32; xi3 = xi3 + 1) {
            int px2 = 5, py2 = 5;
            if (call_args[0] == 0) { px2 = 5 + xi3; py2 = 5; }
            if (call_args[0] == 1) { px2 = 5; py2 = 5 + xi3; }
            if (GetPixel((HANDLE)dptc, px2, py2) == 0) bits = bits | (1u << xi3);
        }
        SelectObject((HANDLE)dptc, (void *)oldq);
        DeleteObject((void *)penq);
        call_result = bits;
        break;
    }
    case 415: {
        /*dashopen — 同じ 3 点 (5,5)-(50,5)-(5,40) を Polyline で (閉じない)。
           args0: 0=上辺・1=斜辺の下端の列 (x4-8 y40) — 斜辺の終わりの位相が分かる */
        static void *odc = 0;
        static const unsigned char bmio[40] = { 40, 0, 0, 0, 64, 0, 0, 0, 64, 0, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 };
        void *peno;
        void *oldo;
        DWORD bits = 0;
        int xi4;
        long pts2[6];
        if (!odc) {
            void *bitso[1];
            void *dibo;
            bitso[0] = 0;
            dibo = (void *)CreateDIBSection(NULL, (const void *)bmio, 0, bitso, 0, 0);
            odc = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)odc, (HANDLE)dibo);
        }
        PatBlt((HANDLE)odc, 0, 0, 64, 64, 0x00ff0062u);
        peno = (void *)CreatePen(1, 1, 0);
        oldo = (void *)SelectObject((HANDLE)odc, (void *)peno);
        pts2[0] = 5; pts2[1] = 5;
        pts2[2] = 50; pts2[3] = 5;
        pts2[4] = 5; pts2[5] = 40;
        Polyline((HANDLE)odc, (const void *)pts2, 3);
        for (xi4 = 0; xi4 < 32; xi4 = xi4 + 1) {
            int px3 = 5, py3 = 5;
            if (call_args[0] == 0) { px3 = 5 + xi4; py3 = 5; }
            if (call_args[0] == 1) { px3 = 5 + xi4; py3 = 40; }
            if (GetPixel((HANDLE)odc, px3, py3) == 0) bits = bits | (1u << xi4);
        }
        SelectObject((HANDLE)odc, (void *)oldo);
        DeleteObject((void *)peno);
        call_result = bits;
        break;
    }
    case 416: {
        /* dashpolyr — 軸平行だけの多角形 (2,2)-(39,2)-(39,19)-(2,19) の破線。
           args0: 0=上辺 (x2-33 y2)・1=左辺 (x2 y2-33) — 斜辺の無い会計を隔離 */
        static void *rdc = 0;
        static const unsigned char bmir[40] = { 40, 0, 0, 0, 64, 0, 0, 0, 64, 0, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 };
        void *penr;
        void *oldr;
        DWORD bits = 0;
        int xi5;
        long pts3[8];
        if (!rdc) {
            void *bitsr[1];
            void *dibr;
            bitsr[0] = 0;
            dibr = (void *)CreateDIBSection(NULL, (const void *)bmir, 0, bitsr, 0, 0);
            rdc = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)rdc, (HANDLE)dibr);
        }
        PatBlt((HANDLE)rdc, 0, 0, 64, 64, 0x00ff0062u);
        penr = (void *)CreatePen(1, 1, 0);
        oldr = (void *)SelectObject((HANDLE)rdc, (void *)penr);
        SelectObject((HANDLE)rdc, GetStockObject(0));
        pts3[0] = 2; pts3[1] = 2;
        pts3[2] = 39; pts3[3] = 2;
        pts3[4] = 39; pts3[5] = 19;
        pts3[6] = 2; pts3[7] = 19;
        Polygon((HANDLE)rdc, (const void *)pts3, 4);
        for (xi5 = 0; xi5 < 32; xi5 = xi5 + 1) {
            int px4 = 2, py4 = 2;
            if (call_args[0] == 0) { px4 = 2 + xi5; py4 = 2; }
            if (call_args[0] == 1) { px4 = 2; py4 = 2 + xi5; }
            if (GetPixel((HANDLE)rdc, px4, py4) == 0) bits = bits | (1u << xi5);
        }
        SelectObject((HANDLE)rdc, (void *)oldr);
        DeleteObject((void *)penr);
        call_result = bits;
        break;
    }
    case 417: {
        /* dashcont — 先に LineTo で 5 画素引いてから多角形を描く。
           多角形が DC の位相に続くなら上辺は 13on から、位相 0 始めなら 18on から。
           args0: 0=多角形の上辺 (x2-33 y2)・1=更に折れ線を引いたときの最初の 32 画素 */
        static void *cdc2 = 0;
        static const unsigned char bmic[40] = { 40, 0, 0, 0, 64, 0, 0, 0, 64, 0, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 };
        void *penc;
        void *oldc;
        DWORD bits = 0;
        int xi6;
        long pts4[8];
        long pts5[4];
        if (!cdc2) {
            void *bitsc[1];
            void *dibc;
            bitsc[0] = 0;
            dibc = (void *)CreateDIBSection(NULL, (const void *)bmic, 0, bitsc, 0, 0);
            cdc2 = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)cdc2, (HANDLE)dibc);
        }
        PatBlt((HANDLE)cdc2, 0, 0, 64, 64, 0x00ff0062u);
        penc = (void *)CreatePen(1, 1, 0);
        oldc = (void *)SelectObject((HANDLE)cdc2, (void *)penc);
        SelectObject((HANDLE)cdc2, GetStockObject(0));
        MoveToEx((HANDLE)cdc2, 50, 50, 0);
        LineTo((HANDLE)cdc2, 55, 50);
        pts4[0] = 2; pts4[1] = 2;
        pts4[2] = 39; pts4[3] = 2;
        pts4[4] = 39; pts4[5] = 19;
        pts4[6] = 2; pts4[7] = 19;
        Polygon((HANDLE)cdc2, (const void *)pts4, 4);
        if (call_args[0] == 0) {
            for (xi6 = 0; xi6 < 32; xi6 = xi6 + 1) {
                if (GetPixel((HANDLE)cdc2, 2 + xi6, 2) == 0) bits = bits | (1u << xi6);
            }
        }
        if (call_args[0] == 1) {
            /* 多角形の後の折れ線 — 多角形が位相を進めるならずれる */
            pts5[0] = 2; pts5[1] = 40;
            pts5[2] = 60; pts5[3] = 40;
            Polyline((HANDLE)cdc2, (const void *)pts5, 2);
            for (xi6 = 0; xi6 < 32; xi6 = xi6 + 1) {
                if (GetPixel((HANDLE)cdc2, 2 + xi6, 40) == 0) bits = bits | (1u << xi6);
            }
        }
        SelectObject((HANDLE)cdc2, (void *)oldc);
        DeleteObject((void *)penc);
        call_result = bits;
        break;
    }
    case 418: {
        /* xthread — 別スレッドの窓への操作: args0 は操作の番号 */
        static char xtbuf[32];
        DWORD xr = 0;
        switch (call_args[0]) {
        case 0: xr = (DWORD)GetDC((void *)xhwnd); break;
        case 1: xr = (DWORD)GetWindowTextLengthA((void *)xhwnd); break;
        case 2: {
            int xi;
            for (xi = 0; xi < 32; xi = xi + 1) xtbuf[xi] = 0;
            xr = (DWORD)GetWindowTextA((void *)xhwnd, xtbuf, 32);
            line("xthread.text", (DWORD)(xtbuf[0] | (xtbuf[1] << 8)));
            break;
        }
        case 3: xr = (DWORD)SetWindowTextA((void *)xhwnd, "y"); break;
        case 4: xr = (DWORD)InvalidateRect((void *)xhwnd, 0, 1); break;
        case 5: xr = (DWORD)SetWindowPos((void *)xhwnd, 0, 0, 0, 50, 50, 0x0016); break;
        case 6: xr = (DWORD)SetCapture((void *)xhwnd); ReleaseCapture(); break;
        case 7: xr = (DWORD)SetTimer((void *)xhwnd, 1, 100, 0); break;
        case 8: xr = (DWORD)SendMessageA((void *)xhwnd, 0x000e, 0, 0); break;
        default: xr = 0xdead0000; break;
        }
        call_result = xr;
        break;
    }

    case 400: {
        /* sdipal — DIB_PAL_COLORS のメモリ DIB を 24 ビットの面へ StretchDIBits。
           パレットは 3 項目。表の番号は [0,1,2,3,4,0xffff] — 剰余なら 0,1,2,0,1,0 になる。
           args0 は読む画素の x (0-5)。返り値はその画素の色 (GetPixel) */
        static void *sdidest = 0;
        static unsigned char sdibmi[40 + 512 + 16];
        static unsigned char sdipix[16];
        if (!sdidest) {
            unsigned char spl[8 + 12];
            void *shp;
            void *sbmp;
            int si;
            for (si = 0; si < 40 + 512 + 16; si = si + 1) sdibmi[si] = 0;
            spl[0] = 0x00; spl[1] = 0x03;
            spl[2] = 3; spl[3] = 0;
            /* entry0=(0x11,0x22,0x33) entry1=(0x44,0x55,0x66) entry2=(0x77,0x88,0x99) — RGB 順 */
            spl[4] = 0x11; spl[5] = 0x22; spl[6] = 0x33; spl[7] = 0;
            spl[8] = 0x44; spl[9] = 0x55; spl[10] = 0x66; spl[11] = 0;
            spl[12] = 0x77; spl[13] = (char)0x88; spl[14] = (char)0x99; spl[15] = 0;
            shp = (void *)CreatePalette((void *)spl);
            sdidest = (void *)CreateCompatibleDC(NULL);
            sbmp = (void *)CreateCompatibleBitmap((HANDLE)screendc, 8, 8);
            sbmp = (void *)CreateCompatibleBitmap((HANDLE)screendc, 8, 8);
            SelectObject((HANDLE)sdidest, (HANDLE)sbmp);
            SelectPalette((HANDLE)sdidest, (HANDLE)shp, 0);
            /* メモリ DIB: 8 ビット 6x1。表は u16 の番号 [0,1,2,3,4,0xffff] */
            sdibmi[0] = 40; sdibmi[4] = 6; sdibmi[8] = 1; sdibmi[12] = 1; sdibmi[14] = 8;
            sdibmi[40 + 0] = 0; sdibmi[40 + 1] = 0;
            sdibmi[40 + 2] = 1; sdibmi[40 + 3] = 0;
            sdibmi[40 + 4] = 2; sdibmi[40 + 5] = 0;
            sdibmi[40 + 6] = 3; sdibmi[40 + 7] = 0;
            sdibmi[40 + 8] = 4; sdibmi[40 + 9] = 0;
            sdibmi[40 + 10] = (char)0xff; sdibmi[40 + 11] = (char)0xff;
            /* 画素: 0,1,2,3,4,5 (bottom-up の 1 行 — 4 バイト揃えで 8 バイト) */
            for (si = 0; si < 16; si = si + 1) sdipix[si] = 0;
            sdipix[0] = 0; sdipix[1] = 1; sdipix[2] = 2; sdipix[3] = 3; sdipix[4] = 4; sdipix[5] = 5;
            StretchDIBits((HANDLE)sdidest, 0, 0, 6, 1, 0, 0, 6, 1,
                (const void *)sdipix, (const void *)sdibmi, 1, 0x00cc0020);
        }
        call_result = (DWORD)GetPixel((HANDLE)sdidest, (int)call_args[0], 0);
        break;
    }
    case 397: {
        /* SetDIBits — 色の装置ビットマップ (画面と互換) へ有効な見出しで */
        call_result = (DWORD)SetDIBits((HANDLE)screendc, (HANDLE)screenbmp, 0, 1, (const void *)(pages + 0x300), (const void *)call_args[1], 0);
        break;
    }
    case 398: {
        /* dibpalnul — NULL の DC で DIB_PAL_COLORS の DIB を作る。色表の最初の項目を読む */
        static unsigned char bmi_n[40 + 512];
        unsigned char quad2[4];
        void *bits_n[1];
        void *dib_n;
        void *nuldc;
        int ni;
        for (ni = 0; ni < 40 + 512; ni = ni + 1) bmi_n[ni] = 0;
        bmi_n[0] = 40; bmi_n[4] = 4; bmi_n[8] = 4; bmi_n[12] = 1; bmi_n[14] = 8;
        bmi_n[40 + 2] = 1;
        bits_n[0] = 0;
        dib_n = (void *)CreateDIBSection(NULL, (const void *)bmi_n, 1, bits_n, 0, 0);
        if (!dib_n) {
            call_result = 0xdead0000 | (GetLastError() & 0xffff);
            break;
        }
        nuldc = (void *)CreateCompatibleDC(NULL);
        SelectObject((HANDLE)nuldc, (HANDLE)dib_n);
        quad2[0] = 0x78; quad2[1] = 0x78; quad2[2] = 0x78; quad2[3] = 0x78;
        GetDIBColorTable((HANDLE)nuldc, 0, 1, (void *)quad2);
        call_result = (DWORD)quad2[0] | ((DWORD)quad2[1] << 8) | ((DWORD)quad2[2] << 16);
        break;
    }
    case 300: call_result = (DWORD)CreateSolidBrush(call_args[0]); break;
    case 301: call_result = (DWORD)SetTextColor((HANDLE)dc, call_args[0]); break;
    case 302: call_result = (DWORD)SetBkColor((HANDLE)dc, call_args[0]); break;
    case 324:
        {
            static void *mondc = 0;
            void *hb;
            DWORD bits;
            int px;
            int row;
            if (!mondc) {
                void *monobmp = CreateBitmap(16, 16, 1, 1, NULL);
                mondc = (void *)CreateCompatibleDC(NULL);
                SelectObject(mondc, monobmp);
            }
            PatBlt(mondc, 0, 0, 16, 16, 0x00000042);
            hb = (void *)CreateHatchBrush((int)call_args[0], call_args[1]);
            SelectObject(mondc, hb);
            PatBlt(mondc, 0, 0, 16, 16, 0x00f00021);
            for (row = 0; row < 4; row = row + 1) {
                char name[24];
                bits = 0;
                for (px = 0; px < 8; px = px + 1) {
                    if (GetPixel(mondc, px, row)) bits |= 1u << px;
                }
                name[0] = 'h'; name[1] = 'm'; name[2] = '.';
                name[3] = 'r'; name[4] = (char)('0' + row); name[5] = 0;
                line(name, bits);
            }
            call_result = 1;
        }
        break;
    case 325:
        {
            static void *mondc2 = 0;
            void *hb2;
            DWORD packed;
            int px2;
            int row2;
            if (!mondc2) {
                void *monobmp2 = CreateBitmap(16, 16, 1, 1, NULL);
                mondc2 = (void *)CreateCompatibleDC(NULL);
                SelectObject(mondc2, monobmp2);
            }
            PatBlt(mondc2, 0, 0, 16, 16, 0x00000042);
            hb2 = (void *)CreateSolidBrush(call_args[0]);
            SelectObject(mondc2, hb2);
            PatBlt(mondc2, 0, 0, 16, 16, 0x00f00021);
            packed = 0;
            for (row2 = 0; row2 < 4; row2 = row2 + 1) {
                for (px2 = 0; px2 < 8; px2 = px2 + 1) {
                    if (GetPixel(mondc2, px2, row2)) packed |= 1u << (row2 * 8 + px2);
                }
            }
            line("sm.rows03", packed);
            packed = 0;
            for (row2 = 4; row2 < 8; row2 = row2 + 1) {
                for (px2 = 0; px2 < 8; px2 = px2 + 1) {
                    if (GetPixel(mondc2, px2, row2)) packed |= 1u << ((row2 - 4) * 8 + px2);
                }
            }
            line("sm.rows47", packed);
            call_result = 1;
        }
        break;
    case 343:
        {
            /* 白黒のビットマップへのビットマップのブラシ — 2x2 の 32 ビット DIB:
               (0,0)=赤・(1,0)=緑・(0,1)=青・(1,1)=白。8 行のパターンを読む */
            static void *mondc3 = 0;
            static unsigned char dib[40 + 16];
            void *hb3;
            DWORD packed;
            int px3;
            int row3;
            int i3;
            if (!mondc3) {
                void *monobmp3 = CreateBitmap(16, 16, 1, 1, NULL);
                mondc3 = (void *)CreateCompatibleDC(NULL);
                SelectObject(mondc3, monobmp3);
                for (i3 = 0; i3 < 56; i3 = i3 + 1) dib[i3] = 0;
                dib[0] = 40;
                dib[4] = 2;
                dib[6] = 0;
                dib[8] = 2;
                dib[10] = 0;
                dib[12] = 1;
                dib[14] = 32;
                /* bottom-up: 行 0 (メモリの後ろ) は y=0。画素は BGRA */
                /* y=1 の行 (メモリの先): (0,1)=青 (0,1)=青のつもり — x 順 */
                dib[40] = 0xff; dib[41] = 0; dib[42] = 0; dib[43] = 0;      /* (0,1) 青 */
                dib[44] = 0xff; dib[45] = 0xff; dib[46] = 0xff; dib[47] = 0; /* (1,1) 白 */
                /* y=0 の行: 赤・緑 */
                dib[48] = 0; dib[49] = 0; dib[50] = 0xff; dib[51] = 0;      /* (0,0) 赤 */
                dib[52] = 0; dib[53] = 0xff; dib[54] = 0; dib[55] = 0;      /* (1,0) 緑 */
            }
            PatBlt(mondc3, 0, 0, 16, 16, 0x00000042);
            hb3 = (void *)CreateDIBPatternBrushPt(dib, 0);
            SelectObject(mondc3, hb3);
            PatBlt(mondc3, 0, 0, 16, 16, 0x00f00021);
            packed = 0;
            for (row3 = 0; row3 < 4; row3 = row3 + 1) {
                for (px3 = 0; px3 < 8; px3 = px3 + 1) {
                    if (GetPixel(mondc3, px3, row3)) packed |= 1u << (row3 * 8 + px3);
                }
            }
            line("bm.rows03", packed);
            packed = 0;
            for (row3 = 4; row3 < 8; row3 = row3 + 1) {
                for (px3 = 0; px3 < 8; px3 = px3 + 1) {
                    if (GetPixel(mondc3, px3, row3)) packed |= 1u << ((row3 - 4) * 8 + px3);
                }
            }
            line("bm.rows47", packed);
            SelectObject(mondc3, (void *)GetStockObject(4));
            DeleteObject(hb3);
            call_result = 1;
        }
        break;
    case 344:
        {
            /* 選択したままのブラシを DeleteObject — 戻り値と、その後の PatBlt の成否 */
            static void *seldc = 0;
            void *sb;
            DWORD del;
            if (!seldc) {
                seldc = (void *)CreateCompatibleDC(NULL);
            }
            sb = (void *)CreateSolidBrush(0x000000ff);
            SelectObject(seldc, sb);
            del = (DWORD)DeleteObject(sb);
            line("delsel.ret", del);
            line("delsel.blt", (DWORD)PatBlt(seldc, 0, 0, 4, 4, 0x00f00021));
            line("delsel.reselect", (DWORD)SelectObject(seldc, sb));
            call_result = del;
        }
        break;
    case 345:
        {
            /* 選択したままのビットマップを DeleteObject — 戻り値と、その後の描画 */
            static void *bmpdc = 0;
            void *bb;
            DWORD del;
            if (!bmpdc) {
                bmpdc = (void *)CreateCompatibleDC(NULL);
            }
            /* CreateCompatibleBitmap は「既定でないビットマップを選んだ DC」を嫌う — 新しい DC から作る */
            {
                void *srcdc = (void *)CreateCompatibleDC(NULL);
                bb = (void *)CreateCompatibleBitmap(srcdc, 8, 8);
                DeleteDC(srcdc);
            }
            SelectObject(bmpdc, bb);
            del = (DWORD)DeleteObject(bb);
            line("delselbmp.ret", del);
            line("delselbmp.setpx", (DWORD)SetPixel(bmpdc, 0, 0, 0x00ff0000));
            line("delselbmp.reselect", (DWORD)(SelectObject(bmpdc, bb) != 0));
            /* 判別: 選択を外してから選び直せるか — 遅延削除なら失敗、無操作なら成功 */
            {
                void *srcdc2 = (void *)CreateCompatibleDC(NULL);
                void *other = (void *)CreateCompatibleBitmap(srcdc2, 4, 4);
                SelectObject(bmpdc, other);
                line("delselbmp.reselect2", (DWORD)SelectObject(bmpdc, bb) != 0);
                SelectObject(bmpdc, other);
                line("delselbmp.del3", (DWORD)DeleteObject(bb));
                line("delselbmp.type3", (DWORD)GetObjectType(bb));
                DeleteObject(other);
                DeleteDC(srcdc2);
            }
            line("delselbmp.type", (DWORD)GetObjectType(bb));
            line("delselbmp.del2", (DWORD)DeleteObject(bb));
            line("delselbmp.type2", (DWORD)GetObjectType(bb));
            call_result = del;
        }
        break;
    case 346:
        {
            /* 選択したままのパレットを DeleteObject */
            static void *paldc = 0;
            void *hp2;
            DWORD del;
            struct { unsigned short v; unsigned short n; unsigned char e[4]; } pl;
            if (!paldc) {
                paldc = (void *)CreateCompatibleDC(NULL);
            }
            pl.v = 0x300; pl.n = 1;
            pl.e[0] = 0xff; pl.e[1] = 0; pl.e[2] = 0; pl.e[3] = 0;
            hp2 = (void *)CreatePalette((void *)&pl);
            SelectPalette(paldc, hp2, 0);
            del = (DWORD)DeleteObject(hp2);
            line("delselpal.ret", del);
            line("delselpal.reselect", (DWORD)SelectPalette(paldc, hp2, 0));
            call_result = del;
        }
        break;
    case 347:
        {
            /* GetFileVersionInfoA の書けない入れ物 — 実機は access violation と思われる */
            static char ownexe[280];
            DWORD handle = 0;
            DWORD size;
            own_path(ownexe);
            size = GetFileVersionInfoSizeA(ownexe, &handle);
            line("fv.size", size);
            line("fv.handle", handle);
            if (size) {
                line("fv.badbuf", (DWORD)GetFileVersionInfoA(ownexe, 0, size, (void *)1));
            }
        }
        break;
    case 348:
        {
            /* 制御: 書ける入れ物なら TRUE — 大きさは size と同じ */
            static unsigned char vbuf[4096];
            static char ownexe[280];
            DWORD handle = 0;
            DWORD size;
            own_path(ownexe);
            size = GetFileVersionInfoSizeA(ownexe, &handle);
            if (size && size <= 4096) {
                DWORD r = (DWORD)GetFileVersionInfoA(ownexe, 0, size, vbuf);
                line("fvctrl.ret", r);
                line("fvctrl.lasterr", (DWORD)GetLastError());
            }
        }
        break;
    case 349:
        {
            /* 版の情報の大きさの違う入れ物 — 少し大きい/小さい場合の規則 */
            static unsigned char vbuf2[4096];
            static char ownexe[280];
            DWORD handle = 0;
            DWORD size;
            own_path(ownexe);
            size = GetFileVersionInfoSizeA(ownexe, &handle);
            if (size && size + 0x100 <= 4096) {
                line("fvsz.exact", (DWORD)GetFileVersionInfoA(ownexe, 0, size, vbuf2));
                line("fvsz.exacterr", (DWORD)GetLastError());
                line("fvsz.bigger", (DWORD)GetFileVersionInfoA(ownexe, 0, size + 0x100, vbuf2));
                line("fvsz.biggererr", (DWORD)GetLastError());
                line("fvsz.smaller", (DWORD)GetFileVersionInfoA(ownexe, 0, size - 1, vbuf2));
                line("fvsz.smallererr", (DWORD)GetLastError());
                /* 資源の長さの境界を探る — size は資源の 2 倍+4 と思われるので半分付近を掃引 */
                {
                    DWORD half = (size - 4) / 2;
                    line("fvsz.halfm1", (DWORD)GetFileVersionInfoA(ownexe, 0, half - 1, vbuf2));
                    line("fvsz.halfm1err", (DWORD)GetLastError());
                    line("fvsz.half", (DWORD)GetFileVersionInfoA(ownexe, 0, half, vbuf2));
                    line("fvsz.halfp1", (DWORD)GetFileVersionInfoA(ownexe, 0, half + 1, vbuf2));
                    line("fvsz.tiny", (DWORD)GetFileVersionInfoA(ownexe, 0, 4, vbuf2));
                    line("fvsz.tinyerr", (DWORD)GetLastError());
                    line("fvsz.zero", (DWORD)GetFileVersionInfoA(ownexe, 0, 0, vbuf2));
                    line("fvsz.zeroerr", (DWORD)GetLastError());
                    {
                        /* 成功したとき先頭に書かれる wLength — 96 で測る */
                        unsigned short wlen = 0;
                        DWORD r;
                        vbuf2[0] = 0xcc; vbuf2[1] = 0xcc;
                        r = (DWORD)GetFileVersionInfoA(ownexe, 0, 96, vbuf2);
                        wlen = (unsigned short)(vbuf2[0] | (vbuf2[1] << 8));
                        line("fvsz.wlen96", (r << 16) | wlen);
                        vbuf2[0] = 0xcc; vbuf2[1] = 0xcc;
                        r = (DWORD)GetFileVersionInfoA(ownexe, 0, size, vbuf2);
                        wlen = (unsigned short)(vbuf2[0] | (vbuf2[1] << 8));
                        line("fvsz.wlenfull", (r << 16) | wlen);
                    }
                    {
                        static DWORD sizes[10];
                        int i;
                        sizes[0] = 90; sizes[1] = 92; sizes[2] = 94; sizes[3] = 95;
                        sizes[4] = 96; sizes[5] = 100; sizes[6] = 128; sizes[7] = 200;
                        sizes[8] = 316; sizes[9] = 400;
                        for (i = 0; i < 10; i = i + 1) {
                            DWORD r;
                            DWORD wl;
                            DWORD err;
                            vbuf2[0] = 0xcc; vbuf2[1] = 0xcc;
                            SetLastError(0x1234);
                            r = (DWORD)GetFileVersionInfoA(ownexe, 0, sizes[i], vbuf2);
                            err = (DWORD)GetLastError();
                            wl = (DWORD)(vbuf2[0] | (vbuf2[1] << 8));
                            line("fvsz.swlen", (sizes[i] << 24) | (r << 16) | wl);
                            line("fvsz.swerr", (sizes[i] << 24) | (err & 0xffff));
                        }
                    }
                }
            }
        }
        break;
    case 350:
        {
            /* VerQueryValueA の読めない入れ物 — アドレス 1 を読む */
            DWORD v = 0, vl = 0;
            line("vqv.badread", (DWORD)VerQueryValueA((void *)1, "\\", &v, &vl));
        }
        break;
    case 351:
        {
            /* timeGetDevCaps の書けない入れ物 */
            line("tgdc.ctrl", (DWORD)timeGetDevCaps((void *)(pages + 0x600), 8));
            line("tgdc.bad", (DWORD)timeGetDevCaps((void *)1, 8));
        }
        break;
    case 352:
        {
            /* SHGetSpecialFolderPathA の書けない入れ物 (CSIDL_PERSONAL=5) */
            line("shsp.ctrl", (DWORD)SHGetSpecialFolderPathA(NULL, (char *)(pages + 0x600), 5, 0));
            line("shsp.bad", (DWORD)SHGetSpecialFolderPathA(NULL, (char *)1, 5, 0));
        }
        break;
    case 353:
        {
            /* CopyAcceleratorTableA の書けない入れ物 */
            void *acc = (void *)LoadAcceleratorsA(NULL, "SAKEACC");
            line("cacc.table", (DWORD)acc != 0);
            if (acc) {
                static unsigned char abuf[64];
                line("cacc.ctrl", (DWORD)CopyAcceleratorTableA(acc, abuf, 4));
                line("cacc.bad", (DWORD)CopyAcceleratorTableA(acc, (void *)1, 4));
            }
        }
        break;
    case 303: call_result = (DWORD)CreateHatchBrush(2, call_args[0]); break;
    case 304: call_result = SetPixel((HANDLE)dc, 0, 0, call_args[0]); break;
    case 298:
        {
            DWORD got;
            int zi;
            for (zi = 0; zi < 16; zi = zi + 1) pages[0x6c0 + zi] = 0x55;
            got = (DWORD)GetDIBColorTable((HANDLE)dc, 0, 2, (void *)(pages + 0x6c0));
            line("dibctm.count", got);
            line("dibctm.e0", *(DWORD *)(pages + 0x6c0));
            line("dibctm.e1", *(DWORD *)(pages + 0x6c4));
            call_result = got;
        }
        break;
    case 289: call_result = (DWORD)GetDIBits((HANDLE)dc, (HANDLE)bmp, 0, 0, NULL, (void *)call_args[1], (unsigned int)call_args[2]); break;
    case 290: call_result = (DWORD)GetDIBits((HANDLE)dc, (HANDLE)screenbmp, 0, 0, NULL, (void *)call_args[1], (unsigned int)call_args[2]); break;
    case 291:
        {
            int zi;
            DWORD got;
            for (zi = 0; zi < 64; zi = zi + 1) pages[0x600 + zi] = 0;
            pages[0x600] = 40;
            got = (DWORD)GetDIBits((HANDLE)dc, (HANDLE)bmp, 0, 0, NULL, (void *)(pages + 0x600), 0);
            line("qmono.size", *(DWORD *)(pages + 0x600));
            line("qmono.width", *(DWORD *)(pages + 0x604));
            line("qmono.height", *(DWORD *)(pages + 0x608));
            line("qmono.bitcount", *(DWORD *)(pages + 0x60c));
            line("qmono.compression", *(DWORD *)(pages + 0x610));
            line("qmono.image", *(DWORD *)(pages + 0x614));
            line("qmono.used", *(DWORD *)(pages + 0x620));
            line("qmono.table0", *(DWORD *)(pages + 0x628));
            line("qmono.table1", *(DWORD *)(pages + 0x62c));
            line("qmono.masks0", *(DWORD *)(pages + 0x628));
            call_result = got;
        }
        break;
    case 293:
        {
            int zi;
            DWORD got;
            for (zi = 0; zi < 64; zi = zi + 1) pages[0x680 + zi] = 0;
            pages[0x680] = 40;
            got = (DWORD)GetDIBits((HANDLE)dc, (HANDLE)screenbmp, 0, 0, NULL, (void *)(pages + 0x680), (unsigned int)call_args[2]);
            call_result = got;
        }
        break;
    case 292:
        {
            int zi;
            DWORD got;
            for (zi = 0; zi < 64; zi = zi + 1) pages[0x640 + zi] = 0;
            pages[0x640] = 40;
            got = (DWORD)GetDIBits((HANDLE)dc, (HANDLE)screenbmp, 0, 0, NULL, (void *)(pages + 0x640), 0);
            line("qscr.size", *(DWORD *)(pages + 0x640));
            line("qscr.width", *(DWORD *)(pages + 0x644));
            line("qscr.height", *(DWORD *)(pages + 0x648));
            line("qscr.bitcount", *(DWORD *)(pages + 0x64c));
            line("qscr.compression", *(DWORD *)(pages + 0x650));
            line("qscr.image", *(DWORD *)(pages + 0x654));
            line("qscr.used", *(DWORD *)(pages + 0x660));
            line("qscr.mask_r", *(DWORD *)(pages + 0x668));
            line("qscr.mask_g", *(DWORD *)(pages + 0x66c));
            line("qscr.mask_b", *(DWORD *)(pages + 0x670));
            call_result = got;
        }
        break;
    case 150: call_result = (DWORD)Polyline((HANDLE)call_args[0], (const void *)(pages + 0x800), 4); break;
    case 151: call_result = (DWORD)PolyBezierTo((HANDLE)call_args[0], (const void *)(pages + 0x800), 4); break;
    case 152: call_result = (DWORD)GdiAlphaBlend((HANDLE)call_args[0], 0, 0, 2, 2, (HANDLE)dc, 0, 0, 2, 2, 0x00010000); break;
    case 153: call_result = (DWORD)GdiTransparentBlt((HANDLE)call_args[0], 0, 0, 2, 2, (HANDLE)dc, 0, 0, 2, 2, 0); break;
    case 155: call_result = (DWORD)GetClipBox((HANDLE)call_args[0], (void *)(pages + 0x20)); break;
    case 156: call_result = (DWORD)GetCharWidth32A((HANDLE)call_args[0], 65, 65, (void *)(pages + 0x20)); break;
    case 157: call_result = (DWORD)GetCharABCWidthsA((HANDLE)call_args[0], 65, 65, (void *)(pages + 0x20)); break;
    case 158: call_result = (DWORD)GetTextMetricsA((HANDLE)call_args[0], (void *)(pages + 0x20)); break;
    case 159: call_result = (DWORD)GetTextExtentPoint32A((HANDLE)call_args[0], "ab", 2, (void *)(pages + 0x20)); break;
    case 160: call_result = (DWORD)GetTextExtentExPointA((HANDLE)call_args[0], "ab", 2, 100, NULL, NULL, (void *)(pages + 0x20)); break;
    case 161: call_result = (DWORD)SelectObject((HANDLE)call_args[0], brush2); break;
    case 162: call_result = (DWORD)SetBrushOrgEx((HANDLE)call_args[0], 1, 1, (void *)(pages + 0x20)); break;
    case 163: call_result = (DWORD)SetGraphicsMode((HANDLE)call_args[0], 2); break;
    case 165: call_result = (DWORD)GetDeviceGammaRamp((HANDLE)call_args[0], (void *)(pages + 0x20)); break;
    case 166: call_result = (DWORD)GetDIBColorTable((HANDLE)call_args[0], 0, 1, (void *)(pages + 0x20)); break;
    case 168: call_result = (DWORD)CreateCompatibleBitmap((HANDLE)call_args[0], 2, 2); break;
    case 169: call_result = (DWORD)SetDIBColorTable((HANDLE)call_args[0], 0, 1, (void *)(pages + 0x300)); break;
    case 170: call_result = (DWORD)StretchDIBits((HANDLE)call_args[0], 0, 0, 2, 2, 0, 0, 2, 2, (const void *)(pages + 0x300), (const void *)(pages + 0xd00), 0, 0xcc0020); break;
    case 171: call_result = (DWORD)SetDIBitsToDevice((HANDLE)call_args[0], 0, 0, 2, 2, 0, 0, 0, 2, (const void *)(pages + 0x300), (const void *)(pages + 0xd00), 0); break;
    case 172: call_result = (DWORD)GdiGradientFill((HANDLE)call_args[0], (void *)(pages + 0x300), 2, (void *)(pages + 0x380), 1, 0); break;
    case 173: call_result = (DWORD)EnumFontFamiliesExA((HANDLE)call_args[0], (void *)(pages + 0x300), (void *)enumfont_cb, 0, 0); break;
    case 70: call_result = (DWORD)LoadKeyboardLayoutA((LPCSTR)call_args[0], 0); break;
    case 71: call_result = (DWORD)GetKeyboardState((void *)call_args[0]); break;
    case 66: call_result = (DWORD)GetTextExtentExPointA((HANDLE)dc, "ab", 2, 100, (void *)(pages + 0x24), NULL, (void *)call_args[0]); break;
    case 67: call_result = (DWORD)GetTextExtentExPointA((HANDLE)dc, "ab", 2, 100, NULL, (void *)call_args[0], (void *)(pages + 0x20)); break;
    case 46: call_result = (DWORD)CompareStringA(0x409, 0, (LPCSTR)call_args[0], 1, (LPCSTR)call_args[1], 1); break;
    case 47: call_result = (DWORD)lstrcpynA((char *)call_args[0], (LPCSTR)call_args[1], 8); break;
    case 48: call_result = (DWORD)GetKeyboardLayoutNameA((char *)call_args[0]); break;
    case 49: call_result = (DWORD)GetLocaleInfoA(0x409, 0x1001, (char *)call_args[0], 32); break;
    case 50: {
        /* GetVersionExA — 構造体の大きさを先に書く */
        DWORD *osvi = (DWORD *)(pages + 0xa00);
        osvi[0] = 148;
        call_result = (DWORD)GetVersionExA((void *)call_args[0]);
        break;
    }
    case 51: call_result = (DWORD)CreateEventA(NULL, 0, 0, (LPCSTR)call_args[0]); break;
    case 52: call_result = (DWORD)MultiByteToWideChar(0, 0, (LPCSTR)call_args[0], 1, (void *)call_args[1], 4); break;
    case 53: call_result = (DWORD)WideCharToMultiByte(0, 0, (const void *)(pages + 0x940), 2, (void *)call_args[0], 4, NULL, NULL); break;
    case 54: call_result = (DWORD)OemToCharA((LPCSTR)call_args[0], (char *)call_args[1]); break;
    case 55: call_result = (DWORD)OemToCharBuffA((LPCSTR)call_args[0], (char *)call_args[1], 2); break;
    case 56: call_result = (DWORD)CharLowerA((char *)call_args[0]); break;
    case 58: call_result = (DWORD)CoCreateGuid((void *)call_args[0]); break;
    case 59: call_result = (DWORD)GetRegionData((HANDLE)call_args[0], 256, (void *)call_args[1]); break;
    case 60: call_result = (DWORD)FindFirstFileA((LPCSTR)call_args[0], (void *)call_args[1]); break;
    case 61: call_result = (DWORD)SystemParametersInfoA(0x30, 0, (void *)call_args[0], 0); break;
    case 62: call_result = (DWORD)GetDIBits((HANDLE)call_args[0], (HANDLE)bmp, 0, 1, (void *)(pages + 0x300), (void *)call_args[1], 0); break;
    case 63: call_result = (DWORD)SetDIBits((HANDLE)call_args[0], (HANDLE)bmp, 0, 1, (const void *)(pages + 0x300), (const void *)call_args[1], 0); break;
    case 64: call_result = (DWORD)GetDIBColorTable((HANDLE)call_args[0], 0, 1, (void *)call_args[1]); break;
    case 65: call_result = (DWORD)GetWindowRect(GetForegroundWindow(), (void *)call_args[0]); break;
    case 98:
        /* ハーネスの検証: 縁の文字列を素直に読む — 例外にならず 'a' が読めるはず */
        call_result = *(volatile char *)call_args[0];
        break;
    case 99:
        /* ハーネスの検証: 番地 1 を素直に読む — 必ず例外になる */
        call_result = *(volatile DWORD *)1;
        break;
    case 100:
        /* ハーネスの検証: NOACCESS のページを素直に読む — 必ず例外になる */
        call_result = *(volatile char *)call_args[0];
        break;
    default: call_result = 0xdead; break;
    }
}

static long WINAPI probe_wndproc(void *wnd, DWORD msg, DWORD wp, long lp) {
    return DefWindowProcA(wnd, msg, wp, lp);
}

/* 別スレッドの窓の測定 — ワーカーが窓を作ってメッセージを汲み、本線から操作する */
static DWORD WINAPI xthread_main(void *unused) {
    unsigned char m[28];
    (void)unused;
    xhwnd = (DWORD)CreateWindowExA(0, "mbcoop", "x", 0x80000000u, 0, 0, 100, 100, 0, 0, (void *)hmself, 0);
    SetEvent(xready);
    for (;;) {
        if (!GetMessageA((void *)m, 0, 0, 0)) break;
        DispatchMessageA((void *)m);
    }
    return 0;
}

static void measure(const char *name, DWORD kind, DWORD a0, DWORD a1, DWORD a2) {
    Registration frame;
    DWORD escaped;
    caught_code = 0;
    caught_where = 0;
    caught_mem = 0;
    call_kind = kind;
    call_args[0] = a0;
    call_args[1] = a1;
    call_args[2] = a2;
    SetLastError(0x1234u);
    put(name);
    escaped = attempt(&frame, on_bad, body);
    if (escaped) {
        line(" caught", caught_code);
        line(" mem", caught_mem);
        line(" ip", caught_where);
    } else {
        line(" ret", call_result);
        line(" error", GetLastError());
    }
}

/* 2 ページの確保で、2 ページ目を NOACCESS にする。有効なページの末尾のアドレスを返す。 */
static void *bmp;
static void *hpal;
static char *readonly_page;
static DWORD freed_ok;

static char *pages3;

static void setup_pages(void) {
    DWORD old;
    pages = (char *)VirtualAlloc(NULL, 0x2000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    VirtualProtect(pages + 0x1000, 0x1000, PAGE_NOACCESS, &old);
    guarded_page_end = pages + 0x1000;
    pages2 = (char *)VirtualAlloc(NULL, 0x2000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    VirtualProtect(pages2 + 0x1000, 0x1000, PAGE_NOACCESS, &old);
    guarded_page_end2 = pages2 + 0x1000;
    readonly_page = (char *)VirtualAlloc(NULL, 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    readonly_page[0] = 1;
    VirtualProtect(readonly_page, 0x1000, 0x02 /* PAGE_READONLY */, &old);
    pages3 = (char *)VirtualAlloc(NULL, 0x10000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
}

void entry(void) {
    DWORD freed;
    char *edge;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("membad: start\r\n");

    setup_pages();
    line("pages", (DWORD)pages);

    /* 解放済みの番地 */
    {
        char *tmp = (char *)VirtualAlloc(NULL, 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
        freed = (DWORD)tmp;
        freed_ok = (DWORD)VirtualFree(tmp, 0, MEM_RELEASE);
    }
    line("free_ok", freed_ok);
    line("ropage", (DWORD)readonly_page);

    /* 入力の文字列は誰も書かない領域 2 の中盤に置く (出力の測定が頁の末尾を汚すので、
       縁の置き場は入力と出力で分ける) */
    edge = pages2 + 0x800;
    edge[0] = 'a';
    edge[1] = 'b';
    edge[2] = 0;
    {
        static const char path_body[] = { 67, 92, 87, 105, 110, 100, 111, 119, 115, 92, 107, 101, 114, 110, 101, 108, 51, 50, 46, 100, 108, 108, 0 };
        static const char unc_body[] = { 92, 92, 115, 101, 114, 118, 101, 114, 92, 120, 46, 100, 108, 108, 0 };
        int pi;
        for (pi = 0; pi < (int)sizeof(path_body); pi = pi + 1) pages2[0xd00 + pi] = path_body[pi];
        for (pi = 0; pi < (int)sizeof(unc_body); pi = pi + 1) pages2[0xd40 + pi] = unc_body[pi];
    }
    {
        int ov;
        for (ov = 0; ov < 3; ov = ov + 1) {
        pages2[0x900 + ov] = edge[ov];
        pages2[0x980 + ov] = edge[ov];
        pages2[0xa00 + ov] = edge[ov];
    }
    }
    /* 縁またぎ: 第 2 の領域の最後のバイトが 'x' で、0 は読めないページにある */
    *(guarded_page_end2 - 1) = 'x';

    GetSystemMetrics(0);
    measure("selftest.read1", 99, 0, 0, 0);
    measure("selftest.edge_read", 98, (DWORD)(guarded_page_end - 3), 0, 0);
    measure("selftest.guard_read", 100, (DWORD)guarded_page_end, 0, 0);

    /* GetFileAttributesA — 文字列の読み */
    measure("attr.null", 1, 0, 0, 0);
    measure("attr.one", 1, 1, 0, 0);
    measure("attr.freed", 1, freed, 0, 0);
    measure("attr.edge_ok", 1, (DWORD)edge, 0, 0);
    measure("attr.edge_nonul", 1, (DWORD)(guarded_page_end2 - 1), 0, 0);

    /* lstrlenA — CRT でない kernel32 の素直な読み */
    measure("lstrlen.null", 3, 0, 0, 0);
    measure("lstrlen.one", 3, 1, 0, 0);
    measure("lstrlen.edge_ok", 3, (DWORD)edge, 0, 0);
    measure("lstrlen.edge_nonul", 3, (DWORD)(guarded_page_end2 - 1), 0, 0);

    /* cwd を固定する — 環境ごとの深さの差が curdir/fullpath の長さに混ざるのを除く */
    SetCurrentDirectoryA("C:\\Windows");

    /* GetCurrentDirectoryA — 出力の書き */
    measure("curdir.null", 2, 0, 0, 0);
    measure("curdir.one", 2, 1, 0, 0);
    measure("curdir.freed", 2, freed, 0, 0);
    measure("curdir.edge", 2, (DWORD)(guarded_page_end - 4), 0, 0);
    measure("curdir.readonly", 2, (DWORD)readonly_page, 0, 0);

    /* GetFullPathNameA — 名前は有効で出力先が縁 */
    measure("fullpath.control", 7, (DWORD)"ab", 260, (DWORD)pages);
    measure("fullpath.edge_out", 7, (DWORD)"ab", 260, (DWORD)(guarded_page_end - 4));
    measure("fullpath.out_null", 7, (DWORD)"ab", 260, 0);

    {
        /* 単位 xform を pages に置く: {1,0,0,1,0,0} float */
        float *xf = (float *)pages;
        xf[0] = 1.0f; xf[1] = 0.0f; xf[2] = 0.0f; xf[3] = 1.0f; xf[4] = 0.0f; xf[5] = 0.0f;
        xf[6] = 1.0f; xf[7] = 0.0f; xf[8] = 0.0f; xf[9] = 1.0f; xf[10] = 0.0f; xf[11] = 0.0f;
    }
    /* CombineTransform — 入力 2 つと出力 */
    measure("xform.in_null", 4, (DWORD)pages, 0, (DWORD)pages);
    measure("xform.in_freed", 4, (DWORD)pages, freed, (DWORD)pages);
    measure("xform.out_null", 4, 0, (DWORD)pages, (DWORD)pages);
    measure("xform.out_freed", 4, freed, (DWORD)pages, (DWORD)pages);
    measure("xform.in_edge", 4, (DWORD)pages, (DWORD)(guarded_page_end - 8), (DWORD)pages);
    measure("xform.out_edge", 4, (DWORD)(guarded_page_end - 8), (DWORD)pages, (DWORD)pages);
    measure("xform.out_readonly", 4, (DWORD)readonly_page, (DWORD)pages, (DWORD)pages);
    measure("xform.control", 4, (DWORD)pages, (DWORD)pages, (DWORD)pages);

    /* GetViewportExtEx — メモリ DC で出力先だけ変える */
    dc = CreateCompatibleDC(NULL);
    brush = CreateSolidBrush(0);
    rgn = CreateRectRgn(0, 0, 10, 10);

    /* DirectDraw — COM の this の検証の台 */
    {
        static const unsigned char IID_DD7_BYTES[16] = {0xc0, 0x5e, 0xe6, 0x15, 0x9c, 0x3b, 0xd2, 0x11, 0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b};
        int ci;
        long hr;
        dd7 = 0;
        hr = DirectDrawCreateEx(NULL, &dd7, IID_DD7_BYTES, NULL);
        line("ddcreate", (DWORD)hr);
        line("dd7", (DWORD)dd7);
        mixerOpen(&hmixer, 0, 0, 0, 0);
        line("hmixer", (DWORD)hmixer);
        {
            /* IID_IDirect3D7 = f5049e77-4861-11d2-a407-00a0c90629a8 */
            static const unsigned char IID_D3D7_BYTES[16] = {0x77, 0x9e, 0x04, 0xf5, 0x61, 0x48, 0xd2, 0x11, 0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8};
            DWORD *vt = dd7 ? *(DWORD **)dd7 : 0;
            long (WINAPI *qi)(void *, const void *, void **) = vt ? (long (WINAPI *)(void *, const void *, void **))vt[0] : 0;
            d3d7 = 0;
            if (qi) qi(dd7, IID_D3D7_BYTES, &d3d7);
            line("d3d7", (DWORD)d3d7);
        }
        for (ci = 0; ci < 16; ci = ci + 1) {
            pages[0xc00 + ci] = (char)IID_DD7_BYTES[ci];
        }
        /* DDSURFACEDESC2 — size 124 */
        {
            DWORD *desc = (DWORD *)(pages + 0xc20);
            desc[0] = 124;
        }
        /* 主面を作る — 協調レベルが要る */
        if (dd7) {
            DWORD *vtbl = *(DWORD **)dd7;
            long (WINAPI *setcoop)(void *, void *, DWORD) = (long (WINAPI *)(void *, void *, DWORD))vtbl[20];
            long (WINAPI *createsurf)(void *, void *, void **, void *) = (long (WINAPI *)(void *, void *, void **, void *))vtbl[6];
            long hr2;
            setcoop(dd7, NULL, 8);
            {
                static const DWORD desc_bits[31] = {124, 0x21, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0};
                /* caps (28 番目の語) = DDSCAPS_PRIMARYSURFACE (0x200) — flags 0x21 = CAPS|HEIGHT? — 簡単に caps だけ */
                DWORD dbuf[31];
                int di;
                for (di = 0; di < 31; di = di + 1) {
                    dbuf[di] = 0;
                }
                dbuf[0] = 124;
                dbuf[1] = 0x1;
                dbuf[26] = 0x200;
                (void)desc_bits;
                surf = 0;
                hr2 = createsurf(dd7, dbuf, &surf, NULL);
                line("createsurf", (DWORD)hr2);
                line("surf", (DWORD)surf);
                /* vtable をスナップショット — 後続の測定がメモリを汚しても呼べるように */
                {
                    int vi;
                    DWORD *v7 = *(DWORD **)dd7;
                    for (vi = 0; vi < 31; vi = vi + 1) {
                        ddvt[vi] = v7[vi];
                    }
                    if (surf) {
                        DWORD *vs = *(DWORD **)surf;
                        for (vi = 0; vi < 40; vi = vi + 1) {
                            surfvt[vi] = vs[vi];
                        }
                    }
                }
            }
        }
    }
    /* DirectSound — 音のオブジェクトの this の検証の台 */
    {
        long dshr;
        ds8 = 0;
        dshr = DirectSoundCreate(NULL, &ds8, NULL);
        line("dscreate", (DWORD)dshr);
        line("ds8", (DWORD)ds8);
        *(DWORD *)(pages + 0xc60) = 0x100;
        if (ds8) {
            int vi;
            DWORD *vs = *(DWORD **)ds8;
            for (vi = 0; vi < 12; vi = vi + 1) {
                dsvt[vi] = vs[vi];
            }
        }
    }
    {
        /* SECURITY_ATTRIBUTES — length=12・残りは 0 */
        *(DWORD *)(pages + 0x600) = 12;
    }
    {
        /* ExtCreateRegion の対照 — RGNDATAHEADER (dwSize=32・iType=1・nCount=1・nRgnSize=16) + RECT */
        *(DWORD *)(pages + 0x500) = 32;
        *(DWORD *)(pages + 0x504) = 1;
        *(DWORD *)(pages + 0x508) = 1;
        *(DWORD *)(pages + 0x50c) = 16;
        *(DWORD *)(pages + 0x514) = 1;
        *(DWORD *)(pages + 0x518) = 1;
        *(DWORD *)(pages + 0x51c) = 3;
        *(DWORD *)(pages + 0x520) = 3;
        *(DWORD *)(pages + 0x524) = 1;
        *(DWORD *)(pages + 0x528) = 1;
        *(DWORD *)(pages + 0x52c) = 3;
        *(DWORD *)(pages + 0x530) = 3;
    }
    brush2 = CreateSolidBrush(0);
    rgn2 = CreateRectRgn(0, 0, 10, 10);
    /* 既定の 1 ビットのビットマップのままだと描画系が測れないので、色のビットマップを選ぶ */
    bmp = CreateCompatibleBitmap(dc, 16, 16);
    SelectObject(dc, bmp);
    {
        /* DIB セクション — 32 ビット 16x16 (bmih は後で pages に仕込むが、ここでは静的なものを使う) */
        static const unsigned char bmih32[40] = { 40, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 };
        void *bits_out[1];
        bits_out[0] = 0;
        dibsec = (void *)CreateDIBSection((HANDLE)dc, (const void *)bmih32, 0, bits_out, 0, 0);
        colordc = (void *)CreateCompatibleDC(NULL);
        SelectObject((HANDLE)colordc, (HANDLE)dibsec);
        {
            /* 背景の色の測定用 — 16x16 の 32 ビット DIB セクション */
            static const unsigned char bmih16[40] = { 40, 0, 0, 0, 16, 0, 0, 0, 16, 0, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 };
            void *bits16[1];
            void *dib16;
            bits16[0] = 0;
            dib16 = (void *)CreateDIBSection((HANDLE)dc, (const void *)bmih16, 0, bits16, 0, 0);
            colordc2 = (void *)CreateCompatibleDC(NULL);
            SelectObject((HANDLE)colordc2, (HANDLE)dib16);
        }
        screendc = GetDC(NULL);
        screenbmp = CreateCompatibleBitmap(screendc, 16, 16);
        freshdc = CreateCompatibleDC(NULL);
    }
    {
        /* BITMAPINFOHEADER: 大きさ 40・幅 2・高さ 2・1 面・32 ビット */
        static const unsigned char bmih[40] = { 40, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 1, 0, 32, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0 };
        int bi;
        for (bi = 0; bi < 40; bi = bi + 1) pages[0xd00 + bi] = (char)bmih[bi];
        /* BITMAPV4HEADER (大きさ 108) と BITMAPV5HEADER (124) — 40 バイトの見出しと同じ内容で */
        for (bi = 0; bi < 40; bi = bi + 1) pages[0xd40 + bi] = (char)bmih[bi];
        pages[0xd40] = 108;
        for (bi = 0; bi < 40; bi = bi + 1) pages[0xd80 + bi] = (char)bmih[bi];
        pages[0xd80] = 124;
          /* BITMAPCOREHEADER: 大きさ 12・2x2・24 ビット */
        for (bi = 0; bi < 12; bi = bi + 1) pages[0xdc0 + bi] = 0;
        pages[0xdc0] = 12;
        pages[0xdc4] = 2; pages[0xdc6] = 2;
        for (bi = 0; bi < 40; bi = bi + 1) {
            pages[0xe00 + bi] = (char)bmih[bi];
            pages[0xe40 + bi] = (char)bmih[bi];
            pages[0xe80 + bi] = (char)bmih[bi];
            pages[0xec0 + bi] = (char)bmih[bi];
        }
        pages[0xe00] = 0; pages[0xe01] = 0; pages[0xe02] = 0; pages[0xe03] = 0;
        pages[0xe40] = 4; pages[0xe41] = 0; pages[0xe42] = 0; pages[0xe43] = 0;
        pages[0xe80] = 44; pages[0xe81] = 0; pages[0xe82] = 0; pages[0xe83] = 0;
        pages[0xec0] = 0xff; pages[0xec1] = 0xff; pages[0xec2] = 0xff; pages[0xec3] = 0xff;
        {
            static const unsigned char sizes[8] = {8, 16, 20, 30, 39, 41, 100, 110};
            int si;
            int base;
            for (si = 0; si < 8; si = si + 1) {
                char *where;
                if (si < 4) {
                    base = 0xf00 + si * 0x40;
                    for (bi = 0; bi < 40; bi = bi + 1) pages[base + bi] = (char)bmih[bi];
                    pages[base] = (char)sizes[si];
                    pages[base + 1] = 0; pages[base + 2] = 0; pages[base + 3] = 0;
                } else {
                    base = 0xa40 + (si - 4) * 0x40;
                    where = pages2 + base;
                    for (bi = 0; bi < 40; bi = bi + 1) where[bi] = (char)bmih[bi];
                    where[0] = (char)sizes[si];
                    where[1] = 0; where[2] = 0; where[3] = 0;
            }
            {
                int bi2;
                for (bi2 = 0; bi2 < 40; bi2 = bi2 + 1) {
                    pages2[0xb40 + bi2] = (char)bmih[bi2];
                    pages2[0xb80 + bi2] = (char)bmih[bi2];
                    pages2[0xbc0 + bi2] = (char)bmih[bi2];
                }
                pages2[0xb40] = (char)249; pages2[0xb41] = 0; pages2[0xb42] = 0; pages2[0xb43] = 0;
                pages2[0xb80] = (char)252; pages2[0xb81] = 0; pages2[0xb82] = 0; pages2[0xb83] = 0;
                pages2[0xbc0] = (char)254; pages2[0xbc1] = 0; pages2[0xbc2] = 0; pages2[0xbc3] = 0;
                }
            }
        }
        pages[0xdc8] = 1; pages[0xdca] = 24;
    }
    {
        /* LOGPALETTE: 版 0x300・1 項目 */
        unsigned char plpal[8 + 4];
        plpal[0] = 0x00; plpal[1] = 0x03;
        plpal[2] = 1; plpal[3] = 0;
        plpal[4] = 0x10; plpal[5] = 0x20; plpal[6] = 0x30; plpal[7] = 0;
        hpal = CreatePalette(plpal);
    }
    {
        /* LOGPALETTE: 版 0x300・1 項目 */
        unsigned char plpal[8 + 4];
        plpal[0] = 0x00; plpal[1] = 0x03;
        plpal[2] = 1; plpal[3] = 0;
        plpal[4] = 0x10; plpal[5] = 0x20; plpal[6] = 0x30; plpal[7] = 0;
        hpal = CreatePalette(plpal);
    }
    line("dc", (DWORD)dc);
    measure("vpext.null", 5, (DWORD)dc, 0, 0);
    measure("vpext.freed", 5, (DWORD)dc, freed, 0);
    measure("vpext.edge", 5, (DWORD)dc, (DWORD)(guarded_page_end - 4), 0);
    measure("vpext.readonly", 5, (DWORD)dc, (DWORD)readonly_page, 0);

    {
        /* 有効な矩形 [1,1,2,2] を pages + 0x40 に置く */
        DWORD *rc = (DWORD *)(pages + 0x40);
        rc[0] = 1; rc[1] = 1; rc[2] = 2; rc[3] = 2;
    }

    /* CopyRect — 出力と入力 */
    measure("copyr.out_null", 8, 0, (DWORD)(pages + 0x40), 0);
    measure("copyr.out_ro", 8, (DWORD)readonly_page, (DWORD)(pages + 0x40), 0);
    measure("copyr.out_edge", 8, (DWORD)(guarded_page_end - 8), (DWORD)(pages + 0x40), 0);
    measure("copyr.in_null", 8, (DWORD)pages, 0, 0);
    measure("copyr.in_ro_edge", 8, (DWORD)pages, (DWORD)(guarded_page_end - 8), 0);

    /* InflateRect — 読み書き同じ場所 */
    measure("infl.null", 9, 0, 0, 0);
    measure("infl.ro", 9, (DWORD)readonly_page, 0, 0);
    measure("infl.edge", 9, (DWORD)(guarded_page_end - 8), 0, 0);

    /* SetRect — 書くだけ */
    measure("setr.null", 10, 0, 0, 0);
    measure("setr.ro", 10, (DWORD)readonly_page, 0, 0);
    measure("setr.edge", 10, (DWORD)(guarded_page_end - 8), 0, 0);

    /* IsRectEmpty — 読みだけ */
    measure("isempty.null", 11, 0, 0, 0);
    measure("isempty.edge", 11, (DWORD)(guarded_page_end - 8), 0, 0);

    /* EqualRect — 読み 2 つ */
    measure("equalr.a_null", 12, 0, (DWORD)(pages + 0x40), 0);
    measure("equalr.b_edge", 12, (DWORD)(pages + 0x40), (DWORD)(guarded_page_end - 8), 0);

    /* FillRect — 読みだけ (書かない) */

    /* GetClientRect — 出力 (ウィンドウ 0 は無効だが出力検証の順序が見える) */
    measure("clientr.ro", 14, 0, (DWORD)readonly_page, 0);

    /* GetTextExtentPoint32A — 文字列の読みと出力 */
    measure("tep.out_null", 15, (DWORD)dc, (DWORD)edge, 0);
    measure("tep.out_ro", 15, (DWORD)dc, (DWORD)edge, (DWORD)readonly_page);
    measure("tep.in_null", 15, (DWORD)dc, 0, (DWORD)pages);
    measure("tepin.len1", 419, (DWORD)dc, 0, 1);
    measure("tepin.len2", 419, (DWORD)dc, 0, 2);
    measure("tepin.len3", 419, (DWORD)dc, 0, 3);
    measure("tepin.len4", 419, (DWORD)dc, 0, 4);
    measure("tepin.len8", 419, (DWORD)dc, 0, 8);
    measure("tepin.at1len4", 419, (DWORD)dc, 1, 4);

    /* GetTextMetricsA — 出力 */
    measure("tm.out_ro", 16, (DWORD)dc, (DWORD)readonly_page, 0);

    /* AdjustWindowRect — RECT の読み書き */
    measure("awr.null", 6, 0, 0, 0);
    measure("awr.freed", 6, freed, 0, 0);
    measure("awr.edge", 6, (DWORD)(guarded_page_end - 8), 0, 0);
    measure("awr.readonly", 6, (DWORD)readonly_page, 0x00cf0000, 0);
    measure("awr.ones", 6, 1, 0x00cf0000, 0);




    /* GetObjectA — 出力 (ブラシの LOGBRUSH は 16 バイトだけど大きく渡す) */
    measure("getobj.out_null", 18, (DWORD)GetStockObject(4), 0, 0);
    measure("getobj.out_ro", 18, (DWORD)GetStockObject(4), (DWORD)readonly_page, 0);
    measure("getobj.out_edge", 18, (DWORD)GetStockObject(4), (DWORD)(guarded_page_end - 8), 0);

    /* GetCharWidth32A — 出力 */
    measure("gcw.out_null", 20, (DWORD)dc, 0, 0);
    measure("gcw.out_ro", 20, (DWORD)dc, (DWORD)readonly_page, 0);

    /* CharLowerA — その場の読み書き (文字列) */
    measure("clower.null", 21, 0, 0, 0);
    measure("clower.one", 21, 1, 0, 0);
    measure("clower.edge_ok", 21, (DWORD)edge, 0, 0);

    /* GetKeyboardState — 256 バイトの出力 */

    /* Polygon — 点の列の読み (有効な 3 点は pages + 0x50) */
    {
        DWORD *pts = (DWORD *)(pages + 0x800);
        pts[0] = 0; pts[1] = 0; pts[2] = 10; pts[3] = 0; pts[4] = 0; pts[5] = 10;
        /* pages + 0x940 に wide の "A" */
        ((unsigned short *)pages)[0x4a0] = 0x41;
        ((unsigned short *)pages)[0x4a1] = 0;
        pages[0x9b0] = 'A';
        pages[0x9b1] = 'B';
        pages[0x9b2] = 0;
        {
            const char *soft = "Software";
            int si;
            for (si = 0; si < 9; si = si + 1) {
                pages[0x9d0 + si] = soft[si];
            }
        }
        {
            const char *dir = "ffdir";
            const char *pat = "ffdir\\*";
            const char *file = "ffdir\\f.txt";
            int fi;
            for (fi = 0; fi < 5; fi = fi + 1) {
                pages[0xb00 + fi] = dir[fi];
            }
            pages[0xb05] = 0;
            for (fi = 0; fi < 8; fi = fi + 1) {
                pages[0xb08 + fi] = pat[fi];
            }
            pages[0xb10] = 0;
            CreateDirectoryA(dir, NULL);
            {
                HANDLE hf = CreateFileA(file, 0x40000000, 0, NULL, 2, 0x80, NULL);
                if (hf != (HANDLE)-1) {
                    CloseHandle(hf);
                }
            }
        }
        {
            /* 名前の無い道筋の測定のパス — pages + 0xd00 以降 */
            static const char p_dot[] = ".";
            static const char p_dir[] = "ffdir";
            static const char p_file[] = "ffdir\f.txt";
            static const char p_root[] = "C:\\";
            static const char p_missing[] = "ffdir\\missing";
            {
                int pi;
                for (pi = 0; pi <= 1; pi = pi + 1) pages2[0x300 + pi] = p_dot[pi];
                for (pi = 0; pi <= 5; pi = pi + 1) pages2[0x310 + pi] = p_dir[pi];
                for (pi = 0; pi <= 11; pi = pi + 1) pages2[0x320 + pi] = p_file[pi];
                for (pi = 0; pi <= 3; pi = pi + 1) pages2[0x330 + pi] = p_root[pi];
                for (pi = 0; pi <= 13; pi = pi + 1) pages2[0x340 + pi] = p_missing[pi];
            }
        }
        {
            /* コロンとデバイスの名前 — pages + 0xc00 以降 */
            static const char stream_name[] = "ffdir/f.txt:str";
            static const char nul_name[] = "NUL";
            static const char con_name[] = "CON";
            static const char com1_name[] = "COM1";
            static const char lpt9_name[] = "lpt9.txt";
            static const char nultxt_name[] = "nul.txt";
            int ci;
            for (ci = 0; ci < (int)sizeof(stream_name); ci = ci + 1) pages2[0x700 + ci] = stream_name[ci];
            for (ci = 0; ci < (int)sizeof(nul_name); ci = ci + 1) pages2[0x720 + ci] = nul_name[ci];
            for (ci = 0; ci < (int)sizeof(con_name); ci = ci + 1) pages2[0x740 + ci] = con_name[ci];
            for (ci = 0; ci < (int)sizeof(com1_name); ci = ci + 1) pages2[0x760 + ci] = com1_name[ci];
            for (ci = 0; ci < (int)sizeof(lpt9_name); ci = ci + 1) pages2[0x780 + ci] = lpt9_name[ci];
            for (ci = 0; ci < (int)sizeof(nultxt_name); ci = ci + 1) pages2[0x7a0 + ci] = nultxt_name[ci];
        }
        {
            /* アトムの名前の計測用 — pages2 に (pages は残りが少ない) */
            static const char digits_only[] = "12345";
            static const char hash_digits[] = "#12345";
            static const char hash_zero[] = "#0";
            static const char hash_zerozero[] = "#007";
            static const char hash_long[] = "#123456";
            static const char high_bytes[] = "abc ";
            int ai;
            for (ai = 0; ai < (int)sizeof(digits_only); ai = ai + 1) pages2[0x100 + ai] = digits_only[ai];
            for (ai = 0; ai < (int)sizeof(hash_digits); ai = ai + 1) pages2[0x110 + ai] = hash_digits[ai];
            for (ai = 0; ai < (int)sizeof(hash_zero); ai = ai + 1) pages2[0x120 + ai] = hash_zero[ai];
            for (ai = 0; ai < (int)sizeof(hash_zerozero); ai = ai + 1) pages2[0x130 + ai] = hash_zerozero[ai];
            for (ai = 0; ai < (int)sizeof(hash_long); ai = ai + 1) pages2[0x140 + ai] = hash_long[ai];
            for (ai = 0; ai < (int)sizeof(high_bytes); ai = ai + 1) pages2[0x150 + ai] = high_bytes[ai];
            /* 256 バイトと 300 バイトの名前 */
            for (ai = 0; ai < 256; ai = ai + 1) pages2[0x200 + ai] = 'a';
            pages2[0x200 + 256] = 0;
            {
            static const char arrow_str[] = "#32512";
            static const char ibeam_str[] = "#32513";
            static const char bad_str[] = "hello";
            static const char empty_str[] = "";
            for (ai = 0; ai < (int)sizeof(arrow_str); ai = ai + 1) pages2[0xd80 + ai] = arrow_str[ai];
            for (ai = 0; ai < (int)sizeof(ibeam_str); ai = ai + 1) pages2[0xda0 + ai] = ibeam_str[ai];
            for (ai = 0; ai < (int)sizeof(bad_str); ai = ai + 1) pages2[0xdc0 + ai] = bad_str[ai];
            for (ai = 0; ai < (int)sizeof(empty_str); ai = ai + 1) pages2[0xde0 + ai] = empty_str[ai];
        }
        for (ai = 0; ai < 300; ai = ai + 1) pages2[0x400 + ai] = 'b';
            pages2[0x400 + 300] = 0;
        }
        {
            /* 33000 バイトの名前 — pages3 に */
            int ni;
            for (ni = 0; ni < 33000; ni = ni + 1) pages3[ni] = 'n';
            pages3[33000] = 0;
        }
        {
            int rni;
            for (rni = 0; rni < 255; rni = rni + 1) pages2[0x500 + rni] = 'r';
            pages2[0x500 + 255] = 0;
            for (rni = 0; rni < 300; rni = rni + 1) pages2[0x500 + 0x120 + rni] = 's';
            pages2[0x500 + 0x120 + 300] = 0;
        }
        /* pages + 0x40 に矩形 (0,0)-(8,8) */
        {
            DWORD *rc = (DWORD *)(pages + 0x40);
            rc[0] = 0; rc[1] = 0; rc[2] = 8; rc[3] = 8;
        }
    }
    measure("poly.in_null", 23, (DWORD)dc, 0, 0);
    measure("poly.in_edge", 23, (DWORD)dc, (DWORD)(guarded_page_end - 8), 0);

    /* FillRgn — 領域とブラシは有効 */
    {
        HANDLE rgn = CreateRectRgn(0, 0, 10, 10);
        line("rgn", (DWORD)rgn);
        measure("fillrgn.control", 24, (DWORD)dc, (DWORD)rgn, (DWORD)GetStockObject(4));
    }

    /* GetClipBox — 矩形の出力 */
    measure("clipbox.null", 25, (DWORD)dc, 0, 0);
    measure("clipbox.ro", 25, (DWORD)dc, (DWORD)readonly_page, 0);
    measure("clipbox.edge", 25, (DWORD)dc, (DWORD)(guarded_page_end - 8), 0);


    /* 追加の測定 — 野性のポインタと制御 */
    measure("poly.in_one", 23, (DWORD)dc, 1, 0);
    measure("tm.out_null", 16, (DWORD)dc, 0, 0);
    measure("tm.out_edge", 16, (DWORD)dc, (DWORD)(guarded_page_end - 8), 0);
    measure("tep.control", 15, (DWORD)dc, (DWORD)edge, (DWORD)(pages + 0x30));
    measure("tm.control", 16, (DWORD)dc, (DWORD)(pages + 0x30), 0);
    measure("clipbox.control", 25, (DWORD)dc, (DWORD)(pages + 0x30), 0);
    measure("gcw.control", 20, (DWORD)dc, (DWORD)(pages + 0x30), 0);
    measure("getobj.control", 18, (DWORD)GetStockObject(4), (DWORD)(pages + 0x30), 0);
    measure("getobj.out_one", 18, (DWORD)GetStockObject(4), 1, 0);
    measure("poly.control", 23, (DWORD)dc, (DWORD)(pages + 0x800), 0);
    HANDLE rgn2 = CreateRectRgn(0, 0, 10, 10);
    /* FillRect — 制御と野性 */
    measure("fillr.control", 13, (DWORD)dc, (DWORD)(pages + 0x40), (DWORD)GetStockObject(4));
    measure("fillr.in_one", 13, (DWORD)dc, 1, (DWORD)GetStockObject(4));
    measure("fillr.ro", 13, (DWORD)dc, (DWORD)readonly_page, (DWORD)GetStockObject(4));

    /* FrameRect — 矩形の読み */
    measure("framer.control", 29, (DWORD)dc, (DWORD)(pages + 0x40), (DWORD)GetStockObject(4));
    measure("framer.null", 29, (DWORD)dc, 0, (DWORD)GetStockObject(4));
    measure("framer.edge", 29, (DWORD)dc, (DWORD)(guarded_page_end - 8), (DWORD)GetStockObject(4));
    measure("framer.in_one", 29, (DWORD)dc, 1, (DWORD)GetStockObject(4));

    /* InvertRect — 矩形の読み */
    measure("invertr.control", 30, (DWORD)dc, (DWORD)(pages + 0x40), 0);
    measure("invertr.null", 30, (DWORD)dc, 0, 0);
    measure("invertr.edge", 30, (DWORD)dc, (DWORD)(guarded_page_end - 8), 0);
    measure("invertr.in_one", 30, (DWORD)dc, 1, 0);

    /* CreateRectRgnIndirect — 矩形の読み */
    measure("crri.control", 31, (DWORD)(pages + 0x40), 0, 0);
    measure("crri.null", 31, 0, 0, 0);
    measure("crri.edge", 31, (DWORD)(guarded_page_end - 8), 0, 0);
    measure("crri.in_one", 31, 1, 0, 0);

    /* GetRgnBox — 矩形の出力 */
    measure("rgnbox.control", 32, (DWORD)rgn2, (DWORD)(pages + 0x40), 0);
    measure("rgnbox.null", 32, (DWORD)rgn2, 0, 0);
    measure("rgnbox.ro", 32, (DWORD)rgn2, (DWORD)readonly_page, 0);
    measure("rgnbox.edge", 32, (DWORD)rgn2, (DWORD)(guarded_page_end - 8), 0);

    /* RectVisible — 矩形の読み */
    measure("rectvis.control", 33, (DWORD)dc, (DWORD)(pages + 0x40), 0);
    measure("rectvis.null", 33, (DWORD)dc, 0, 0);
    measure("rectvis.edge", 33, (DWORD)dc, (DWORD)(guarded_page_end - 8), 0);
    measure("rectvis.in_one", 33, (DWORD)dc, 1, 0);
    measure("rectvis.ro", 33, (DWORD)dc, (DWORD)readonly_page, 0);
    measure("extrgn.null", 233, 0, 0, 0);
    measure("extrgn.wild", 233, 1, 0, 0);
    measure("extrgn.edge", 233, (DWORD)(guarded_page_end - 4), 0, 0);
    measure("extrgn.control", 233, (DWORD)(pages + 0x500), 0, 0);

    /* ExtCreateRegion — データの読み */
    measure("extcr.null", 34, 0, 0, 0);
    measure("extcr.edge", 34, (DWORD)(guarded_page_end - 8), 0, 0);



    /* テキスト描画 — sake の Unsupported (既定フォントの描画) で止まるので後ろに */
    measure("textout.in_null", 17, (DWORD)dc, 0, 0);
    measure("textout.in_one", 17, (DWORD)dc, 1, 0);
    measure("exttextout.in_null", 26, (DWORD)dc, 0, 0);

    unsigned short atom = GlobalAddAtomA("membad");
    /* RectInRegion — 矩形の読み */
    measure("rectinrgn.control", 35, (DWORD)rgn2, (DWORD)(pages + 0x40), 0);
    measure("rectinrgn.null", 35, (DWORD)rgn2, 0, 0);
    measure("rectinrgn.edge", 35, (DWORD)rgn2, (DWORD)(guarded_page_end - 8), 0);
    measure("rectinrgn.in_one", 35, (DWORD)rgn2, 1, 0);

    /* CharNextA — 文字列の読み */
    measure("charnext.null", 36, 0, 0, 0);
    measure("charnext.in_one", 36, 1, 0, 0);
    measure("charnext.edge_ok", 36, (DWORD)edge, 0, 0);

    /* CharLowerBuffA — その場の読み書き */
    measure("clowerbuf.null", 37, 0, 0, 0);
    measure("clowerbuf.in_one", 37, 1, 0, 0);
    measure("clowerbuf.ro", 37, (DWORD)readonly_page, 0, 0);

    /* GetCPInfo — 出力 */
    measure("cpinfo.null", 38, 0, 0, 0);
    measure("cpinfo.ro", 38, (DWORD)readonly_page, 0, 0);
    measure("cpinfo.edge", 38, (DWORD)(guarded_page_end - 8), 0, 0);
    measure("cpinfo.control", 38, (DWORD)(pages + 0x910), 0, 0);

    /* CreateMutexA — 名前の読み */
    measure("mutex.null", 39, 0, 0, 0);
    measure("mutex.in_one", 39, 1, 0, 0);
    measure("mutex.edge_ok", 39, (DWORD)edge, 0, 0);

    /* RegOpenKeyExA — 名前の読み */

    /* GetTextFaceA — 出力 */
    measure("textface.null", 41, (DWORD)dc, 0, 0);
    measure("textface.ro", 41, (DWORD)dc, (DWORD)readonly_page, 0);
    measure("textface.edge", 41, (DWORD)dc, (DWORD)(guarded_page_end - 8), 0);
    measure("textface.control", 41, (DWORD)dc, (DWORD)(pages + 0x920), 0);

    /* GlobalGetAtomNameA — 出力 (atom は control で作る) */
    measure("atomname.null", 42, atom, 0, 0);
    measure("atomname.ro", 42, atom, (DWORD)readonly_page, 0);
    measure("atomname.control", 42, atom, (DWORD)(pages + 0x990), 0);

    /* GetProcessAffinityMask — 2 つの出力 */
    measure("affinity.null1", 43, 0, (DWORD)(pages + 0x930), 0);
    measure("affinity.null2", 43, (DWORD)(pages + 0x930), 0, 0);
    measure("affinity.ro1", 43, (DWORD)readonly_page, (DWORD)(pages + 0x930), 0);
    measure("affinity.control", 43, (DWORD)(pages + 0x930), (DWORD)(pages + 0x934), 0);

    /* GetTextExtentExPointA — 文字列と fit */
    measure("tepex.in_null", 45, (DWORD)dc, 0, (DWORD)(pages + 0x20));
    measure("tepex.fit_null", 45, (DWORD)dc, (DWORD)edge, 0);
    measure("tepex.size_null", 66, 0, 0, 0);
    measure("tepex.size_ro", 66, (DWORD)readonly_page, 0, 0);
    measure("tepex.partial_ro", 67, (DWORD)readonly_page, 0, 0);
    measure("tepex.fit_ro", 45, (DWORD)dc, (DWORD)edge, (DWORD)readonly_page);
    measure("tepex.control", 45, (DWORD)dc, (DWORD)edge, (DWORD)(pages + 0x20));

    /* CompareStringA — 2 つの文字列 */
    measure("cmpstr.a_null", 46, 0, (DWORD)edge, 0);
    measure("cmpstr.b_null", 46, (DWORD)edge, 0, 0);
    measure("cmpstr.control", 46, (DWORD)edge, (DWORD)edge, 0);

    /* lstrcpynA — 入出力 */
    measure("lcynn.out_null", 47, 0, (DWORD)edge, 0);
    measure("lcynn.in_null", 47, (DWORD)(pages + 0x940), 0, 0);
    measure("lcynn.out_ro", 47, (DWORD)readonly_page, (DWORD)edge, 0);
    measure("lcynn.control", 47, (DWORD)(pages + 0x940), (DWORD)edge, 0);

    /* GetKeyboardLayoutNameA — 出力 */
    measure("kbdname.null", 48, 0, 0, 0);
    measure("kbdname.ro", 48, (DWORD)readonly_page, 0, 0);
    measure("kbdname.control", 48, (DWORD)(pages + 0x950), 0, 0);

    /* GetLocaleInfoA — 出力 */
    measure("localeinfo.null", 49, 0, 0, 0);
    measure("localeinfo.ro", 49, (DWORD)readonly_page, 0, 0);
    measure("localeinfo.control", 49, (DWORD)(pages + 0x960), 0, 0);

    /* GetVersionExA — 出力 */
    measure("verex.null", 50, 0, 0, 0);
    measure("verex.ro", 50, (DWORD)readonly_page, 0, 0);
    measure("verex.control", 50, (DWORD)(pages + 0xa00), 0, 0);

    /* CreateEventA — 名前 */
    measure("event.null", 51, 0, 0, 0);
    measure("event.in_one", 51, 1, 0, 0);

    /* MultiByteToWideChar — 入出力 */
    measure("mb2wc.in_null", 52, 0, (DWORD)(pages + 0x970), 0);
    measure("mb2wc.in_one", 52, 1, (DWORD)(pages + 0x970), 0);
    measure("mb2wc.out_null", 52, (DWORD)edge, 0, 0);
    measure("mb2wc.out_ro", 52, (DWORD)edge, (DWORD)readonly_page, 0);
    measure("mb2wc.control", 52, (DWORD)edge, (DWORD)(pages + 0x970), 0);

    /* WideCharToMultiByte — 出力 (入力は pages の有効な wide 文字) */
    measure("wc2mb.out_null", 53, 0, 0, 0);
    measure("wc2mb.out_ro", 53, (DWORD)readonly_page, 0, 0);
    measure("wc2mb.control", 53, (DWORD)(pages + 0x980), 0, 0);


    /* OemToCharA — 入出力 */
    measure("oem.in_null", 54, 0, (DWORD)(pages + 0x9a0), 0);
    measure("oem.out_null", 54, (DWORD)edge, 0, 0);
    measure("oem.in_one", 54, 1, (DWORD)(pages + 0x9a0), 0);
    measure("oem.out_ro", 54, (DWORD)edge, (DWORD)readonly_page, 0);
    measure("oem.control", 54, (DWORD)edge, (DWORD)(pages + 0x9a0), 0);
    measure("cs.enter_zero", 255, (DWORD)(pages2 + 0xc00), 0, 0);
    measure("heapmake.control", 260, 0, 0, 0);
    measure("gmh.path", 216, (DWORD)(pages2 + 0xd00), 0, 0);
    measure("gmh.unc", 216, (DWORD)(pages2 + 0xd40), 0, 0);
    measure("findres.hash", 252, 0, 0, 0);
    measure("crdir.dot", 311, 0x300, 0, 0);
    measure("crdir.exists", 311, 0x310, 0, 0);
    measure("crdir.root", 311, 0x330, 0, 0);
    measure("rmdir.dot", 312, 0x300, 0, 0);
    measure("rmdir.file", 312, 0x320, 0, 0);
    measure("rmdir.missing", 312, 0x340, 0, 0);
    measure("rmdir.nonempty", 312, 0x310, 0, 0);
    measure("delfile.dot", 313, 0x300, 0, 0);
    measure("delfile.dir", 313, 0x310, 0, 0);
    measure("delfile.missing", 313, 0x340, 0, 0);
    measure("rmdir.root", 312, 0x330, 0, 0);
    measure("delfile.root", 313, 0x330, 0, 0);
    measure("mixer.control", 262, 0, 0, 0);
    measure("mixer.badid", 262, 99, 0, 0);
    measure("mixer.wild", 262, 0xdead0000, 0, 0);
    measure("menustate.id64k", 263, 0x10000, 0, 0);
    measure("menustate.idbig", 263, 0xffffffff, 0, 0);
    measure("menustate.control", 263, 0, 0, 0);
    measure("appendmenu.id64k", 309, 0x10000, 0, 0);
    measure("appendmenu.idbig", 309, 0xffffffff, 0, 0);
    measure("appendmenu.id65535", 309, 0xffff, 0, 0);
    measure("appendmenu.id8k", 309, 0x8000, 0, 0);
    measure("appendmenu.id64k1", 309, 0x10001, 0, 0);
    measure("appendmenu.id64kp1", 309, 0x110000, 0, 0);
    measure("appendmenu.idff0000", 309, 0xff0000, 0, 0);
    measure("appendmenu.idffff0000", 309, 0xffff0000, 0, 0);
    measure("appendmenu.id7fffffff", 309, 0x7fffffff, 0, 0);
    measure("appendmenu.id80000000", 309, 0x80000000, 0, 0);
    measure("cooplevel.normal", 310, 0, 8, 0);
    measure("cooplevel.exclusive", 310, 0, 0x11, 0);
    measure("cooplevel.exconly", 310, 0, 0x10, 0);
    measure("cooplevel.fullonly", 310, 0, 1, 0);
    measure("cooplevel.zero", 310, 0, 0, 0);
    measure("cooplevel.normalwin", 310, 0x10000, 8, 0);
    measure("cooplevel.excnull", 310, 0, 0x11, 0);
    measure("cooplevel.excvalid", 310, (DWORD)mainhwnd, 0x11, 0);
    measure("cooplevel.normc", 310, (DWORD)mainhwnd, 0xc, 0);
    measure("cooplevel.normfs", 310, (DWORD)mainhwnd, 9, 0);
    measure("cooplevel.excall", 310, (DWORD)mainhwnd, 0x15, 0);
    measure("cooplevel.normreboot", 310, (DWORD)mainhwnd, 0xa, 0);
    measure("cooplevel.norminvalid", 310, 0x10000, 8, 0);
    measure("cooplevel.norm80", 310, (DWORD)mainhwnd, 0x88, 0);
    measure("cooplevel.excvalid2", 310, (DWORD)mainhwnd, 0x11, 0);
    measure("cooplevel.norm20", 310, (DWORD)mainhwnd, 0x28, 0);
    measure("cooplevel.norm40", 310, (DWORD)mainhwnd, 0x48, 0);
    measure("cooplevel.nowinb", 310, 0, 0x21, 0);
    measure("heapflags.serialize", 264, 1, 0, 0);
    measure("heapflags.zero", 264, 8, 0, 0);
    measure("heapflags.other", 264, 0x4000, 0, 0);
    measure("cs.delete_zero", 256, (DWORD)(pages2 + 0xc40), 0, 0);
    measure("cs.leave_zero", 257, (DWORD)(pages2 + 0xc80), 0, 0);
    measure("cs.enter_wild", 255, 0xdead0000, 0, 0);
    measure("oem.overlap1", 54, (DWORD)(pages2 + 0xac0), (DWORD)(pages2 + 0x901), 0);
    measure("oem.same", 54, (DWORD)(pages2 + 0x980), (DWORD)(pages2 + 0x980), 0);
    measure("oembuff.overlap", 55, (DWORD)(pages2 + 0xa00), (DWORD)(pages2 + 0xa01), 0);

    /* OemToCharBuffA — 入出力 */
    measure("oemb.in_null", 55, 0, (DWORD)(pages + 0x9a0), 0);
    measure("oemb.out_null", 55, (DWORD)edge, 0, 0);
    measure("oemb.in_one", 55, 1, (DWORD)(pages + 0x9a0), 0);
    measure("oemb.out_ro", 55, (DWORD)edge, (DWORD)readonly_page, 0);
    measure("oemb.control", 55, (DWORD)edge, (DWORD)(pages + 0x9a0), 0);

    /* CharLowerA — 文字列の形 (上位の語が 0 でないポインタ) */
    measure("clowera.in_one", 56, 1, 0, 0);
    measure("clowera.ro", 56, (DWORD)readonly_page, 0, 0);
    measure("clowera.edge", 56, (DWORD)edge, 0, 0);
    measure("clowera.control", 56, (DWORD)(pages + 0x9b0), 0, 0);

    /* CoCreateGuid — 出力 */
    measure("guid.null", 58, 0, 0, 0);
    measure("guid.ro", 58, (DWORD)readonly_page, 0, 0);
    measure("guid.control", 58, (DWORD)(pages + 0x9c0), 0, 0);



    /* FillRect — sake の Unsupported で止まるので最後 */






    /* ハンドルの型混線 — brush は DC で使い、region はオブジェクト */
    measure("objtype.brush_as_obj", 73, (DWORD)brush, 0, 0);
    measure("objtype.rgn_as_obj", 73, (DWORD)rgn, 0, 0);
    measure("objtype.dc_as_obj", 73, (DWORD)dc, 0, 0);
    measure("objtype.garbage_obj", 73, 0xdead0000, 0, 0);
    measure("objtype.null_obj", 73, 0, 0, 0);
    measure("textout.brush_dc", 74, (DWORD)brush, 0, 0);
    measure("textout.garbage_dc", 74, 0xdead0000, 0, 0);
    measure("select.brush_into_dc", 75, (DWORD)dc, (DWORD)brush, 0);
    measure("select.dc_into_dc", 75, (DWORD)dc, (DWORD)dc, 0);
    measure("select.garbage_dc", 75, 0xdead0000, (DWORD)brush, 0);


    /* 型混線の追加 — 読み系・描き系・削除 */
    measure("getpixel.brush_dc", 77, (DWORD)brush, 0, 0);
    measure("getpixel.garbage", 77, 0xdead0000, 0, 0);
    measure("getpixel.rgn_dc", 77, (DWORD)rgn, 0, 0);
    measure("moveto.brush_dc", 78, (DWORD)brush, 0, 0);
    measure("rect.brush_dc", 79, (DWORD)brush, 0, 0);
    measure("rect.rgn_dc", 79, (DWORD)rgn, 0, 0);
    measure("delete.brush", 81, (DWORD)brush2, 0, 0);
    measure("delete.garbage", 81, 0xdead0000, 0, 0);
    measure("delete.null", 81, 0, 0, 0);
    measure("delete.rgn", 81, (DWORD)rgn2, 0, 0);




    /* DC の型混線 — 残り族の代表 (brush as dc) */
    measure("fillrect.brushdc", 121, (DWORD)brush, 0, 0);
    measure("ellipse.brushdc", 122, (DWORD)brush, 0, 0);
    measure("stretchblt.brushdc", 123, (DWORD)brush, 0, 0);
    measure("polygon.brushdc", 124, (DWORD)brush, 0, 0);
    measure("savedc.brush", 125, (DWORD)brush, 0, 0);
    measure("restoredc.brush", 126, (DWORD)brush, 0, 0);
    measure("createcompat.brush", 127, (DWORD)brush, 0, 0);
    measure("deletedc.brush", 128, (DWORD)brush, 0, 0);
    measure("vporg.brush", 129, (DWORD)brush, 0, 0);
    measure("setvporg.brush", 130, (DWORD)brush, 0, 0);
    measure("scalevp.brush", 131, (DWORD)brush, 0, 0);
    measure("offsetvp.brush", 132, (DWORD)brush, 0, 0);
    measure("getworld.brush", 133, (DWORD)brush, 0, 0);
    measure("setworld.brush", 134, (DWORD)brush, 0, 0);
    measure("intcliprect.brush", 135, (DWORD)brush, 0, 0);
    measure("getarcdir.brush", 136, (DWORD)brush, 0, 0);
    measure("setarcdir.brush", 137, (DWORD)brush, 0, 0);
    measure("setpixel.brush", 138, (DWORD)brush, 0, 0);
    measure("realizepal.brush", 139, (DWORD)brush, 0, 0);
    measure("selpalette.brush", 140, (DWORD)brush, 0, 0);
    measure("invertrect.brushdc", 141, (DWORD)brush, 0, 0);
    measure("roundrect.brushdc", 142, (DWORD)brush, 0, 0);
    measure("maskblt.brushdc", 143, (DWORD)brush, 0, 0);
    measure("plgblt.brushdc", 144, (DWORD)brush, 0, 0);
    measure("polypolygon.brushdc", 145, (DWORD)brush, 0, 0);
    measure("polybezier.brushdc", 146, (DWORD)brush, 0, 0);
    measure("settextextra.brush", 147, (DWORD)brush, 0, 0);
    measure("gettextextra.brush", 148, (DWORD)brush, 0, 0);
    measure("getcurobj.brush", 149, (DWORD)brush, 0, 0);
    measure("polyline.brush", 150, (DWORD)brush, 0, 0);
    measure("polybezierto.brush", 151, (DWORD)brush, 0, 0);
    measure("alphablend.brush", 152, (DWORD)brush, 0, 0);
    measure("transpblt.brush", 153, (DWORD)brush, 0, 0);
    measure("clipbox.brush", 155, (DWORD)brush, 0, 0);
    measure("gcw32.brush", 156, (DWORD)brush, 0, 0);
    measure("abcw.brush", 157, (DWORD)brush, 0, 0);
    measure("tm.brush", 158, (DWORD)brush, 0, 0);
    measure("tep32.brush", 159, (DWORD)brush, 0, 0);
    measure("tepex.brush", 160, (DWORD)brush, 0, 0);
    measure("selobj.brushdc", 161, (DWORD)brush, 0, 0);
    measure("setbrushorg.brush", 162, (DWORD)brush, 0, 0);
    measure("setgfxmode.brush", 163, (DWORD)brush, 0, 0);
    measure("createcompatbmp.brush", 168, (DWORD)brush, 0, 0);
    measure("setdibct.brush", 169, (DWORD)brush, 0, 0);
    measure("stretchdib.brush", 170, (DWORD)brush, 0, 0);
    measure("dibtodev.brush", 171, (DWORD)brush, 0, 0);
    measure("gradfill.brush", 172, (DWORD)brush, 0, 0);
    measure("enumfonts.brush", 173, (DWORD)brush, 0, 0);

    /* DC の型混線の掃引 — brush/rgn/1 を dc として (graceful のはず) */
    measure("mapmode.brush", 105, (DWORD)brush, 0, 0);
    measure("mapmode.control", 105, (DWORD)dc, 0, 0);
    measure("gfxmode.brush", 106, (DWORD)brush, 0, 0);
    measure("textcolor.brush", 107, (DWORD)brush, 0, 0);
    measure("settextcolor.brush", 108, (DWORD)brush, 0, 0);
    measure("rop2.brush", 109, (DWORD)brush, 0, 0);
    measure("lineto.brush", 110, (DWORD)brush, 0, 0);
    measure("lineto.rgn", 110, (DWORD)rgn, 0, 0);
    measure("curpos.brush", 111, (DWORD)brush, 0, 0);
    measure("dptolp.brush", 112, (DWORD)brush, 0, 0);
    measure("setmapmode.brush", 113, (DWORD)brush, 0, 0);
    measure("patblt.brush", 114, (DWORD)brush, 0, 0);
    measure("bitblt.brush", 115, (DWORD)brush, 0, 0);
    measure("brushorg.brush", 116, (DWORD)brush, 0, 0);
    measure("getcliprgn.brush", 117, (DWORD)brush, 0, 0);
    measure("selcliprgn.brush", 118, (DWORD)brush, 0, 0);
    measure("textface.brush", 119, (DWORD)brush, 0, 0);
    measure("arc.brush", 120, (DWORD)brush, 0, 0);
    measure("mapmode.one", 105, 1, 0, 0);
    measure("lineto.one", 110, 1, 0, 0);
    measure("lineto.null", 110, 0, 0, 0);
    measure("lineto.control", 110, (DWORD)dc, 0, 0);

    /* COM — this の検証 (DirectDraw) */
    measure("comdd.addref_null", 82, 0, 0, 0);
    measure("comdd.addref_one", 82, 1, 0, 0);
    measure("comdd.addref_ro", 82, (DWORD)readonly_page, 0, 0);
    measure("comdd.addref_edge", 82, (DWORD)guarded_page_end, 0, 0);
    measure("comdd.addref_control", 82, (DWORD)dd7, 0, 0);
    measure("closeh.pseudo_thread", 199, 0xfffffffe, 0, 0);
    measure("closeh.regkey", 199, (DWORD)regkey, 0, 0);
    measure("relmutex.pseudo", 200, 0xffffffff, 0, 0);
    static char *names_page;
    if (!names_page) {
        int ni;
        names_page = (char *)VirtualAlloc(NULL, 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
        for (ni = 0; ni < 300; ni = ni + 1) {
            names_page[ni] = 'a';
        }
        names_page[300] = 0;
        names_page[0x400] = 0x82; names_page[0x401] = 0xa0; names_page[0x402] = 0;  /* cp932 の「あ」 */
        names_page[0x500] = 0xff; names_page[0x501] = 0xff; names_page[0x502] = 0;  /* 不正なバイト */
        names_page[0x600] = 0x82; names_page[0x601] = 0xa2; names_page[0x602] = 0;  /* cp932 の「い」 */
    }
    /* 名前系 — 長い名前と ASCII 外 */
    measure("regmsg.longname", 218, (DWORD)names_page, 0, 0);
    measure("regmsg.cp932", 218, (DWORD)(names_page + 0x400), 0, 0);
    measure("regclass.longname", 219, (DWORD)names_page, 0, 0);
    measure("regclass.cp932", 219, (DWORD)(names_page + 0x600), 0, 0);
    measure("gmh.longname", 216, (DWORD)names_page, 0, 0);
    measure("gmh.cp932", 216, (DWORD)(names_page + 0x400), 0, 0);
    measure("gmh.badbytes", 216, (DWORD)(names_page + 0x500), 0, 0);
    measure("mutex.longname", 217, (DWORD)names_page, 0, 0);
    measure("mutex.cp932", 217, (DWORD)(names_page + 0x400), 0, 0);
    measure("atom.digits", 243, (DWORD)(pages2 + 0x100), 0, 0);
    measure("atom.hash5", 243, (DWORD)(pages2 + 0x110), 0, 0);
    measure("atom.hash0", 243, (DWORD)(pages2 + 0x120), 0, 0);
    measure("atom.hash007", 243, (DWORD)(pages2 + 0x130), 0, 0);
    measure("atom.hash6", 243, (DWORD)(pages2 + 0x140), 0, 0);
    measure("atom.highbytes", 243, (DWORD)(pages2 + 0x150), 0, 0);
    measure("atom.len256", 243, (DWORD)(pages2 + 0x200), 0, 0);
    measure("atom.len300", 243, (DWORD)(pages2 + 0x400), 0, 0);
    measure("atom.control", 243, (DWORD)(pages + 0x9b0), 0, 0);
    measure("tep.neglen", 244, 0, 0xfffffffe, 0);
    measure("tep.len0", 244, 0, 0, 0);
    measure("llib.null", 245, 0, 0, 0);
    measure("llib.missing", 245, (DWORD)(pages + 0x9b0), 0, 0);
    measure("mbt.acp", 246, 0, 0, 0);
    measure("mbt.oemcp", 246, 0, 1, 0);
    measure("mbt.maccp", 246, 0, 2, 0);
    measure("mbt.cp932", 246, 0, 932, 0);
    measure("mbt.cp1000", 246, 0, 1000, 0);
    measure("mutex.len33000", 39, (DWORD)pages3, 0, 0);
    measure("poly.control", 249, 1, 0, 0);
    measure("poly.pts_null", 249, 0, 0, 0);
    measure("poly.pts_wild", 249, 0xdead0000, 0, 0);
    measure("poly.pts_edge", 249, (DWORD)(pages + 0x1000 - 4), 0, 0);
    measure("insmenu.nullname", 248, 0, 0, 0);
    measure("vk.255", 238, 255, 0, 0);
    measure("vk.256", 238, 256, 0, 0);
    measure("vk.1000", 238, 1000, 0, 0);
    measure("vk.neg1", 238, 0xffffffff, 0, 0);
    measure("secattr.valid", 239, (DWORD)(pages + 0x600), 0, 0);
    measure("secattr.null_ptr", 239, 0, 0, 0);
    measure("cf.stream", 242, (DWORD)(pages2 + 0x700), 0, 0);
    measure("cf.nul", 242, (DWORD)(pages2 + 0x720), 0, 0);
    measure("cf.con", 242, (DWORD)(pages2 + 0x740), 0, 0);
    measure("cf.com1", 242, (DWORD)(pages2 + 0x760), 0, 0);
    measure("cf.lpt9txt", 242, (DWORD)(pages2 + 0x780), 0, 0);
    measure("cf.nultxt", 242, (DWORD)(pages2 + 0x7a0), 0, 0);
    /* GetRegionData — 小さい入れ物の意味論 */
    measure("grd.control", 210, 256, (DWORD)pages, 0);
    measure("grd.small", 210, 8, (DWORD)pages, 0);
    measure("grd.zero", 210, 0, (DWORD)pages, 0);
    measure("grd.null_buf", 210, 256, 0, 0);
    /* COM 集約 — outer に有効なポインタ */
    measure("agg.ddcreate", 211, (DWORD)dd7, 0, 0);
    measure("agg.palette", 214, (DWORD)dd7, 0, 0);
    measure("agg.surface", 215, (DWORD)dd7, 0, 0);
    /* レジストリ — 予め決まったキー */
    measure("regkey.len300", 40, (DWORD)(pages2 + 0x500 + 0x120), 0, 0);
    measure("regout.control", 251, 0, (DWORD)(pages + 0x910), 0);
    measure("nores.self", 252, 0, 0, 0);
    measure("loadstr.control", 254, 0, (DWORD)(pages + 0xa00), 0);
    measure("loadstr.null", 254, 0, 0, 0);
    measure("loadstr.wild", 254, 0, 0xdead0000, 0);
    measure("gci.control", 253, 0, (DWORD)(pages + 0xa00), 0);
    measure("gci.null", 253, 0, 0, 0);
    measure("gci.wild", 253, 0, 0xdead0000, 0);
    measure("gci.ro", 253, 0, (DWORD)readonly_page, 0);
    measure("regout.null", 251, 0, 0, 0);
    measure("regout.wild", 251, 0, 0xdead0000, 0);
    measure("regout.edge", 251, 0, (DWORD)(pages + 0x1000 - 2), 0);
    measure("regout.ro", 251, 0, (DWORD)readonly_page, 0);

    measure("setmenu.brush", 204, (DWORD)brush, 0, 0);
    measure("drawmenubar.brush", 205, (DWORD)brush, 0, 0);
    measure("setwinpos.brush", 201, (DWORD)brush, 0, 0);
    measure("invrect.brush", 202, (DWORD)brush, 0, 0);
    measure("updwin.brush", 203, (DWORD)brush, 0, 0);
    measure("closeh.pseudo_proc", 199, 0xffffffff, 0, 0);
    measure("closeh.pseudo_thread", 199, 0xfffffffe, 0, 0);
    measure("closeh.regkey", 199, (DWORD)regkey, 0, 0);
    measure("relmutex.pseudo_proc", 200, 0xffffffff, 0, 0);
    measure("relmutex.regkey", 200, (DWORD)regkey, 0, 0);
    measure("showwin.brush", 192, (DWORD)brush, 0, 0);
    measure("showwin.wild", 192, 1, 0, 0);
    measure("isvis.brush", 193, (DWORD)brush, 0, 0);
    measure("wintlen.brush", 194, (DWORD)brush, 0, 0);
    measure("getdc.brush", 195, (DWORD)brush, 0, 0);
    measure("filesize.regkey", 196, (DWORD)regkey, 0, 0);
    measure("filesize.brush", 196, (DWORD)brush, 0, 0);
    measure("setevent.regkey", 197, (DWORD)regkey, 0, 0);
    measure("wait.regkey", 198, (DWORD)regkey, 0, 0);
    measure("fillrgn.brush_in_rgn", 179, (DWORD)brush, (DWORD)brush2, 0);
    measure("fillrgn.dc_in_rgn", 179, (DWORD)dc, (DWORD)brush2, 0);
    measure("fillrgn.rgn_in_brush", 179, (DWORD)rgn, (DWORD)rgn2, 0);
    measure("fillrgn.dc_in_brush", 179, (DWORD)rgn, (DWORD)dc, 0);
    measure("fillrgn.control", 179, (DWORD)rgn, (DWORD)brush, 0);
    measure("combinergn.brush_dst", 180, (DWORD)brush, 0, 0);
    measure("combinergn.dc_dst", 180, (DWORD)dc, 0, 0);
    measure("getrgnbox.brush", 181, (DWORD)brush, 0, 0);
    measure("getrgnbox.dc", 181, (DWORD)dc, 0, 0);
    measure("offsetrgn.brush", 182, (DWORD)brush, 0, 0);
    measure("fillrect.rgn_brush", 183, (DWORD)rgn, 0, 0);
    measure("fillrect.dc_brush", 183, (DWORD)dc, 0, 0);
    measure("comdd.gm_outnull", 174, (DWORD)dd7, 0, 0);
    measure("comdd.gm_outro", 174, (DWORD)dd7, (DWORD)readonly_page, 0);
    measure("comdd.gm_outwild", 174, (DWORD)dd7, 1, 0);
    measure("comdd.gm_outedge", 174, (DWORD)dd7, (DWORD)(guarded_page_end - 4), 0);
    measure("comdd.getmode_null", 84, 0, 0, 0);
    measure("comdd.getmode_control", 84, (DWORD)dd7, 0, 0);
    measure("comsurf.addref_null", 85, 0, 0, 0);
    measure("comsurf.addref_control", 85, (DWORD)surf, 0, 0);
    measure("comsurf.addref_dd", 85, (DWORD)dd7, 0, 0);


    /* COM — DD7 の全スロットを this=NULL で (addref/release 以外) */
    measure("comdd.release_null", 88, 0, 0, 0);
    measure("comdd.s3_null", 86, 3, 0, 0);
    measure("comdd.s4_null", 86, 4, 0, 0);
    measure("comdd.s5_null", 86, 5, 0, 0);
    measure("comdd.s6_null", 86, 6, 0, 0);
    measure("comdd.s7_null", 86, 7, 0, 0);
    measure("comdd.s8_null", 86, 8, 0, 0);
    measure("comdd.s9_null", 86, 9, 0, 0);
    measure("comdd.s10_null", 86, 10, 0, 0);
    measure("comdd.s11_null", 86, 11, 0, 0);
    measure("comdd.s12_null", 86, 12, 0, 0);
    measure("comdd.s13_null", 86, 13, 0, 0);
    measure("comdd.s14_null", 86, 14, 0, 0);
    measure("comdd.s15_null", 86, 15, 0, 0);
    measure("comdd.s16_null", 86, 16, 0, 0);
    measure("comdd.s17_null", 86, 17, 0, 0);
    measure("comdd.s18_null", 86, 18, 0, 0);
    measure("comdd.s19_null", 86, 19, 0, 0);
    measure("comdd.s20_null", 86, 20, 0, 0);
    measure("comdd.s21_null", 86, 21, 0, 0);
    measure("comdd.s22_null", 86, 22, 0, 0);
    measure("comdd.s23_null", 86, 23, 0, 0);
    measure("comdd.s24_null", 86, 24, 0, 0);
    measure("comdd.s25_null", 86, 25, 0, 0);
    measure("comdd.s26_null", 86, 26, 0, 0);
    measure("comdd.s27_null", 86, 27, 0, 0);
    measure("comsurf.s3_null", 87, 3, 0, 0);
    measure("comsurf.s10_null", 87, 10, 0, 0);
    measure("comsurf.s14_null", 87, 14, 0, 0);
    measure("comsurf.s25_null", 87, 25, 0, 0);

    /* GetDeviceGammaRamp — 出力 */

    /* CreateFontA — 名前 */
    measure("fontname.wild", 69, 1, 0, 0);
    measure("fontname.ro", 69, (DWORD)readonly_page, 0, 0);
    measure("fontname.null", 69, 0, 0, 0);

    /* LoadKeyboardLayoutA — 名前 */

    /* GetKeyboardState — 出力 */
    measure("kbdstate.null", 71, 0, 0, 0);
    measure("kbdstate.ro", 71, (DWORD)readonly_page, 0, 0);


    /* GetRegionData — 出力 */
    measure("rgndata.null", 59, (DWORD)rgn, 0, 0);
    measure("rgndata.ro", 59, (DWORD)rgn, (DWORD)readonly_page, 0);
    measure("rgndata.control", 59, (DWORD)rgn, (DWORD)(pages + 0x9e0), 0);

    /* FindFirstFileA — 出力 (型紙はこの exe のあるディレクトリ) */
    measure("findfirst.out_null", 60, (DWORD)(pages + 0xb08), 0, 0);
    measure("findfirst.out_ro", 60, (DWORD)(pages + 0xb08), (DWORD)readonly_page, 0);
    measure("findfirst.control", 60, (DWORD)(pages + 0xb08), (DWORD)(pages + 0x200), 0);
    measure("findfirst.control", 60, (DWORD)(pages + 0xb08), (DWORD)(pages + 0x200), 0);

    /* GetPaletteEntries — 出力 */
    measure("palentries.out_null", 19, (DWORD)hpal, 0, 0);
    measure("palentries.out_ro", 19, (DWORD)hpal, (DWORD)readonly_page, 0);
    measure("palentries.control", 19, (DWORD)hpal, (DWORD)(pages + 0x9f0), 0);

    /* GetBitmapBits — 出力 */
    measure("bmpbits.out_null", 44, (DWORD)bmp, 0, 0);
    measure("bmpbits.out_ro", 44, (DWORD)bmp, (DWORD)readonly_page, 0);
    measure("bmpbits.control", 44, (DWORD)bmp, (DWORD)(pages + 0xa00), 0);

    /* SystemParametersInfoA — 出力 (SPI_GETKEYBOARDPREF) */
    measure("spi.out_null", 61, 0, 0, 0);
    measure("spi.out_ro", 61, (DWORD)readonly_page, 0, 0);
    measure("spi.control", 61, (DWORD)(pages + 0xa10), 0, 0);

    {
        gmove = GlobalAlloc(2, 64);
        gptr = GlobalLock(gmove);
        GlobalUnlock(gmove);
    }
    {
        void *kh = NULL;
        /* 自分のキーを作って開く — HKCU\Software 本体は中身が機種に寄るので列挙を測れない */
        if (RegCreateKeyExA(0x80000001u, "Software\\membad", 0, NULL, 0, 0x20019, NULL, &kh, NULL) == 0) {
            void *ks = NULL;
            regkey = (DWORD)kh;
            /* 列挙に写す経路を測るための子 */
            if (RegCreateKeyExA((DWORD)kh, "asub", 0, NULL, 0, 0x20019, NULL, &ks, NULL) == 0) {
                RegCloseKey((DWORD)ks);
            }
        }
        hmself = (DWORD)GetModuleHandleA(NULL);
        hkernel32 = (DWORD)GetModuleHandleA("kernel32.dll");
        {
            /* 協調レベルの測定のためのウィンドウ */
            static unsigned char coopwc[40];
            int wi;
            for (wi = 0; wi < 40; wi = wi + 1) coopwc[wi] = 0;
            *(DWORD *)(coopwc + 4) = (DWORD)probe_wndproc;
            *(void **)(coopwc + 16) = (void *)hmself;
            *(void **)(coopwc + 36) = (void *)"mbcoop";
            RegisterClassA((void *)coopwc);
            mainhwnd = (DWORD)CreateWindowExA(0, "mbcoop", "t", 0x80000000u, 0, 0, 100, 100, 0, 0, (void *)hmself, 0);
            xready = (void *)CreateEventA(0, 0, 0, 0);
            CreateThread(0, 0, xthread_main, 0, 0, 0);
            WaitForSingleObject(xready, 5000);
        }
        pages[0xb00] = 120; pages[0xb01] = 0;
    }
    measure("glock.brush", 188, (DWORD)brush, 0, 0);
    measure("glock.wild", 188, 1, 0, 0);
    measure("glock.interior", 188, (DWORD)gptr, 0, 0);
    measure("glock.control", 188, (DWORD)gmove, 0, 0);
    measure("gunlock.brush", 189, (DWORD)brush, 0, 0);
    measure("gunlock.interior", 189, (DWORD)gptr, 0, 0);

    measure("fillr.null", 13, (DWORD)dc, 0, (DWORD)GetStockObject(4));
    measure("fillr.edge", 13, (DWORD)dc, (DWORD)(guarded_page_end - 8), (DWORD)GetStockObject(4));

    /* GetDIBits — 画素の読み出しが DIB セクション以外で Unsupported なので最後 */
    measure("comdd.qi_null", 83, 0, 0, 0);
    measure("comdd.qi_outnull", 176, (DWORD)dd7, 0, 0);
    measure("comdd.qi_outro", 176, (DWORD)dd7, (DWORD)readonly_page, 0);
    measure("comdd.qi_outwild", 176, (DWORD)dd7, 1, 0);
    measure("comdd.qi_innull", 177, 0, 0, 0);
    measure("comdd.qi_inwild", 177, 0, 1, 0);
    measure("comdd.qi_inedge", 177, 0, (DWORD)(guarded_page_end - 2), 0);
    measure("comdd.qi_inro", 177, 0, (DWORD)readonly_page, 0);
    measure("comdd.qi_control", 83, (DWORD)dd7, 0, 0);
    measure("comdd.pal_innull", 178, 0, 0, 0);
    measure("comdd.pal_inwild", 178, 0, 1, 0);
    measure("comdd.pal_inro", 178, 0, (DWORD)readonly_page, 0);
    measure("comdd.pal_control", 178, 0, (DWORD)(pages + 0x300), 0);

    /* 野良の this — vtable の追い方で 4 パターン */
    *(DWORD *)(pages + 0x500) = 0;                    /* vtable ポインタ 0 */
    *(DWORD *)(pages + 0x540) = (DWORD)(pages + 0x600); /* 読めるが中身 0 の vtable */
    *(DWORD *)(pages + 0x580) = 1;                    /* 野性の vtable ポインタ */
    measure("comwild.this_null", 220, 0, 0, 0);
    measure("comwild.this_zeros", 220, (DWORD)(pages + 0x500), 0, 0);
    measure("comwild.this_vtzeros", 220, (DWORD)(pages + 0x540), 0, 0);
    measure("comwild.this_vtwild", 220, (DWORD)(pages + 0x580), 0, 0);
    measure("comwild.control", 220, (DWORD)dd7, 0, 0);
    measure("comwildp.this_null", 221, 0, 0, 0);
    measure("comwildp.this_zeros", 221, (DWORD)(pages + 0x500), 0, 0);
    measure("comwildp.this_vtzeros", 221, (DWORD)(pages + 0x540), 0, 0);
    measure("comwildp.this_vtwild", 221, (DWORD)(pages + 0x580), 0, 0);
    measure("comwildp.control", 221, (DWORD)dd7, 0, 0);
    measure("comsurf.this_null", 222, 0, 0, 0);
    measure("comsurf.this_zeros", 222, (DWORD)(pages + 0x500), 0, 0);
    measure("comsurf.this_vtzeros", 222, (DWORD)(pages + 0x540), 0, 0);
    measure("comsurf.this_vtwild", 222, (DWORD)(pages + 0x580), 0, 0);
    measure("comsurf.control", 222, (DWORD)surf, 0, 0);
    measure("comds.this_null", 223, 0, 0, 0);
    measure("comds.this_zeros", 223, (DWORD)(pages + 0x500), 0, 0);
    measure("comds.this_vtzeros", 223, (DWORD)(pages + 0x540), 0, 0);
    measure("comds.this_vtwild", 223, (DWORD)(pages + 0x580), 0, 0);
    measure("comds.control", 223, (DWORD)ds8, 0, 0);
    measure("comsurf.s03_null", 87, 3, 0, 0);
    measure("comsurf.s04_null", 87, 4, 0, 0);
    measure("comsurf.s05_null", 87, 5, 0, 0);
    measure("comsurf.s06_null", 87, 6, 0, 0);
    measure("comsurf.s07_null", 87, 7, 0, 0);
    measure("comsurf.s08_null", 87, 8, 0, 0);
    measure("comsurf.s09_null", 87, 9, 0, 0);
    measure("comsurf.s10_null", 87, 10, 0, 0);
    measure("comsurf.s11_null", 87, 11, 0, 0);
    measure("comsurf.s12_null", 87, 12, 0, 0);
    measure("comsurf.s13_null", 87, 13, 0, 0);
    measure("comsurf.s14_null", 87, 14, 0, 0);
    measure("comsurf.s15_null", 87, 15, 0, 0);
    measure("comsurf.s16_null", 87, 16, 0, 0);
    measure("comsurf.s17_null", 87, 17, 0, 0);
    measure("comsurf.s18_null", 87, 18, 0, 0);
    measure("comsurf.s19_null", 87, 19, 0, 0);
    measure("comsurf.s20_null", 87, 20, 0, 0);
    measure("comsurf.s21_null", 87, 21, 0, 0);
    measure("comsurf.s22_null", 87, 22, 0, 0);
    measure("comsurf.s23_null", 87, 23, 0, 0);
    measure("comsurf.s24_null", 87, 24, 0, 0);
    measure("comsurf.s25_null", 87, 25, 0, 0);
    measure("comsurf.s26_null", 87, 26, 0, 0);
    measure("comsurf.s27_null", 87, 27, 0, 0);
    measure("comsurf.s28_null", 87, 28, 0, 0);
    measure("comsurf.s29_null", 87, 29, 0, 0);
    measure("comsurf.s30_null", 87, 30, 0, 0);
    measure("comsurf.s31_null", 87, 31, 0, 0);
    measure("comsurf.s32_null", 87, 32, 0, 0);
    measure("comsurf.s33_null", 87, 33, 0, 0);
    measure("comsurf.s34_null", 87, 34, 0, 0);
    measure("comsurf.s35_null", 87, 35, 0, 0);
    measure("comsurf.s36_null", 87, 36, 0, 0);
    measure("comsurf.s37_null", 87, 37, 0, 0);
    measure("comdd.s03_null", 224, 3, 0, 0);
    measure("comdd.s04_null", 224, 4, 0, 0);
    measure("comdd.s05_null", 224, 5, 0, 0);
    measure("comdd.s06_null", 224, 6, 0, 0);
    measure("comdd.s07_null", 224, 7, 0, 0);
    measure("comdd.s08_null", 224, 8, 0, 0);
    measure("comdd.s09_null", 224, 9, 0, 0);
    measure("comdd.s10_null", 224, 10, 0, 0);
    measure("comdd.s11_null", 224, 11, 0, 0);
    measure("comdd.s12_null", 224, 12, 0, 0);
    measure("comdd.s13_null", 224, 13, 0, 0);
    measure("comdd.s14_null", 224, 14, 0, 0);
    measure("comdd.s15_null", 224, 15, 0, 0);
    measure("comdd.s16_null", 224, 16, 0, 0);
    measure("comdd.s17_null", 224, 17, 0, 0);
    measure("comdd.s18_null", 224, 18, 0, 0);
    measure("comdd.s19_null", 224, 19, 0, 0);
    measure("comdd.s20_null", 224, 20, 0, 0);
    measure("comdd.s21_null", 224, 21, 0, 0);
    measure("comdd.s22_null", 224, 22, 0, 0);
    measure("comdd.s23_null", 224, 23, 0, 0);
    measure("comdd.s24_null", 224, 24, 0, 0);
    measure("comdd.s25_null", 224, 25, 0, 0);
    measure("comdd.s26_null", 224, 26, 0, 0);
    measure("comdd.s27_null", 224, 27, 0, 0);
    measure("comdd.s28_null", 224, 28, 0, 0);
    measure("comdd.s29_null", 224, 29, 0, 0);
    measure("comds.s03_null", 225, 3, 0, 0);
    measure("comds.s04_null", 225, 4, 0, 0);
    measure("comds.s05_null", 225, 5, 0, 0);
    measure("comds.s06_null", 225, 6, 0, 0);
    measure("comds.s07_null", 225, 7, 0, 0);
    measure("comds.s08_null", 225, 8, 0, 0);
    measure("comds.s09_null", 225, 9, 0, 0);
    measure("comds.s10_null", 225, 10, 0, 0);
    measure("comsig.attach_null", 226, 0, 0, 0);
    measure("comsig.attach_zeros", 226, (DWORD)(pages + 0x500), 0, 0);
    measure("comsig.getcaps_null", 227, 0, 0, 0);
    measure("comsig.getcaps_zeros", 227, (DWORD)(pages + 0x500), 0, 0);
    measure("comsig.getdm_null", 228, 0, 0, 0);
    measure("comsig.getdm_zeros", 228, (DWORD)(pages + 0x500), 0, 0);
    measure("comsig.getcaps_control", 227, (DWORD)surf, 0, 0);
    measure("comsig.getdm_control", 228, (DWORD)dd7, 0, 0);
    measure("agg.palette_null", 214, 0, 0, 0);
    measure("setdib.info_null", 235, (DWORD)dc, 0, 0);
    measure("setdib.info_wild", 235, (DWORD)dc, 1, 0);
    measure("setdib.info_edge", 235, (DWORD)dc, (DWORD)(guarded_page_end - 8), 0);
    measure("regopen.null", 40, 0, 0, 0);
    measure("regopen.valid", 40, (DWORD)(pages + 0x9d0), 0, 0);
    measure("regopen.in_one", 40, 1, 0, 0);
    measure("winrect.null", 65, 0, 0, 0);
    measure("winrect.ro", 65, (DWORD)readonly_page, 0, 0);
    measure("winrect.control", 65, (DWORD)(pages + 0xa20), 0, 0);
    measure("gamma.brush", 165, (DWORD)brush, 0, 0);
    measure("dibct.brush", 166, (DWORD)brush, 0, 0);
    measure("gamma.out_null", 68, 0, 0, 0);
    measure("gamma.out_ro", 68, (DWORD)readonly_page, 0, 0);
    measure("gamma.control", 68, (DWORD)(pages + 0x300), 0, 0);
    measure("loadkbd.wild", 70, 1, 0, 0);
    measure("loadkbd.null", 70, 0, 0, 0);
    measure("dibct.out_null", 64, (DWORD)dc, 0, 0);
    measure("dibct.control", 64, (DWORD)dc, (DWORD)(pages + 0x100), 0);
    measure("dibct.control_dib", 64, (DWORD)colordc, (DWORD)(pages + 0x100), 0);
    measure("dibct.mono_content", 298, 0, 0, 0);
    measure("comarg.attach_null", 229, 0, 0, 0);
    measure("comarg.attach_zeros", 229, (DWORD)(pages + 0x500), 0, 0);
    measure("comarg.flip_zeros", 230, (DWORD)(pages + 0x500), 0, 0);
    measure("strdib.info_wild", 236, 0, 1, 0);
    measure("frn.highbytes", 266, (DWORD)(pages2 + 0x600), 0, 0);
    measure("frn.mod_null", 252, 0, 0, 0);
    measure("frn.mod_self", 252, (DWORD)hmself, 0, 0);
    measure("frn.mod_one", 252, 1, 0, 0);
    measure("frn.mod_small", 252, 0x10000, 0, 0);
    measure("frn.mod_k32", 252, (DWORD)hkernel32, 0, 0);
    measure("frn.mod_stack", 252, (DWORD)pages, 0, 0);
    measure("ldstr.mod_one", 307, 1, 0, 0);
    measure("ldcur.mod_one", 308, 1, 0, 0);
    measure("clower.control", 265, (DWORD)(pages2 + 0x200), 0, 0);
    measure("clower.wild", 265, 0xdead0000, 0, 0);
    measure("clower.ro", 265, (DWORD)readonly_page, 0, 0);
    measure("gstw.control", 267, (DWORD)(pages2 + 0x200), (DWORD)(pages + 0x500), 0);
    measure("gstw.inwild", 267, 0xdead0000, (DWORD)(pages + 0x500), 0);
    measure("gstw.outro", 267, (DWORD)(pages2 + 0x200), (DWORD)readonly_page, 0);
    measure("istream.control", 270, 1, 0, 0);
    measure("istream.null", 270, 0, 0, 0);
    measure("wcmb.defc_wild", 269, 0xdead0000, 0, 0);
    measure("wcmb.defc_control", 269, (DWORD)(pages + 0x600), 0, 0);
    measure("wcmb.defc_ro", 269, (DWORD)readonly_page, 0, 0);
    measure("lcmw.control", 268, (DWORD)(pages2 + 0x200), (DWORD)(pages + 0x500), 0);
    measure("lcmw.inwild", 268, 0xdead0000, (DWORD)(pages + 0x500), 0);
    measure("lcmw.outro", 268, (DWORD)(pages2 + 0x200), (DWORD)readonly_page, 0);
    {
        /* 消したキーの再利用 — 開いて閉じてから照会 */
        DWORD k = 0;
        long rc = RegOpenKeyExA(0x80000001u, "Software", 0, 0x20019, &k);
        if (rc == 0 && k) {
            RegCloseKey(k);
            measure("regclosed.query", 213, k, 0, 0);
        }
    }
    measure("ipic.width_control", 274, 1, (DWORD)(pages + 0x600), 0);
    measure("ipic.width_null", 274, 0, (DWORD)(pages + 0x600), 0);
    measure("ipic.width_outnull", 274, 1, 0, 0);
    measure("oleload.nullstream", 275, 0, (DWORD)(pages + 0x600), 0);
    measure("oleload.nullout", 275, 1, 0, 0);
    measure("oleload.notimage", 275, 1, (DWORD)(pages + 0x600), 0);
    measure("cstream.outnull", 276, 0, 0, 0);
    measure("cstream.control", 276, (DWORD)(pages + 0x600), 0, 0);
    measure("setdib.palcolors", 277, 0, (DWORD)(pages + 0xd00), 1);
    measure("setdib.v4", 277, 0, (DWORD)(pages + 0xd40), 0);
    measure("setdib.v5", 277, 0, (DWORD)(pages + 0xd80), 0);
    measure("setdib.rgb", 277, 0, (DWORD)(pages + 0xd00), 0);
    measure("strdib.palcolors", 278, 0, (DWORD)(pages + 0xd00), 1);
    measure("strdib.v4", 278, 0, (DWORD)(pages + 0xd40), 0);
    measure("strdib.rgb", 278, 0, (DWORD)(pages + 0xd00), 0);
    measure("cdibsect.rgb", 279, 0, (DWORD)(pages + 0xd00), 0);
    measure("cdibsect.palcolors", 279, 0, (DWORD)(pages + 0xd00), 1);
    measure("cdibsect.v4", 279, 0, (DWORD)(pages + 0xd40), 0);
    measure("setdib.core", 277, 0, (DWORD)(pages + 0xdc0), 0);
    measure("setdib.size0", 277, 0, (DWORD)(pages + 0xe00), 0);
    measure("setdib.size4", 277, 0, (DWORD)(pages + 0xe40), 0);
    measure("setdib.size44", 277, 0, (DWORD)(pages + 0xe80), 0);
    measure("setdib.sizewild", 277, 0, (DWORD)(pages + 0xec0), 0);
    measure("strdib.size44", 278, 0, (DWORD)(pages + 0xe80), 0);
    measure("strdib.size4", 278, 0, (DWORD)(pages + 0xe40), 0);
    measure("setdib.size8", 277, 0, (DWORD)(pages + 0xf00), 0);
    measure("setdib.size16", 277, 0, (DWORD)(pages + 0xf40), 0);
    measure("setdib.size20", 277, 0, (DWORD)(pages + 0xf80), 0);
    measure("setdib.size30", 277, 0, (DWORD)(pages + 0xfc0), 0);
    measure("setdib.size39", 277, 0, (DWORD)(pages2 + 0xa40), 0);
    measure("setdib.size41", 277, 0, (DWORD)(pages2 + 0xa80), 0);
    measure("setdib.size100", 277, 0, (DWORD)(pages2 + 0xac0), 0);
    measure("setdib.size110", 277, 0, (DWORD)(pages2 + 0xb00), 0);
    measure("setdib.size249", 277, 0, (DWORD)(pages2 + 0xb40), 0);
    measure("setdib.size252", 277, 0, (DWORD)(pages2 + 0xb80), 0);
    measure("setdib.size254", 277, 0, (DWORD)(pages2 + 0xbc0), 0);
    measure("cdibbrush.control", 316, (DWORD)(pages + 0xd00), 0, 0);
    measure("cdibbrush.core", 316, (DWORD)(pages + 0xdc0), 0, 0);
    measure("cdibbrush.size39", 316, (DWORD)(pages2 + 0xa40), 0, 0);
    measure("cdibbrush.size44", 316, (DWORD)(pages + 0xe80), 0, 0);
    measure("toascii.control", 317, 0x41, 0, 0);
    measure("toascii.vk255", 317, 0xff, 0, 0);
    measure("toascii.vk256", 317, 0x100, 0, 0);
    measure("toascii.vk300", 317, 0x12c, 0, 0);
    measure("toascii.vkwild", 317, 0xffff, 0, 0);
    measure("mxline.control", 319, (DWORD)hmixer, 0, 0);
    measure("mxline.null", 319, 0, 0, 0);
    measure("mxline.one", 319, 1, 0, 0);
    measure("mxline.zeros", 319, (DWORD)(pages + 0x500), 0, 0);
    measure("mxline.devid", 319, 1 + 0x10000, 0, 0);
    measure("mvk.control", 320, 0x41, 0, 0);
    measure("mvk.kind3", 320, 0x41, 3, 0);
    measure("mvk.kind4", 320, 0x41, 4, 0);
    measure("mvk.kindwild", 320, 0x41, 99, 0);
    measure("regopt.control", 321, 0, 0, 0);
    measure("regopt.one", 321, 1, 0, 0);
    measure("cmpstr.control", 322, 0, 3, 0);
    measure("cmpstr.lenneg2", 322, 0, 0xfffffffe, 0);
    measure("cmpstr.flags1", 322, 1, 3, 0);
    measure("cmpstr.flagswild", 322, 0x8000, 3, 0);
    measure("textface.control", 323, 100, 0, 0);
    measure("textface.size0", 323, 0, 0, 0);
    measure("tm.control", 318, 0x41, 0, 0);
    measure("tm.vk256", 318, 0x100, 0, 0);
    measure("tm.vkwild", 318, 0xffff, 0, 0);
    measure("cdibsect.core", 279, 0, (DWORD)(pages + 0xdc0), 0);
    measure("screen.bkcolor", 280, (DWORD)screendc, 0, 0);
    measure("screen.bkmode", 281, (DWORD)screendc, 0, 0);
    measure("screen.textalign", 282, (DWORD)screendc, 0, 0);
    measure("screen.stretchmode", 283, (DWORD)screendc, 0, 0);
    measure("screen.polyfill", 284, (DWORD)screendc, 0, 0);
    measure("screen.settextalign", 285, (DWORD)screendc, 0, 0);
    measure("screen.exclip", 286, (DWORD)screendc, 0, 0);
    measure("screen.ptvis", 287, (DWORD)screendc, 0, 0);
    measure("screen.offsetclip", 288, (DWORD)screendc, 0, 0);
    measure("screen.rop2", 109, (DWORD)screendc, 0, 0);
    measure("screen.arcdir", 136, (DWORD)screendc, 0, 0);
    measure("screen.charextra", 148, (DWORD)screendc, 0, 0);
    measure("screen.textcolor", 107, (DWORD)screendc, 0, 0);
    measure("screen.clipbox", 25, (DWORD)screendc, (DWORD)(pages + 0x100), 0);
    measure("screen.rectvis", 33, (DWORD)screendc, (DWORD)(pages + 0x100), 0);
    measure("screen.getpixel", 77, (DWORD)screendc, 0, 0);
    measure("screen.textface", 41, (DWORD)screendc, (DWORD)(pages + 0x100), 0);
    measure("screen.textmetrics", 16, (DWORD)screendc, (DWORD)(pages + 0x100), 0);
    measure("screen.tep", 15, (DWORD)screendc, (DWORD)(pages2 + 0x800), (DWORD)(pages + 0x100));
    measure("screen.curobj", 149, (DWORD)screendc, 0, 0);
    measure("screen.selpal", 140, (DWORD)screendc, 0, 0);
    measure("screen.setarcdir", 137, (DWORD)screendc, 0, 0);
    measure("screen.setcharextra", 147, (DWORD)screendc, 0, 0);
    measure("screen.charwidth", 20, (DWORD)screendc, (DWORD)(pages + 0x100), 0);
    measure("screen.charabc", 157, (DWORD)screendc, 0, 0);
    /* 既定の 1 ビットのビットマップを選んだままのメモリ DC への描画 */
    measure("defbmp.setpixel", 294, (DWORD)freshdc, 0, 0);
    measure("defbmp.getpixel", 77, (DWORD)freshdc, 0, 0);
    measure("defbmp.patblt", 295, (DWORD)freshdc, 0, 0);
    measure("defbmp.fillrect", 296, (DWORD)freshdc, 0, 0);
    measure("defbmp.bitblt", 297, (DWORD)freshdc, 0, 0);
    measure("comarg.flip_null", 230, 0, 0, 0);
    measure("comarg.blt_null", 240, 0, 0, 0);
    measure("getdib.brush", 62, (DWORD)brush, (DWORD)(pages + 0xd00), 0);
    /* 照会形 (lpvBits が NULL): 見出しだけを書く呼び出し。入力の見出しは pages+0x100 (全部 0 — ビット数 0) */
    measure("getdibq.mono", 291, 0, 0, 0);
    measure("getdibq.rgb", 292, 0, 0, 0);
    measure("getdibq.palcolors", 293, 0, 0, 1);
    measure("getdibq.mono_content", 291, 0, 0, 0);
    measure("getdibq.scr_content", 292, 0, 0, 0);
    measure("comsig.attach_control", 226, (DWORD)surf, 0, 0);
    measure("comarg.bltfast_null", 241, 0, 0, 0);
    measure("crclipper.control", 314, 0, 0, 0);
    measure("crclipper.flags1", 314, 1, 0, 0);
    measure("crclipper.outer", 314, 0, 1, 0);
    measure("crclipper.outervalid", 314, 0, (DWORD)pages, 0);
    measure("d3devict.control", 315, (DWORD)d3d7, 0, 0);
    measure("d3devict.null", 315, 0, 0, 0);
    measure("d3devict.zeros", 315, (DWORD)(pages + 0x500), 0, 0);
    measure("d3devict.one", 315, 1, 0, 0);
    measure("dibct.out_ro", 64, (DWORD)dc, (DWORD)readonly_page, 0);
    measure("getdib.info_ro", 62, (DWORD)dc, (DWORD)readonly_page, 0);
    measure("getdib.info_edge", 62, (DWORD)dc, (DWORD)(guarded_page_end - 8), 0);
    measure("getdib.info_null", 62, (DWORD)dc, 0, 0);
    measure("regqv.outnull", 184, 0, 0, 0);
    measure("regqv.outro", 184, (DWORD)readonly_page, 0, 0);
    measure("regqv.outwild", 184, 1, 0, 0);
    measure("regqv.control", 184, (DWORD)(pages2 + 0x700), 0, 0);
    measure("regsv.innull", 185, 0, 0, 0);
    measure("regsv.inwild", 185, 1, 0, 0);
    measure("regsv.inedge", 185, (DWORD)(guarded_page_end - 1), 0, 0);
    measure("regsv.control", 185, (DWORD)(pages2 + 0x700), 0, 0);
    measure("addfont.innull", 187, 0, (DWORD)(pages + 0xc00), 0);
    measure("addfont.inwild", 187, 1, (DWORD)(pages + 0xc00), 0);
    measure("addfont.outnull", 187, (DWORD)(pages + 0x300), 0, 0);
    measure("addfont.outro", 187, (DWORD)(pages + 0x300), (DWORD)readonly_page, 0);
    measure("pal.brushidx", 300, 0x01000005, 0, 0);
    measure("pal.brushrgb", 300, 0x02000005, 0, 0);
    measure("pal.brushctl", 300, 0x00000005, 0, 0);
    measure("pal.tcidx", 301, 0x01000005, 0, 0);
    measure("pal.tcrgb", 301, 0x02000005, 0, 0);
    measure("pal.tcctl", 301, 0x00000005, 0, 0);
    measure("pal.bkidx", 302, 0x01000005, 0, 0);



    measure("vqv.badread", 350, 0, 0, 0);
    measure("cacc.badbuf", 353, 0, 0, 0);
    measure("tgdc.badbuf", 351, 0, 0, 0);
    measure("shsp.badbuf", 352, 0, 0, 0);
    measure("fv.badbuf", 347, 0, 0, 0);
    measure("fv.control", 348, 0, 0, 0);
    measure("delsel.bitmap", 345, 0, 0, 0);
    measure("delsel.palette", 346, 0, 0, 0);
    measure("delsel.brush", 344, 0, 0, 0);
    measure("bmbrush.mono", 343, 0, 0, 0);
    measure("pal.hatchidx", 303, 0x01000005, 0, 0);

    measure("hm.horz_red", 324, 0, 0x000000ff, 0);
    measure("hm.vert_white", 324, 1, 0x00ffffff, 0);
    measure("hm.diag_blue", 324, 2, 0x00ff0000, 0);
    measure("hm.cross_green", 324, 4, 0x0000ff00, 0);
    measure("pal.setpxidx", 304, 0x01000005, 0, 0);
    measure("pal.setpxrgb", 304, 0x02000005, 0, 0);
    measure("pal.setpxctl", 304, 0x00000005, 0, 0);
    measure("pal.mgreen", 304, 0x0000ff00, 0, 0);
    measure("pal.mred", 304, 0x000000ff, 0, 0);
    measure("pal.mblue", 304, 0x00ff0000, 0, 0);
    measure("pal.myellow", 304, 0x0000ffff, 0, 0);
    measure("pal.mgray7f", 304, 0x007f7f7f, 0, 0);
    measure("pal.mgray80", 304, 0x00808080, 0, 0);
    measure("pal.midx5", 304, 0x01000005, 0, 0);
    measure("pal.cidx0", 306, 0x01000000, 0, 0);
    measure("pal.cidx5", 306, 0x01000005, 0, 0);
    measure("pal.cidx255", 306, 0x010000ff, 0, 0);
    measure("pal.cidx300", 306, 0x0100012c, 0, 0);
    measure("pal.cidxbig", 306, 0x01ff0005, 0, 0);
    measure("pal.crgb", 306, 0x02112233, 0, 0);
    measure("pal.cctl", 306, 0x00112233, 0, 0);
    measure("bkfill.control", 328, 0x000000ff, 0, 0);
    measure("bkfill.hi3", 328, 0x030000ff, 0, 0);
    measure("bkfill.hiff", 328, 0xff0000ff, 0, 0);
    measure("bkfill.pidx4", 328, 0x01000004, 0, 0);
    measure("bkfill.pidxbig", 328, 0x01ff0004, 0, 0);
    measure("bkfill.prgb", 328, 0x0211ff33, 0, 0);
    measure("bkfill.hi3idx4", 328, 0x03000004, 0, 0);
    measure("bkfill.hi3rgb", 328, 0x0311ff33, 0, 0);
    measure("bkfill.hi1rgb", 328, 0x0111ff33, 0, 0);
    measure("csetpx.hi3", 306, 0x030000ff, 0, 0);
    measure("csetpx.hi3idx4", 306, 0x03000004, 0, 0);
    measure("csetpx.hiff", 306, 0xff0000ff, 0, 0);
    measure("brushbit.ctl1", 329, 1, 0, 0);
    measure("brushbit.bit2", 329, 2, 0, 0);
    measure("brushbit.bit3", 329, 3, 0, 0);
    measure("brushbit.bit5", 329, 5, 0, 0);
    measure("brushbit.used2in8", 329, 8, 2, 0);
    measure("brushbit.used300", 329, 8, 300, 0);
    measure("setdibbit.ctl8", 330, 8, 0, 0);
    measure("setdibbit.bit2", 330, 2, 0, 0);
    measure("setdibbit.used300", 330, 8, 300, 0);
    measure("cdibused.ctl1", 331, 1, 0, 0);
    measure("cdibused.used3in1", 331, 1, 3, 0);
    measure("cdibused.bit2", 331, 2, 0, 0);
    measure("strdibbit.bit2", 332, 2, 0, 0);
    measure("pxout.ctl0", 333, 0, 2, 0);
    measure("pxout.ctl1", 333, 0, 2, 1);
    measure("pxout.two", 333, 0, 2, 2);
    measure("pxout.three", 333, 0, 2, 3);
    measure("pxout.five", 333, 0, 2, 5);
    measure("pxout.big", 333, 0, 2, 255);
    measure("pxout.full5", 333, 0, 0, 5);
    measure("hollowbit.patcopy", 334, 0x00f00021, 0, 0);
    measure("hollowbit.patinvert", 334, 0x005a0049, 0, 0);
    measure("hollowbit.blackness", 334, 0x00000042, 0, 0);
    measure("hollowbit.dstinvert", 334, 0x00550009, 0, 0);
    measure("hollowfill.rect", 335, 0, 0, 0);
    measure("hollowpat.patcopy", 336, 0x00f00021, 0, 0);
    measure("hollowpat.blackness", 336, 0x00000042, 0, 0);
    measure("hollowpat.dstinvert", 336, 0x00550009, 0, 0);
    measure("hollowstr.srccopy", 337, 0x00cc0020, 0, 0);
    measure("hollowstr.patcopy", 337, 0x00f00021, 0, 0);
    measure("hollowstr.blackness", 337, 0x00000042, 0, 0);
    measure("bfsec.ctl565", 338, 0, 0, 0);
    measure("bfsec.555", 338, 1, 0, 0);
    measure("bfsec.wild", 338, 2, 0, 0);
    measure("bfsec.zero", 338, 3, 0, 0);
    measure("dashh.solid_lo", 339, 0, 0, 0);
    measure("dashh.dash_lo", 339, 1, 0, 0);
    measure("dashh.dash_hi", 339, 1, 0, 32);
    measure("dashh.dot_lo", 339, 2, 0, 0);
    measure("dashh.dot_hi", 339, 2, 0, 32);
    measure("dashh.dashdot_lo", 339, 3, 0, 0);
    measure("dashh.dashdotdot_lo", 339, 4, 0, 0);
    measure("dashv.dash_lo", 339, 1, 1, 0);
    measure("etorect.wild", 234, 1, 0, 0);
    measure("etorect.edge", 234, (DWORD)(guarded_page_end - 8), 0, 0);
    measure("frameadj.caption", 342, 0x00c00000, 0, 0);
    measure("frameadj.child", 342, 0x40000000, 0, 0);
    measure("frameadj.childcap", 342, 0x40c00000, 0, 0);
    measure("frameadj.vscroll", 342, 0x00200000, 0, 0);
    measure("frameadj.hscroll", 342, 0x00100000, 0, 0);
    measure("frameadj.dlgframe", 342, 0x00400000, 0, 0);
    measure("frameadj.toolwin", 342, 0x00c00000, 0x80, 0);
    measure("frameadj.edge2", 342, 0, 0x200, 0);
    measure("frameadj.ex2", 342, 0, 2, 0);
    measure("frameadj.ex4", 342, 0, 4, 0);
    measure("frameadj.ex10", 342, 0, 0x10, 0);
    measure("frameadj.ex40", 342, 0, 0x40, 0);
    measure("frameadj.ex400", 342, 0, 0x400, 0);
    measure("frameadj.ex2000", 342, 0, 0x2000, 0);
    measure("frameadj.ex4000", 342, 0, 0x4000, 0);
    measure("frameadj.ex8000", 342, 0, 0x8000, 0);
    measure("frameadj.ex10000", 342, 0, 0x10000, 0);
    measure("frameadj.exdlgcap", 342, 0xc00000, 1, 0);
    measure("frameadj.thickonly", 342, 0x40000, 0, 0);
    measure("frameadj.thickborder", 342, 0x840000, 0, 0);
    measure("frameadj.thickdlg", 342, 0x440000, 0, 0);
    measure("frameadj.exwinonly", 342, 0, 0x100, 0);
    measure("frameadj.exwinthick", 342, 0x40000, 0x100, 0);
    measure("frameadj.capvscroll", 342, 0x00e00000, 0, 0);
    measure("frameadj.caphscroll", 342, 0x00d00000, 0, 0);
    measure("frameadj.thick", 342, 0x00c40000, 0, 0);
    measure("frameadj.childonly", 342, 0x40000000, 0x200, 0);
    measure("frameadj.disabled", 342, 0x08000000, 0, 0);
    measure("frameadj.minimize", 342, 0x20000000, 0, 0);
    measure("frameadj.maximize", 342, 0x01000000, 0, 0);
    measure("frameadj.ex_topmost", 342, 0, 8, 0);
    measure("frameadj.ex_trans", 342, 0, 0x20, 0);
    measure("frameadj.ex_layered", 342, 0, 0x80000, 0);
    measure("frameadj.ex_appwin", 342, 0, 0x40000, 0);
    measure("frameadj.ex_ltr", 342, 0, 0x1000, 0);
    measure("frameadj.ex_dlgmodal", 342, 0, 1, 0);
    measure("frameadj.ex_static", 342, 0, 0x20000, 0);
    measure("frameadj.ex_winedge", 342, 0, 0x100, 0);
    measure("frameadj.menu", 342, 0x00c00000, 0, 1);
    measure("frameadj.lo1", 342, 0x1, 0, 0);
    measure("frameadj.lo2", 342, 0x2, 0, 0);
    measure("frameadj.lo4", 342, 0x4, 0, 0);
    measure("frameadj.lo8", 342, 0x8, 0, 0);
    measure("frameadj.lo10", 342, 0x10, 0, 0);
    measure("frameadj.lo20", 342, 0x20, 0, 0);
    measure("frameadj.lo40", 342, 0x40, 0, 0);
    measure("frameadj.lo80", 342, 0x80, 0, 0);
    measure("frameadj.lo100", 342, 0x100, 0, 0);
    measure("frameadj.lo200", 342, 0x200, 0, 0);
    measure("frameadj.lo400", 342, 0x400, 0, 0);
    measure("frameadj.lo800", 342, 0x800, 0, 0);
    measure("frameadj.lo1000", 342, 0x1000, 0, 0);
    measure("frameadj.lo2000", 342, 0x2000, 0, 0);
    measure("frameadj.lo4000", 342, 0x4000, 0, 0);
    measure("frameadj.lo8000", 342, 0x8000, 0, 0);
    measure("frameadj.lominmax", 342, 0x00030000, 0, 0);
    measure("frameadj.exh1000000", 342, 0, 0x1000000, 0);
    measure("frameadj.exh2000000", 342, 0, 0x2000000, 0);
    measure("frameadj.exh4000000", 342, 0, 0x4000000, 0);
    measure("frameadj.exh8000000", 342, 0, 0x8000000, 0);
    measure("frameadj.exh10000000", 342, 0, 0x10000000, 0);
    measure("frameadj.exh20000000", 342, 0, 0x20000000, 0);
    measure("frameadj.exh40000000", 342, 0, 0x40000000, 0);
    measure("frameadj.exh80000000", 342, 0, 0x80000000, 0);
    measure("frameadj.exh80000", 342, 0, 0x80000, 0);
    measure("frameadj.exmdlframe", 342, 0, 1, 0);
    measure("frameadj.exstatic", 342, 0, 0x20000, 0);
    measure("frameadj.exm100000", 342, 0, 0x100000, 0);
    measure("frameadj.exm200000", 342, 0, 0x200000, 0);
    measure("frameadj.exm400000", 342, 0, 0x400000, 0);
    measure("frameadj.exm800000", 342, 0, 0x800000, 0);
    measure("dibpalnul.e0", 398, 0, 0, 0);
    measure("dibpal.e0", 399, 0, 0, 0);
    measure("dasharc.ret", 402, 99, 0, 0);
    measure("dasharc.dash_count", 402, 98, 0, 0);
    measure("dashchord.dash", 405, 0, 0, 0);
    measure("dashchord.solid", 405, 1, 0, 0);
    measure("dasharc.solid_count", 402, 97, 0, 0);
    measure("dashpoly.row0", 401, 0, 0, 0);
    measure("dashpoly.row1", 401, 1, 0, 0);
    measure("dashpoly.row7", 401, 7, 0, 0);
    measure("sdipal.x0", 400, 0, 0, 0);
    measure("setdibct.dib32", 408, 0, 0, 0);
    measure("getpal.e0", 409, 0, 0, 0);
    measure("setdibpal.x0", 410, 0, 0, 0);
    measure("cdibpal.x0", 411, 0, 0, 0);
    measure("cdibpal.idx9", 411, 0, 9, 0);
    measure("cdibpal.idx10", 411, 0, 10, 0);
    measure("cdibpal.idx249", 411, 0, 249, 0);
    measure("cdibpal.idx255", 411, 0, 255, 0);
    measure("cdibpal.idx257", 411, 0, 257, 0);
    measure("cdibpal.idx300", 411, 0, 300, 0);
    measure("cdibpal.idx65535", 411, 0, 65535, 0);
    measure("cdibpaldc.custom", 412, 0, 0, 0);
    measure("dashpos.base", 413, 2, 2, 38);
    measure("dashpos.x1", 413, 3, 2, 38);
    measure("dashpos.y1", 413, 2, 3, 38);
    measure("dashpos.w39", 413, 2, 2, 39);
    measure("dashpos.w37", 413, 2, 2, 37);
    measure("dashpos.x24", 413, 26, 2, 38);
    measure("dashpos.h19", 413, 2, 2, 38 | (19 << 16));
    measure("dashpos.h17", 413, 2, 2, 38 | (17 << 16));
    measure("dashpos.w39h19", 413, 2, 2, 39 | (19 << 16));
    measure("dashrect.top", 340, 1, 0, 0);
    measure("dashrect.right", 340, 1, 1, 0);
    measure("dashrect.bottom", 340, 1, 2, 0);
    measure("dashrect.left", 340, 1, 3, 0);
    measure("dashrect.dot_top", 340, 2, 0, 0);
    measure("dashpoly2.top", 414, 0, 0, 0);
    measure("dashpoly2.left", 414, 1, 0, 0);
    measure("dashopen.top", 415, 0, 0, 0);
    measure("dashopen.diag", 415, 1, 0, 0);
    measure("dashpolyr.top", 416, 0, 0, 0);
    measure("dashpolyr.left", 416, 1, 0, 0);
    measure("dashcont.poly", 417, 0, 0, 0);
    measure("dashcont.after", 417, 1, 0, 0);
    measure("cdibpal.d0", 411, 0, 0, 0);
    measure("cdibpal.d1", 411, 0, 1, 0);
    measure("cdibpal.d2", 411, 0, 2, 0);
    measure("cdibpal.d3", 411, 0, 3, 0);
    measure("cdibpal.d4", 411, 0, 4, 0);
    measure("cdibpal.d5", 411, 0, 5, 0);
    measure("cdibpal.d6", 411, 0, 6, 0);
    measure("cdibpal.d7", 411, 0, 7, 0);
    measure("cdibpal.d8", 411, 0, 8, 0);
    measure("cdibpal.d9", 411, 0, 9, 0);
    measure("cdibpal.d10", 411, 0, 10, 0);
    measure("cdibpal.d11", 411, 0, 11, 0);
    measure("cdibpal.d12", 411, 0, 12, 0);
    measure("cdibpal.d13", 411, 0, 13, 0);
    measure("cdibpal.d14", 411, 0, 14, 0);
    measure("cdibpal.d15", 411, 0, 15, 0);
    measure("cdibpal.d16", 411, 0, 16, 0);
    measure("cdibpal.d17", 411, 0, 17, 0);
    measure("cdibpal.d18", 411, 0, 18, 0);
    measure("cdibpal.d19", 411, 0, 19, 0);
    measure("cdibpal.x1", 411, 1, 0, 0);
    measure("setdibpal.x1", 410, 1, 0, 0);
    measure("setdibpal.x2", 410, 2, 0, 0);
    measure("getpal.e1", 409, 1, 0, 0);
    measure("getpal.e2", 409, 2, 0, 0);
    measure("getpal.e3", 409, 3, 0, 0);
    measure("setdibct.mono", 408, 1, 0, 0);
    measure("tabrange.f0c256", 406, 0, 256, 0);
    measure("tabrange.f255c1", 406, 255, 1, 0);
    measure("tabrange.f255c2", 406, 255, 2, 0);
    measure("tabrange.f256c1", 406, 256, 1, 0);
    measure("tabrange.f250c10", 406, 250, 10, 0);
    measure("tabrange.f0c300", 406, 0, 300, 0);
    measure("tabrangeget.f255c1", 407, 255, 1, 0);
    measure("tabrangeget.f255c2", 407, 255, 2, 0);
    measure("tabrangeget.f256c1", 407, 256, 1, 0);
    measure("tabrangeget.f250c10", 407, 250, 10, 0);
    measure("sdidepth.d32x0", 404, 32, 0, 0);
    measure("sdidepth.d32x1", 404, 32, 1, 0);
    measure("sdidepth.d24x0", 404, 24, 0, 0);
    measure("sdidepth.d24x1", 404, 24, 1, 0);
    measure("sdidepth.d16x0", 404, 16, 0, 0);
    measure("sdidepth.d16x1", 404, 16, 1, 0);
    measure("sdidepth.d8x0", 404, 8, 0, 0);
    measure("sdidepth.d8x1", 404, 8, 1, 0);
    measure("sdidepth.d4x0", 404, 4, 0, 0);
    measure("sdidepth.d4x1", 404, 4, 1, 0);
    measure("sdidepth.d1x0", 404, 1, 0, 0);
    measure("sdidepth.d1x1", 404, 1, 1, 0);
    measure("sdipal.x1", 400, 1, 0, 0);
    measure("sdipal.x2", 400, 2, 0, 0);
    measure("sdipal.x3", 400, 3, 0, 0);
    measure("sdipal.x4", 400, 4, 0, 0);
    measure("sdipal.x5", 400, 5, 0, 0);
    measure("dibpal.e1", 399, 1, 0, 0);
    measure("dibpal.e2", 399, 2, 0, 0);
    measure("dibpal.e3", 399, 3, 0, 0);
    measure("dibpal.e4", 399, 4, 0, 0);
    measure("dibpal.e5", 399, 5, 0, 0);
    measure("dibpal.e6", 399, 6, 0, 0);
    measure("dibpal.e7", 399, 7, 0, 0);
    measure("emptytab.red", 341, 0x00ff0000, 0, 0);
    measure("emptytab.green", 341, 0x0000ff00, 0, 0);
    measure("emptytab.blue", 341, 0x000000ff, 0, 0);
    measure("emptytab.white", 341, 0x00ffffff, 0, 0);
    measure("emptytab.black", 341, 0, 0, 0);
    measure("cursor.hash_arrow", 261, (DWORD)(pages2 + 0xd80), 0, 0);
    measure("cursor.hash_ibeam", 261, (DWORD)(pages2 + 0xda0), 0, 0);
    measure("cursor.hash_bad", 261, (DWORD)(pages2 + 0xdc0), 0, 0);
    measure("cursor.hash_empty", 261, (DWORD)(pages2 + 0xde0), 0, 0);
    measure("cursor.num_arrow", 261, 32512, 0, 0);
    measure("cursor.num_ibeam", 261, 32513, 0, 0);
    measure("cursor.num_wait", 261, 32514, 0, 0);
    measure("getdibq.v4", 290, 0, (DWORD)(pages + 0xd40), 0);
    measure("regkey.len255", 40, (DWORD)(pages2 + 0x500), 0, 0);
    measure("regopen.hkcu", 212, 0x80000001, 0, 0);
    measure("regopen.hkcr", 212, 0x80000000, 0, 0);
    measure("regopen.hkcc", 212, 0x80000005, 0, 0);
    measure("strdib.control", 236, 0, (DWORD)(pages + 0xd00), 0);
    measure("strdib.info_null", 236, 0, 0, 0);
    measure("setdib.control", 235, (DWORD)dc, (DWORD)(pages + 0xd00), 0);
    measure("setdib.colorbmp", 397, 0, (DWORD)(pages + 0xd00), 0);
    measure("setdib.info_ro", 235, (DWORD)dc, (DWORD)readonly_page, 0);
    measure("heapalloc.wild", 258, 0xdead0000, 0, 0);
    measure("heapalloc.zero", 258, 0, 0, 0);
    measure("heapfree.cross", 259, 0, 0, 0);
    measure("ipic.width_outwild", 274, 1, 0x400000, 0);
    measure("cstream.outwild", 276, 0x400000, 0, 0);
    *(DWORD *)(pages + 0xb20) = 250;
    measure("regenum.outnull", 186, 0, 0, 0);
    *(DWORD *)(pages + 0xb20) = 250;
    measure("regenum.outro", 186, (DWORD)readonly_page, 0, 0);
    *(DWORD *)(pages + 0xb20) = 250;
    measure("regenum.control", 186, (DWORD)(pages2 + 0x700), 0, 0);
    *(DWORD *)(pages + 0xb20) = 2;
    measure("regenum.small", 186, (DWORD)(pages2 + 0x710), 0, 0);
    *(DWORD *)(pages + 0xb20) = 4;
    measure("regenum.edge", 186, (DWORD)(pages2 + 0x720), 0, 0);
    *(DWORD *)(pages + 0xb20) = 5;
    measure("regenum.exact", 186, (DWORD)(pages2 + 0x730), 0, 0);
    measure("strdibbit.ctl8", 332, 8, 0, 0);
    measure("strdibbit.used300", 332, 8, 300, 0);
    measure("istream.zeros", 270, (DWORD)(pages + 0x700), 0, 0);
    measure("ipic.width_zeros", 274, (DWORD)(pages + 0x700), (DWORD)(pages + 0x600), 0);
    measure("comarg.flip_dd", 230, (DWORD)dd7, 0, 0);
    measure("comarg.setpalette_dd", 273, (DWORD)dd7, 0, 0);
    measure("comarg.attach_dd", 229, (DWORD)dd7, 0, 0);
    measure("comarg.blt_dd", 240, (DWORD)dd7, 0, 0);
    measure("comarg.delattach_dd", 271, 0, (DWORD)dd7, 0);
    measure("comarg.setclipper_dd", 272, (DWORD)dd7, 0, 0);
    measure("comarg.bltfast_dd", 241, (DWORD)dd7, 0, 0);
    measure("comkind.islost_dd", 222, (DWORD)dd7, 0, 0);
    measure("comkind.islost_ds", 222, (DWORD)ds8, 0, 0);
    measure("comkind.getdm_surf", 228, (DWORD)surf, 0, 0);
    measure("d3devict.dd7", 315, (DWORD)dd7, 0, 0);
    {
        /* 輝度の全掃引 — 白黒へのブラシのディザの敷居を位置ごとに較正する */
        char nm[8];
        int lv;
        for (lv = 0; lv < 256; lv = lv + 1) {
            nm[0] = 's'; nm[1] = 'm'; nm[2] = 'g'; nm[3] = '.';
            nm[4] = (char)("0123456789abcdef"[lv >> 4]);
            nm[5] = (char)("0123456789abcdef"[lv & 15]);
            nm[6] = 0;
            measure(nm, 325, (DWORD)(lv * 0x10101), 0, 0);
        }
    }
    {
        /* 単チャンネルの掃引 — 輝度の係数をチャンネルごとに較正する */
        char nm[8];
        int lv;
        for (lv = 0; lv < 256; lv = lv + 1) {
            nm[0] = 's'; nm[1] = 'm'; nm[2] = 'r'; nm[3] = '.';
            nm[4] = (char)("0123456789abcdef"[lv >> 4]);
            nm[5] = (char)("0123456789abcdef"[lv & 15]);
            nm[6] = 0;
            measure(nm, 325, (DWORD)lv, 0, 0);
            nm[2] = 'n';
            measure(nm, 325, (DWORD)(lv << 8), 0, 0);
            nm[2] = 'b';
            measure(nm, 325, (DWORD)(lv << 16), 0, 0);
        }
    }
    measure("sm.red", 325, 0x000000ff, 0, 0);
    measure("sm.green", 325, 0x0000ff00, 0, 0);
    measure("sm.yellow", 325, 0x0000ffff, 0, 0);
    measure("sm.gray7f", 325, 0x007f7f7f, 0, 0);
    measure("sm.gray80", 325, 0x00808080, 0, 0);
    measure("sm.gray40", 325, 0x00404040, 0, 0);
    measure("sm.grayc0", 325, 0x00c0c0c0, 0, 0);
    measure("sm.g20", 325, 0x00202020, 0, 0);
    measure("sm.g60", 325, 0x00606060, 0, 0);
    measure("sm.ga0", 325, 0x00a0a0a0, 0, 0);
    measure("sm.ge0", 325, 0x00e0e0e0, 0, 0);
    measure("sm.blue", 325, 0x00ff0000, 0, 0);
    measure("frameadj.exstaticthick", 342, 0x40000, 0x20000, 0);
    measure("drawtext.in_null", 27, (DWORD)dc, 0, (DWORD)(pages + 0x40));
    measure("drawtext.rect_null", 27, (DWORD)dc, (DWORD)edge, 0);
    measure("drawtext.rect_ro", 27, (DWORD)dc, (DWORD)edge, (DWORD)readonly_page);
    measure("cbmpfmt.b1", 403, 1, 1, 0);
    measure("cbmpfmt.b4", 403, 4, 1, 0);
    measure("cbmpfmt.b8", 403, 8, 1, 0);
    measure("cbmpfmt.b16", 403, 16, 1, 0);
    measure("cbmpfmt.b24", 403, 24, 1, 0);
    measure("cbmpfmt.b32", 403, 32, 1, 0);
    measure("xthread.getdc", 418, 0, 0, 0);
    measure("xthread.textlen", 418, 1, 0, 0);
    measure("xthread.gettext", 418, 2, 0, 0);
    measure("xthread.settext", 418, 3, 0, 0);
    measure("xthread.invalidate", 418, 4, 0, 0);
    measure("xthread.capture", 418, 6, 0, 0);
    measure("xthread.timer", 418, 7, 0, 0);
    measure("xthread.sendlen", 418, 8, 0, 0);
    measure("fv.sizes", 349, 0, 0, 0); /* 切り詰めの債務 — 小さい入れ物は構造ごとに詰めて成功する (fvsz.wlen96 の wLength 44) */
    measure("etorect.null", 234, 0, 0, 0);
    measure("etorect.control", 234, (DWORD)(pages + 0x40), 0, 0);
    measure("xthread.setpos", 418, 5, 0, 0); /* heap 系より前 — 実機は heap で死ぬので後ろでは測れない。実機は TRUE・エラー温存 */
    measure("heapalloc.readable", 258, (DWORD)pages, 0, 0);
    measure("heapalloc.exe", 258, 0x400000, 0, 0);
    measure("heapfree.readable", 259, (DWORD)pages, 0, 0);
    measure("gsize.brush", 190, (DWORD)brush, 0, 0);
    measure("gsize.interior", 190, (DWORD)gptr, 0, 0); /* 債務 — 実機は GDI のハンドルを GlobalSize に渡すと回復不能に死ぬ (掃引の最後尾に置く) */
    put("membad: done\r\n");
    ExitProcess(42);
}
