#include "place.h"

#include <flutter_windows.h>
#include <shlwapi.h>

#include <algorithm>
#include <cstdio>
#include <string>

#include "text.h"

namespace {

// Next to what the core keeps for the user (`ask.rs`).
std::wstring Folder() {
  const std::wstring own = Variable(L"CAKRAWALA_HOME");
  if (!own.empty() && !PathIsRelativeW(own.c_str())) return own;
  const std::wstring data = Variable(L"LOCALAPPDATA");
  return data.empty() ? data : data + L"\\cakrawala";
}

}  // namespace

Place FirstPlace(DWORD style) {
  MONITORINFO screen = {sizeof(screen)};
  HMONITOR monitor = MonitorFromPoint({0, 0}, MONITOR_DEFAULTTOPRIMARY);
  GetMonitorInfoW(monitor, &screen);
  const RECT& free = screen.rcWork;
  const UINT dpi = FlutterDesktopGetDpiForMonitor(monitor);
  RECT size = {0, 0, MulDiv(1440, dpi, 96), MulDiv(900, dpi, 96)};
  AdjustWindowRectExForDpi(&size, style, FALSE, 0, dpi);
  const LONG width = std::min(size.right - size.left, free.right - free.left), height = std::min(size.bottom - size.top, free.bottom - free.top);
  const LONG left = free.left + (free.right - free.left - width) / 2, top = free.top + (free.bottom - free.top - height) / 2;
  return {{left, top, left + width, top + height}, false};
}

bool ReadPlace(Place* place) {
  FILE* file = nullptr;
  if (_wfopen_s(&file, (Folder() + L"\\window").c_str(), L"r") != 0) return false;
  RECT at;
  int is_full = 0;
  const int found = fscanf_s(file, "%ld %ld %ld %ld %d", &at.left, &at.top, &at.right, &at.bottom, &is_full);
  fclose(file);
  if (found != 5 || at.right - at.left < 200 || at.bottom - at.top < 200) return false;
  // The part of its top edge where somebody can take it.
  const RECT top = {at.left + 50, at.top + 5, at.right - 150, at.top + 30};
  if (MonitorFromRect(&top, MONITOR_DEFAULTTONULL) == nullptr) return false;
  *place = {at, is_full != 0};
  return true;
}

void WritePlace(HWND window) {
  // Also while it fills the screen or is folded, this says where it goes back to.
  WINDOWPLACEMENT now = {sizeof(now)};
  const std::wstring folder = Folder();
  if (folder.empty() || !GetWindowPlacement(window, &now)) return;
  RECT at = now.rcNormalPosition;
  // It is counted from where the taskbar ends.
  MONITORINFO screen = {sizeof(screen)};
  GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &screen);
  OffsetRect(&at, screen.rcWork.left - screen.rcMonitor.left, screen.rcWork.top - screen.rcMonitor.top);
  const bool is_full = now.showCmd == SW_SHOWMAXIMIZED || (now.showCmd == SW_SHOWMINIMIZED && (now.flags & WPF_RESTORETOMAXIMIZED) != 0);
  // Without it, the next window stands where a first one does.
  CreateDirectoryW(folder.c_str(), nullptr);
  FILE* file = nullptr;
  if (_wfopen_s(&file, (folder + L"\\window").c_str(), L"w") != 0) return;
  fprintf_s(file, "%ld %ld %ld %ld %d\n", at.left, at.top, at.right, at.bottom, is_full ? 1 : 0);
  fclose(file);
}
