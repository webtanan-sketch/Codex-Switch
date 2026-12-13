import {useMemo, useState} from "react";
import {parseStudioMessage, type MessageBlock} from "./studio-message-format";

type Translate = (message: string) => string;

function CodeBlock({block, t}: {
  block: Extract<MessageBlock, {kind:"code"}>; t: Translate;
}) {
  const [copiedText, setCopiedText] = useState<string>();
  const [copyError, setCopyError] = useState(false);
  async function copy() {
    const source = block.text;
    setCopyError(false);
    try {
      await navigator.clipboard.writeText(source);
      setCopiedText(source);
    } catch {
      setCopyError(true);
    }
  }

  return <div className="studio-code-block" dir="ltr">
    <div className="studio-code-toolbar">
      <bdi>{block.language || t("کد")}</bdi>
      <button type="button" disabled={!block.complete} onClick={() => void copy()}>
        {t(copiedText === block.text ? "کد کپی شد" : "کپی کد")}
      </button>
    </div>
    <pre tabIndex={0}><code>{block.text}</code></pre>
    {copyError && <p className="hint" role="status" dir="auto">{t("کپی انجام نشد؛ متن کد را انتخاب کنید.")}</p>}
  </div>;
}

export function StudioMessageBody({text, t}: {text:string; t:Translate}) {
  const blocks = useMemo(() => parseStudioMessage(text), [text]);
  return <div className="studio-message-body" dir="auto">
    {blocks.map((block, index) => {
      if (block.kind === "code") return <CodeBlock key={index} block={block} t={t}/>;
      if (block.kind === "heading") return <p key={index} className="studio-message-heading"
        role="heading" aria-level={Math.min(6, block.level + 2)}>{block.text}</p>;
      return <p key={index} className="studio-message-prose">{block.text}</p>;
    })}
  </div>;
}
