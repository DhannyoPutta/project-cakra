#include "system.h"

#include <cstring>

namespace {

GtkWindow* window = nullptr;
FlView* view = nullptr;

void Give(FlMethodCall* call, FlValue* value) {
  g_autoptr(FlValue) result = value;
  fl_method_call_respond_success(call, result, nullptr);
}

const char* Words(FlValue* list, size_t at) {
  FlValue* one = fl_value_get_list_value(list, at);
  return fl_value_get_type(one) == FL_VALUE_TYPE_STRING ? fl_value_get_string(one) : nullptr;
}

void OnChosen(GtkNativeDialog* dialog, int answer, gpointer data) {
  g_autoptr(FlMethodCall) call = FL_METHOD_CALL(data);
  g_autofree char* path = answer == GTK_RESPONSE_ACCEPT ? gtk_file_chooser_get_filename(GTK_FILE_CHOOSER(dialog)) : nullptr;
  g_object_unref(dialog);
  if (path != nullptr && !g_utf8_validate(path, -1, nullptr)) {
    fl_method_call_respond_error(call, "bad_name", "This name has letters that Cakrawala can not read", nullptr, nullptr);
  } else {
    Give(call, path == nullptr ? fl_value_new_null() : fl_value_new_string(path));
  }
}

void Choose(FlMethodCall* call, GtkFileChooserAction action, const char* title, const char* yes, const char* folder, const char* name) {
  GtkFileChooserNative* dialog = gtk_file_chooser_native_new(title, window, action, yes, nullptr);
  gtk_native_dialog_set_modal(GTK_NATIVE_DIALOG(dialog), TRUE);
  GtkFileChooser* chooser = GTK_FILE_CHOOSER(dialog);
  gtk_file_chooser_set_local_only(chooser, TRUE);
  gtk_file_chooser_set_do_overwrite_confirmation(chooser, TRUE);
  if (folder != nullptr) gtk_file_chooser_set_current_folder(chooser, folder);
  if (name != nullptr) gtk_file_chooser_set_current_name(chooser, name);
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

void SetLook(bool is_dark, int64_t page) {
  g_object_set(gtk_settings_get_default(), "gtk-application-prefer-dark-theme", is_dark, nullptr);
  const GdkRGBA colour = {((page >> 16) & 255) / 255.0, ((page >> 8) & 255) / 255.0, (page & 255) / 255.0, 1};
  fl_view_set_background_color(view, &colour);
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
  } else if (strcmp(name, "folder") == 0) {
    Choose(call, GTK_FILE_CHOOSER_ACTION_SELECT_FOLDER, Words(with, 0), "_Open", Words(with, 1), nullptr);
  } else if (strcmp(name, "file") == 0) {
    Choose(call, GTK_FILE_CHOOSER_ACTION_SAVE, Words(with, 0), "_Save", nullptr, Words(with, 1));
  } else if (strcmp(name, "browser") == 0) {
    Browse(call, Words(with, 0));
  } else if (strcmp(name, "picture") == 0) {
    gtk_clipboard_request_image(gtk_clipboard_get(GDK_SELECTION_CLIPBOARD), OnPicture, g_object_ref(call));
  } else {
    fl_method_call_respond_not_implemented(call, nullptr);
  }
}

}  // namespace

void Listen(GtkWindow* of, FlView* in) {
  window = of;
  view = in;
  g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
  FlMethodChannel* channel =
      fl_method_channel_new(fl_engine_get_binary_messenger(fl_view_get_engine(view)), "cakrawala/system", FL_METHOD_CODEC(codec));
  fl_method_channel_set_method_call_handler(channel, OnCall, nullptr, nullptr);
  // As long as the window is there, somebody can ask.
  g_object_set_data_full(G_OBJECT(window), "channel", channel, g_object_unref);
}
