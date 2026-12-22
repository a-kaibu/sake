/*
 * ゲームが LoadLibrary で読み込む d3dcompiler_47.dll の export する名前を書くゲスト。書き方は guest/exports.c と同じ
 * (guest/exports.golden と合わせて GetProcAddress の在る名前の表になる)。
 */
#define EXPORTS_NAME "exportsd3dc"
static const char *const dlls[] = {
    "d3dcompiler_47.dll",
};
#include "../guest/exports.c"
