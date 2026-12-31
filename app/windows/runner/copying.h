#ifndef RUNNER_COPYING_H_
#define RUNNER_COPYING_H_

#include <windows.h>

#include <cstdint>
#include <vector>

// Puts a picture on the clipboard: the PNG as it is, a plain bitmap for programs that know no PNG, and the
// same one as SVG, unless `drawing` is empty. Gives 0, or the number of Windows for what went wrong.
DWORD CopyPicture(HWND window, const std::vector<uint8_t>& png, const std::vector<uint8_t>& drawing);

#endif  // RUNNER_COPYING_H_
