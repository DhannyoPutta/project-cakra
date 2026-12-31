#include "frame.h"

#include <commctrl.h>
#include <dwmapi.h>
#include <shellapi.h>
#include <windowsx.h>

#include <algorithm>
#include <utility>

namespace {

// How far from its edge somebody can still take a window to make it larger.
int Edge(UINT dpi) { return GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi); }

POINT PointOf(LPARAM data) { return {GET_X_LPARAM(data), GET_Y_LPARAM(data)}; }

// A finger, which Windows also says as a mouse.
bool IsTouch() { return (GetMessageExtraInfo() & 0xFFFFFF00) == 0xFF515700; }

// What of `size` is inside. Windows would leave room for the title bar.
void Shrink(HWND window, RECT* size) {
  const LONG top = size->top;
  DefWindowProcW(window, WM_NCCALCSIZE, FALSE, reinterpret_cast<LPARAM>(size));
  size->top = top;
  if (!IsZoomed(window)) return;
  // Its edges are outside of the screen then.
  size->top += Edge(GetDpiForWindow(window));
  // A taskbar that hides comes back only if something of the screen is left for it.
  MONITORINFO screen = {sizeof(screen)};
  GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST), &screen);
  const RECT& all = screen.rcMonitor;
  const auto hides = [&all](UINT edge) {
    APPBARDATA bar = {sizeof(bar)};
    bar.uEdge = edge;
    bar.rc = all;
    return SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &bar) != 0;
  };
  constexpr LONG kLeft = 2;
  if (hides(ABE_TOP)) size->top = std::max(size->top, all.top + kLeft);
  if (hides(ABE_BOTTOM)) size->bottom = std::min(size->bottom, all.bottom - kLeft);
  if (hides(ABE_LEFT)) size->left = std::max(size->left, all.left + kLeft);
  if (hides(ABE_RIGHT)) size->right = std::min(size->right, all.right - kLeft);
}

// The menu that Alt and Space open too. By itself, Windows shows it only on a title bar of its own.
void ShowMenu(HWND window, POINT at) {
  HMENU menu = GetSystemMenu(window, FALSE);
  const bool is_full = IsZoomed(window) != FALSE;
  const std::pair<UINT, bool> all[] = {{SC_RESTORE, is_full}, {SC_MAXIMIZE, !is_full}, {SC_MOVE, !is_full}, {SC_SIZE, !is_full}};
  for (const auto& [what, is_on] : all) {
    EnableMenuItem(menu, what, MF_BYCOMMAND | (is_on ? MF_ENABLED : MF_GRAYED));
  }
  const UINT side = GetSystemMetrics(SM_MENUDROPALIGNMENT) != 0 ? TPM_RIGHTALIGN : TPM_LEFTALIGN;
  if (const int chosen = TrackPopupMenu(menu, TPM_RETURNCMD | side, at.x, at.y, 0, window, nullptr)) PostMessageW(window, WM_SYSCOMMAND, chosen, 0);
}

}  // namespace

SIZE Frame::Around(LONG width, LONG height, DWORD style, UINT dpi) {
  RECT size = {0, 0, width, height};
  AdjustWindowRectExForDpi(&size, style, FALSE, 0, dpi);
  return {size.right - size.left, size.bottom};
}

void Frame::Begin(HWND window, HWND drawn) {
  drawn_ = drawn;
  SetWindowSubclass(drawn, Inside, 1, reinterpret_cast<DWORD_PTR>(this));
  // `DWMWA_WINDOW_CORNER_PREFERENCE` and `DWMWCP_ROUND`, which older tools do not know. Windows 11 does not round
  // every window that has no title bar.
  const int round = 2;
  DwmSetWindowAttribute(window, 33, &round, sizeof(round));
}

void Frame::Set(std::vector<Area> free, std::optional<Area> full) {
  free_ = std::move(free);
  full_ = full;
}

LRESULT Frame::Find(HWND window, POINT at) const {
  ScreenToClient(window, &at);
  RECT inside;
  GetClientRect(window, &inside);
  if (!PtInRect(&inside, at)) return HTCLIENT;
  const UINT dpi = GetDpiForWindow(window);
  // The other edges are around the inside, as for each window.
  if (const int edge = Edge(dpi); at.y < edge && !IsZoomed(window)) return at.x < edge ? HTTOPLEFT : at.x >= inside.right - edge ? HTTOPRIGHT : HTTOP;
  const double x = at.x * 96.0 / dpi, y = at.y * 96.0 / dpi;
  const auto holds = [x, y](const Area& one) { return x >= one.left && x < one.right && y >= one.top && y < one.bottom; };
  if (full_ && holds(*full_)) return HTMAXBUTTON;
  return std::any_of(free_.begin(), free_.end(), holds) ? HTCAPTION : HTCLIENT;
}

LRESULT CALLBACK Frame::Inside(HWND drawn, UINT message, WPARAM wide, LPARAM data, UINT_PTR, DWORD_PTR frame) {
  auto* that = reinterpret_cast<Frame*>(frame);
  switch (message) {
    case WM_NCHITTEST:
      // Then Windows asks the window under it, and that is ours.
      if (that->Find(GetParent(drawn), PointOf(data)) != HTCLIENT) return HTTRANSPARENT;
      break;
    case WM_MOUSELEAVE:
      // It is on the button, or pressed one and went out. For Windows it has left, and for Flutter not yet.
      if (that->is_on_full_ || GetCapture() == drawn) {
        that->has_missed_ = true;
        return 0;
      }
      break;
    case WM_MOUSEMOVE:
      if (that->is_passing_ || GetCapture() == drawn) break;
      that->is_on_full_ = false;
      // Flutter believes that it still hears when the mouse leaves.
      if (std::exchange(that->has_missed_, false)) {
        TRACKMOUSEEVENT track = {sizeof(track), TME_LEAVE, drawn, 0};
        TrackMouseEvent(&track);
      }
      break;
    case WM_NCDESTROY:
      RemoveWindowSubclass(drawn, Inside, 1);
      break;
  }
  return DefSubclassProc(drawn, message, wide, data);
}

void Frame::Press(UINT message, WPARAM keys, POINT at) {
  ScreenToClient(drawn_, &at);
  is_passing_ = true;
  SendMessageW(drawn_, message, keys, MAKELPARAM(at.x, at.y));
  is_passing_ = false;
}

void Frame::Leave() {
  if (!std::exchange(is_on_full_, false)) return;
  has_missed_ = false;
  SendMessageW(drawn_, WM_MOUSELEAVE, 0, 0);
}

std::optional<LRESULT> Frame::Handle(HWND window, UINT message, WPARAM wide, LPARAM data) {
  switch (message) {
    case WM_NCCALCSIZE:
      // With `wide`, the size is the first of several there.
      Shrink(window, reinterpret_cast<RECT*>(data));
      return 0;
    case WM_NCHITTEST: {
      const LRESULT found = DefWindowProcW(window, message, wide, data);
      return found == HTCLIENT ? Find(window, PointOf(data)) : found;
    }
    case WM_NCMOUSEMOVE:
      if (wide != HTMAXBUTTON) {
        Leave();
      } else if (!IsTouch()) {
        is_on_full_ = true;
        TRACKMOUSEEVENT track = {sizeof(track), TME_LEAVE | TME_NONCLIENT, window, 0};
        TrackMouseEvent(&track);
        Press(WM_MOUSEMOVE, 0, PointOf(data));
      }
      break;
    case WM_NCMOUSELEAVE:
      Leave();
      break;
    case WM_NCLBUTTONDOWN:
    case WM_NCLBUTTONDBLCLK:
      if (wide == HTMAXBUTTON) {
        // From now on until it goes up, Flutter has the mouse. It hears a finger in another way, and not here.
        if (IsTouch()) {
          PostMessageW(window, WM_SYSCOMMAND, IsZoomed(window) ? SC_RESTORE : SC_MAXIMIZE, 0);
        } else {
          Press(WM_LBUTTONDOWN, MK_LBUTTON, PointOf(data));
        }
        return 0;
      }
      if (wide == HTCAPTION && message == WM_NCLBUTTONDOWN) {
        // Windows waits half a second for the first move, and nothing in the app would move until then.
        POINT at = PointOf(data);
        ScreenToClient(window, &at);
        PostMessageW(window, WM_MOUSEMOVE, 0, MAKELPARAM(at.x, at.y));
      }
      break;
    case WM_NCLBUTTONUP:
      if (wide == HTMAXBUTTON) return 0;
      break;
    case WM_NCRBUTTONDOWN:
      if (wide == HTCAPTION || wide == HTMAXBUTTON) return 0;
      break;
    case WM_NCRBUTTONUP:
      if (wide == HTCAPTION) ShowMenu(window, PointOf(data));
      if (wide == HTCAPTION || wide == HTMAXBUTTON) return 0;
      break;
  }
  return std::nullopt;
}
