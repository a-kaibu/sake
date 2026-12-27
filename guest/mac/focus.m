// A window whose code gives the second of two fields the keys before it is shown: what an agent
// types replaces that field. Declares what it uses; needs no SDK header.
typedef struct {
    double x, y, width, height;
} NSRect;
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
- (instancetype)init;
@end
@interface NSString : NSObject
- (const char *)UTF8String;
- (NSString *)uppercaseString;
@end
@interface NSView : NSObject
- (instancetype)initWithFrame:(NSRect)frame;
- (void)addSubview:(NSView *)view;
@end
@interface NSControl : NSView
- (NSString *)stringValue;
- (void)setStringValue:(NSString *)value;
@end
@interface NSTextField : NSControl
+ (instancetype)labelWithString:(NSString *)text;
@end
@interface NSButton : NSControl
+ (instancetype)buttonWithTitle:(NSString *)title target:(id)target action:(SEL)action;
@end
@interface NSWindow : NSObject
- (instancetype)initWithContentRect:(NSRect)rect styleMask:(NSUInteger)style backing:(NSUInteger)backing defer:(BOOL)defer;
- (NSView *)contentView;
- (void)setTitle:(NSString *)title;
- (void)setIsVisible:(BOOL)visible;
- (BOOL)makeFirstResponder:(id)responder;
@end
@interface NSApplication : NSObject
+ (NSApplication *)sharedApplication;
- (void)setDelegate:(id)delegate;
- (void)run;
- (void)terminate:(id)sender;
@end
extern NSApplication *NSApp;

int printf(const char *, ...);
int fflush(void *);

int main(void) {
    [NSApplication sharedApplication];
    NSWindow *window = [[NSWindow alloc] initWithContentRect:(NSRect){0, 0, 300, 300} styleMask:3 backing:2 defer:0];
    NSTextField *one = [[NSTextField alloc] initWithFrame:(NSRect){10, 270, 100, 20}];
    [one setStringValue:@"textBox1"];
    NSTextField *two = [[NSTextField alloc] initWithFrame:(NSRect){10, 230, 100, 20}];
    [two setStringValue:@"textBox2"];
    [[window contentView] addSubview:one];
    [[window contentView] addSubview:two];
    int made = [window makeFirstResponder:two];
    printf("made %d\n", made);
    fflush(0);
    [window setIsVisible:1];
    [NSApp run];
    return 0;
}
