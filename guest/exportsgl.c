/*
 * guest/exports.c と同じ書き方で、opengl32.dll・glu32.dll が export する名前を全て書くゲスト。GetProcAddress で引ける名前の表になる。
 */
#define EXPORTS_NAME "exportsgl"
static const char *const dlls[] = {
    "opengl32.dll", "glu32.dll",
};
#include "exports.c"
