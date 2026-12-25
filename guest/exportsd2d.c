/*
 * guest/exports.c と同じ書き方で、d2d1.dll が export する名前を全て書くゲスト。GetProcAddress で引ける名前の表になる。
 */
#define EXPORTS_NAME "exportsd2d"
static const char *const dlls[] = {
    "d2d1.dll",
};
#include "exports.c"
