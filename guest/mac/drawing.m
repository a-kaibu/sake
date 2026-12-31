// Drawing with no view being drawn: NSColor's set and NSRectFill outside drawRect:. Declares what it
// uses; needs no SDK header.
typedef struct { double x, y, width, height; } NSRect;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSColor : NSObject
+ (NSColor *)greenColor;
- (void)set;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(unsigned long)style backing:(unsigned long)backing defer:(signed char)flag;
- (void)setIsVisible:(signed char)flag;
@end
void NSRectFill(NSRect rect);
int printf(const char *, ...);
int fflush(void *);
#define say(...) (printf(__VA_ARGS__), fflush(0))

int main(void) {
    [NSApplication sharedApplication];
    NSWindow *window = [[NSWindow alloc] initWithContentRect:(NSRect){100, 100, 300, 300} styleMask:15 backing:2 defer:0];
    [[NSColor greenColor] set];
    say("set\n");
    NSRectFill((NSRect){21, 21, 210, 210});
    say("filled\n");
    [window setIsVisible:1];
    NSRectFill((NSRect){21, 21, 210, 210});
    say("filled shown\n");
    return 0;
}
