#include "frame.h"

#include <utility>
#include <vector>

namespace {

GtkWindow* window = nullptr;
FlView* view = nullptr;
GtkCssProvider* look = nullptr;
std::vector<double> places;

// The left button went down on a free place, and did not move much since then.
GdkEvent* held = nullptr;
// What went down there also goes up there, and is not for Flutter.
bool is_taken = false;

// Where it is in the view.
bool PlaceOf(GdkEvent* event, double* x, double* y) {
  GdkWindow* outside = gtk_widget_get_window(GTK_WIDGET(window));
  GdkWindow* in = gdk_event_get_window(event);
  if (!gdk_event_get_coords(event, x, y)) return false;
  for (; in != nullptr && in != outside; in = gdk_window_get_parent(in)) gdk_window_coords_to_parent(in, *x, *y, x, y);
  int left = 0, top = 0;
  if (in == nullptr || !gtk_widget_translate_coordinates(GTK_WIDGET(view), GTK_WIDGET(window), 0, 0, &left, &top)) return false;
  *x -= left;
  *y -= top;
  return true;
}

bool IsFree(GdkEvent* event) {
  double x = 0, y = 0;
  if (!PlaceOf(event, &x, &y)) return false;
  for (size_t i = 0; i + 3 < places.size(); i += 4) {
    if (x >= places[i] && y >= places[i + 1] && x < places[i + 2] && y < places[i + 3]) return true;
  }
  return false;
}

void Drop() {
  if (held != nullptr) gdk_event_free(held);
  held = nullptr;
}

// Each desktop has its own wish what a click on a title bar does.
void Act(const char* wish, GdkEvent* event) {
  g_autofree char* what = nullptr;
  g_object_get(gtk_settings_get_default(), wish, &what, nullptr);
  GdkWindow* outside = gtk_widget_get_window(GTK_WIDGET(window));
  if (g_strcmp0(what, "toggle-maximize") == 0) {
    ToggleFull(window);
  } else if (g_strcmp0(what, "minimize") == 0) {
    gtk_window_iconify(window);
  } else if (g_strcmp0(what, "lower") == 0) {
    gdk_window_lower(outside);
  } else if (g_strcmp0(what, "menu") == 0) {
    gdk_window_show_window_menu(outside, event);
  }
}

}  // namespace

void OwnFrame(GtkWindow* of, FlView* in) {
  window = of;
  view = in;
  // A menu, as the tests have it, has no bar anyway.
  if (gtk_window_get_window_type(window) == GTK_WINDOW_POPUP) return;
  // With a bar of our own, the desktop draws none. It never shows, because Flutter draws what is in its place.
  GtkWidget* none = gtk_drawing_area_new();
  gtk_widget_set_no_show_all(none, TRUE);
  gtk_window_set_titlebar(window, none);
  look = gtk_css_provider_new();
  // The edge hears only styles for everything, so this one says whose it is. The dialogs keep theirs.
  gtk_style_context_add_class(gtk_widget_get_style_context(GTK_WIDGET(window)), "own-frame");
  gtk_style_context_add_provider_for_screen(gtk_widget_get_screen(GTK_WIDGET(window)), GTK_STYLE_PROVIDER(look), GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
}

void SetFrameColour(const GdkRGBA* page) {
  if (look == nullptr) return;
  // What Flutter draws has square corners. Where the desktop can not draw a shadow, there is a line instead.
  g_autofree char* colour = gdk_rgba_to_string(page);
  g_autofree char* text = g_strdup_printf(
      "window.own-frame, window.own-frame decoration { border-radius: 0; background: %s; }"
      "window.own-frame.solid-csd decoration { border-color: %s; box-shadow: none; }", colour, colour);
  gtk_css_provider_load_from_data(look, text, -1, nullptr);
}

void SetFree(FlValue* numbers) {
  places.clear();
  for (size_t i = 0; i < fl_value_get_length(numbers); i++) places.push_back(fl_value_get_float(fl_value_get_list_value(numbers, i)));
}

bool TakeForFrame(GdkEvent* event) {
  switch (event->type) {
    case GDK_BUTTON_PRESS:
      Drop();
      is_taken = IsFree(event);
      if (!is_taken) return false;
      if (event->button.button == GDK_BUTTON_PRIMARY) {
        held = gdk_event_copy(event);
      } else if (event->button.button == GDK_BUTTON_SECONDARY) {
        Act("gtk-titlebar-right-click", event);
      } else if (event->button.button == GDK_BUTTON_MIDDLE) {
        Act("gtk-titlebar-middle-click", event);
      }
      return true;
    case GDK_2BUTTON_PRESS:
      if (is_taken && event->button.button == GDK_BUTTON_PRIMARY) {
        Drop();
        Act("gtk-titlebar-double-click", event);
      }
      return is_taken;
    case GDK_3BUTTON_PRESS:
      return is_taken;
    case GDK_MOTION_NOTIFY: {
      if (held == nullptr) return false;
      const GdkEventButton& from = held->button;
      const auto& to = event->motion;
      if (!gtk_drag_check_threshold(GTK_WIDGET(window), int(from.x_root), int(from.y_root), int(to.x_root), int(to.y_root))) return true;
      // From now on, the desktop has the mouse until the button goes up.
      gtk_window_begin_move_drag(window, int(from.button), int(from.x_root), int(from.y_root), from.time);
      Drop();
      is_taken = false;
      return true;
    }
    case GDK_BUTTON_RELEASE:
      Drop();
      return std::exchange(is_taken, false);
    default:
      return false;
  }
}

void ToggleFull(GtkWindow* of) { gtk_window_is_maximized(of) ? gtk_window_unmaximize(of) : gtk_window_maximize(of); }

void Close(GtkWindow* of) {
  // GTK has a call for it, and that one would not wait for what somebody types (`order.cc`).
  GdkEvent* event = gdk_event_new(GDK_DELETE);
  event->any.window = GDK_WINDOW(g_object_ref(gtk_widget_get_window(GTK_WIDGET(of))));
  event->any.send_event = TRUE;
  gdk_event_put(event);
  gdk_event_free(event);
}
