// The window of the app on Linux. Everything in it is drawn by Flutter.

#include <unistd.h>

#include <initializer_list>

#include <flutter_linux/flutter_linux.h>
#include <gtk/gtk.h>

#include "frame.h"
#include "order.h"
#include "place.h"
#include "system.h"

namespace {

// Somewhere that nobody looks at.
constexpr int kAway = -20000;

bool IsAway() {
  const char* said = g_getenv("APP_AWAY");
  return said != nullptr && *said != 0;
}

// With Wayland, the desktop takes the one of the entry in its menu instead.
void SetIcon(GtkWindow* window) {
  g_autofree char* program = g_file_read_link("/proc/self/exe", nullptr);
  if (program == nullptr) return;
  g_autofree char* folder = g_path_get_dirname(program);
  g_autolist(GdkPixbuf) icons = nullptr;
  for (const char* name : {"16.png", "32.png", "48.png", "128.png"}) {
    g_autofree char* path = g_build_filename(folder, "data", "icons", name, nullptr);
    if (GdkPixbuf* icon = gdk_pixbuf_new_from_file(path, nullptr)) icons = g_list_append(icons, icon);
  }
  gtk_window_set_icon_list(window, icons);
}

// Before that, there would be an empty window for a moment.
void OnFirstFrame(FlView* view, gpointer window) { gtk_widget_show(GTK_WIDGET(window)); }

void OnActivate(GtkApplication* application, gpointer words) {
  WaitForInputPrograms();
  // A menu is the only window that a desktop never moves and never gives the keyboard to.
  const bool is_away = IsAway();
  GtkWindow* window = GTK_WINDOW(gtk_window_new(is_away ? GTK_WINDOW_POPUP : GTK_WINDOW_TOPLEVEL));
  gtk_window_set_application(window, application);
  gtk_window_set_title(window, "Cakrawala");
  SetIcon(window);
  g_autoptr(FlDartProject) project = fl_dart_project_new();
  fl_dart_project_set_dart_entrypoint_arguments(project, static_cast<char**>(words));
  FlView* view = fl_view_new(project);
  gtk_widget_show(GTK_WIDGET(view));
  gtk_container_add(GTK_CONTAINER(window), GTK_WIDGET(view));
  OwnFrame(window, view);
  // After that, because GTK then knows of the shadow around the place.
  if (is_away) {
    gtk_window_set_default_size(window, kWidth, kHeight);
    gtk_window_move(window, kAway, 0);
  } else {
    Remember(window);
  }
  g_signal_connect(view, "first-frame", G_CALLBACK(OnFirstFrame), window);
  // It draws only once it has its place in the window.
  gtk_widget_realize(GTK_WIDGET(view));
  Listen(window, view);
  KeepOrder(window, view);
  gtk_widget_grab_focus(GTK_WIDGET(view));
}

}  // namespace

int main(int count, char** words) {
  // With Wayland, a program can not say where its window is.
  if (IsAway()) gdk_set_allowed_backends("x11");
  g_set_prgname(APPLICATION_ID);
  g_autoptr(GtkApplication) application = gtk_application_new(APPLICATION_ID, G_APPLICATION_NON_UNIQUE);
  g_signal_connect(application, "activate", G_CALLBACK(OnActivate), words + 1);
  // The words are for Dart. GTK would refuse those that it does not know.
  const int status = g_application_run(G_APPLICATION(application), 1, words);
  // Everything is saved by now. The threads of Flutter still draw, and would crash while the rest of the
  // program is cleared away under them.
  _exit(status);
}
