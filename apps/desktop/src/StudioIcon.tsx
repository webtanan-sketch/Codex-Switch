type IconName = "panel" | "plus" | "paperclip" | "send" | "stop" | "refresh" | "message" | "settings";

export function StudioIcon({name}: {name: IconName}) {
  const shape = {
    panel: <><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/></>,
    plus: <path d="M12 5v14M5 12h14"/>,
    paperclip: <path d="m9 12 6-6a3 3 0 0 1 4.2 4.2l-8 8a5 5 0 0 1-7.1-7.1l8-8"/>,
    send: <path d="M12 19V5m-6 6 6-6 6 6"/>,
    stop: <rect x="6" y="6" width="12" height="12" rx="2"/>,
    refresh: <><path d="M20 7v5h-5M4 17v-5h5"/><path d="M5.5 9a7 7 0 0 1 11.6-3L20 9M4 15l2.9 3A7 7 0 0 0 18.5 15"/></>,
    message: <path d="M20 11.5a7.5 7.5 0 0 1-7.5 7.5H5l1.5-4A7.5 7.5 0 1 1 20 11.5Z"/>,
    settings: <><path d="M4 6h16M4 12h16M4 18h16"/><circle cx="8" cy="6" r="2" fill="var(--studio-panel)"/><circle cx="16" cy="12" r="2" fill="var(--studio-panel)"/><circle cx="10" cy="18" r="2" fill="var(--studio-panel)"/></>,
  }[name];
  return <svg className="studio-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
    strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false">{shape}</svg>;
}
