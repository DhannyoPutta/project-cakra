#ifndef RUNNER_SYSTEM_H_
#define RUNNER_SYSTEM_H_

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>
#include <windows.h>
#include <shellapi.h>

#include "frame.h"

// Answers what `lib/system/system.dart` asks.
class System {
 public:
  System(HWND window, Frame* frame, flutter::BinaryMessenger* messenger);

  // Fills the window with the colour of the page.
  void Paint(HDC on) const;

  // Somebody let go of files above the window.
  void Drop(HDROP files);

  // Whether the window fills the screen now.
  void TellFull(bool is_full);

 private:
  using Result = flutter::MethodResult<flutter::EncodableValue>;

  void Answer(const std::string& name, const flutter::EncodableList& with, Result& result);

  HWND window_;
  Frame* frame_;
  bool is_full_ = false;
  COLORREF page_ = 0;
  flutter::MethodChannel<flutter::EncodableValue> channel_;
};

#endif  // RUNNER_SYSTEM_H_
