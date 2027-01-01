// A bundled application that waits to be driven: the window of Info.plist's main nib gets a button, which quits.
// Declares what it uses; needs no SDK header.
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef double CGFloat;
typedef signed char BOOL;
typedef struct { CGFloat x, y; } NSPoint;
typedef struct { CGFloat width, height; } NSSize;
typedef struct { NSPoint origin; NSSize size; } NSRect;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSView : NSObject
- (void)addSubview:(NSView *)view;
@end
@interface NSButton : NSView
- (instancetype)initWithFrame:(NSRect)frame;
- (void)setTitle:(id)title;
- (void)setTarget:(id)target;
- (void)setAction:(SEL)action;
@end
@interface NSWindow : NSObject
- (NSView *)contentView;
@end
@interface NSApplication : NSObject
- (void)terminate:(id)sender;
@end
extern NSApplication *NSApp;

int printf(const char *, ...);
int NSApplicationMain(int argc, const char **argv);

@interface AppDelegate : NSObject {
    NSWindow *window;
}
@end

@implementation AppDelegate
- (void)setWindow:(NSWindow *)value {
    window = value;
}
- (void)quit:(id)sender {
    printf("quit pressed\n");
    [NSApp terminate:self];
}
- (void)applicationDidFinishLaunching:(id)note {
    NSButton *button = [[NSButton alloc] initWithFrame:(NSRect){{10, 10}, {100, 32}}];
    [button setTitle:@"Quit"];
    [button setTarget:self];
    [button setAction:@selector(quit:)];
    [[window contentView] addSubview:button];
}
@end

int main(int argc, const char **argv) {
    return NSApplicationMain(argc, argv);
}
