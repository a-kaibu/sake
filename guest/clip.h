/*
 * クリップボードを測るゲスト (guest/clipboard.c・guest/clipboard2.c) が共に使う宣言と書き出し。
 */
#ifndef SAKE_GUEST_CLIP_H
#define SAKE_GUEST_CLIP_H

#include "out.h"
#include "user.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI OpenClipboard(HWND owner);
IMPORT BOOL WINAPI CloseClipboard(void);
IMPORT BOOL WINAPI EmptyClipboard(void);
IMPORT HANDLE WINAPI SetClipboardData(UINT format, HANDLE memory);
IMPORT HANDLE WINAPI GetClipboardData(UINT format);
IMPORT BOOL WINAPI IsClipboardFormatAvailable(UINT format);
IMPORT int WINAPI CountClipboardFormats(void);
IMPORT UINT WINAPI EnumClipboardFormats(UINT format);
IMPORT int WINAPI GetPriorityClipboardFormat(UINT *formats, int count);
IMPORT int WINAPI GetClipboardFormatNameA(UINT format, char *name, int size);
IMPORT UINT WINAPI RegisterClipboardFormatA(LPCSTR name);
IMPORT UINT WINAPI RegisterClipboardFormatW(const WCHAR *name);
IMPORT DWORD WINAPI GetClipboardSequenceNumber(void);
IMPORT HWND WINAPI GetClipboardOwner(void);
IMPORT HWND WINAPI GetOpenClipboardWindow(void);
IMPORT DWORD WINAPI GetWindowThreadProcessId(HWND hwnd, DWORD *process);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HWND WINAPI SetClipboardViewer(HWND hwnd);
IMPORT HWND WINAPI GetClipboardViewer(void);
IMPORT BOOL WINAPI ChangeClipboardChain(HWND hwnd, HWND next);
IMPORT BOOL WINAPI AddClipboardFormatListener(HWND hwnd);
IMPORT BOOL WINAPI RemoveClipboardFormatListener(HWND hwnd);

IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT HANDLE WINAPI GlobalAlloc(DWORD flags, DWORD bytes);
IMPORT LPVOID WINAPI GlobalLock(HANDLE memory);
IMPORT BOOL WINAPI GlobalUnlock(HANDLE memory);
IMPORT DWORD WINAPI GlobalSize(HANDLE memory);
IMPORT DWORD WINAPI GlobalFlags(HANDLE memory);

#define MARK 1234u
#define GMEM_FIXED 0u
#define GMEM_MOVEABLE 2u
#define CF_TEXT 1u
#define CF_SYLK 4u
#define CF_OEMTEXT 7u
#define CF_UNICODETEXT 13u
#define CF_LOCALE 16u
#define CF_PRIVATEFIRST 0x200u
#define WM_RENDERFORMAT 0x0305u
#define WM_RENDERALLFORMATS 0x0306u
#define WM_DESTROYCLIPBOARD 0x0307u
#define WM_DRAWCLIPBOARD 0x0308u
#define WM_CHANGECBCHAIN 0x030Du
#define WM_CLIPBOARDUPDATE 0x031Du

static void value(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

/*
 * クリップボードを開く。中身が変わると、Windows のクリップボードの履歴のサービスなど、他のプロセスが少しの間だけ開く。その間の
 * OpenClipboard は ERROR_ACCESS_DENIED で失敗するので、閉じるまで待って開き直す。自分のスレッドが開いているための失敗は、待っても
 * 同じ失敗になる。ゲストは OpenClipboard を直に呼べない (下の poison)。
 */
static BOOL open_clipboard(HWND owner) {
    DWORD before = GetLastError();
    DWORD tries;
    for (tries = 0; tries < 40; tries++) {
        if (OpenClipboard(owner)) {
            if (tries != 0) {
                SetLastError(before);
            }
            return TRUE;
        }
        if (GetLastError() != 5) {
            return FALSE;
        }
        Sleep(5);
        SetLastError(before);
    }
    return OpenClipboard(owner);
}
#pragma GCC poison OpenClipboard

/*
 * クリップボードを開いているこのプロセスのウィンドウ。中身が変わった直後は、Windows の他のプロセスのウィンドウが少しの間だけ
 * 開くので、それは NULL にする。ゲストは GetOpenClipboardWindow を直に呼べない (下の poison)。
 */
static HWND open_clipboard_window(void) {
    HWND hwnd = GetOpenClipboardWindow();
    DWORD before = GetLastError();
    DWORD process = 0;
    if (hwnd == NULL) {
        return NULL;
    }
    GetWindowThreadProcessId(hwnd, &process);
    SetLastError(before);
    return process == GetCurrentProcessId() ? hwnd : NULL;
}
#pragma GCC poison GetOpenClipboardWindow

static HANDLE memory(DWORD flags, const void *bytes, DWORD size) {
    HANDLE handle = GlobalAlloc(flags, size);
    unsigned char *to = GlobalLock(handle);
    for (DWORD i = 0; i < size; i++) {
        to[i] = ((const unsigned char *)bytes)[i];
    }
    GlobalUnlock(handle);
    SetLastError(MARK);
    return handle;
}

static HANDLE text(LPCSTR string) {
    return memory(GMEM_MOVEABLE, string, length(string) + 1);
}

#endif
