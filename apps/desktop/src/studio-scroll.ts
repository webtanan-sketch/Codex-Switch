export const FOLLOW_DISTANCE_PX = 64;

// Browser zoom can produce fractional scroll positions; overscroll should
// still count as being at the bottom. This is purely a presentation policy.
export function isNearConversationEnd(scrollTop: number, clientHeight: number, scrollHeight: number): boolean {
  return Math.max(0, scrollHeight - clientHeight - Math.max(0, scrollTop)) <= FOLLOW_DISTANCE_PX;
}
