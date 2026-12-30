/** Selects all of a field that just got the focus. In WebKit, letting go of the mouse would
 * take that back. */
export function selectAll(field: HTMLInputElement) {
  field.select();
  const keep = (event: Event) => event.preventDefault();
  field.addEventListener("mouseup", keep, { once: true });
  // With the keyboard there is no mouse to let go of.
  setTimeout(() => field.removeEventListener("mouseup", keep), 500);
}
