/*
 * guest/exports.c と同じ書き方で、dwrite.dll が export する名前を全て書くゲスト。
 */
#define EXPORTS_NAME "exportsdw"
static const char *const dlls[] = {
    "dwrite.dll",
};
#include "exports.c"
