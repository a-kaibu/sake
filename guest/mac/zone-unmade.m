// 作っていないゾーンを返すと、sake は名前を付けて止まる。
typedef struct _NSZone NSZone;
void NSRecycleZone(NSZone *zone);
NSZone *NSDefaultMallocZone(void);

int main(void) {
    NSRecycleZone(NSDefaultMallocZone());
    return 0;
}
