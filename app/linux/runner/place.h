#ifndef RUNNER_PLACE_H_
#define RUNNER_PLACE_H_

#include <gtk/gtk.h>

// The size of a first window.
constexpr int kWidth = 1440;
constexpr int kHeight = 900;

// Puts the window where it was the last time, and notes from now on where it goes.
void Remember(GtkWindow* window);

#endif  // RUNNER_PLACE_H_
