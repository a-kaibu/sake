/*
 * guest/exports.c と同じ書き方で、d3dx9_43.dll が export する名前を全て書くゲスト (体験版 47d8 は LoadLibraryA("d3dx9_43.dll") と
 * GetProcAddress で D3DXCreateEffect を引く)。Windows に付かない再頒布の DLL なので、CI では .github/actions/windows-machine が入れる。
 */
#define EXPORTS_NAME "exportsdx43"
static const char *const dlls[] = {
    "d3dx9_43.dll",
};
#include "exports.c"
