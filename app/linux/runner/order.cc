// Flutter sends each key to Dart at once. Only when Dart did not want it, the input method makes a letter of
// it, and that goes to Dart as well. So a key behind a letter was there before it, and Enter ran half a line.
// On Windows and on a Mac, Flutter waits with the next key until the one before it is done. Here it does not,
// so this does. `tool/typed/run.sh` tries it.
#include "order.h"

namespace {

GtkWindow* window = nullptr;
FlBasicMessageChannel* channel = nullptr;

// What came while a key was on its way.
GQueue waiting = G_QUEUE_INIT;
bool is_busy = false;

bool IsKey(GdkEvent* event) { return event->type == GDK_KEY_PRESS || event->type == GDK_KEY_RELEASE; }

// A click counts too. It can be on a button that does something with the text.
bool IsFromHand(GdkEvent* event) {
  switch (event->type) {
    case GDK_KEY_PRESS:
    case GDK_KEY_RELEASE:
    case GDK_BUTTON_PRESS:
    case GDK_2BUTTON_PRESS:
    case GDK_3BUTTON_PRESS:
    case GDK_BUTTON_RELEASE:
    case GDK_MOTION_NOTIFY:
    case GDK_SCROLL:
    case GDK_ENTER_NOTIFY:
    case GDK_LEAVE_NOTIFY:
    case GDK_TOUCH_BEGIN:
    case GDK_TOUCH_UPDATE:
    case GDK_TOUCH_END:
    case GDK_TOUCH_CANCEL:
    case GDK_TOUCHPAD_SWIPE:
    case GDK_TOUCHPAD_PINCH:
    case GDK_FOCUS_CHANGE:
      return true;
    default:
      return false;
  }
}

// The windows of an input method and of the dialogs are none of ours.
bool IsOurs(GdkEvent* event) {
  GtkWidget* widget = gtk_get_event_widget(event);
  return window != nullptr && widget != nullptr && gtk_widget_get_toplevel(widget) == GTK_WIDGET(window);
}

void OnDone(GObject*, GAsyncResult* result, gpointer);

void Give(GdkEvent* event) {
  gtk_main_do_event(event);
  if (!IsKey(event) || window == nullptr) return;
  is_busy = true;
  // Dart hears everything in its order and answers in that order too. So once this is answered, it has said
  // what it does with the key, and the letter is on its way. It does not know this message and does nothing.
  g_autoptr(FlValue) about = fl_value_new_map();
  fl_value_set_string_take(about, "type", fl_value_new_string("typed"));
  fl_basic_message_channel_send(channel, about, nullptr, OnDone, nullptr);
}

void OnDone(GObject*, GAsyncResult* result, gpointer) {
  g_autoptr(FlValue) answer = fl_basic_message_channel_send_finish(channel, result, nullptr);
  is_busy = false;
  while (!is_busy && !g_queue_is_empty(&waiting)) {
    GdkEvent* event = static_cast<GdkEvent*>(g_queue_pop_head(&waiting));
    Give(event);
    gdk_event_free(event);
  }
}

void OnEvent(GdkEvent* event, gpointer) {
  if (!IsFromHand(event) || !IsOurs(event)) return gtk_main_do_event(event);
  is_busy ? g_queue_push_tail(&waiting, gdk_event_copy(event)) : Give(event);
}

}  // namespace

void WaitForInputPrograms() {
  // Programs for Chinese, Japanese and others run on their own, and by default nobody waits for what they
  // make of a key. The next one would overtake it again. Somebody who set this knows why.
  g_setenv("IBUS_ENABLE_SYNC_MODE", "1", FALSE);
  g_setenv("FCITX_ENABLE_SYNC_MODE", "1", FALSE);
}

void KeepOrder(GtkWindow* of, FlView* view) {
  window = of;
  g_object_add_weak_pointer(G_OBJECT(window), reinterpret_cast<gpointer*>(&window));
  g_autoptr(FlJsonMessageCodec) codec = fl_json_message_codec_new();
  // The one that Flutter itself listens on from the start.
  channel = fl_basic_message_channel_new(fl_engine_get_binary_messenger(fl_view_get_engine(view)), "flutter/system", FL_MESSAGE_CODEC(codec));
  gdk_event_handler_set(OnEvent, nullptr, nullptr);
}
