#ifndef RUNNER_WINDOW_H_
#define RUNNER_WINDOW_H_

#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>
#include <windows.h>

#include <memory>

#include "frame.h"
#include "system.h"

// The window of the app. When it closes, the app ends.
class Window {
 public:
  bool Create(const flutter::DartProject& project);

 private:
  static LRESULT CALLBACK Receive(HWND window, UINT message, WPARAM wide, LPARAM data) noexcept;
  LRESULT Handle(UINT message, WPARAM wide, LPARAM data) noexcept;

  HWND window_ = nullptr;
  bool is_away_ = false;
  bool is_full_ = false;
  Frame frame_;
  std::unique_ptr<flutter::FlutterViewController> view_;
  std::unique_ptr<System> system_;
};

#endif  // RUNNER_WINDOW_H_
