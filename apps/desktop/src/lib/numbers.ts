// Numbers a person types, read the way the active language writes them. A value from `<input type="number">` is not one of these: the
// browser already gives it with a dot.
import { locale } from "./i18n/index.ts";

const intl = (language: string) => (language === "en-XA" ? "en" : language);

function separators(language: string): { decimal: string; group: string } {
  const parts = new Intl.NumberFormat(intl(language)).formatToParts(12345.5);
  return { decimal: parts.find((p) => p.type === "decimal")?.value ?? ".", group: parts.find((p) => p.type === "group")?.value ?? "," };
}

const escape = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * What was typed: `null` for nothing, `NaN` for what is not a number. Groups of three digits written with the language's own group
 * separator are thousands (`1.500` in Portuguese is fifteen hundred); one separator anywhere else is the decimal point, whichever of
 * `.` and `,` it is, so nobody's amount is silently a hundred times larger.
 */
export function parseNumber(text: string, language: string = locale()): number | null {
  const clean = text.replace(/[\s  ]/g, "");
  if (clean === "") return null;
  const { decimal, group } = separators(language);
  const sign = clean.startsWith("-") ? -1 : 1;
  const digits = clean.replace(/^[+-]/, "");
  if (/^\d+$/.test(digits)) return sign * Number(digits);
  const grouped = new RegExp(`^[1-9]\\d{0,2}(${escape(group)}\\d{3})+(${escape(decimal)}\\d*)?$`);
  if (grouped.test(digits)) return sign * Number(digits.split(group).join("").replace(decimal, "."));
  if (/^(\d+[.,]\d*|[.,]\d+)$/.test(digits)) return sign * Number(digits.replace(",", "."));
  return Number.NaN;
}

/** A number as it is put back in a field, with the language's decimal separator and no grouping. */
export function numberField(value: number, language: string = locale()): string {
  return new Intl.NumberFormat(intl(language), { useGrouping: false, maximumFractionDigits: 6 }).format(value);
}
