/* 32 ビットと x64 のどちらでも、語とハンドルを行き来する (ハンドルは符号を広げる)。 */
#define HANDLE_OF(value) ((HANDLE)(__INTPTR_TYPE__)(int)(value))
#define WORD_OF(handle) ((DWORD)(__UINTPTR_TYPE__)(handle))

/* DPI の関数の宣言 (guest/dpictx.c・guest/dpimetrics.c)。 */
#ifndef SAKE_GUEST_DPIIMPORTS_H
#define SAKE_GUEST_DPIIMPORTS_H

IMPORT HANDLE WINAPI GetThreadDpiAwarenessContext(void);
IMPORT HANDLE WINAPI SetThreadDpiAwarenessContext(HANDLE context);
IMPORT HANDLE WINAPI GetWindowDpiAwarenessContext(HWND window);
IMPORT int WINAPI GetAwarenessFromDpiAwarenessContext(HANDLE context);
IMPORT UINT WINAPI GetDpiFromDpiAwarenessContext(HANDLE context);
IMPORT BOOL WINAPI AreDpiAwarenessContextsEqual(HANDLE a, HANDLE b);
IMPORT BOOL WINAPI IsValidDpiAwarenessContext(HANDLE context);
IMPORT BOOL WINAPI SetProcessDpiAwarenessContext(HANDLE context);
IMPORT BOOL WINAPI IsProcessDPIAware(void);
IMPORT UINT WINAPI GetDpiForWindow(HWND window);
IMPORT UINT WINAPI GetDpiForSystem(void);
IMPORT UINT WINAPI GetSystemDpiForProcess(HANDLE process);
IMPORT BOOL WINAPI EnableNonClientDpiScaling(HWND window);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT int WINAPI GetSystemMetricsForDpi(int index, UINT dpi);
IMPORT BOOL WINAPI AdjustWindowRectExForDpi(RECT *rect, DWORD style, BOOL menu, DWORD ex_style, UINT dpi);
IMPORT BOOL WINAPI SystemParametersInfoForDpi(UINT action, UINT param, void *value, UINT ini, UINT dpi);

#endif
