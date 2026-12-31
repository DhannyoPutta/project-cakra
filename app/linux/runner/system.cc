#include "system.h"

#include <cstring>

#include "frame.h"

namespace {

GtkWindow* window = nullptr;
FlView* view = nullptr;
FlMethodChannel* channel = nullptr;

void Give(FlMethodCall* call, FlValue* value) {
  g_autoptr(FlValue) result = value;
  fl_method_call_respond_success(call, result, nullptr);
}

const char* Words(FlValue* list, size_t at) {
  FlValue* one = fl_value_get_list_value(list, at);
  return fl_value_get_type(one) == FL_VALUE_TYPE_STRING ? fl_value_get_string(one) : nullptr;
}

// Dart has only UTF-8 for names, and Linux takes anything.
bool AddAll(GSList* files, FlValue* paths) {
  for (GSList* one = files; one != nullptr; one = one->next) {
    g_autofree char* path = g_file_get_path(G_FILE(one->data));
    if (path == nullptr || !g_utf8_validate(path, -1, nullptr)) return false;
    fl_value_append_take(paths, fl_value_new_string(path));
  }
  return true;
}

void OnChosen(GtkNativeDialog* dialog, int answer, gpointer data) {
  g_autoptr(FlMethodCall) call = FL_METHOD_CALL(data);
  const bool is_many = gtk_file_chooser_get_select_multiple(GTK_FILE_CHOOSER(dialog));
  g_autoslist(GFile) files = answer == GTK_RESPONSE_ACCEPT ? gtk_file_chooser_get_files(GTK_FILE_CHOOSER(dialog)) : nullptr;
  g_object_unref(dialog);
  g_autoptr(FlValue) paths = fl_value_new_list();
  if (!AddAll(files, paths)) {
    fl_method_call_respond_error(call, "bad_name", "This name has letters that Cakrawala can not read", nullptr, nullptr);
  } else if (fl_value_get_length(paths) == 0) {
    Give(call, fl_value_new_null());
  } else {
    Give(call, fl_value_ref(is_many ? paths : fl_value_get_list_value(paths, 0)));
  }
}

void Choose(FlMethodCall* call, GtkFileChooserAction action, const char* title, const char* yes, const char* folder, const char* name, FlValue* endings = nullptr) {
  GtkFileChooserNative* dialog = gtk_file_chooser_native_new(title, window, action, yes, nullptr);
  gtk_native_dialog_set_modal(GTK_NATIVE_DIALOG(dialog), TRUE);
  GtkFileChooser* chooser = GTK_FILE_CHOOSER(dialog);
  gtk_file_chooser_set_local_only(chooser, TRUE);
  gtk_file_chooser_set_do_overwrite_confirmation(chooser, TRUE);
  if (folder != nullptr) gtk_file_chooser_set_current_folder(chooser, folder);
  if (name != nullptr) gtk_file_chooser_set_current_name(chooser, name);
  if (endings != nullptr) {
    gtk_file_chooser_set_select_multiple(chooser, TRUE);
    GtkFileFilter* pictures = gtk_file_filter_new();
    gtk_file_filter_set_name(pictures, "Pictures");
    for (size_t at = 0; at < fl_value_get_length(endings); at++) {
      g_autofree char* small = g_strdup_printf("*.%s", Words(endings, at));
      g_autofree char* large = g_ascii_strup(small, -1);
      gtk_file_filter_add_pattern(pictures, small);
      gtk_file_filter_add_pattern(pictures, large);
    }
    gtk_file_chooser_add_filter(chooser, pictures);
  }
  g_signal_connect(dialog, "response", G_CALLBACK(OnChosen), g_object_ref(call));
  gtk_native_dialog_show(GTK_NATIVE_DIALOG(dialog));
}

// Dart has checked it. Pages of files go there too, and not to what else opens such files.
void Browse(FlMethodCall* call, const char* address) {
  g_autoptr(GAppInfo) browser = g_app_info_get_default_for_uri_scheme("https");
  g_autoptr(GdkAppLaunchContext) context = gdk_display_get_app_launch_context(gdk_display_get_default());
  g_autoptr(GList) addresses = g_list_append(nullptr, const_cast<char*>(address));
  if (browser == nullptr || !g_app_info_launch_uris(browser, addresses, G_APP_LAUNCH_CONTEXT(context), nullptr)) {
    fl_method_call_respond_error(call, "no_browser", "No browser could be started", nullptr, nullptr);
    return;
  }
  Give(call, fl_value_new_null());
}

void OnPicture(GtkClipboard*, GdkPixbuf* picture, gpointer data) {
  g_autoptr(FlMethodCall) call = FL_METHOD_CALL(data);
  g_autofree char* bytes = nullptr;
  gsize length = 0;
  const bool is_there = picture != nullptr && gdk_pixbuf_save_to_buffer(picture, &bytes, &length, "png", nullptr, nullptr);
  Give(call, is_there ? fl_value_new_uint8_list(reinterpret_cast<uint8_t*>(bytes), length) : fl_value_new_null());
}

// A picture that this app copied, until another program copies something.
struct Copied {
  GBytes* picture;
  // The same as SVG, or nothing.
  GBytes* drawing;
};

enum { kPicture, kDrawing };

void OnPaste(GtkClipboard*, GtkSelectionData* data, guint which, gpointer all) {
  const auto* copied = static_cast<const Copied*>(all);
  gsize length = 0;
  const auto* bytes = static_cast<const guchar*>(g_bytes_get_data(which == kDrawing ? copied->drawing : copied->picture, &length));
  gtk_selection_data_set(data, gtk_selection_data_get_target(data), 8, bytes, static_cast<gint>(length));
}

void OnOther(GtkClipboard*, gpointer all) {
  auto* copied = static_cast<Copied*>(all);
  g_bytes_unref(copied->picture);
  g_clear_pointer(&copied->drawing, g_bytes_unref);
  delete copied;
}

GBytes* BytesOf(FlValue* list, size_t at) {
  FlValue* one = fl_value_get_list_value(list, at);
  if (fl_value_get_type(one) != FL_VALUE_TYPE_UINT8_LIST) return nullptr;
  return g_bytes_new(fl_value_get_uint8_list(one), fl_value_get_length(one));
}

void Copy(FlMethodCall* call, GBytes* picture, GBytes* drawing) {
  GtkTargetEntry kinds[] = {{const_cast<char*>("image/png"), 0, kPicture}, {const_cast<char*>("image/svg+xml"), 0, kDrawing}};
  const guint count = drawing == nullptr ? 1 : 2;
  GtkClipboard* clipboard = gtk_clipboard_get(GDK_SELECTION_CLIPBOARD);
  auto* copied = new Copied{picture, drawing};
  if (!gtk_clipboard_set_with_data(clipboard, kinds, count, OnPaste, OnOther, copied)) {
    OnOther(clipboard, copied);
    fl_method_call_respond_error(call, "not_copied", "The clipboard did not take it", nullptr, nullptr);
    return;
  }
  // A desktop that keeps what was copied after a program ended may keep this too.
  gtk_clipboard_set_can_store(clipboard, nullptr, 0);
  Give(call, fl_value_new_null());
}

void OnMarked(GtkClipboard*, const char* text, gpointer data) {
  g_autoptr(FlMethodCall) call = FL_METHOD_CALL(data);
  Give(call, text != nullptr ? fl_value_new_string(text) : fl_value_new_null());
}

// Somebody let go of files above the window.
void OnDrop(GtkWidget*, GdkDragContext*, int x, int y, GtkSelectionData* data, guint, guint, gpointer) {
  g_auto(GStrv) addresses = gtk_selection_data_get_uris(data);
  g_autoslist(GFile) files = nullptr;
  for (char** one = addresses; one != nullptr && *one != nullptr; one++) files = g_slist_append(files, g_file_new_for_uri(*one));
  g_autoptr(FlValue) about = fl_value_new_list();
  fl_value_append_take(about, fl_value_new_float(x));
  fl_value_append_take(about, fl_value_new_float(y));
  FlValue* paths = fl_value_new_list();
  // Those that are not on this computer have no path. The rest still comes.
  for (GSList* one = files; one != nullptr; one = one->next) {
    GSList only = {one->data, nullptr};
    AddAll(&only, paths);
  }
  fl_value_append_take(about, paths);
  fl_method_channel_invoke_method(channel, "dropped", about, nullptr, nullptr, nullptr);
}

void SetLook(bool is_dark, int64_t page) {
  g_object_set(gtk_settings_get_default(), "gtk-application-prefer-dark-theme", is_dark, nullptr);
  const GdkRGBA colour = {((page >> 16) & 255) / 255.0, ((page >> 8) & 255) / 255.0, (page & 255) / 255.0, 1};
  fl_view_set_background_color(view, &colour);
  SetFrameColour(&colour);
}

gboolean OnState(GtkWidget*, GdkEventWindowState* event, gpointer) {
  if ((event->changed_mask & GDK_WINDOW_STATE_MAXIMIZED) == 0) return FALSE;
  g_autoptr(FlValue) about = fl_value_new_list();
  fl_value_append_take(about, fl_value_new_bool((event->new_window_state & GDK_WINDOW_STATE_MAXIMIZED) != 0));
  fl_method_channel_invoke_method(channel, "full", about, nullptr, nullptr, nullptr);
  return FALSE;
}

void OnCall(FlMethodChannel*, FlMethodCall* call, gpointer) {
  const char* name = fl_method_call_get_name(call);
  FlValue* with = fl_method_call_get_args(call);
  if (strcmp(name, "title") == 0) {
    gtk_window_set_title(window, Words(with, 0));
    Give(call, fl_value_new_null());
  } else if (strcmp(name, "look") == 0) {
    SetLook(fl_value_get_bool(fl_value_get_list_value(with, 0)), fl_value_get_int(fl_value_get_list_value(with, 1)));
    Give(call, fl_value_new_null());
  } else if (strcmp(name, "frame") == 0) {
    SetFree(fl_value_get_list_value(with, 0));
    Give(call, fl_value_new_null());
  } else if (strcmp(name, "toggle") == 0) {
    ToggleFull(window);
    Give(call, fl_value_new_null());
  } else if (strcmp(name, "minimize") == 0) {
    gtk_window_iconify(window);
    Give(call, fl_value_new_null());
  } else if (strcmp(name, "close") == 0) {
    Close(window);
    Give(call, fl_value_new_null());
  } else if (strcmp(name, "folder") == 0) {
    Choose(call, GTK_FILE_CHOOSER_ACTION_SELECT_FOLDER, Words(with, 0), "_Open", Words(with, 1), nullptr);
  } else if (strcmp(name, "file") == 0) {
    Choose(call, GTK_FILE_CHOOSER_ACTION_SAVE, Words(with, 0), "_Save", nullptr, Words(with, 1));
  } else if (strcmp(name, "pictures") == 0) {
    Choose(call, GTK_FILE_CHOOSER_ACTION_OPEN, Words(with, 0), "_Open", nullptr, nullptr, fl_value_get_list_value(with, 1));
  } else if (strcmp(name, "browser") == 0) {
    Browse(call, Words(with, 0));
  } else if (strcmp(name, "picture") == 0) {
    gtk_clipboard_request_image(gtk_clipboard_get(GDK_SELECTION_CLIPBOARD), OnPicture, g_object_ref(call));
  } else if (strcmp(name, "copy") == 0) {
    Copy(call, BytesOf(with, 0), BytesOf(with, 1));
  } else if (strcmp(name, "mark") == 0) {
    gtk_clipboard_set_text(gtk_clipboard_get(GDK_SELECTION_PRIMARY), Words(with, 0), -1);
    Give(call, fl_value_new_null());
  } else if (strcmp(name, "marked") == 0) {
    gtk_clipboard_request_text(gtk_clipboard_get(GDK_SELECTION_PRIMARY), OnMarked, g_object_ref(call));
  } else {
    fl_method_call_respond_not_implemented(call, nullptr);
  }
}

}  // namespace

void Listen(GtkWindow* of, FlView* in) {
  window = of;
  view = in;
  g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
  channel =
      fl_method_channel_new(fl_engine_get_binary_messenger(fl_view_get_engine(view)), "cakrawala/system", FL_METHOD_CODEC(codec));
  fl_method_channel_set_method_call_handler(channel, OnCall, nullptr, nullptr);
  // As long as the window is there, somebody can ask.
  g_object_set_data_full(G_OBJECT(window), "channel", channel, g_object_unref);
  g_signal_connect(window, "window-state-event", G_CALLBACK(OnState), nullptr);
  gtk_drag_dest_set(GTK_WIDGET(view), static_cast<GtkDestDefaults>(GTK_DEST_DEFAULT_MOTION | GTK_DEST_DEFAULT_DROP), nullptr, 0, GDK_ACTION_COPY);
  gtk_drag_dest_add_uri_targets(GTK_WIDGET(view));
  g_signal_connect(view, "drag-data-received", G_CALLBACK(OnDrop), nullptr);
}
