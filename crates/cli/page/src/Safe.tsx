// Keeps a mistake of ours to the part of the page where it is. Without it, nothing at all would
// show any more.

import { Component, type ReactNode } from "./react.ts";

export class Safe extends Component<{ children: ReactNode }, { isBroken: boolean }> {
  override state = { isBroken: false };

  static getDerivedStateFromError() {
    return { isBroken: true };
  }

  override render() {
    if (!this.state.isBroken) return this.props.children;
    return (
      <p className="soft" role="alert">
        This tab cannot show what is here. This is a bug on our side. Your files are as they were. Open another tab, or load the page again.
      </p>
    );
  }
}
