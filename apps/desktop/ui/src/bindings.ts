import type { Binding, BindingConfig, BindingOp, BindingSubject } from "./types";

// What the session sheet works out about bindings (T-0040). The rules are the
// backend's (crates/tracr-app/src/bindings.rs): several bindings may apply to
// the same time, and where they name different targets the time counts for
// none of them. A new binding therefore never replaces an old one by itself.

/** From when ending or changing a binding takes effect: now, or as if it had never applied. */
export type When = "now" | "start";

export const sameSubject = (a: BindingSubject, b: BindingSubject) => a.kind === b.kind && a.id === b.id;

/** Not ended. An end is never in the future, so a binding with one is over. */
export const isOpen = (b: Binding) => b.valid_to === undefined || b.valid_to === null;

export const openFor = (config: BindingConfig, subject: BindingSubject) =>
  config.bindings.filter((b) => sameSubject(b.subject, subject) && isOpen(b));

/** Applies at some time at or after `from`. */
const reaches = (b: Binding, from: number) => isOpen(b) || (b.valid_to! > from && b.valid_to! > b.valid_from);

/**
 * Where a new binding of a session starts: at its first activity, or where its
 * last binding ended, so that it never disagrees with what was bound before.
 * null: now.
 */
export function sessionStart(config: BindingConfig, subject: BindingSubject, first: number | null): number | null {
  if (first === null) return null;
  const ends = config.bindings.filter((b) => sameSubject(b.subject, subject) && !isOpen(b)).map((b) => b.valid_to!);
  return Math.max(first, ...ends);
}

/** Targets that would disagree with `target` from `from` on, for any of `subjects`; `replaced` is about to end. */
export function disagreeing(config: BindingConfig, subjects: BindingSubject[], target: string, from: number, replaced?: Binding): string[] {
  const hits = config.bindings.filter(
    (b) => b.id !== replaced?.id && b.target !== target && reaches(b, from) && subjects.some((s) => sameSubject(s, b.subject)),
  );
  return [...new Set(hits.map((b) => b.target))];
}

/** The backend refuses a second binding of one subject to one target for the same time. */
export function alreadyBound(config: BindingConfig, subject: BindingSubject, target: string, from: number, replaced?: Binding): boolean {
  return config.bindings.some(
    (b) => b.id !== replaced?.id && b.target === target && sameSubject(b.subject, subject) && (isOpen(b) || b.valid_to! > from),
  );
}

export type ChangeResult =
  | { outcome: "changed" }
  /** The old binding applies as before. */
  | { outcome: "unchanged"; error: unknown }
  /** The old binding is ended and nothing took its place. */
  | { outcome: "ended"; error: unknown }
  /** An error came back and what is stored is not what was asked for or before, or cannot be read. */
  | { outcome: "unsure"; error: unknown };

/**
 * Puts `next` in the place of `old`. Two operations with one instant: the old
 * one ends exactly where the new one starts, so there is neither a gap nor a
 * time with both. Ending comes first, because the other order would leave the
 * two in conflict in between. If the new one is refused, the old one is bound
 * again from that instant.
 */
export async function changeBinding(
  api: { bindingOp: (op: BindingOp) => Promise<string>; bindings: () => Promise<BindingConfig> },
  old: Binding,
  next: string,
  when: When,
  now: number,
): Promise<ChangeResult> {
  const at = when === "start" ? old.valid_from : now;
  const bind = (target: string) => api.bindingOp({ op: "bind", subject: old.subject, target, valid_from: at });
  // An operation can be stored and still report an error (the update after it failed), so look before undoing.
  const stored = async () => openFor(await api.bindings(), old.subject);
  try {
    await api.bindingOp({ op: "end", id: old.id, at });
  } catch (error) {
    try {
      return (await stored()).some((b) => b.id === old.id) ? { outcome: "unchanged", error } : { outcome: "ended", error };
    } catch {
      return { outcome: "unsure", error };
    }
  }
  try {
    await bind(next);
    return { outcome: "changed" };
  } catch (error) {
    try {
      if ((await stored()).length > 0) return { outcome: "unsure", error };
    } catch {
      return { outcome: "unsure", error };
    }
    try {
      await bind(old.target);
      return { outcome: "unchanged", error };
    } catch {
      return { outcome: "ended", error };
    }
  }
}
