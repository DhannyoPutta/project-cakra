#ifndef RUNNER_ORDER_H_
#define RUNNER_ORDER_H_

#include <flutter_linux/flutter_linux.h>
#include <gtk/gtk.h>

// What is typed arrives in the order in which it was typed.
void KeepOrder(GtkWindow* window, FlView* view);

// Belongs to it, but has to come before the first view.
void WaitForInputPrograms();

#endif  // RUNNER_ORDER_H_
