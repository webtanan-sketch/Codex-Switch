import {useMemo} from "react";
import ReactMarkdown, {type Components} from "react-markdown";
import rehypeSanitize from "rehype-sanitize";
import remarkGfm from "remark-gfm";
import {safeExternalUrl} from "./studio-link-policy";

const remarkPlugins = [remarkGfm];
const rehypePlugins = [rehypeSanitize];

export default function StudioMarkdown({text, onOpenLink, t}: {text:string; onOpenLink:(url:string)=>void; t:(key:string)=>string}) {
  const components = useMemo<Components>(() => ({
    p: ({children}) => <p className="studio-message-prose">{children}</p>,
    h1: ({children}) => <h1 className="studio-markdown-heading">{children}</h1>,
    h2: ({children}) => <h2 className="studio-markdown-heading">{children}</h2>,
    h3: ({children}) => <h3 className="studio-markdown-heading">{children}</h3>,
    h4: ({children}) => <h4 className="studio-markdown-heading">{children}</h4>,
    h5: ({children}) => <h5 className="studio-markdown-heading">{children}</h5>,
    h6: ({children}) => <h6 className="studio-markdown-heading">{children}</h6>,
    a: ({href, children}) => {
      const url = safeExternalUrl(href ?? "");
      if (!url) return <span>{children}</span>;
      return <a href={url} rel="noopener noreferrer" onClick={event => {
        event.preventDefault();
        onOpenLink(url);
      }}>{children}</a>;
    },
    img: ({alt}) => alt
      ? <span className="studio-markdown-image-label" role="img" aria-label={alt}>[{t("تصویر")}: {alt}]</span>
      : null,
    code: ({children}) => <code dir="ltr" className="studio-markdown-inline-code">{children}</code>,
    ul: ({children}) => <ul className="studio-markdown-list">{children}</ul>,
    ol: ({children}) => <ol className="studio-markdown-list">{children}</ol>,
    blockquote: ({children}) => <blockquote className="studio-markdown-quote">{children}</blockquote>,
    table: ({children}) => <div className="studio-markdown-table-wrap"><table>{children}</table></div>,
  }), [onOpenLink, t]);

  return <div className="studio-markdown" dir="auto">
    <ReactMarkdown
      remarkPlugins={remarkPlugins}
      rehypePlugins={rehypePlugins}
      skipHtml
      urlTransform={url => safeExternalUrl(url) ?? ""}
      components={components}
    >{text}</ReactMarkdown>
  </div>;
}
