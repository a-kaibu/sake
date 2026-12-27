/* CALLBACK_WINDOW に窓でない値を渡したときの答えと IsWindow の関係。 */
#include "winmm.h"
#include "out.h"

IMPORT BOOL WINAPI IsWindow(HWND window);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT BOOL WINAPI DestroyWindow(HWND window);
IMPORT HANDLE WINAPI CreateMutexA(void *attributes, BOOL owned, LPCSTR name);

static WAVEFORMATEX format = {1, 1, 8000, 16000, 2, 16, 0};

static void one(const char *name, DWORD value) {
    HWAVEOUT wave = 0;
    DWORD opened;
    put(name);
    put("\r\n");
    line("  value", value);
    line("  iswindow", IsWindow((HWND)value) != 0);
    opened = waveOutOpen(&wave, 0xFFFFFFFFu, &format, value, 0, 0x10000u);
    line("  open", opened);
    if (opened == 0) {
        waveOutClose(wave);
    }
}

void entry(void) {
    HWND window, gone;
    HANDLE event[6];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wavewindow: start\r\n");
    window = CreateWindowExA(0, "STATIC", "w", 0, 0, 0, 10, 10, 0, 0, 0, 0);
    gone = CreateWindowExA(0, "STATIC", "g", 0, 0, 0, 10, 10, 0, 0, 0, 0);
    one("window", (DWORD)window);
    one("window.low", (DWORD)window & 0xFFFF);
    one("desktop", (DWORD)GetDesktopWindow());
    DestroyWindow(gone);
    one("destroyed", (DWORD)gone);
    for (i = 0; i < 6; i++) {
        event[i] = CreateEventA(NULL, TRUE, FALSE, NULL);
        one("event", (DWORD)event[i]);
    }
    one("mutex", (DWORD)CreateMutexA(NULL, FALSE, NULL));
    CloseHandle(event[0]);
    one("closed", (DWORD)event[0]);
    one("n1", 1);
    one("n2", 2);
    one("n4", 4);
    one("n100", 0x100);
    one("n1000", 0x1000);
    one("n8000", 0x8000);
    one("nffff", 0xFFFF);
    one("n10000", 0x10000);
    one("broadcast", 0xFFFF);
    one("minus", 0xFFFFFFFFu);
    put("wavewindow: end\r\n");
    ExitProcess(42);
}
