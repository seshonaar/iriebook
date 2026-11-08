//! The one prompt policy for companion title/blurb generation.
//!
//! All prompt prose lives here. Managers and presentation layers pass typed context only;
//! the rendered messages and the stored `CompanionPromptIdentity` are produced by the same
//! assembly call, so the digest cannot describe a different prompt from the one dispatched.

use crate::{
    resource_access::translation_provider::{Message, MessageRole, TranslationRequest},
    utilities::{
        companion_generation::{
            CompanionContextFailureCode, CompanionFailure, CompanionGenerationContext,
        },
        companion_proposal::{CompanionPromptIdentity, CompanionTarget},
        hash::{sha256_hex, sha256_hex_bytes},
    },
};
use serde::Serialize;

/// Version of the prompt policy. A change to the template or its rules must bump this.
pub const COMPANION_PROMPT_POLICY_VERSION: u32 = 1;

/// The complete policy prose. Parameters are substituted without `format!`, so braces in
/// source text cannot be interpreted as placeholders.
const COMPANION_PROMPT_TEMPLATE: &str = "\
You translate a single companion text for an ebook: the book {{target}}.\n\
Translate from {{source_language}} into {{target_language}}. Use {{review_language}} for any \
notes, but return only the translated companion text.\n\
Preserve these structural elements exactly: heading levels and order, link and image targets, \
footnote labels and positions, and caption presence and order. Translate visible prose but \
never translate URLs, image targets, or footnote labels.\n\
Preserve meaning, voice, tone, setting and cultural identity. Do not add commentary, labels, \
titles, code fences, or surrounding quotation marks.\n\
Return only the translated companion text, with no explanation.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionPrompt {
    pub identity: CompanionPromptIdentity,
    pub request: TranslationRequest,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CompanionPromptPolicy;

impl CompanionPromptPolicy {
    /// Validate context, render the exact messages, and derive the identity in one pass.
    pub fn assemble(
        context: &CompanionGenerationContext,
    ) -> Result<CompanionPrompt, CompanionFailure> {
        context
            .validate()
            .map_err(|code| CompanionFailure::InvalidContext { code })?;
        if context.policy_version != COMPANION_PROMPT_POLICY_VERSION {
            return Err(CompanionFailure::InvalidContext {
                code: CompanionContextFailureCode::UnsupportedPolicyVersion,
            });
        }

        let messages = render_messages(context);
        let template_digest = sha256_hex(COMPANION_PROMPT_TEMPLATE);
        let material = CompanionDigestMaterial {
            policy_version: context.policy_version,
            template_digest: &template_digest,
            rendered_messages: &messages,
        };
        let canonical = serde_json::to_vec(&material)
            .expect("companion prompt digest material is serializable");
        let prompt_digest = sha256_hex_bytes(&canonical);

        let identity = CompanionPromptIdentity {
            policy_version: context.policy_version,
            prompt_digest,
            target: context.target,
            source_language: context.source_language.clone(),
            target_language: context.target_language.clone(),
            review_language: context.review_language.clone(),
        };
        identity
            .validate()
            .map_err(|code| CompanionFailure::InvalidProposal { code })?;

        let request = TranslationRequest {
            model: context.model.model.clone(),
            messages,
            reserved_output_tokens: context.reserved_output_tokens,
            reasoning_effort: context.reasoning_effort,
        };
        Ok(CompanionPrompt { identity, request })
    }
}

/// Canonical digest material: fixed struct field order, no maps, and the exact rendered
/// message sequence. Model and budget are deliberately absent.
#[derive(Debug, Serialize)]
struct CompanionDigestMaterial<'a> {
    policy_version: u32,
    template_digest: &'a str,
    rendered_messages: &'a [Message],
}

fn render_messages(context: &CompanionGenerationContext) -> Vec<Message> {
    let target = match context.target {
        CompanionTarget::Title => "title",
        CompanionTarget::Blurb => "blurb",
    };
    let system = COMPANION_PROMPT_TEMPLATE
        .replace("{{target}}", target)
        .replace("{{source_language}}", &context.source_language)
        .replace("{{target_language}}", &context.target_language)
        .replace("{{review_language}}", &context.review_language);

    let baseline = context.target_baseline.text();
    let user = format!(
        "Source language: {}\nTarget language: {}\nReview language: {}\nTarget: {}\n\n\
         Source text:\n<<<SOURCE\n{}\nSOURCE>>>\n\n\
         Current target baseline (reference only; translate the source):\n<<<TARGET\n{}\nTARGET>>>\n\n\
         Return only the translated companion text.",
        context.source_language,
        context.target_language,
        context.review_language,
        target,
        context.source.text,
        baseline
    );

    vec![
        Message {
            role: MessageRole::System,
            content: system,
        },
        Message {
            role: MessageRole::User,
            content: user,
        },
    ]
}

#[cfg(test)]
#[path = "companion_prompt_tests.rs"]
mod tests;
