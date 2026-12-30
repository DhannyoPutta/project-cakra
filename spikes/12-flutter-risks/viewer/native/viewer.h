// A closed viewer for one page of another tool, with the WebView2 that Windows has.
#pragma once

#include <flutter/flutter_engine.h>
#include <flutter/method_channel.h>
#include <windows.h>

#include <memory>

class Viewer {
 public:
  Viewer(flutter::FlutterEngine* engine, HWND window);
  ~Viewer();
  // The window tells its place, because lists and tips of a page are windows of their own.
  void WindowMoved();

 private:
  struct Inside;
  std::shared_ptr<Inside> inside_;
  std::unique_ptr<flutter::MethodChannel<>> channel_;
};
