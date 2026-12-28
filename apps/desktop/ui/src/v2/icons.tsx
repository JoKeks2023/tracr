import type { ReactNode } from "react";

const svg = (d: ReactNode) => (
  <svg viewBox="0 0 24 24" aria-hidden="true">
    {d}
  </svg>
);

export const icons = {
  plans: svg(<path d="M6 3h8l4 4v14H6zM14 3v4h4M9 12h6M9 16h4" />),
  hooks: svg(<path d="M12 3v9a4 4 0 1 1-8 0M12 3l-2.5 2.5M12 3l2.5 2.5M16 14h4M18 12v4" />),
  commands: svg(<path d="M3 5h18v14H3zM7 9.5l3 2.5-3 2.5M12.5 15H17" />),
  mcp: svg(<path d="M8 3v5M16 3v5M5 8h14v3a7 7 0 0 1-14 0zM12 18v3" />),
  skills: svg(<path d="M13 3L5 14h6l-1 7 9-12h-6z" />),
  agents: svg(
    <>
      <path d="M5 9h14v10H5zM12 9V5M2.5 13v3M21.5 13v3M9.5 16h5" />
      <circle cx="12" cy="4" r="1" />
      <path d="M9 12.6v.2M15 12.6v.2" />
    </>,
  ),
  plugins: svg(<path d="M4 4h7v7H4zM4 13h7v7H4zM13 13h7v7h-7zM16.5 4v7M13 7.5h7" />),
  memory: svg(<path d="M6 3h12v18l-6-4-6 4z" />),
  canon: svg(<path d="M4 9l8-5 8 5zM6 9v8M10 9v8M14 9v8M18 9v8M4 20h16" />),
  permissions: svg(<path d="M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3" />),
  check: svg(<path d="M12 3l8 3v6c0 4.5-3.4 7.7-8 9-4.6-1.3-8-4.5-8-9V6zM8.5 12l2.5 2.5 4.5-5" />),
  tools: svg(<path d="M14.5 6.5a4 4 0 0 1 5-3.9l-2.6 2.6 1.9 1.9 2.6-2.6a4 4 0 0 1-5.3 4.9L8 17.5a2.1 2.1 0 1 1-3-3l8.100-8.100" />),
  today: svg(<path d="M4 11l8-7 8 7v8a1 1 0 0 1-1 1h-4v-6H9v6H5a1 1 0 0 1-1-1z" />),
  analytics: svg(<path d="M4 20h16M7 16v-4M12 16V5M17 16V9" />),
  projects: svg(<path d="M3 7l9-4 9 4-9 4zM3 12l9 4 9-4M3 17l9 4 9-4" />),
  sessions: svg(
    <>
      <circle cx="10.5" cy="10.5" r="6.5" />
      <path d="M15.5 15.5L20 20" />
    </>,
  ),
  worktime: svg(
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 7v5l3 2" />
    </>,
  ),
  limits: svg(
    <>
      <path d="M4 18a8 8 0 1 1 16 0" />
      <path d="M12 18l4-6" />
    </>,
  ),
  settings: svg(
    <>
      <circle cx="12" cy="12" r="3" />
      <path d="M19 12a7 7 0 0 0-.1-1.2l2-1.5-2-3.4-2.3.9a7 7 0 0 0-2-1.2L14 3h-4l-.6 2.6a7 7 0 0 0-2 1.2l-2.3-.9-2 3.4 2 1.5A7 7 0 0 0 5 12c0 .4 0 .8.1 1.2l-2 1.5 2 3.4 2.3-.9a7 7 0 0 0 2 1.2L10 21h4l.6-2.6a7 7 0 0 0 2-1.2l2.3.9 2-3.4-2-1.5c.1-.4.1-.8.1-1.2z" />
    </>,
  ),
};
