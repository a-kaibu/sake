/* 終わりに A も W も付かない名前の CreatePropertySheetPage が、A と同じ関数かを問うゲスト。 */
#include "out.h"
#include "user.h"

IMPORT void *WINAPI CreatePropertySheetPage(const DWORD *page);
IMPORT void *WINAPI CreatePropertySheetPageA(const DWORD *page);
IMPORT void *WINAPI CreatePropertySheetPageW(const DWORD *page);
IMPORT BOOL WINAPI DestroyPropertySheetPage(void *page);

static UINT WINAPI callback(HWND window, UINT message, const DWORD *page) {
    (void)window;
    line("message", message);
    line("flags", page[1]);
    put("title=");
    put((const char *)page[5]);
    put("\r\n");
    return 0;
}

void entry(void) {
    DWORD page[14];
    void *made;
    int i;
    for (i = 0; i < 14; i++) {
        page[i] = 0;
    }
    page[0] = 56;
    page[1] = 0x4088;
    page[5] = (DWORD)"title";
    page[8] = (DWORD)callback;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("same.a", (DWORD)&CreatePropertySheetPage == (DWORD)&CreatePropertySheetPageA);
    line("same.w", (DWORD)&CreatePropertySheetPage == (DWORD)&CreatePropertySheetPageW);
    made = CreatePropertySheetPage(page);
    line("made", made != NULL);
    line("destroyed", (DWORD)DestroyPropertySheetPage(made));
    ExitProcess(42);
}
