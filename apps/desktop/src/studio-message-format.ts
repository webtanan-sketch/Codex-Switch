export type MessageBlock =
  | {kind: "text"; text: string}
  | {kind: "heading"; text: string; level: number}
  | {kind: "code"; text: string; language: string; complete: boolean};

// Deliberately small presentation subset. Unrecognized syntax, links and HTML
// remain text. Never interpret a model message as HTML or a resource URL.
export function parseStudioMessage(source: string): MessageBlock[] {
  const lines = source.replace(/\r\n?/g, "\n").split("\n");
  const blocks: MessageBlock[] = [];
  let prose: string[] = [];
  function flush() {
    if (prose.length) blocks.push({kind: "text", text: prose.join("\n")});
    prose = [];
  }
  for (let index = 0; index < lines.length; index++) {
    const line = lines[index];
    const fence = /^ {0,3}(`{3,}|~{3,})([ \t]*[\w.+#-]{0,40}[ \t]*)$/.exec(line);
    if (fence) {
      flush();
      const marker = fence[1][0];
      const size = fence[1].length;
      const code: string[] = [];
      let complete = false;
      for (index++; index < lines.length; index++) {
        const close = /^ {0,3}(`{3,}|~{3,})[ \t]*$/.exec(lines[index]);
        if (close && close[1][0] === marker && close[1].length >= size) {
          complete = true;
          break;
        }
        code.push(lines[index]);
      }
      blocks.push({kind: "code", text: code.join("\n"), language: fence[2].trim(), complete});
      continue;
    }
    const heading = /^ {0,3}(#{1,6})[ \t]+(.+)$/.exec(line);
    if (heading) {
      flush();
      blocks.push({kind: "heading", level: heading[1].length, text: heading[2]});
    } else {
      prose.push(line);
    }
  }
  flush();
  return blocks;
}
