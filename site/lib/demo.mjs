// The approval demo on the landing page: a call is shown with its fingerprint, and the fingerprint is a real SHA-256 of the
// call, so editing the call changes it. The same text is hashed in assets/main.js (`fingerprintOf`); a test keeps the two together.

import { createHash } from "node:crypto";

export const DEMO_TOOL = "notes.put";
export const DEMO_KEY = "release-note";
export const DEMO_VALUE = "Release 0.26.0 is ready.";

/** The text that is hashed for a call: the tool, a newline, and its arguments as JSON. */
export const callText = (value) => `${DEMO_TOOL}\n${JSON.stringify({ key: DEMO_KEY, value })}`;

/** The first twelve hex digits of the SHA-256 of the call of the demo. */
export const demoFingerprint = (value = DEMO_VALUE) => createHash("sha256").update(callText(value)).digest("hex").slice(0, 12);
