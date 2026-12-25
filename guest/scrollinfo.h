/* SCROLLINFO と GetScrollInfo。 */
#ifndef SCROLLINFO_H
#define SCROLLINFO_H

typedef struct {
    UINT size;
    UINT mask;
    int min;
    int max;
    UINT page;
    int pos;
    int track;
} SCROLLINFO;

IMPORT BOOL WINAPI GetScrollInfo(HWND hwnd, int bar, SCROLLINFO *info);

#endif
