#ifndef RUNNER_FRAME_H_
#define RUNNER_FRAME_H_

#include <flutter_linux/flutter_linux.h>
#include <gtk/gtk.h>

// The window without a title bar of the desktop. GTK draws its shadow, and the edges where somebody can make it
// larger are in there. Has to come before the window is realized.
void OwnFrame(GtkWindow* window, FlView* view);

// The colour of the page, for the edge of the window.
void SetFrameColour(const GdkRGBA* page);

// Where somebody can take the window: each four numbers are the sides of one place, from the top left corner of the
// view (`lib/system/own_frame.dart`).
void SetFree(FlValue* numbers);

// Whether this was for the window itself, and not for what Flutter draws.
bool TakeForFrame(GdkEvent* event);

void ToggleFull(GtkWindow* window);

// As if somebody had closed it with the keyboard.
void Close(GtkWindow* window);

#endif  // RUNNER_FRAME_H_
