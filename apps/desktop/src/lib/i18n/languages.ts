// The languages of the interface, each named in itself so a person finds theirs whatever the screen says.
export const LANGUAGE_NAMES = { en: "English", "pt-BR": "Português (Brasil)", es: "Español", "zh-CN": "简体中文" } as const;

export type Language = keyof typeof LANGUAGE_NAMES;
