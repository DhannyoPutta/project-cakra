#include "window.h"

#include <optional>

#include "place.h"
#include "text.h"

namespace {

// Somewhere that nobody looks at.
constexpr int kAway = -20000;
// The background is painted only where Flutter does not draw.
constexpr DWORD kStyle = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;

RECT Inside(HWND window) {
  RECT inside;
  GetClientRect(window, &inside);
  return inside;
}

}  // namespace

bool Window::Create(const flutter::DartProject& project) {
  is_away_ = !Variable(L"APP_AWAY").empty();
  Place place = FirstPlace(kStyle);
  if (is_away_) {
    OffsetRect(&place.at, kAway - place.at.left, 0);
  } else {
    ReadPlace(&place);
  }
  is_full_ = place.is_full;

  WNDCLASSW kind = {};
  kind.hCursor = LoadCursorW(nullptr, IDC_ARROW);
  kind.hInstance = GetModuleHandleW(nullptr);
  // In `Runner.rc`.
  kind.hIcon = LoadIconW(kind.hInstance, MAKEINTRESOURCEW(1));
  kind.lpszClassName = L"CAKRAWALA";
  kind.lpfnWndProc = Receive;
  RegisterClassW(&kind);
  CreateWindowExW(is_away_ ? WS_EX_NOACTIVATE : 0, kind.lpszClassName, L"Cakrawala", kStyle, place.at.left, place.at.top,
                  place.at.right - place.at.left, place.at.bottom - place.at.top, nullptr, nullptr, kind.hInstance, this);
  if (window_ == nullptr) return false;

  const RECT inside = Inside(window_);
  view_ = std::make_unique<flutter::FlutterViewController>(inside.right, inside.bottom, project);
  if (!view_->engine() || !view_->view()) return false;
  system_ = std::make_unique<System>(window_, &frame_, view_->engine()->messenger());
  HWND drawn = view_->view()->GetNativeWindow();
  SetParent(drawn, window_);
  MoveWindow(drawn, 0, 0, inside.right, inside.bottom, TRUE);
  frame_.Begin(window_, drawn);
  if (!is_away_) SetFocus(drawn);

  // Before that, there would be an empty window for a moment.
  view_->engine()->SetNextFrameCallback([this] { ShowWindow(window_, is_away_ ? SW_SHOWNOACTIVATE : is_full_ ? SW_SHOWMAXIMIZED : SW_SHOWNORMAL); });
  // The first frame can be there already.
  view_->ForceRedraw();
  return true;
}

LRESULT CALLBACK Window::Receive(HWND window, UINT message, WPARAM wide, LPARAM data) noexcept {
  if (message == WM_NCCREATE) {
    auto* that = static_cast<Window*>(reinterpret_cast<CREATESTRUCTW*>(data)->lpCreateParams);
    that->window_ = window;
    SetWindowLongPtrW(window, GWLP_USERDATA, reinterpret_cast<LONG_PTR>(that));
  }
  auto* that = reinterpret_cast<Window*>(GetWindowLongPtrW(window, GWLP_USERDATA));
  return that != nullptr && that->window_ != nullptr ? that->Handle(message, wide, data) : DefWindowProcW(window, message, wide, data);
}

LRESULT Window::Handle(UINT message, WPARAM wide, LPARAM data) noexcept {
  if (message == WM_CLOSE) {
    // A dialog is open, and it still has to answer.
    if (!IsWindowEnabled(window_)) return 0;
    if (!is_away_) WritePlace(window_);
  }
  if (view_) {
    if (const std::optional<LRESULT> answer = view_->HandleTopLevelWindowProc(window_, message, wide, data)) return *answer;
  }
  if (const std::optional<LRESULT> answer = frame_.Handle(window_, message, wide, data)) return *answer;
  switch (message) {
    // Everything is saved, and the core has ended. Flutter would take itself apart now, and it breaks
    // there for some seconds when a screen reader has read a sentence that was called out.
    case WM_DESTROY:
      TerminateProcess(GetCurrentProcess(), EXIT_SUCCESS);
      return 0;
    case WM_NCDESTROY: {
      HWND gone = window_;
      window_ = nullptr;
      return DefWindowProcW(gone, message, wide, data);
    }
    // It is not left for the end, because the app can be killed.
    case WM_EXITSIZEMOVE:
      if (!is_away_) WritePlace(window_);
      return 0;
    case WM_DPICHANGED: {
      const RECT& at = *reinterpret_cast<RECT*>(data);
      SetWindowPos(window_, nullptr, at.left, at.top, at.right - at.left, at.bottom - at.top, SWP_NOZORDER | SWP_NOACTIVATE);
      return 0;
    }
    case WM_SIZE:
      if (view_ && wide != SIZE_MINIMIZED) {
        const RECT inside = Inside(window_);
        MoveWindow(view_->view()->GetNativeWindow(), 0, 0, inside.right, inside.bottom, TRUE);
        if (system_) system_->TellFull(wide == SIZE_MAXIMIZED);
      }
      return 0;
    // Windows brings a full one back onto a screen, whatever the window says, and nobody wants to see it there.
    case WM_SYSCOMMAND:
      if (is_away_ && (wide & 0xFFF0) == SC_MAXIMIZE) return 0;
      break;
    case WM_ACTIVATE:
      if (view_ && LOWORD(wide) != WA_INACTIVE) SetFocus(view_->view()->GetNativeWindow());
      return 0;
    // While the size changes, this shows for a moment where the picture is not yet.
    case WM_ERASEBKGND:
      if (system_) system_->Paint(reinterpret_cast<HDC>(wide));
      return 1;
    case WM_DROPFILES:
      if (system_) system_->Drop(reinterpret_cast<HDROP>(wide));
      return 0;
    case WM_FONTCHANGE:
      if (view_) view_->engine()->ReloadSystemFonts();
      return 0;
  }
  return DefWindowProcW(window_, message, wide, data);
}
