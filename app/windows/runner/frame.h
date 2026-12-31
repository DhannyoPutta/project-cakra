#ifndef RUNNER_FRAME_H_
#define RUNNER_FRAME_H_

#include <windows.h>

#include <optional>
#include <vector>

// The window without a title bar of the system. Everything that Windows does with one stays, because Windows still
// hears that a place is one: moving, snapping, a double click, and the ways to place a window beside the button that
// makes it fill the screen. Dart says where those places are (`lib/system/own_frame.dart`).
class Frame {
 public:
  // In points of the app, from the top left corner inside of the window.
  struct Area {
    double left, top, right, bottom;
  };

  // `drawn` is the window of Flutter. It covers everything inside, and would keep the mouse to itself.
  void Begin(HWND window, HWND drawn);

  // Where somebody can take the window, and the button that makes it fill the screen.
  void Set(std::vector<Area> free, std::optional<Area> full);

  // Nothing if the window does with it what it always does.
  std::optional<LRESULT> Handle(HWND window, UINT message, WPARAM wide, LPARAM data);

  // Room for `width` x `height` inside, in pixels.
  static SIZE Around(LONG width, LONG height, DWORD style, UINT dpi);

 private:
  static LRESULT CALLBACK Inside(HWND drawn, UINT message, WPARAM wide, LPARAM data, UINT_PTR, DWORD_PTR frame);

  // What is at this place of the screen, as `WM_NCHITTEST` says it.
  LRESULT Find(HWND window, POINT at) const;

  // The button is drawn by Flutter, which has to hear what the mouse does there.
  void Press(UINT message, WPARAM keys, POINT at);
  void Leave();

  HWND drawn_ = nullptr;
  std::vector<Area> free_;
  std::optional<Area> full_;
  bool is_on_full_ = false, is_passing_ = false, has_missed_ = false;
};

#endif  // RUNNER_FRAME_H_
