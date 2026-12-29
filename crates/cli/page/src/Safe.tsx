// Keeps a mistake of ours to the part of the page where it is. Without it, nothing at all would
// show any more.

import { Component, type ReactNode } from "./react.ts";

type Props = {
  children: ReactNode;
  /** What it is, and what one can do then. */
  words?: string;
};

export class Safe extends Component<Props, { isBroken: boolean }> {
  override state = { isBroken: false };

  static getDerivedStateFromError() {
    return { isBroken: true };
  }

  /** With something new to show, it is worth another try. */
  override componentDidUpdate(before: Props) {
    if (this.state.isBroken && before.children !== this.props.children) this.setState({ isBroken: false });
  }

  override render() {
    if (!this.state.isBroken) return this.props.children;
    return (
      <p className="soft" role="alert">
        {this.props.words ?? "This tab cannot show what is here. This is a bug on our side. Your files are as they were. Open another tab, or load the page again."}
      </p>
    );
  }
}
