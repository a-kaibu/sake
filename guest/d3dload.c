/*
 * d3dcompiler_47.dll を名前で読み込む縦断シナリオ (kernel32 の LoadLibraryA・GetProcAddress)。ゲームは D3DCompile などを
 * import せずに、こうして引く。名前だけで初めて読み込み、最後のエラーと、引いた D3DCreateBlob の答えを書く。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *CREATE)(DWORD size, void **blob);
typedef DWORD(WINAPI *COUNT)(void *self);

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

void entry(void) {
    static const char *const NAMES[] = {"D3DCreateBlob", "D3DGetBlobPart", "D3DGetDebugInfo", "D3DGetInputAndOutputSignatureBlob", "D3DGetInputSignatureBlob", "D3DGetOutputSignatureBlob", "D3DSetBlobPart", "D3DStripShader"};
    HANDLE module;
    DWORD error, i;
    CREATE create;
    void *blob = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    field("before=", (DWORD)(GetModuleHandleA("d3dcompiler_47.dll") != NULL));
    SetLastError(1234);
    module = LoadLibraryA("d3dcompiler_47.dll");
    error = GetLastError();
    field(" null=", (DWORD)(module == NULL));
    field(" error=", error);
    field(" same=", (DWORD)(GetModuleHandleA("D3DCompiler_47") == module));
    put("\r\n");
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        SetLastError(1234);
        field("found=", (DWORD)(GetProcAddress(module, NAMES[i]) != NULL));
        field(" error=", GetLastError());
        put(" ");
        put(NAMES[i]);
        put("\r\n");
    }
    create = (CREATE)GetProcAddress(module, "D3DCreateBlob");
    SetLastError(1234);
    field("create=", create(12, &blob));
    field(" error=", GetLastError());
    field(" size=", ((COUNT)(*(void ***)blob)[4])(blob));
    field(" left=", ((COUNT)(*(void ***)blob)[2])(blob));
    put("\r\n");
    ExitProcess(42);
}
