#ifndef RUNNER_PLACE_H_
#define RUNNER_PLACE_H_

#include <windows.h>

// Where the window stands, in pixels of the screen, and whether it fills the screen.
struct Place {
  RECT at;
  bool is_full;
};

// Where a first window stands: 1440x900 inside, in the middle, and smaller if the screen is.
Place FirstPlace(DWORD style);

// Puts the window where it was the last time. Returns false if that is not known, or no longer on
// any screen.
bool ReadPlace(Place* place);

void WritePlace(HWND window);

#endif  // RUNNER_PLACE_H_
