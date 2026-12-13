export type DiffKind = "meta" | "hunk" | "context" | "added" | "removed";
export type DiffRow = {text: string; kind: DiffKind; oldLine: number | null; newLine: number | null};

// Presentation only: preserve every displayed line, never reconstruct a patch.
// Track hunk counts so file headers and content beginning with +++/--- differ.
export function parseStudioDiff(source: string): DiffRow[] {
  const lines = source.split(/\r?\n/);
  if (lines.at(-1) === "") lines.pop();
  let old = 0, next = 0, oldRemaining = 0, newRemaining = 0;
  return lines.map(text => {
    const hunk = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@(?:.*)$/.exec(text);
    if (hunk) {
      old = Number(hunk[1]); next = Number(hunk[3]);
      oldRemaining = Number(hunk[2] ?? 1); newRemaining = Number(hunk[4] ?? 1);
      if (![old, next, oldRemaining, newRemaining].every(Number.isSafeInteger)) {
        oldRemaining = newRemaining = 0;
      }
      return {text, kind: "hunk", oldLine: null, newLine: null};
    }
    if (text.startsWith("-") && oldRemaining > 0) {
      oldRemaining--;
      return {text, kind: "removed", oldLine: old++, newLine: null};
    }
    if (text.startsWith("+") && newRemaining > 0) {
      newRemaining--;
      return {text, kind: "added", oldLine: null, newLine: next++};
    }
    if (text.startsWith(" ") && oldRemaining > 0 && newRemaining > 0) {
      oldRemaining--; newRemaining--;
      return {text, kind: "context", oldLine: old++, newLine: next++};
    }
    if (!text.startsWith("\\")) oldRemaining = newRemaining = 0;
    const kind = text.startsWith("+") && !text.startsWith("+++") ? "added"
      : text.startsWith("-") && !text.startsWith("---") ? "removed" : "meta";
    return {text, kind, oldLine: null, newLine: null};
  });
}
