import type { PdfPageProfile } from "./bindings";

/**
 * The one default PDF page profile, mirroring `PdfPageProfile::default()` in
 * the core. Keep this the only frontend literal so the initial state, the
 * session fallback, and the selector cannot drift apart.
 */
export const DEFAULT_PDF_PROFILE: PdfPageProfile = "draft_2_digital";
