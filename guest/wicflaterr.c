/*
 * WICConvertBitmapSource が最後のエラーを 0 にする時の測定: 他の windowscodecs の関数を呼ぶ前と後で、変換の後の最後のエラーを書く。
 */
#include "wicmeta.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI CreateFileMappingA(HANDLE file, void *security, DWORD protect, DWORD high, DWORD low, LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *CONVERT)(const GUID *, void *, void **);
typedef HRESULT(WINAPI *CREATE)(DWORD, void **);
typedef HRESULT(WINAPI *TO_NAME)(const GUID *, DWORD, WCHAR *, DWORD *);
typedef HRESULT(WINAPI *SCHEMA)(const GUID *, WCHAR *, DWORD, WCHAR *, DWORD *);
typedef HRESULT(WINAPI *SECTION)(DWORD, DWORD, const GUID *, HANDLE, DWORD, DWORD, void **);
typedef HRESULT(WINAPI *SIZE_OF)(void *, DWORD *, DWORD *);
typedef HRESULT(WINAPI *TO_GUID)(const WCHAR *, GUID *);

static CONVERT convert;
static void *source;

static void tried(const char *when) {
    DWORD i;
    put(when);
    put("\r\n");
    for (i = 0; i < 3; i++) {
        void *made = NULL;
        SetLastError(MARK);
        show("  convert", convert(&formats[i == 1 ? F_BGRA : F_BGR24].guid, source, &made));
        SetLastError(MARK);
        line("    release", RELEASE(made));
        show("    after", 0);
    }
    SetLastError(MARK);
}

void entry(void) {
    HANDLE module = LoadLibraryA("windowscodecs.dll");
    CREATE create = (CREATE)GetProcAddress(module, "WICCreateImagingFactory_Proxy");
    TO_NAME to_name = (TO_NAME)GetProcAddress(module, "WICMapGuidToShortName");
    TO_GUID to_guid = (TO_GUID)GetProcAddress(module, "WICMapShortNameToGuid");
    static DWORD pixels[64];
    SCHEMA schema = (SCHEMA)GetProcAddress(module, "WICMapSchemaToName");
    SECTION section = (SECTION)GetProcAddress(module, "WICCreateBitmapFromSection");
    SIZE_OF size = (SIZE_OF)GetProcAddress(module, "IWICBitmapSource_GetSize_Proxy");
    HANDLE mapping = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, 4, 0, 4096, NULL);
    DWORD width, height;
    static WCHAR schemas[64];
    void *first, *made;
    WCHAR name[32];
    GUID guid;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    widen(schemas, "http://ns.adobe.com/tiff/1.0/");
    convert = (CONVERT)GetProcAddress(module, "WICConvertBitmapSource");
    void *wic = factory();
    CALL7(wic, NEW_BITMAP_MEMORY, 4, 2, &formats[F_BGRA].guid, 32, 64, pixels, &source);
    tried("start");
    SetLastError(MARK);
    show("to name", to_name(&formats[F_BGRA].guid, 32, name, &i));
    tried("format");
    widen(name, "png");
    SetLastError(MARK);
    show("to guid", to_guid(name, &guid));
    tried("guid");
    SetLastError(MARK);
    show("to name", to_name(&guid, 32, name, &i));
    tried("name");
    SetLastError(MARK);
    show("schema", schema(&guid, schemas, 32, name, &i));
    tried("schema");
    SetLastError(MARK);
    show("section", section(4, 2, &formats[F_BGRA].guid, mapping, 16, 0, &first));
    tried("section");
    SetLastError(MARK);
    show("size", size(source, &width, &height));
    tried("proxy");
    for (i = 0x236; i < 0x238; i++) {
        SetLastError(MARK);
        show("create", create(i, &first));
        tried("created");
        RELEASE(first);
        tried("released");
    }
    SetLastError(MARK);
    widen(name, "png");
    show("to guid", to_guid(name, &guid));
    tried("guid");
    show("to name", to_name(&guid, 32, name, &i));
    tried("name");
    CoInitialize(NULL);
    tried("initialized");
    CoCreateInstance(&CLSID_WIC1, NULL, 1, &IID_WICFACTORY, &made);
    tried("two");
    RELEASE(made);
    tried("one");
    RELEASE(wic);
    tried("none");
    ExitProcess(42);
}
