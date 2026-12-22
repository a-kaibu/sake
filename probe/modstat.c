#include "out.h"
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI K32EnumProcessModules(HANDLE process, HANDLE *modules, DWORD size, DWORD *needed);
IMPORT int WINAPI HidD_GetHidGuid(void *);
IMPORT int WINAPI GetDesktopWindow(void);
IMPORT int WINAPI GetFileVersionInfoSizeA(LPCSTR, DWORD *);
IMPORT int WINAPI CoInitialize(void *);
IMPORT int WINAPI PathFileExistsA(LPCSTR);
IMPORT int WINAPI RegCloseKey(HANDLE);
IMPORT int WINAPI GetStockObject(int);
IMPORT int WINAPI SHGetMalloc(void *);
IMPORT int WINAPI wglGetCurrentDC(void);
IMPORT DWORD WINAPI timeGetTime(void);
IMPORT int WINAPI WSAGetLastError(void);
IMPORT int WINAPI SysAllocString(void *);
IMPORT int WINAPI ImmGetDefaultIMEWnd(HANDLE);
IMPORT int WINAPI DnsFree(void *, int);
IMPORT int WINAPI GetNumberOfInterfaces(void *);
IMPORT int WINAPI WinHttpCheckPlatform(void);
static HANDLE modules[400];
static char name[300];
static void *volatile keep[20];
void entry(void) {
    DWORD needed = 0, i, k, from;
    unsigned char *base = (unsigned char *)GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
#ifdef ALL
    keep[0] = (void *)HidD_GetHidGuid; keep[2] = (void *)GetFileVersionInfoSizeA; keep[4] = (void *)PathFileExistsA; keep[8] = (void *)wglGetCurrentDC;
    keep[9] = (void *)timeGetTime; keep[10] = (void *)WSAGetLastError; keep[11] = (void *)SysAllocString; keep[12] = (void *)ImmGetDefaultIMEWnd; keep[13] = (void *)DnsFree;
    keep[14] = (void *)GetNumberOfInterfaces; keep[15] = (void *)WinHttpCheckPlatform;
#endif
    keep[1] = (void *)GetDesktopWindow; keep[3] = (void *)CoInitialize; keep[5] = (void *)RegCloseKey; keep[6] = (void *)GetStockObject; keep[7] = (void *)SHGetMalloc;
    {
        DWORD nt = *(DWORD *)(base + 60), dir = *(DWORD *)(base + nt + 128);
        put("imports");
        for (; *(DWORD *)(base + dir + 12); dir += 20) { put(" "); put((char *)base + *(DWORD *)(base + dir + 12)); }
        put("\r\n");
    }
    for (k = 0; k < 2; k++) {
        K32EnumProcessModules(GetCurrentProcess(), modules, sizeof modules, &needed);
        put("list");
        for (i = 0; i < needed / 4; i++) {
            DWORD j;
            GetModuleFileNameA(modules[i], name, 300);
            for (j = 0, from = 0; name[j]; j++) if (name[j] == '\\') from = j + 1;
            put(" "); put(i ? name + from : "exe");
        }
        put("\r\n");
        if (!k) { LoadLibraryA("dxgi"); LoadLibraryA("d3d11"); LoadLibraryA("shcore"); }
    }
    ExitProcess(42);
}
