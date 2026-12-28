import { lang } from "../i18n";

/** Title, advice and how to read the detail, per rule. The backend sends ids and facts only. */
const RULES: Record<string, { en: [string, string, string?]; de: [string, string, string?] }> = {
  "SEC-01": {
    en: ["Every session starts without asking", "The default mode is bypassPermissions, so Claude runs everything unasked. Remove defaultMode or choose acceptEdits or auto."],
    de: ["Jede Sitzung startet ohne Nachfragen", "Der Standardmodus ist bypassPermissions, Claude führt also alles ungefragt aus. Entferne defaultMode oder nimm acceptEdits oder auto."],
  },
  "SEC-02": {
    en: ["Every shell command is allowed", "This rule lets any command run unasked. Replace it with rules for the commands you need."],
    de: ["Jeder Shell-Befehl ist erlaubt", "Diese Regel lässt jeden Befehl ungefragt laufen. Ersetze sie durch Regeln für die Befehle, die du brauchst."],
  },
  "SEC-03": {
    en: ["Shell rule lets too much through", "The star also covers other commands or any code. Put it after the subcommand, for example Bash(git log *)."],
    de: ["Shell-Regel lässt zu viel durch", "Der Stern deckt auch andere Befehle oder beliebigen Code ab. Setze ihn hinter den Unterbefehl, zum Beispiel Bash(git log *)."],
  },
  "SEC-04": {
    en: ["No rule keeps Claude out of .env files", "Files with keys can be read like any other. Add Read(./.env) and Read(./.env.*) under deny."],
    de: ["Keine Regel schützt .env-Dateien", "Dateien mit Schlüsseln lassen sich lesen wie jede andere. Trage Read(./.env) und Read(./.env.*) unter deny ein."],
  },
  "SEC-05": {
    en: ["Sandbox is on but has a hole", "This setting takes away part of the protection. Remove it unless a tool really needs it."],
    de: ["Sandbox ist an, hat aber ein Loch", "Diese Einstellung nimmt einen Teil des Schutzes weg. Entferne sie, wenn kein Werkzeug sie wirklich braucht."],
  },
  "SEC-06": {
    en: ["MCP servers of every project are approved", "A repository you open can start its own servers without asking. Remove the setting and approve servers one by one."],
    de: ["MCP-Server aller Projekte sind freigegeben", "Ein geöffnetes Repository kann eigene Server ohne Nachfrage starten. Entferne die Einstellung und gib Server einzeln frei."],
  },
  "SEC-07": {
    en: ["Connection without encryption", "Data goes to this address over plain http. Use https.", "{d}"],
    de: ["Verbindung ohne Verschlüsselung", "Daten gehen über einfaches http an diese Adresse. Nimm https.", "{d}"],
  },
  "SEC-08": {
    en: ["Key written into the settings file", "The value stands in the file as plain text and reaches every program Claude starts. Set it in your shell or a password manager instead."],
    de: ["Schlüssel steht in der Einstellungsdatei", "Der Wert steht im Klartext in der Datei und erreicht jedes Programm, das Claude startet. Setze ihn in deiner Shell oder über einen Passwortmanager."],
  },
  "SEC-09": {
    en: ["Agent works without asking", "Its permissionMode is bypassPermissions. Choose a stricter mode or remove the line."],
    de: ["Agent arbeitet ohne Nachfragen", "Sein permissionMode ist bypassPermissions. Nimm einen strengeren Modus oder entferne die Zeile."],
  },
  "SEC-10": {
    en: ["A safeguard is gone", "tracr added this rule when you switched the safeguard on, and it is no longer in the file. Add it again under Permissions › Safeguards, or remove the safeguard there if that was you."],
    de: ["Eine Absicherung fehlt", "Diese Regel hat tracr eingetragen, als du die Absicherung angeschaltet hast. Sie steht nicht mehr in der Datei. Trage sie unter Rechte › Absicherungen wieder ein, oder entferne die Absicherung dort, wenn du das selbst warst."],
  },
  "SES-01": {
    en: ["Expensive session", "It cost more than your limit from the cost alerts ($25 if none is set). Start a new session for a new task. The amount is an estimate; requests without a known price are not in it.", "≈ ${d} estimated"],
    de: ["Teure Sitzung", "Sie liegt über deinem Limit aus den Kostenhinweisen (ohne eigenes Limit 25 $). Beginne für eine neue Aufgabe eine neue Sitzung. Der Betrag ist geschätzt, Anfragen ohne bekannten Preis fehlen darin.", "≈ {d} $ geschätzt"],
  },
  "SES-02": {
    en: ["Context was compacted often", "Each compaction loses details. Split large tasks, or use /clear between them.", "{d} times"],
    de: ["Kontext oft zusammengefasst", "Bei jedem Zusammenfassen gehen Einzelheiten verloren. Teile große Aufgaben auf oder nutze dazwischen /clear.", "{d}-mal"],
  },
  "SES-03": {
    en: ["Resumed after a long break", "The cache had run out, so the whole context was paid for again. Use /compact before a break, or start a new session after it.", "{d} tokens again"],
    de: ["Nach langer Pause fortgesetzt", "Der Cache war abgelaufen, der ganze Kontext wurde noch einmal bezahlt. Nutze /compact vor der Pause oder beginne danach neu.", "{d} Tokens erneut"],
  },
  "SES-04": {
    en: ["Very long context", "Every request sends all of it again, and answers get less exact. Use /compact earlier or /clear between tasks.", "up to {d} tokens"],
    de: ["Sehr langer Kontext", "Jede Anfrage schickt ihn ganz mit, und Antworten werden ungenauer. Nutze früher /compact oder /clear zwischen Aufgaben.", "bis {d} Tokens"],
  },
  "SKL-01": {
    en: ["Skill without a description", "Claude Code uses its first line of text instead, which seldom says when the skill helps. Add a description."],
    de: ["Skill ohne Beschreibung", "Claude Code nimmt stattdessen die erste Textzeile, und die sagt selten, wann der Skill hilft. Ergänze eine Beschreibung."],
  },
  "SKL-02": {
    en: ["Skill name differs from its folder", "Two names for one skill are easy to mix up. Give both the same name.", "folder {d}"],
    de: ["Skill-Name weicht vom Ordner ab", "Zwei Namen für einen Skill verwechselt man leicht. Gib beiden denselben Namen.", "Ordner {d}"],
  },
  "SKL-03": {
    en: ["Skill description is cut off", "Claude sees only the first part of description and when_to_use, normally 1,536 characters. Shorten them.", "{d} characters"],
    de: ["Skill-Beschreibung wird abgeschnitten", "Claude sieht von description und when_to_use nur den Anfang, normalerweise 1.536 Zeichen. Kürze sie.", "{d} Zeichen"],
  },
  "SKL-04": {
    en: ["Skill name used more than once", "Skills of plugins run as /plugin:name, so none is lost. But Claude may pick the wrong one. Remove the copy you do not need.", "{d} times"],
    de: ["Skill-Name mehrfach vergeben", "Skills aus Plugins laufen als /plugin:name, es geht also keiner verloren. Claude greift aber leicht zum falschen. Entferne die Kopie, die du nicht brauchst.", "{d}-mal"],
  },
  "SKL-05": {
    en: ["Header block is not read", "The block between the --- lines must start on the first line and be closed. Otherwise name and description are ignored."],
    de: ["Kopfblock wird nicht gelesen", "Der Block zwischen den Zeilen mit --- muss in der ersten Zeile beginnen und geschlossen sein. Sonst zählen Name und Beschreibung nicht."],
  },
  "SKL-06": {
    en: ["Unusual skill name", "Use lower-case letters, digits and single hyphens, at most 64 characters. Claude Code refuses names with < > or invisible characters."],
    de: ["Ungewöhnlicher Skill-Name", "Nimm Kleinbuchstaben, Ziffern und einzelne Bindestriche, höchstens 64 Zeichen. Namen mit < > oder unsichtbaren Zeichen lehnt Claude Code ab."],
  },
  "SKL-07": {
    en: ["Description does not say when to use the skill", "Claude decides by this text. Add a sentence such as “Use when …”.", "{d} characters"],
    de: ["Beschreibung sagt nicht, wann der Skill passt", "Claude entscheidet nach diesem Text. Ergänze einen Satz wie „Nutze ihn, wenn …“.", "{d} Zeichen"],
  },
  "SKL-08": {
    en: ["Skill over 500 lines", "The whole file stays in the context once the skill runs. Move details to files next to it and link them.", "{d} lines"],
    de: ["Skill mit über 500 Zeilen", "Die ganze Datei bleibt im Kontext, sobald der Skill läuft. Lege Einzelheiten in Dateien daneben und verlinke sie.", "{d} Zeilen"],
  },
  "SKL-09": {
    en: ["Skill links to a missing file", "Claude cannot open it. Correct the link or add the file.", "{d}"],
    de: ["Skill verlinkt eine fehlende Datei", "Claude kann sie nicht öffnen. Berichtige den Link oder ergänze die Datei.", "{d}"],
  },
  "SKL-10": {
    en: ["Too many skills for the list", "Claude gets a list of all skills with limited room; beyond it, descriptions are left out. Switch off plugins and skills you do not use.", "{d} characters"],
    de: ["Zu viele Skills für die Liste", "Claude bekommt eine Liste aller Skills mit begrenztem Platz, darüber hinaus fallen Beschreibungen weg. Schalte Plugins und Skills ab, die du nicht nutzt.", "{d} Zeichen"],
  },
  "CMD-01": {
    en: ["Large command file", "It is loaded completely each time it runs. Shorten it to under 20 KB.", "{d}"],
    de: ["Große Befehlsdatei", "Sie wird bei jedem Aufruf ganz geladen. Kürze sie auf unter 20 KB.", "{d}"],
  },
  "AGT-01": {
    en: ["Agent without a name or description", "Claude Code does not load the agent. Add both to the block at the start of the file."],
    de: ["Agent ohne Name oder Beschreibung", "Claude Code lädt den Agenten nicht. Ergänze beides im Block am Anfang der Datei."],
  },
  "HOOK-01": {
    en: ["Hook program not found", "The hook points to a file that does not exist, so it fails every time. Correct the path or remove the hook."],
    de: ["Hook-Programm nicht gefunden", "Der Hook zeigt auf eine Datei, die es nicht gibt, und schlägt jedes Mal fehl. Berichtige den Pfad oder entferne den Hook."],
  },
  "HOOK-02": {
    en: ["Same hook registered more than once", "One entry is enough. A copy from a plugin runs in addition. Remove the others.", "{d} times"],
    de: ["Derselbe Hook mehrfach eingetragen", "Ein Eintrag genügt. Eine Kopie aus einem Plugin läuft zusätzlich. Entferne die übrigen.", "{d}-mal"],
  },
  "HOOK-03": {
    en: ["Hook for an unknown event", "Claude Code does not know this event and skips the hook. Check the spelling, including capitals."],
    de: ["Hook für ein unbekanntes Ereignis", "Claude Code kennt dieses Ereignis nicht und übergeht den Hook. Prüfe die Schreibweise, auch Groß- und Kleinbuchstaben."],
  },
  "HOOK-04": {
    en: ["Matcher has no effect", "This event has no matcher, so the hook always runs. Remove the matcher and check inside the hook."],
    de: ["Matcher wirkt nicht", "Dieses Ereignis kennt keinen Matcher, der Hook läuft also immer. Entferne den Matcher und prüfe im Hook selbst."],
  },
  "HOOK-05": {
    en: ["Matcher never matches", "The hook never runs. A matcher is a text such as Edit|Write with exact capitals; for a server use mcp__name__.*"],
    de: ["Matcher trifft nie zu", "Der Hook läuft nie. Ein Matcher ist ein Text wie Edit|Write mit genauer Großschreibung, für einen Server mcp__name__.*"],
  },
  "HOOK-06": {
    en: ["Very long hook timeout", "The number is in seconds, not milliseconds. Set it to what the hook needs.", "{d} seconds"],
    de: ["Sehr langer Hook-Timeout", "Die Zahl steht für Sekunden, nicht für Millisekunden. Setze sie auf das, was der Hook braucht.", "{d} Sekunden"],
  },
  "HOOK-07": {
    en: ["All hooks are switched off", "disableAllHooks is set, so none of your hooks runs. Remove the line if that was meant for a while only.", "{d} hooks"],
    de: ["Alle Hooks sind ausgeschaltet", "disableAllHooks ist gesetzt, deshalb läuft keiner deiner Hooks. Entferne die Zeile, wenn das nur vorübergehend sein sollte.", "{d} Hooks"],
  },
  "HOOK-08": {
    en: ["Hook program may not run", "The file is not marked as executable. Run chmod +x on it."],
    de: ["Hook-Programm darf nicht laufen", "Die Datei ist nicht als ausführbar markiert. Führe chmod +x dafür aus."],
  },
  "CFG-01": {
    en: ["Settings file is not valid JSON", "Claude Code cannot read it. Look for a missing comma or bracket."],
    de: ["Einstellungsdatei ist kein gültiges JSON", "Claude Code kann sie nicht lesen. Suche nach einem fehlenden Komma oder einer fehlenden Klammer."],
  },
  "CFG-02": {
    en: ["Rule both allowed and restricted", "The stricter list wins, so the allow entry has no effect. Remove one of the two.", "also in {d}"],
    de: ["Regel erlaubt und zugleich eingeschränkt", "Die strengere Liste gewinnt, der Eintrag unter allow wirkt also nicht. Entferne einen der beiden.", "auch in {d}"],
  },
  "CFG-03": {
    en: ["Many settings backups", "You can delete old copies next to settings.json.", "{d} copies"],
    de: ["Viele Einstellungs-Sicherungen", "Alte Kopien neben settings.json kannst du löschen.", "{d} Kopien"],
  },
  "CFG-04": {
    en: ["Permission rule is skipped", "Write it as Tool or Tool(content). Under allow, a star in the tool name works only after mcp__server__.", "in {d}"],
    de: ["Berechtigungsregel wird übergangen", "Schreibe sie als Tool oder Tool(Inhalt). Unter allow geht ein Stern im Werkzeugnamen nur nach mcp__server__.", "in {d}"],
  },
  "CFG-05": {
    en: ["Path rule for the wrong tool", "Paths are checked only for Read and Edit; those cover the other file tools too.", "use {d}(…)"],
    de: ["Pfadregel für das falsche Werkzeug", "Pfade prüft Claude Code nur bei Read und Edit. Diese gelten für die anderen Datei-Werkzeuge mit.", "nimm {d}(…)"],
  },
  "CFG-06": {
    en: ["Unknown tool in a permission rule", "This looks like a typing mistake, so the rule does nothing. Correct the name.", "{d}?"],
    de: ["Unbekanntes Werkzeug in einer Regel", "Das sieht nach einem Tippfehler aus, die Regel bewirkt dann nichts. Berichtige den Namen.", "{d}?"],
  },
  "CFG-07": {
    en: ["Path rule points to the wrong folder", "With one slash at the start, the path counts from the settings folder. A full path needs two.", "{d}"],
    de: ["Pfadregel zeigt auf den falschen Ordner", "Mit einem Schrägstrich am Anfang zählt der Pfad ab dem Einstellungsordner. Ein voller Pfad braucht zwei.", "{d}"],
  },
  "CFG-08": {
    en: ["Outdated setting", "Claude Code no longer uses it or is phasing it out. Remove it or use its successor from the documentation."],
    de: ["Veraltete Einstellung", "Claude Code nutzt sie nicht mehr oder schafft sie gerade ab. Entferne sie oder nimm den Nachfolger aus der Dokumentation."],
  },
  "CFG-09": {
    en: ["MCP servers in the settings file", "Claude Code does not read them there. Add them with claude mcp add or in .mcp.json."],
    de: ["MCP-Server in der Einstellungsdatei", "Dort liest Claude Code sie nicht. Trage sie mit claude mcp add oder in .mcp.json ein."],
  },
  "CFG-10": {
    en: ["Setting has an invalid value", "Claude Code does not accept it. Look up the allowed values in the documentation."],
    de: ["Einstellung hat einen ungültigen Wert", "Claude Code nimmt ihn nicht an. Die erlaubten Werte stehen in der Dokumentation."],
  },
  "CFG-11": {
    en: ["Your setup fills much of the context", "Instructions and the lists of skills and agents load in every session. Shorten what you seldom need. The number is a rough estimate.", "≈ {d} tokens"],
    de: ["Deine Einrichtung belegt viel Kontext", "Anweisungen und die Listen der Skills und Agenten laden in jeder Sitzung. Kürze, was du selten brauchst. Die Zahl ist grob geschätzt.", "≈ {d} Tokens"],
  },
  "PLG-01": {
    en: ["Plugin switched on but not installed", "Install it again or remove it from enabledPlugins."],
    de: ["Plugin eingeschaltet, aber nicht installiert", "Installiere es neu oder entferne es aus enabledPlugins."],
  },
  "PLG-02": {
    en: ["Plugin folder missing", "The plugin is listed as installed, but its folder is gone. Install it again."],
    de: ["Plugin-Ordner fehlt", "Das Plugin ist als installiert eingetragen, sein Ordner fehlt aber. Installiere es neu."],
  },
  "PLG-03": {
    en: ["Plugin installed but switched off", "It is not loaded. Uninstall it if you no longer need it."],
    de: ["Plugin installiert, aber ausgeschaltet", "Es wird nicht geladen. Deinstalliere es, wenn du es nicht mehr brauchst."],
  },
  "PLG-04": {
    en: ["Plugin needs another plugin", "The other one is missing or switched off, so this one does not load. Install it or switch it on.", "{d}"],
    de: ["Plugin braucht ein anderes Plugin", "Das andere fehlt oder ist ausgeschaltet, deshalb lädt dieses nicht. Installiere es oder schalte es ein.", "{d}"],
  },
  "PLG-05": {
    en: ["Plugins need each other", "If you switch one of them off, the others stop as well. Keep all of them or none."],
    de: ["Plugins brauchen sich gegenseitig", "Schaltest du eines davon aus, fallen die anderen mit aus. Behalte alle oder keines."],
  },
  "PLG-06": {
    en: ["Plugin brings nothing", "No skills, commands, agents, hooks or servers were found in it. Update it or uninstall it."],
    de: ["Plugin bringt nichts mit", "Darin wurden keine Skills, Befehle, Agenten, Hooks oder Server gefunden. Aktualisiere oder deinstalliere es."],
  },
  "PLG-07": {
    en: ["Plugin description file is broken", "plugin.json is not valid JSON or has no name, so the plugin does not load. Install it again."],
    de: ["Beschreibungsdatei des Plugins ist kaputt", "plugin.json ist kein gültiges JSON oder hat keinen Namen, das Plugin lädt deshalb nicht. Installiere es neu."],
  },
  "MCP-01": {
    en: ["Same MCP server from several plugins", "Claude Code connects to it only once. You can switch off the plugin you need only for this.", "{d} times"],
    de: ["Derselbe MCP-Server aus mehreren Plugins", "Claude Code verbindet sich nur einmal damit. Ein Plugin, das du nur dafür hast, kannst du ausschalten.", "{d}-mal"],
  },
  "MEM-01": {
    en: ["Very large instruction file", "It loads in every session. Shorten it to under 40,000 characters or move parts to rules with paths.", "{d} characters"],
    de: ["Sehr große Anweisungsdatei", "Sie lädt in jeder Sitzung. Kürze sie auf unter 40.000 Zeichen oder verschiebe Teile in Regeln mit paths.", "{d} Zeichen"],
  },
  "MEM-02": {
    en: ["Auto-memory index is cut off", "Only the first 200 lines or 25 KB load. Move details to topic files.", "{d} lines"],
    de: ["Auto-Memory-Index wird abgeschnitten", "Nur die ersten 200 Zeilen oder 25 KB werden geladen. Verschiebe Einzelheiten in Themendateien.", "{d} Zeilen"],
  },
  "INS-01": {
    en: ["CLAUDE.md over 200 lines", "Claude follows long instructions less closely. Keep what always matters and move the rest to rules or skills.", "{d} lines"],
    de: ["CLAUDE.md mit über 200 Zeilen", "Langen Anweisungen folgt Claude weniger genau. Behalte, was immer gilt, und verschiebe den Rest in Regeln oder Skills.", "{d} Zeilen"],
  },
  "INS-02": {
    en: ["Import of a missing file", "The file after the @ does not exist, so Claude never sees it. Correct the path or remove the import.", "@{d}"],
    de: ["Import einer fehlenden Datei", "Die Datei hinter dem @ gibt es nicht, Claude sieht sie also nie. Berichtige den Pfad oder entferne den Import.", "@{d}"],
  },
  "INS-03": {
    en: ["Path pattern of a rule is invalid", "It has an open [ and matches nothing, so the rule never loads. Write \\[ for a plain bracket."],
    de: ["Pfadmuster einer Regel ist ungültig", "Es hat eine offene [ und trifft nichts, die Regel lädt also nie. Schreibe \\[ für eine normale Klammer."],
  },
  "INS-04": {
    en: ["Rule is not tied to its files", "Claude Code reads only paths in a closed block at the start. Without it, the rule loads in every session.", "has {d}"],
    de: ["Regel ist nicht an ihre Dateien gebunden", "Claude Code liest nur paths in einem geschlossenen Block am Anfang. Ohne ihn lädt die Regel in jeder Sitzung.", "hat {d}"],
  },
  "CAN-01": {
    en: ["Canon without reading rules", "Without .claude/rules/canon.md no agent knows that the canon exists. Add the file."],
    de: ["Canon ohne Leseregeln", "Ohne .claude/rules/canon.md weiß kein Agent, dass es den Canon gibt. Lege die Datei an."],
  },
  "CAN-02": {
    en: ["Canon is ignored by git", "It stays on this Mac and nobody else gets it. Take it out of .gitignore."],
    de: ["Canon wird von Git ignoriert", "Er bleibt auf diesem Mac, und niemand sonst bekommt ihn. Nimm ihn aus der .gitignore."],
  },
  "CAN-03": {
    en: ["Canon record is incomplete", "Below the title belongs a line with kind, date and status. Complete it.", "no. {d}"],
    de: ["Canon-Eintrag ist unvollständig", "Unter den Titel gehört eine Zeile mit kind, date und status. Ergänze sie.", "Nr. {d}"],
  },
  "CAN-04": {
    en: ["Canon record points to nothing", "It says it was replaced, but no record has that title. Correct the title.", "no. {d}"],
    de: ["Canon-Eintrag verweist ins Leere", "Er gilt als ersetzt, aber kein Eintrag trägt den genannten Titel. Berichtige den Titel.", "Nr. {d}"],
  },
};

export function rule(id: string): [string, string, string?] {
  const r = RULES[id] ?? SETUP_RULES[id];
  return r ? r[lang] : [id, ""];
}

/** Setup findings per repository (TRACR-23): title and advice, keyed by rule without its version. */
const SETUP_RULES: Record<string, { en: [string, string, string?]; de: [string, string, string?] }> = {
  "setup.reference_missing": {
    en: ["Reference to a missing file", "An instruction file imports a path that does not exist, so agents never see it. Correct the path or remove it.", "@{d}"],
    de: ["Verweis auf eine fehlende Datei", "Eine Anweisungsdatei importiert einen Pfad, den es nicht gibt. Agenten sehen ihn deshalb nie. Berichtige oder entferne ihn.", "@{d}"],
  },
  "setup.instructions_unlinked": {
    en: ["CLAUDE.md and AGENTS.md are not linked", "Neither file references the other, so different agents may get different instructions. Put @AGENTS.md into CLAUDE.md."],
    de: ["CLAUDE.md und AGENTS.md sind nicht verknüpft", "Keine der Dateien verweist auf die andere. Verschiedene Agenten bekommen so womöglich verschiedene Anweisungen. Schreibe @AGENTS.md in CLAUDE.md."],
  },
  "setup.single_instruction_file": {
    en: ["Only CLAUDE.md, no AGENTS.md", "Agents that read AGENTS.md get no project instructions. Add one if you use such agents."],
    de: ["Nur CLAUDE.md, keine AGENTS.md", "Agenten, die AGENTS.md lesen, bekommen keine Projekt-Anweisungen. Lege eine an, wenn du solche nutzt."],
  },
  "setup.no_instructions": {
    en: ["No instruction file", "There is no CLAUDE.md or AGENTS.md at the repository root. Claude can write a first one with /init."],
    de: ["Keine Anweisungsdatei", "Im Repository-Ordner gibt es weder CLAUDE.md noch AGENTS.md. Mit /init schreibt Claude eine erste."],
  },
};

export function setupRule(rule: string, message: string): [string, string, string | null] {
  const r = SETUP_RULES[rule.split("@")[0]];
  // The one fact worth repeating is the missing path; the backend's sentence is English.
  const missing = /references (.+), which does not exist$/.exec(message)?.[1] ?? null;
  return r ? [r[lang][0], r[lang][1], missing] : [rule, message, null];
}
