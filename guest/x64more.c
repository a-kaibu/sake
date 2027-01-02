/*
 * x64 のアプリが呼ぶ advapi32・comctl32・uxtheme・imm32・kernel32・ole32・version の関数の縦断シナリオ: ハッシュ、SID、
 * レジストリの列挙、イメージリスト、テーマ、入力の文脈、スレッドプール、版の資源。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、機械や実行で変わる値 (ハンドル、
 * 時刻、道筋、利用者) を含めない。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned char BYTE;
typedef unsigned int UINT;
typedef void *HKEY, *HWND, *HDC, *HICON, *HIMAGELIST, *HTHEME;
typedef unsigned long long QWORD, ULONG_PTR;
typedef struct { LONG left, top, right, bottom; } RECT;
typedef struct { DWORD data1; unsigned short data2, data3; BYTE data4[8]; } GUID;
typedef struct { BYTE value[6]; } SID_AUTHORITY;
typedef struct { DWORD size, classes; } INITCOMMONCONTROLSEX;
typedef struct { BOOL icon; DWORD x, y; void *mask, *color; } ICONINFO;
typedef struct { unsigned short year, month, day_of_week, day, hour, minute, second, ms; } TIME;

IMPORT BOOL WINAPI CryptAcquireContextW(ULONG_PTR *provider, const WCHAR *container, const WCHAR *name, DWORD type, DWORD flags);
IMPORT BOOL WINAPI CryptCreateHash(ULONG_PTR provider, DWORD algorithm, ULONG_PTR key, DWORD flags, ULONG_PTR *hash);
IMPORT BOOL WINAPI CryptHashData(ULONG_PTR hash, const BYTE *data, DWORD length, DWORD flags);
IMPORT BOOL WINAPI CryptGetHashParam(ULONG_PTR hash, DWORD parameter, BYTE *data, DWORD *length, DWORD flags);
IMPORT BOOL WINAPI CryptDestroyHash(ULONG_PTR hash);
IMPORT BOOL WINAPI CryptReleaseContext(ULONG_PTR provider, DWORD flags);
IMPORT BOOL WINAPI AllocateAndInitializeSid(SID_AUTHORITY *authority, BYTE count, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f, DWORD g, DWORD h, void **sid);
IMPORT void *WINAPI FreeSid(void *sid);
IMPORT BYTE *WINAPI GetSidSubAuthorityCount(void *sid);
IMPORT DWORD *WINAPI GetSidSubAuthority(void *sid, DWORD index);
IMPORT BOOL WINAPI CheckTokenMembership(HANDLE token, void *sid, BOOL *member);
IMPORT LONG WINAPI RegCreateKeyExW(HKEY key, const WCHAR *path, DWORD reserved, WCHAR *class_name, DWORD options, DWORD access, void *security, HKEY *result, DWORD *disposition);
IMPORT LONG WINAPI RegDeleteKeyW(HKEY key, const WCHAR *path);
IMPORT LONG WINAPI RegEnumKeyExW(HKEY key, DWORD index, WCHAR *name, DWORD *length, DWORD *reserved, WCHAR *class_name, DWORD *class_length, void *written);
IMPORT LONG WINAPI RegQueryInfoKeyW(HKEY key, WCHAR *class_name, DWORD *class_length, DWORD *reserved, DWORD *keys, DWORD *max_key, DWORD *max_class, DWORD *values, DWORD *max_name, DWORD *max_data, DWORD *security, void *written);
IMPORT LONG WINAPI RegCloseKey(HKEY key);
IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT HICON WINAPI CreateIconIndirect(ICONINFO *info);
IMPORT void *WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *data);
IMPORT BOOL WINAPI DeleteObject(void *object);
IMPORT BOOL WINAPI DestroyIcon(HICON icon);
IMPORT BOOL WINAPI InitCommonControlsEx(const INITCOMMONCONTROLSEX *init);
IMPORT HIMAGELIST WINAPI ImageList_Create(int width, int height, UINT flags, int initial, int grow);
IMPORT int WINAPI ImageList_ReplaceIcon(HIMAGELIST list, int index, HICON icon);
IMPORT BOOL WINAPI ImageList_Draw(HIMAGELIST list, int index, HDC dc, int x, int y, UINT style);
IMPORT BOOL WINAPI ImageList_GetIconSize(HIMAGELIST list, int *width, int *height);
IMPORT BOOL WINAPI ImageList_SetIconSize(HIMAGELIST list, int width, int height);
IMPORT BOOL WINAPI ImageList_Remove(HIMAGELIST list, int index);
IMPORT BOOL WINAPI ImageList_Destroy(HIMAGELIST list);
typedef struct {
    DWORD size;
    HIMAGELIST list;
    int index;
    HDC dc;
    int x;
    int y;
    int cx;
    int cy;
    int from_x;
    int from_y;
    COLORREF back;
    COLORREF fore;
    UINT style;
    DWORD rop;
    DWORD state;
    DWORD frame;
    COLORREF effect;
} IMAGELISTDRAWPARAMS;
IMPORT BOOL WINAPI ImageList_DrawIndirect(IMAGELISTDRAWPARAMS *params);

/* 構造体の大きさは番地の幅で違う。受ける大きさと受けない大きさの答えを順の桁に並べる。 */
static DWORD indirect(HIMAGELIST list, HDC dc) {
    static const DWORD sizes[5] = {56, 68, 72, sizeof(IMAGELISTDRAWPARAMS), 96};
    DWORD answers = 0;
    int i;
    for (i = 0; i < 5; i++) {
        IMAGELISTDRAWPARAMS params = {0};
        params.size = sizes[i];
        params.list = list;
        params.dc = dc;
        params.from_x = 1;
        params.back = 0xFFFFFFFFu;
        params.fore = 0xFF000000u;
        answers = answers * 16 + (DWORD)ImageList_DrawIndirect(&params);
    }
    return answers;
}
IMPORT BOOL WINAPI ImageList_SetImageCount(HIMAGELIST list, UINT count);
IMPORT BOOL WINAPI ImageList_SetOverlayImage(HIMAGELIST list, int image, int overlay);
IMPORT HICON WINAPI ImageList_GetIcon(HIMAGELIST list, int index, UINT flags);
IMPORT BOOL WINAPI ImageList_Replace(HIMAGELIST list, int index, HANDLE image, HANDLE mask);
IMPORT BOOL WINAPI FlatSB_EnableScrollBar(HWND window, int bar, UINT arrows);
IMPORT BOOL WINAPI FlatSB_GetScrollInfo(HWND window, int bar, UINT *info);
IMPORT BOOL WINAPI FlatSB_GetScrollProp(HWND window, int index, int *value);
IMPORT BOOL WINAPI FlatSB_GetScrollRange(HWND window, int bar, int *min, int *max);
IMPORT int WINAPI FlatSB_SetScrollPos(HWND window, int bar, int pos, BOOL redraw);
IMPORT int WINAPI FlatSB_SetScrollRange(HWND window, int bar, int min, int max, BOOL redraw);
IMPORT BOOL WINAPI FlatSB_ShowScrollBar(HWND window, int bar, BOOL show);
IMPORT HTHEME WINAPI OpenThemeData(HWND window, const WCHAR *classes);
IMPORT long WINAPI DrawThemeBackground(HTHEME theme, HDC dc, int part, int state, const RECT *rect, const RECT *clip);
IMPORT long WINAPI CloseThemeData(HTHEME theme);
typedef long long LRESULT;
typedef struct {
    UINT size, style;
    LRESULT (WINAPI *proc)(HWND, UINT, ULONG_PTR, long long);
    int class_extra, window_extra;
    void *instance, *icon, *cursor, *background;
    const WCHAR *menu_name, *class_name;
    void *small_icon;
} WNDCLASSEXW;
IMPORT LRESULT WINAPI DefWindowProcW(HWND window, UINT message, ULONG_PTR wparam, long long lparam);
IMPORT unsigned short WINAPI RegisterClassExW(const WNDCLASSEXW *cls);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex, const WCHAR *cls, const WCHAR *title, DWORD style, int x, int y, int w, int h, HWND parent, void *menu, void *instance, void *param);
IMPORT void *WINAPI GetModuleHandleW(const WCHAR *name);
IMPORT BOOL WINAPI DestroyWindow(HWND window);
IMPORT void *WINAPI ImmGetContext(HWND window);
IMPORT BOOL WINAPI ImmReleaseContext(HWND window, void *context);
IMPORT void *WINAPI LoadLibraryExA(const char *name, void *file, DWORD flags);
IMPORT __declspec(noreturn) void WINAPI FreeLibraryAndExitThread(void *module, DWORD code);
IMPORT HANDLE WINAPI CreateThread(void *security, QWORD stack, DWORD (WINAPI *start)(void *), void *argument, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT BOOL WINAPI GetExitCodeThread(HANDLE thread, DWORD *code);
IMPORT BOOL WINAPI TerminateThread(HANDLE thread, DWORD code);
IMPORT HANDLE WINAPI CreateEventW(void *security, BOOL manual, BOOL state, const WCHAR *name);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT BOOL WINAPI SystemTimeToTzSpecificLocalTime(const void *zone, const TIME *utc, TIME *local);
IMPORT long WINAPI CoInitialize(void *reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT long WINAPI CLSIDFromProgID(const WCHAR *name, GUID *id);
IMPORT DWORD WINAPI GetFileVersionInfoSizeW(const WCHAR *path, DWORD *handle);

IMPORT LONG WINAPI DwmGetColorizationColor(DWORD *color, BOOL *opaque);
IMPORT unsigned WINAPI GetDpiForSystem(void);

static void hashes(void) {
    ULONG_PTR provider = 0, hash = 0;
    BYTE digest[32];
    DWORD length = sizeof(digest);
    line("acquire", CryptAcquireContextW(&provider, NULL, NULL, 1, 0xf0000000u));
    line("create", CryptCreateHash(provider, 0x8003, 0, 0, &hash));
    line("hash_data", CryptHashData(hash, (const BYTE *)"sake", 4, 0));
    line("get", CryptGetHashParam(hash, 2, digest, &length, 0));
    line("length", length);
    line("digest", ((DWORD)digest[0] << 24) | ((DWORD)digest[1] << 16) | ((DWORD)digest[14] << 8) | digest[15]);
    line("destroy", CryptDestroyHash(hash));
    line("release", CryptReleaseContext(provider, 0));
}

static void sids(void) {
    SID_AUTHORITY authority = {{0, 0, 0, 0, 0, 5}};
    void *everyone = NULL;
    BOOL member = 0;
    line("sid", AllocateAndInitializeSid(&authority, 2, 32, 544, 0, 0, 0, 0, 0, 0, &everyone));
    line("sid_count", *GetSidSubAuthorityCount(everyone));
    line("sid_first", *GetSidSubAuthority(everyone, 0));
    line("member", CheckTokenMembership(NULL, everyone, &member));
    line("member_known", member == 0 || member == 1);
    line("freed", FreeSid(everyone) == NULL);
}

static void keys(void) {
    static const WCHAR path[] = {'S', 'o', 'f', 't', 'w', 'a', 'r', 'e', '\\', 's', 'a', 'k', 'e', '-', 'x', '6', '4', '-', 'm', 'o', 'r', 'e', 0};
    static const WCHAR child[] = {'c', 'h', 'i', 'l', 'd', 0};
    HKEY key = NULL;
    WCHAR name[256];
    DWORD length = 256, subkeys = 0;
    HKEY made = NULL;
    line("open", (DWORD)RegCreateKeyExW((HKEY)(ULONG_PTR)0xffffffff80000001ull, path, 0, NULL, 0, 0xf003f, NULL, &key, NULL));
    line("child", (DWORD)RegCreateKeyExW(key, child, 0, NULL, 0, 0xf003f, NULL, &made, NULL));
    RegCloseKey(made);
    line("enum", (DWORD)RegEnumKeyExW(key, 0, name, &length, NULL, NULL, NULL, NULL));
    line("enum_named", length);
    line("info", (DWORD)RegQueryInfoKeyW(key, NULL, NULL, NULL, &subkeys, NULL, NULL, NULL, NULL, NULL, NULL, NULL));
    line("has_keys", subkeys > 0);
    RegDeleteKeyW(key, child);
    line("close", (DWORD)RegCloseKey(key));
    RegDeleteKeyW((HKEY)(ULONG_PTR)0xffffffff80000001ull, path);
}

static void images(void) {
    static const BYTE shape[32 * 4] = {0};
    static const DWORD colors[32 * 32] = {0};
    ICONINFO info = {1, 0, 0, NULL, NULL};
    INITCOMMONCONTROLSEX init = {8, 0xff};
    HICON icon;
    HIMAGELIST list;
    HDC dc = CreateCompatibleDC(NULL);
    int width = 0, height = 0;
    line("init", InitCommonControlsEx(&init));
    info.mask = CreateBitmap(32, 32, 1, 1, shape);
    info.color = CreateBitmap(32, 32, 1, 32, colors);
    icon = CreateIconIndirect(&info);
    DeleteObject(info.mask);
    DeleteObject(info.color);
    list = ImageList_Create(32, 32, 0x21, 1, 1);
    line("list", list != NULL);
    line("add", (DWORD)ImageList_ReplaceIcon(list, -1, icon));
    line("draw", ImageList_Draw(list, 0, dc, 0, 0, 0));
    line("size", ImageList_GetIconSize(list, &width, &height));
    line("size_value", (DWORD)(width * 256 + height));
    {
        HICON taken = ImageList_GetIcon(list, 0, 0);
        line("icon", taken != NULL);
        DestroyIcon(taken);
    }
    line("replace", ImageList_Replace(list, 0, NULL, NULL));
    line("indirect", indirect(list, dc));
    line("remove", ImageList_Remove(list, 0));
    line("resize", ImageList_SetIconSize(list, 24, 24));
    line("overlay", ImageList_SetOverlayImage(list, 0, 1));
    line("count", ImageList_SetImageCount(list, 2));
    line("destroy", ImageList_Destroy(list));
    DestroyIcon(icon);
    DeleteDC(dc);
}

static LRESULT WINAPI procedure(HWND window, UINT message, ULONG_PTR wparam, long long lparam) {
    return DefWindowProcW(window, message, wparam, lparam);
}

/* 平らなスクロールバーの関数を、差し替えていないウィンドウで呼ぶ (user32 に任せる)。 */
static void flat_scroll(HWND window) {
    UINT info[7] = {28, 0x17};
    int min;
    int max;
    int value;
    FlatSB_SetScrollRange(window, 0, 0, 10, 0);
    FlatSB_SetScrollPos(window, 0, 4, 0);
    FlatSB_GetScrollRange(window, 0, &min, &max);
    FlatSB_GetScrollInfo(window, 0, info);
    FlatSB_ShowScrollBar(window, 0, 0);
    FlatSB_EnableScrollBar(window, 0, 3);
    FlatSB_GetScrollProp(window, 0x100, &value);
    line("flat", (DWORD)(min + max + (int)info[5]));
}

static void themes(void) {
    static const WCHAR button[] = {'B', 'u', 't', 't', 'o', 'n', 0};
    RECT rect = {0, 0, 13, 13};
    HDC dc = CreateCompatibleDC(NULL);
    HTHEME theme = OpenThemeData(NULL, button);
    line("theme", theme != NULL);
    line("background", (DWORD)DrawThemeBackground(theme, dc, 3, 1, &rect, NULL));
    line("theme_closed", (DWORD)CloseThemeData(theme));
    {
        static const WCHAR class_name[] = {'s', 'a', 'k', 'e', 'm', 'o', 'r', 'e', 0};
        WNDCLASSEXW cls = {0};
        HWND window;
        cls.size = sizeof(cls);
        cls.proc = procedure;
        cls.instance = GetModuleHandleW(NULL);
        cls.class_name = class_name;
        RegisterClassExW(&cls);
        window = CreateWindowExW(0, class_name, class_name, 0x00cf0000u, 0, 0, 100, 100, NULL, NULL, cls.instance, NULL);
        void *context = ImmGetContext(window);
        line("context", context != NULL);
        line("context_released", ImmReleaseContext(window, context));
        flat_scroll(window);
        DestroyWindow(window);
    }
    DeleteDC(dc);
}

static DWORD WINAPI leaving(void *argument) {
    FreeLibraryAndExitThread(argument, 7);
}

static DWORD WINAPI waiting(void *argument) {
    WaitForSingleObject(argument, 0xffffffffu);
    return 1;
}

static void threads(void) {
    HANDLE never = CreateEventW(NULL, 1, 0, NULL);
    HANDLE thread = CreateThread(NULL, 0, leaving, LoadLibraryExA("version.dll", NULL, 0), 0, NULL);
    DWORD code = 0;
    WaitForSingleObject(thread, 0xffffffffu);
    GetExitCodeThread(thread, &code);
    line("left", code);
    thread = CreateThread(NULL, 0, waiting, never, 0, NULL);
    line("terminate", TerminateThread(thread, 9));
    WaitForSingleObject(thread, 0xffffffffu);
    GetExitCodeThread(thread, &code);
    line("terminated", code);
}

static void desktop(void) {
    DWORD color = 0;
    BOOL opaque = 2;
    line("colorization", (DWORD)DwmGetColorizationColor(&color, &opaque));
    line("colorization.opaque", (DWORD)opaque);
    line("dpi", GetDpiForSystem());
}

static void others(void) {
    static const WCHAR explorer[] = {'S', 'h', 'e', 'l', 'l', '.', 'E', 'x', 'p', 'l', 'o', 'r', 'e', 'r', '.', '2', 0};
    static const WCHAR missing[] = {'s', 'a', 'k', 'e', '.', 'd', 'l', 'l', 0};
    GUID id = {0};
    TIME utc = {2026, 12, 0, 26, 12, 0, 0, 0};
    TIME local = {0};
    DWORD code = 0, handle = 1;
    line("own_process", GetExitCodeProcess(NULL, &code));
    line("local_time", SystemTimeToTzSpecificLocalTime(NULL, &utc, &local));
    line("local_year", local.year);
    CoInitialize(NULL);
    line("prog", (DWORD)CLSIDFromProgID(explorer, &id));
    line("prog_id", id.data1);
    CoUninitialize();
    line("no_version", GetFileVersionInfoSizeW(missing, &handle));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    hashes();
    sids();
    keys();
    themes();
    images();
    threads();
    others();
    desktop();
    ExitProcess(42);
}
