import { useEffect, useRef } from "react";
import { t } from "../i18n";
import { MAIN, TOOLS, type Area } from "../nav";
import { icons } from "./icons";

const LABEL: Record<Area, Parameters<typeof t>[0]> = {
  today: "today",
  analytics: "railAnalytics",
  projects: "areaProjects",
  sessions: "railSessions",
  tools: "tabTools",
  worktime: "railWorktime",
  limits: "railLimits",
  plans: "setupPlans",
  hooks: "envHooks",
  commands: "envCommands",
  mcp: "railMcp",
  skills: "envSkills",
  agents: "envAgents",
  plugins: "envPlugins",
  memory: "envMemory",
  canon: "setupCanon",
  permissions: "railPermissions",
  check: "envCheck",
  settings: "railSettings",
};

/** The areas, as an icon rail: what the agents do on top, how they are set up below. */
export function Rail({ area, alert, onArea, onSettings }: { area: Area; alert: Area | null; onArea: (a: Area) => void; onSettings: () => void }) {
  // In a low window the rail scrolls; the chosen entry stays in sight.
  const nav = useRef<HTMLElement>(null);
  // In braces: newer browsers return a promise here, which React would call as a cleanup.
  useEffect(() => {
    nav.current?.querySelector('[aria-current="page"]')?.scrollIntoView({ block: "nearest" });
  }, [area]);
  const item = (a: Area, go: () => void, title?: string) => (
    <button key={a} className="nav" aria-current={area === a ? "page" : undefined} onClick={go} title={title}>
      {icons[a]}
      <span>{t(LABEL[a])}</span>
      {alert === a && <span className="badge" aria-label="!" />}
    </button>
  );
  return (
    <nav ref={nav} className="rail" aria-label={t("railAria")}>
      <div className="rail-drag" data-tauri-drag-region />
      <div className="rail-items">
        {MAIN.map((a) => item(a, () => onArea(a)))}
        <hr />
        {TOOLS.map((a) => item(a, () => onArea(a)))}
      </div>
      <hr />
      {item("settings", onSettings, t("settingsHint"))}
    </nav>
  );
}
