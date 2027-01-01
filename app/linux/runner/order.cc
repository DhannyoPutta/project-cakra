// Flutter sends each key to Dart at once. Only when Dart did not want it, the input method makes a letter of
// it, and that goes to Dart as well. So a key behind a letter was there before it, and Enter ran half a line.
// On Windows and on a Mac, Flutter waits with the next key until the one before it is done. Here it does not,
// so this does. `tool/typed/run.sh` tries it.
#include "order.h"

#include <initializer_list>

#include "frame.h"

namespace {

GtkWindow* window = nullptr;
FlBasicMessageChannel* channel = nullptr;

// What came while a key was on its way.
GQueue waiting = G_QUEUE_INIT;
bool is_busy = false;

// So many ticks without an answer, two seconds in all.
constexpr guint kTick = 100;
constexpr int kPatience = 20;
int silent = 0;
bool is_watched = false;

bool IsKey(GdkEvent* event) { return event->type == GDK_KEY_PRESS || event->type == GDK_KEY_RELEASE; }

// A click counts too. It can be on a button that does something with the text. And a close saves it.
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
    case GDK_DELETE:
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

gint IsClose(gconstpointer event, gconstpointer) { return static_cast<const GdkEvent*>(event)->type == GDK_DELETE ? 0 : 1; }

// Runs as long as a close waits, which must not be for ever. While Dart only works hard, nothing else runs
// in this program, so these do not add up.
gboolean OnTick(gpointer) {
  const bool is_left = g_queue_find_custom(&waiting, nullptr, IsClose) != nullptr;
  if (is_left && ++silent < kPatience) return G_SOURCE_CONTINUE;
  while (is_left && !g_queue_is_empty(&waiting)) {
    GdkEvent* event = static_cast<GdkEvent*>(g_queue_pop_head(&waiting));
    gtk_main_do_event(event);
    gdk_event_free(event);
  }
  is_watched = false;
  return G_SOURCE_REMOVE;
}

void Give(GdkEvent* event) {
  if (TakeForFrame(event)) return;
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
  // Older compilers call it unused, though it has to be freed.
  [[maybe_unused]] g_autoptr(FlValue) answer = fl_basic_message_channel_send_finish(channel, result, nullptr);
  is_busy = false;
  silent = 0;
  while (!is_busy && !g_queue_is_empty(&waiting)) {
    GdkEvent* event = static_cast<GdkEvent*>(g_queue_pop_head(&waiting));
    Give(event);
    gdk_event_free(event);
  }
}

void OnEvent(GdkEvent* event, gpointer) {
  if (!IsFromHand(event) || !IsOurs(event)) return gtk_main_do_event(event);
  if (!is_busy) return Give(event);
  g_queue_push_tail(&waiting, gdk_event_copy(event));
  if (event->type != GDK_DELETE || is_watched) return;
  is_watched = true;
  silent = 0;
  g_timeout_add(kTick, OnTick, nullptr);
}

// Whether the input method said that it begins to put something together, and nothing is ready since then.
bool is_begun = false;

// Ibus, when one waits for it, does not say that a word is over, and so not that the next one begins. Flutter
// would put that one in a wrong place and leave half of it there. This comes before Flutter hears of it.
gboolean OnCompose(GSignalInvocationHint* hint, guint, const GValue* values, gpointer) {
  GObject* object = G_OBJECT(g_value_get_object(values));
  if (!GTK_IS_IM_MULTICONTEXT(object)) return TRUE;
  const char* name = g_signal_name(hint->signal_id);
  if (g_str_equal(name, "preedit-changed")) {
    g_autofree char* words = nullptr;
    gtk_im_context_get_preedit_string(GTK_IM_CONTEXT(object), &words, nullptr, nullptr);
    if (!is_begun && words != nullptr && *words != 0) g_signal_emit_by_name(object, "preedit-start");
  } else {
    is_begun = g_str_equal(name, "preedit-start");
  }
  return TRUE;
}

}  // namespace

void WaitForInputPrograms() {
  // Programs for Chinese, Japanese and others run on their own, and by default nobody waits for what they
  // make of a key. The next one would overtake it again. Somebody who set this knows why.
  const char* names[] = {"IBUS_ENABLE_SYNC_MODE", "FCITX_ENABLE_SYNC_MODE"};
  bool is_ours[] = {false, false};
  for (int i = 0; i < 2; i++) is_ours[i] = g_getenv(names[i]) == nullptr && g_setenv(names[i], "1", FALSE);
  // The first question loads the part of GTK that talks to such a program, and that part reads them only
  // then. It stays loaded as long as somebody has a context, so nobody gives this one back.
  static GtkIMContext* first = gtk_im_multicontext_new();
  g_autofree char* words = nullptr;
  gtk_im_context_get_preedit_string(first, &words, nullptr, nullptr);
  for (const char* name : {"preedit-start", "preedit-changed", "preedit-end", "commit"}) {
    g_signal_add_emission_hook(g_signal_lookup(name, GTK_TYPE_IM_CONTEXT), 0, OnCompose, nullptr, nullptr);
  }
  // They are not for the core, the steps and the shell, which the app starts.
  for (int i = 0; i < 2; i++) {
    if (is_ours[i]) g_unsetenv(names[i]);
  }
}

void KeepOrder(GtkWindow* of, FlView* view) {
  window = of;
  g_object_add_weak_pointer(G_OBJECT(window), reinterpret_cast<gpointer*>(&window));
  g_autoptr(FlJsonMessageCodec) codec = fl_json_message_codec_new();
  // The one that Flutter itself listens on from the start.
  channel = fl_basic_message_channel_new(fl_engine_get_binary_messenger(fl_view_get_engine(view)), "flutter/system", FL_MESSAGE_CODEC(codec));
  gdk_event_handler_set(OnEvent, nullptr, nullptr);
}
