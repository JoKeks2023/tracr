import { lang } from "../i18n";

/** Title, advice and how to read the detail, per rule. The backend sends ids and facts only. */
const RULES: Record<string, { en: [string, string, string?]; de: [string, string, string?] }> = {
  "SKL-01": {
    en: ["Skill without a description", "Claude picks skills by their description. Without one the skill is never chosen."],
    de: ["Skill ohne Beschreibung", "Claude wählt Skills anhand ihrer Beschreibung aus. Ohne Beschreibung wird der Skill nie gewählt."],
  },
  "SKL-02": {
    en: ["Skill name differs from its folder", "Claude Code shows both names. Matching them avoids confusion.", "folder {d}"],
    de: ["Skill-Name weicht vom Ordner ab", "Claude Code zeigt beide Namen. Gleiche Namen vermeiden Verwechslungen.", "Ordner {d}"],
  },
  "SKL-03": {
    en: ["Very long skill description", "Descriptions over 1,024 characters may be cut off.", "{d} characters"],
    de: ["Sehr lange Skill-Beschreibung", "Beschreibungen über 1.024 Zeichen werden womöglich abgeschnitten.", "{d} Zeichen"],
  },
  "SKL-04": {
    en: ["Skill name used more than once", "With the same name in several places it is unclear which one runs.", "{d} times"],
    de: ["Skill-Name mehrfach vergeben", "Bei gleichem Namen an mehreren Stellen ist unklar, welcher Skill läuft.", "{d}-mal"],
  },
  "CMD-01": {
    en: ["Large command file", "A command is loaded completely each time it runs. Over 20 KB costs context on every call.", "{d}"],
    de: ["Große Befehlsdatei", "Ein Befehl wird bei jedem Aufruf vollständig geladen. Über 20 KB kostet das bei jedem Aufruf Kontext.", "{d}"],
  },
  "AGT-01": {
    en: ["Agent without a name or description", "Claude needs both to choose and start the agent."],
    de: ["Agent ohne Name oder Beschreibung", "Claude braucht beides, um den Agenten zu wählen und zu starten."],
  },
  "HOOK-01": {
    en: ["Hook program not found", "The hook points to a file that does not exist, so it fails every time it fires."],
    de: ["Hook-Programm nicht gefunden", "Der Hook zeigt auf eine Datei, die es nicht gibt, und schlägt deshalb jedes Mal fehl."],
  },
  "HOOK-02": {
    en: ["Same hook registered twice", "It runs twice for every event.", "{d} times"],
    de: ["Derselbe Hook doppelt eingetragen", "Er läuft bei jedem Ereignis zweimal.", "{d}-mal"],
  },
  "PLG-01": {
    en: ["Plugin switched on but not installed", "Your settings name a plugin that is not installed. Install it again or remove it from enabledPlugins."],
    de: ["Plugin eingeschaltet, aber nicht installiert", "Deine Einstellungen nennen ein Plugin, das nicht installiert ist. Installiere es neu oder entferne es aus enabledPlugins."],
  },
  "PLG-02": {
    en: ["Plugin folder missing", "The plugin is listed as installed, but its folder is gone."],
    de: ["Plugin-Ordner fehlt", "Das Plugin ist als installiert eingetragen, sein Ordner fehlt aber."],
  },
  "PLG-03": {
    en: ["Plugin installed but switched off", "It is not loaded. Uninstall it if you no longer need it."],
    de: ["Plugin installiert, aber ausgeschaltet", "Es wird nicht geladen. Deinstalliere es, wenn du es nicht mehr brauchst."],
  },
  "MCP-01": {
    en: ["MCP server name used more than once", "Two plugins bring a server with the same name; only one of them can be reached under it.", "{d} times"],
    de: ["MCP-Server-Name mehrfach vergeben", "Zwei Plugins bringen einen Server mit gleichem Namen mit; nur einer ist darunter erreichbar.", "{d}-mal"],
  },
  "CFG-01": {
    en: ["Settings file is not valid JSON", "Claude Code ignores a settings file it cannot read."],
    de: ["Einstellungsdatei ist kein gültiges JSON", "Claude Code ignoriert eine Einstellungsdatei, die es nicht lesen kann."],
  },
  "CFG-02": {
    en: ["Rule both allowed and restricted", "The stricter list wins, so the allow entry has no effect.", "also in {d}"],
    de: ["Regel erlaubt und zugleich eingeschränkt", "Die strengere Liste gewinnt, der Eintrag unter allow wirkt also nicht.", "auch in {d}"],
  },
  "CFG-03": {
    en: ["Many settings backups", "Old backup copies next to settings.json can be deleted.", "{d} copies"],
    de: ["Viele Einstellungs-Sicherungen", "Alte Sicherungskopien neben settings.json kannst du löschen.", "{d} Kopien"],
  },
  "MEM-01": {
    en: ["Large memory file", "It is loaded into every session. Over 40,000 characters costs context in each one.", "{d} characters"],
    de: ["Große Memory-Datei", "Sie wird in jede Sitzung geladen. Über 40.000 Zeichen kostet das in jeder Sitzung Kontext.", "{d} Zeichen"],
  },
  "MEM-02": {
    en: ["Auto-memory index over 200 lines", "Only the first 200 lines are loaded; the rest is never seen.", "{d} lines"],
    de: ["Auto-Memory-Index über 200 Zeilen", "Nur die ersten 200 Zeilen werden geladen, der Rest wird nie gesehen.", "{d} Zeilen"],
  },
};

export function rule(id: string): [string, string, string?] {
  const r = RULES[id];
  return r ? r[lang] : [id, ""];
}

/** Setup findings per repository (TRACR-23): title and advice, keyed by rule without its version. */
const SETUP_RULES: Record<string, { en: [string, string]; de: [string, string] }> = {
  "setup.reference_missing": {
    en: ["Reference to a missing file", "An instruction file imports a path that does not exist, so agents never see it."],
    de: ["Verweis auf eine fehlende Datei", "Eine Anweisungsdatei importiert einen Pfad, den es nicht gibt. Agenten sehen ihn deshalb nie."],
  },
  "setup.instructions_unlinked": {
    en: ["CLAUDE.md and AGENTS.md are not linked", "Neither file references the other, so different agents may get different instructions."],
    de: ["CLAUDE.md und AGENTS.md sind nicht verknüpft", "Keine der Dateien verweist auf die andere. Verschiedene Agenten bekommen so womöglich verschiedene Anweisungen."],
  },
  "setup.single_instruction_file": {
    en: ["Only one instruction file", "Agents that read the other file get no project instructions."],
    de: ["Nur eine Anweisungsdatei", "Agenten, die die andere Datei lesen, bekommen keine Projekt-Anweisungen."],
  },
  "setup.no_instructions": {
    en: ["No instruction file", "There is no CLAUDE.md or AGENTS.md at the repository root."],
    de: ["Keine Anweisungsdatei", "Im Repository-Ordner gibt es weder CLAUDE.md noch AGENTS.md."],
  },
};

export function setupRule(rule: string, message: string): [string, string, string | null] {
  const r = SETUP_RULES[rule.split("@")[0]];
  // The one fact worth repeating is the missing path; the backend's sentence is English.
  const missing = /references (.+), which does not exist$/.exec(message)?.[1] ?? null;
  return r ? [...r[lang], missing] : [rule, message, null];
}
