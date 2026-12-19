import {lazy, Suspense, useCallback, useMemo, useState} from "react";
import {parseStudioMessage, type MessageBlock} from "./studio-message-format";

type Translate = (message: string) => string;
const StudioMarkdown = lazy(() => import("./StudioMarkdown"));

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
  const [linkError, setLinkError] = useState(false);
  const blocks = useMemo(() => parseStudioMessage(text), [text]);
  const handleOpenLink = useCallback(async (url: string) => {
    setLinkError(false);
    try {
      const {openUrl} = await import("@tauri-apps/plugin-opener");
      await openUrl(url);
    } catch {
      setLinkError(true);
    }
  }, []);

  return <div className="studio-message-body" dir="auto">
    {blocks.map((block, index) => {
      if (block.kind === "code") return <CodeBlock key={index} block={block} t={t}/>;
      const markdown = block.kind === "heading" ? `${"#".repeat(block.level)} ${block.text}` : block.text;
      return <Suspense key={index} fallback={<div className="studio-markdown-fallback">{markdown}</div>}>
        <StudioMarkdown text={markdown} onOpenLink={handleOpenLink} t={t}/>
      </Suspense>;
    })}
    {linkError && <p className="hint" role="status" dir="auto">{t("پیوند در مرورگر سیستم باز نشد.")}</p>}
  </div>;
}
