// The faces offered when choosing an agent's emoji, each with the words that find it. Any other emoji can be typed.
import type { Key } from "./i18n/index.ts";

export const FACES: [face: string, words: Key][] = [
  ["🤖", "emoji.robot"],
  ["🔎", "emoji.search"],
  ["🧐", "emoji.inspect"],
  ["📊", "emoji.chart"],
  ["✍️", "emoji.writing"],
  ["🛠️", "emoji.tools"],
  ["📚", "emoji.books"],
  ["🧪", "emoji.test"],
  ["🧭", "emoji.compass"],
  ["💡", "emoji.idea"],
  ["🔒", "emoji.lock"],
  ["🚀", "emoji.rocket"],
  ["🦉", "emoji.owl"],
  ["🐙", "emoji.octopus"],
  ["🌱", "emoji.plant"],
  ["⚖️", "emoji.scales"],
  ["💬", "emoji.chat"],
  ["🗂️", "emoji.files"],
  ["📣", "emoji.megaphone"],
  ["💰", "emoji.money"],
  ["🧾", "emoji.receipt"],
  ["🩺", "emoji.health"],
  ["🎨", "emoji.art"],
  ["⚙️", "emoji.gear"],
  ["🐞", "emoji.bug"],
  ["🧑‍💻", "emoji.developer"],
  ["🗓️", "emoji.calendar"],
  ["📝", "emoji.notes"],
  ["🌍", "emoji.world"],
  ["🗄️", "emoji.database"],
  ["📈", "emoji.growth"],
  ["🎯", "emoji.target"],
  ["🧩", "emoji.puzzle"],
  ["🛡️", "emoji.shield"],
  ["📦", "emoji.package"],
  ["🔧", "emoji.wrench"],
  ["🖥️", "emoji.computer"],
  ["📱", "emoji.phone"],
  ["✉️", "emoji.mail"],
  ["🤝", "emoji.handshake"],
  ["🧠", "emoji.brain"],
  ["👀", "emoji.eyes"],
  ["🔥", "emoji.fire"],
  ["⭐", "emoji.star"],
  ["🐝", "emoji.bee"],
  ["🦊", "emoji.fox"],
  ["🐢", "emoji.turtle"],
  ["🦜", "emoji.parrot"],
];

/** The face in what was typed or pasted: its first sign as a person sees it, if it fits in a definition (eight characters). */
export function typedFace(typed: string): string | null {
  const first = new Intl.Segmenter().segment(typed.trim())[Symbol.iterator]().next().value?.segment;
  return first && [...first].length <= 8 ? first : null;
}

/** The faces whose words start with what was typed; all of them when nothing was. `words` gives a face's words. */
export function searchFaces(query: string, words: (key: Key) => string): string[] {
  const typed = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return FACES.filter(([face, key]) => {
    const known = words(key).toLowerCase().split(/\s+/);
    return typed.every((part) => face === part || known.some((word) => word.startsWith(part)));
  }).map(([face]) => face);
}
