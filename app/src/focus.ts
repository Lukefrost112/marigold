/** Where typing belongs: the message box, or the conversation when there is none. */
export function focusChat() {
  const box = document.querySelector<HTMLElement>(".composer textarea:enabled");
  (box?.checkVisibility() ? box : document.querySelector<HTMLElement>("[role=log]"))?.focus();
}

/** How often you went on to another session: a dialog that closes for that doesn't take you back. */
let went = 0, wentAt = -Infinity;
export const onward = () => ((wentAt = performance.now()), void went++);
/** You have just come to this session: how long ago, in ms. */
export const sinceOnward = () => performance.now() - wentAt;
export const wentOn = () => went;

/** A dialog closes. Its keys go to where you were at once, not when it has faded: you may be typing already. */
export function giveBack(to: Element | null) {
  const now = document.activeElement;
  // It went somewhere by itself, perhaps into another dialog while this one faded: what is typed there must stay.
  if (now && now !== document.body && !now.closest("[role=dialog][data-state=closed], [inert]")) return;
  if (to instanceof HTMLElement && to !== document.body && to.isConnected) to.focus();
  else focusChat();
}

/** After something closed: if the focus went with it, back to `to`, or else to the chat. */
export function settle(to?: Element | null) {
  setTimeout(() => {
    // What fades on its way out can still have it for a moment.
    const none = () => !document.activeElement || document.activeElement === document.body || !!document.activeElement.closest("[inert]");
    if (!none()) return;
    if (to instanceof HTMLElement && to !== document.body && to.isConnected) to.focus();
    if (none()) focusChat();
  });
}
