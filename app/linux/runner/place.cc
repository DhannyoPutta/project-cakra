#include "place.h"

#include <cstdio>
#include <string>

namespace {

struct Place {
  int x = 0, y = 0, width = kWidth, height = kHeight, is_full = 0;
};

Place place;
guint waiting = 0;

// Next to what the core keeps for the user (`ask.rs`).
std::string File() {
  const char* own = g_getenv("CAKRAWALA_HOME");
  g_autofree char* path = own != nullptr && g_path_is_absolute(own) ? g_build_filename(own, "window", nullptr)
                                                                    : g_build_filename(g_get_user_data_dir(), "cakrawala", "window", nullptr);
  return path;
}

bool Read() {
  g_autofree char* text = nullptr;
  Place old;
  if (!g_file_get_contents(File().c_str(), &text, nullptr, nullptr)) return false;
  if (sscanf(text, "%d %d %d %d %d", &old.x, &old.y, &old.width, &old.height, &old.is_full) != 5) return false;
  if (old.width < 200 || old.height < 200) return false;
  place = old;
  return true;
}

gboolean Write(gpointer) {
  waiting = 0;
  const std::string file = File();
  g_autofree char* folder = g_path_get_dirname(file.c_str());
  g_autofree char* text = g_strdup_printf("%d %d %d %d %d\n", place.x, place.y, place.width, place.height, place.is_full);
  // Without it, the next window stands where a first one does.
  if (g_mkdir_with_parents(folder, 0700) == 0) g_file_set_contents(file.c_str(), text, -1, nullptr);
  return G_SOURCE_REMOVE;
}

void Note(GtkWindow* window) {
  GdkWindow* outside = gtk_widget_get_window(GTK_WIDGET(window));
  if (outside == nullptr || !gtk_widget_get_visible(GTK_WIDGET(window))) return;
  const int state = gdk_window_get_state(outside);
  place.is_full = (state & GDK_WINDOW_STATE_MAXIMIZED) != 0;
  // What it goes back to when it is no longer so large.
  if ((state & (GDK_WINDOW_STATE_MAXIMIZED | GDK_WINDOW_STATE_FULLSCREEN | GDK_WINDOW_STATE_TILED | GDK_WINDOW_STATE_ICONIFIED)) == 0) {
    gtk_window_get_position(window, &place.x, &place.y);
    gtk_window_get_size(window, &place.width, &place.height);
  }
  // Not at each step while somebody moves it. It is not left for the end, because the app can be killed.
  if (waiting != 0) g_source_remove(waiting);
  waiting = g_timeout_add(300, Write, nullptr);
}

gboolean OnMove(GtkWidget* window, GdkEvent*, gpointer) {
  Note(GTK_WINDOW(window));
  return FALSE;
}

gboolean OnClose(GtkWidget*, GdkEvent*, gpointer) {
  if (waiting != 0) g_source_remove(waiting);
  if (waiting != 0) Write(nullptr);
  return FALSE;
}

}  // namespace

void Remember(GtkWindow* window) {
  const bool is_known = Read();
  GdkDisplay* display = gdk_display_get_default();
  // The middle of its top edge, where somebody can take it.
  const int x = place.x + place.width / 2, y = place.y + 10;
  GdkMonitor* monitor = is_known ? gdk_display_get_monitor_at_point(display, x, y) : gdk_display_get_primary_monitor(display);
  if (monitor == nullptr) monitor = gdk_display_get_monitor(display, 0);
  GdkRectangle free = {0, 0, kWidth, kHeight};
  if (monitor != nullptr) gdk_monitor_get_workarea(monitor, &free);
  gtk_window_set_default_size(window, MIN(place.width, free.width), MIN(place.height, free.height));
  // The screen that it was on can be gone.
  if (is_known && x >= free.x && x < free.x + free.width && y >= free.y && y < free.y + free.height) gtk_window_move(window, place.x, place.y);
  if (place.is_full) gtk_window_maximize(window);
  g_signal_connect(window, "configure-event", G_CALLBACK(OnMove), nullptr);
  g_signal_connect(window, "window-state-event", G_CALLBACK(OnMove), nullptr);
  g_signal_connect(window, "delete-event", G_CALLBACK(OnClose), nullptr);
}
