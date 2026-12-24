/*
 * d3dx9_35.dll (Microsoft の再頒布の DLL。.github/actions/windows-machine が置く) の export する名前を書くゲスト。書き方は
 * guest/exports.c と同じ (guest/exports.golden と合わせて GetProcAddress の在る名前の表になる)。
 */
#define EXPORTS_NAME "exportsd3dx"
static const char *const dlls[] = {
    "d3dx9_35.dll",
};
#include "exports.c"
