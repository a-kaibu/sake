/*
 * x64 の hid、winhttp、shcore、appcore、msvfw32、imagehlp の関数。番地の欄を持つ構造体は 0xEE で埋めてから渡し、詰め物も含めて
 * 4 バイトずつ書く。各行は答えと最後のエラー (前に 1234 にする)。
 */
#include "out.h"

IMPORT void WINAPI HidD_GetHidGuid(DWORD *guid);
IMPORT BOOL WINAPI WinHttpGetIEProxyConfigForCurrentUser(void *config);
IMPORT long WINAPI GetDpiForMonitor(void *monitor, int kind, DWORD *x, DWORD *y);
IMPORT long WINAPI AppPolicyGetThreadInitializationType(void *token, DWORD *policy);
IMPORT long WINAPI AppPolicyGetWindowingModel(void *token, DWORD *policy);
IMPORT long WINAPI AppPolicyGetShowDeveloperDiagnostic(void *token, DWORD *policy);
IMPORT void *WINAPI DrawDibOpen(void);
IMPORT BOOL WINAPI DrawDibClose(void *draw);
IMPORT BOOL WINAPI DrawDibDraw(void *draw, void *dc, int x, int y, int width, int height, const void *header, const void *bits, int source_x, int source_y, int source_width, int source_height, DWORD flags);
IMPORT BOOL WINAPI MakeSureDirectoryPathExists(const char *path);
IMPORT BOOL WINAPI SearchTreeForFile(const char *root, const char *name, char *found);

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234u);
}

static void devices(void) {
    DWORD guid[4] = {0, 0, 0, 0}, config[8], across = 0, down = 0, kind = 7, at;
    SetLastError(1234u);
    HidD_GetHidGuid(guid);
    for (at = 0; at < 4; at++) {
        line("hid ", guid[at]);
    }
    for (at = 0; at < 8; at++) {
        config[at] = 0xEEEEEEEEu;
    }
    SetLastError(1234u);
    result("proxy", (DWORD)WinHttpGetIEProxyConfigForCurrentUser(config));
    for (at = 0; at < 8; at++) {
        line("proxy ", config[at]);
    }
    SetLastError(1234u);
    result("proxy.null", (DWORD)WinHttpGetIEProxyConfigForCurrentUser(NULL));
    result("dpi.null", (DWORD)GetDpiForMonitor(NULL, 0, &across, &down));
    result("policy", (DWORD)AppPolicyGetThreadInitializationType((void *)(__INTPTR_TYPE__)-6, &kind));
    line("policy.kind ", kind);
    result("policy.null", (DWORD)AppPolicyGetThreadInitializationType(NULL, &kind));
    result("windowing", (DWORD)AppPolicyGetWindowingModel((void *)(__INTPTR_TYPE__)-4, &kind));
    line("windowing.kind ", kind);
    result("diagnostic", (DWORD)AppPolicyGetShowDeveloperDiagnostic((void *)(__INTPTR_TYPE__)-4, &kind));
    line("diagnostic.kind ", kind);
}

static void drawing(void) {
    void *first, *second;
    SetLastError(1234u);
    first = DrawDibOpen();
    result("draw.open", first != NULL);
    second = DrawDibOpen();
    result("draw.second", second != NULL && second != first);
    result("draw.null", (DWORD)DrawDibDraw(first, NULL, 0, 0, 1, 1, NULL, NULL, 0, 0, 1, 1, 0));
    result("draw.close", (DWORD)DrawDibClose(first));
    result("draw.close.second", (DWORD)DrawDibClose(second));
    result("draw.close.null", (DWORD)DrawDibClose(NULL));
}

static void folders(void) {
    static char path[300];
    HANDLE file;
    SetLastError(1234u);
    result("make", (DWORD)MakeSureDirectoryPathExists("side\\one\\two\\"));
    file = CreateFileA("side\\one\\two\\leaf.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    CloseHandle(file);
    SetLastError(1234u);
    result("search", (DWORD)SearchTreeForFile("side", "leaf.txt", path));
    put("search.ends=");
    {
        DWORD at = 0;
        while (path[at] != 0) {
            at++;
        }
        put(at >= 17 ? path + at - 17 : path);
    }
    put("\r\n");
    SetLastError(1234u);
    result("search.missing", (DWORD)SearchTreeForFile("side", "none.txt", path));
    DeleteFileA("side\\one\\two\\leaf.txt");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64sidedlls: start\r\n");
    devices();
    drawing();
    folders();
    put("x64sidedlls: exit\r\n");
    ExitProcess(42);
}
