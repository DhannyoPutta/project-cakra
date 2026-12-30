#ifndef RUNNER_SYSTEM_H_
#define RUNNER_SYSTEM_H_

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>
#include <windows.h>
#include <shellapi.h>

// Answers what `lib/system/system.dart` asks.
class System {
 public:
  System(HWND window, flutter::BinaryMessenger* messenger);

  // Fills the window with the colour of the page.
  void Paint(HDC on) const;

  // Somebody let go of files above the window.
  void Drop(HDROP files);

 private:
  using Result = flutter::MethodResult<flutter::EncodableValue>;

  void Answer(const std::string& name, const flutter::EncodableList& with, Result& result);

  HWND window_;
  COLORREF page_ = 0;
  flutter::MethodChannel<flutter::EncodableValue> channel_;
};

#endif  // RUNNER_SYSTEM_H_
