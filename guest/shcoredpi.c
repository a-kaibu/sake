/* shcore の SetProcessDpiAwareness・GetProcessDpiAwareness・GetScaleFactorForMonitor。意識はプロセスで一度だけ決まるので、
 * 決める前と後を順に呼ぶ。 実機の記録は guest/shcoredpi.golden。 */
#include "out.h"

IMPORT long WINAPI SetProcessDpiAwareness(DWORD value);
IMPORT long WINAPI GetProcessDpiAwareness(HANDLE process, DWORD *value);
IMPORT long WINAPI GetScaleFactorForMonitor(void *monitor, DWORD *scale);
IMPORT void *WINAPI MonitorFromWindow(HANDLE window, DWORD flags);
IMPORT HANDLE WINAPI GetThreadDpiAwarenessContext(void);
IMPORT int WINAPI GetAwarenessFromDpiAwarenessContext(HANDLE context);
IMPORT BOOL WINAPI IsProcessDPIAware(void);
IMPORT HANDLE WINAPI GetCurrentProcess(void);

#define MARK 1234u

static void result(const char *name, long value) {
    DWORD error = GetLastError();
    line(name, (DWORD)value);
    line(" error", error);
}

static void set(const char *name, DWORD value) {
    SetLastError(MARK);
    result(name, SetProcessDpiAwareness(value));
}

static void get(const char *name, HANDLE process) {
    DWORD value = 0xEEEEEEEEu;
    SetLastError(MARK);
    result(name, GetProcessDpiAwareness(process, &value));
    line(" awareness", value);
}

static void scale(const char *name, void *monitor, int write) {
    DWORD value = 0xEEEEEEEEu;
    SetLastError(MARK);
    result(name, GetScaleFactorForMonitor(monitor, write ? &value : NULL));
    line(" scale", value);
}

static void state(void) {
    line("aware", (DWORD)IsProcessDPIAware());
    line(" thread", (DWORD)GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext()));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    get("get.first", NULL);
    get("get.self", GetCurrentProcess());
    get("get.bad", (HANDLE)0x1234);
    SetLastError(MARK);
    result("get.null", GetProcessDpiAwareness(NULL, NULL));
    set("set.three", 3);
    set("set.minus", 0xFFFFFFFFu);
    state();
    set("set.system", 1);
    state();
    get("get.set", NULL);
    set("set.again", 1);
    set("set.unaware", 0);
    set("set.bad", 7);
    get("get.kept", NULL);
    scale("scale.primary", MonitorFromWindow(NULL, 1), 1);
    scale("scale.null", NULL, 1);
    scale("scale.bad", (void *)0x1234, 1);
    scale("scale.out", MonitorFromWindow(NULL, 1), 0);
    ExitProcess(0);
}
