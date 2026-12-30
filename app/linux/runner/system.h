#ifndef RUNNER_SYSTEM_H_
#define RUNNER_SYSTEM_H_

#include <flutter_linux/flutter_linux.h>
#include <gtk/gtk.h>

// Answers what `lib/system/system.dart` asks.
void Listen(GtkWindow* window, FlView* view);

#endif  // RUNNER_SYSTEM_H_
