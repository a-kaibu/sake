// NSAutoreleasePool: when the objects given to a pool are released, inside and across pools, and the
// monotonic clock a polling loop reads. Declares what it uses; needs no SDK header.
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
- (instancetype)autorelease;
- (void)dealloc;
@end
@interface NSAutoreleasePool : NSObject
- (void)drain;
- (void)release;
@end
typedef struct {
    unsigned numer, denom;
} mach_timebase_info_data_t;
int mach_timebase_info(mach_timebase_info_data_t *);
unsigned long long mach_absolute_time(void);

int printf(const char *, ...);
int fflush(void *);
#define say(...) (printf(__VA_ARGS__), fflush(0))

@interface Named : NSObject {
    const char *name;
}
+ (instancetype)named:(const char *)name;
@end
@implementation Named
+ (instancetype)named:(const char *)text {
    Named *made = [[Named alloc] init];
    made->name = text;
    return [made autorelease];
}
- (void)dealloc {
    say("dealloc %s\n", name);
    [super dealloc];
}
@end

int main(void) {
    NSAutoreleasePool *outer = [[NSAutoreleasePool alloc] init];
    [Named named:"a"];
    NSAutoreleasePool *inner = [[NSAutoreleasePool alloc] init];
    [Named named:"b"];
    [Named named:"c"];
    say("release inner\n");
    [inner release];
    say("new inner\n");
    inner = [[NSAutoreleasePool alloc] init];
    [Named named:"d"];
    say("drain inner\n");
    [inner drain];
    [[NSAutoreleasePool alloc] init];
    [Named named:"e"];
    say("release outer over a pool left open\n");
    [outer release];
    mach_timebase_info_data_t base;
    say("timebase %d %u/%u\n", mach_timebase_info(&base), base.numer, base.denom);
    unsigned long long first = mach_absolute_time(), second = mach_absolute_time();
    say("monotonic %d\n", second >= first && first > 0);
    return 0;
}
