/*
 * 年の無い日付の答えを、実行した年に依らない形で書く手続き。
 *
 * 答えが `base` (今年の一月一日) と同じ年の三月より前なら「+日数.秒」で書き、他は元の値のまま書く。日時の数の整数の部分が日、
 * 端数の大きさが時刻で、1900 年より前でも時刻は足す向きに読む。
 */
#ifndef VARYEAR_H
#define VARYEAR_H

#include "varchange.h"

/* 浮動小数点を使う印。 */
int _fltused;

static void add_this_year(HRESULT got, VARIANT *to, const VARIANT *base, DWORD error) {
    if (got == 0) {
        double value = *(const double *)&to->data;
        long whole = (long)value;
        long days = whole - (long)*(const double *)&base->data;
        double part = value - (double)whole;
        if (days >= 0 && days < 59) {
            add('+');
            add_number((DWORD)days);
            add('.');
            add_number((DWORD)(long)((part < 0 ? -part : part) * 86400.0 + 0.5));
            add_error(error);
            return;
        }
    }
    add_changed(got, to, error);
}

#endif
