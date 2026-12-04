// Which dialog is on top, so that a dialog opened over another closes alone.

const open: symbol[] = [];

/** One dialog's place in the pile: `enter` when it opens, `leave` when it closes. */
export function place() {
  const me = Symbol();
  const leave = () => {
    const at = open.indexOf(me);
    if (at >= 0) open.splice(at, 1);
  };
  return {
    enter: () => {
      leave();
      open.push(me);
    },
    leave,
    isTop: () => open.at(-1) === me,
  };
}
