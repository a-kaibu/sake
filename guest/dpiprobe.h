/* DPI の意識の文脈のゲストが共に使う、戻り値と最後のエラーを書く手続き。out.h・user.h・dpiimports.h の後に読む。 */
IMPORT HANDLE WINAPI GetCurrentProcess(void);

#define MARK 1234u

static __attribute__((unused)) void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    line(" error", error);
    SetLastError(MARK);
}

static __attribute__((unused)) void describe(const char *name, HANDLE context) {
    put(name);
    put("\r\n");
    SetLastError(MARK);
    answer(" value", WORD_OF(context));
    answer(" valid", (DWORD)IsValidDpiAwarenessContext(context));
    answer(" awareness", (DWORD)GetAwarenessFromDpiAwarenessContext(context));
    answer(" dpi", GetDpiFromDpiAwarenessContext(context));
}

static __attribute__((unused)) void state(void) {
    describe("thread", GetThreadDpiAwarenessContext());
    SetLastError(MARK);
    answer("process.aware", (DWORD)IsProcessDPIAware());
    answer("process.dpi", GetSystemDpiForProcess(GetCurrentProcess()));
}

static __attribute__((unused)) HWND window(void) {
    static BOOL registered;
    if (!registered) {
        WNDCLASSA class = {0};
        class.proc = DefWindowProcA;
        class.class_name = "dpiprobe";
        registered = RegisterClassA(&class) != 0;
    }
    return CreateWindowExA(0, "dpiprobe", "w", 0x00CF0000u, 0, 0, 200, 100, NULL, NULL, NULL, NULL);
}

static __attribute__((unused)) void window_context(const char *name, HWND made) {
    put(name);
    put("\r\n");
    describe(" window.context", GetWindowDpiAwarenessContext(made));
    SetLastError(MARK);
    answer(" window.dpi", GetDpiForWindow(made));
}

static __attribute__((unused)) void set_thread(DWORD value) {
    HANDLE kept;
    line("set.thread", value);
    put_hex(value);
    put("\r\n");
    SetLastError(MARK);
    kept = SetThreadDpiAwarenessContext(HANDLE_OF(value));
    answer(" previous", WORD_OF(kept));
    describe("thread", GetThreadDpiAwarenessContext());
    if (kept != NULL) {
        SetLastError(MARK);
        answer(" restore", WORD_OF(SetThreadDpiAwarenessContext(kept)));
    }
}

static __attribute__((unused)) void set_process(DWORD value) {
    put("set.process ");
    put_hex(value);
    put("\r\n");
    SetLastError(MARK);
    answer(" result", (DWORD)SetProcessDpiAwarenessContext(HANDLE_OF(value)));
}
