/*
 * guest/exports.c と同じ書き方で、d3d12.dll が export する名前を全て書くゲスト。guest/exports.golden と別の時に測ったので
 * 別の golden に置く。
 */
#define EXPORTS_NAME "exportsd3d12"
static const char *const dlls[] = {
    "d3d12.dll",
};
#include "exports.c"
