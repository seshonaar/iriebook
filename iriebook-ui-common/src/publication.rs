//! Edition publication orchestration: readiness view, one-action start, prepared confirmation,
//! resume and abandon. All readiness/confirmation policy stays in the accepted core managers.

use crate::{
    publication_failure::{attempt_failure, canonical_book_path, failure, parse_attempt_id},
    publication_outcome::{attempt_outcome, failed_outcome, run_view},
    publication_run::run_publication,
    publication_views::{
        PreparedAttemptView, PublicationAcknowledgementView, PublicationActionView,
        PublicationAttemptView, PublicationContextView, PublicationFailureCodeView,
        PublicationFailureView, PublicationView, attempt_view, edition_context_view,
        readiness_unavailable_view, readiness_view, unavailable_reason_view,
    },
};
use chrono::Utc;
use iriebook::{
    managers::{
        ebook_publication::EbookPublicationManager,
        publication_attempt::{
            PreparedAttempt, PublicationAttemptManager, PublicationAttemptSession,
        },
        publication_readiness::PublicationReadinessManager,
    },
    resource_access::publication_context,
    utilities::{
        publication_attempt::{
            AttemptReadiness, ReadinessConfirmation, ReadinessUnavailableReason,
            confirmation_required, confirmation_status,
        },
        publication_context::{PublicationContext, PublicationIdentity},
        publication_readiness::{PublicationReadiness, ReadinessError, ReadinessFingerprint},
        translation::EditionId,
        types::PublicationOptions,
    },
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

struct PreparedEntry {
    book_path: PathBuf,
    edition_id: EditionId,
    prepared: PreparedAttempt,
}

struct Projection {
    context: PublicationContext,
    edition_id: EditionId,
    readiness: Result<PublicationReadiness, ReadinessError>,
}

pub struct PublicationService {
    readiness: Arc<PublicationReadinessManager>,
    attempts: Option<Arc<PublicationAttemptManager>>,
    attempt_store_issue: Option<PublicationFailureView>,
    publication: Arc<EbookPublicationManager>,
    prepared: Mutex<Option<PreparedEntry>>,
}

impl PublicationService {
    pub fn new(
        readiness: Arc<PublicationReadinessManager>,
        attempts: Option<Arc<PublicationAttemptManager>>,
        attempt_store_issue: Option<PublicationFailureView>,
        publication: Arc<EbookPublicationManager>,
    ) -> Self {
        Self {
            readiness,
            attempts,
            attempt_store_issue,
            publication,
            prepared: Mutex::new(None),
        }
    }

    pub fn view(
        &self,
        book_path: &str,
        _library_path: &str,
        options: PublicationOptions,
    ) -> PublicationView {
        match self.project(book_path, options) {
            Ok(projection) => self.view_from_projection(&projection),
            Err(failure) => self.unavailable_view(failure),
        }
    }

    pub fn start(
        &self,
        book_path: &str,
        library_path: &str,
        options: PublicationOptions,
        acknowledgement: PublicationAcknowledgementView,
    ) -> PublicationActionView {
        if let Some((attempt_id, edition_id, _)) = self.cached_prepared_identity() {
            let view = self.view(book_path, library_path, options);
            return action_failure(
                view,
                failure(
                    PublicationFailureCodeView::PreparedAttemptPending {
                        attempt_id,
                        edition_id,
                    },
                    None,
                ),
            );
        }
        let projection = match self.project(book_path, options) {
            Ok(projection) => projection,
            Err(failure) => {
                return action_failure(self.unavailable_view(failure.clone()), failure);
            }
        };
        let view = self.view_from_projection(&projection);
        if !options.generates_ebook_files() {
            return action_failure(
                view,
                failure(PublicationFailureCodeView::NoFormatsSelected, None),
            );
        }
        let Some(attempts) = self.attempts.clone() else {
            return action_failure(
                view,
                self.attempt_store_issue.clone().unwrap_or_else(|| {
                    failure(PublicationFailureCodeView::AttemptStoreUnavailable, None)
                }),
            );
        };

        match &projection.readiness {
            Err(error) => {
                let reason = ReadinessUnavailableReason::from(error);
                if !acknowledgement.acknowledge_readiness_unavailable {
                    return action_failure(
                        view,
                        failure(
                            PublicationFailureCodeView::ReadinessUnavailableAcknowledgementRequired,
                            None,
                        ),
                    );
                }
                let session = match attempts.begin(
                    Path::new(book_path),
                    projection.edition_id,
                    options,
                    None,
                    None,
                    Some(reason),
                ) {
                    Ok(session) => session,
                    Err(error) => {
                        return action_failure(view, attempt_failure(error));
                    }
                };
                self.run_attempt(&attempts, session, book_path, library_path, options)
            }
            Ok(readiness) if confirmation_required(readiness) => {
                let Some(fingerprint) = acknowledgement.fingerprint.clone() else {
                    let prepared = match attempts.prepare(
                        Path::new(book_path),
                        projection.edition_id,
                        options,
                        Some(readiness),
                        None,
                    ) {
                        Ok(prepared) => prepared,
                        Err(error) => {
                            return action_failure(
                                self.view(book_path, library_path, options),
                                attempt_failure(error),
                            );
                        }
                    };
                    let cached = self.cache_prepared(PreparedEntry {
                        book_path: canonical_book_path(book_path)
                            .unwrap_or_else(|_| projection.context.book_path.clone()),
                        edition_id: projection.edition_id,
                        prepared,
                    });
                    if let Some(entry) = cached {
                        let pending = self.cached_prepared_identity();
                        let _ = attempts.abandon_prepared(entry.prepared);
                        let failure_view = match pending {
                            Some((attempt_id, edition_id, _)) => failure(
                                PublicationFailureCodeView::PreparedAttemptPending {
                                    attempt_id,
                                    edition_id,
                                },
                                None,
                            ),
                            None => failure(PublicationFailureCodeView::Internal, None),
                        };
                        return action_failure(
                            self.view(book_path, library_path, options),
                            failure_view,
                        );
                    }
                    let prepared = self.prepared_view_for_current();
                    let view = self.view(book_path, library_path, options);
                    return PublicationActionView {
                        view,
                        prepared,
                        run: None,
                        failure: None,
                    };
                };
                let prepared = match attempts.prepare(
                    Path::new(book_path),
                    projection.edition_id,
                    options,
                    Some(readiness),
                    None,
                ) {
                    Ok(prepared) => prepared,
                    Err(error) => {
                        return action_failure(
                            self.view(book_path, library_path, options),
                            attempt_failure(error),
                        );
                    }
                };
                let current = match self.project(book_path, options) {
                    Ok(current) => current,
                    Err(error) => {
                        let _ = attempts.abandon_prepared(prepared);
                        return action_failure(self.view(book_path, library_path, options), error);
                    }
                };
                let current_ready = current.readiness.as_ref().ok();
                let current_reason = current
                    .readiness
                    .as_ref()
                    .err()
                    .map(ReadinessUnavailableReason::from);
                let confirmation = ReadinessConfirmation {
                    attempt: prepared.id(),
                    fingerprint: ReadinessFingerprint::from_hex(fingerprint),
                    confirmed_at: Utc::now(),
                };
                let session = match attempts.confirm(
                    prepared,
                    Some(&confirmation),
                    current_ready,
                    current_reason,
                ) {
                    Ok(session) => session,
                    Err(error) => {
                        return action_failure(
                            self.view(book_path, library_path, options),
                            attempt_failure(error),
                        );
                    }
                };
                self.run_attempt(&attempts, session, book_path, library_path, options)
            }
            Ok(readiness) => {
                let session = match attempts.begin(
                    Path::new(book_path),
                    projection.edition_id,
                    options,
                    None,
                    Some(readiness),
                    None,
                ) {
                    Ok(session) => session,
                    Err(error) => {
                        return action_failure(view, attempt_failure(error));
                    }
                };
                self.run_attempt(&attempts, session, book_path, library_path, options)
            }
        }
    }

    pub fn confirm(
        &self,
        book_path: &str,
        library_path: &str,
        attempt_id: &str,
        acknowledgement: PublicationAcknowledgementView,
        options: PublicationOptions,
    ) -> PublicationActionView {
        let canonical_path = match canonical_book_path(book_path) {
            Ok(path) => path,
            Err(failure_view) => {
                return action_failure(self.view(book_path, library_path, options), failure_view);
            }
        };
        let Some((cached_id, cached_edition, cached_path)) = self.cached_prepared_identity() else {
            return action_failure(
                self.view(book_path, library_path, options),
                failure(
                    PublicationFailureCodeView::PreparedAttemptMissing {
                        attempt_id: attempt_id.to_owned(),
                    },
                    None,
                ),
            );
        };
        if cached_id != attempt_id || cached_path != canonical_path {
            return action_failure(
                self.view(book_path, library_path, options),
                failure(
                    PublicationFailureCodeView::PreparedAttemptPending {
                        attempt_id: cached_id,
                        edition_id: cached_edition,
                    },
                    None,
                ),
            );
        }
        let prepared_is_unavailable = {
            let guard = self
                .prepared
                .lock()
                .expect("publication prepared cache poisoned");
            guard
                .as_ref()
                .is_some_and(|entry| entry.prepared.attempt().readiness_unavailable.is_some())
        };
        if prepared_is_unavailable && !acknowledgement.acknowledge_readiness_unavailable {
            return action_failure(
                self.view(book_path, library_path, options),
                failure(
                    PublicationFailureCodeView::ReadinessUnavailableAcknowledgementRequired,
                    None,
                ),
            );
        }
        let projection = match self.project(book_path, options) {
            Ok(projection) => projection,
            Err(error) => {
                let prepared = self.prepared_view_for_current();
                return PublicationActionView {
                    view: self.unavailable_view(error.clone()),
                    prepared,
                    run: None,
                    failure: Some(error),
                };
            }
        };
        if cached_edition != projection.edition_id.to_string() {
            return action_failure(
                self.view(book_path, library_path, options),
                failure(
                    PublicationFailureCodeView::PreparedAttemptPending {
                        attempt_id: cached_id,
                        edition_id: cached_edition,
                    },
                    None,
                ),
            );
        }
        let Some(attempts) = self.attempts.clone() else {
            return action_failure(
                self.view(book_path, library_path, options),
                self.attempt_store_issue.clone().unwrap_or_else(|| {
                    failure(PublicationFailureCodeView::AttemptStoreUnavailable, None)
                }),
            );
        };
        let Some(entry) = self.take_prepared_matching(attempt_id) else {
            return action_failure(
                self.view(book_path, library_path, options),
                failure(
                    PublicationFailureCodeView::PreparedAttemptMissing {
                        attempt_id: attempt_id.to_owned(),
                    },
                    None,
                ),
            );
        };
        let confirmation = entry.prepared.attempt().readiness.as_ref().and_then(|_| {
            acknowledgement
                .fingerprint
                .as_ref()
                .map(|fingerprint| ReadinessConfirmation {
                    attempt: entry.prepared.id(),
                    fingerprint: ReadinessFingerprint::from_hex(fingerprint),
                    confirmed_at: Utc::now(),
                })
        });
        let current_ready = projection.readiness.as_ref().ok();
        let current_reason = projection
            .readiness
            .as_ref()
            .err()
            .map(ReadinessUnavailableReason::from);
        let session = match attempts.confirm(
            entry.prepared,
            confirmation.as_ref(),
            current_ready,
            current_reason,
        ) {
            Ok(session) => session,
            Err(error) => {
                return action_failure(
                    self.view(book_path, library_path, options),
                    attempt_failure(error),
                );
            }
        };
        self.run_attempt(&attempts, session, book_path, library_path, options)
    }

    pub fn resume(
        &self,
        book_path: &str,
        library_path: &str,
        attempt_id: &str,
        options: PublicationOptions,
    ) -> PublicationActionView {
        if let Some((cached_id, edition_id, _)) = self.cached_prepared_identity() {
            return action_failure(
                self.view(book_path, library_path, options),
                failure(
                    PublicationFailureCodeView::PreparedAttemptPending {
                        attempt_id: cached_id,
                        edition_id,
                    },
                    None,
                ),
            );
        }
        let projection = match self.project(book_path, options) {
            Ok(projection) => projection,
            Err(failure_view) => {
                return action_failure(self.unavailable_view(failure_view.clone()), failure_view);
            }
        };
        let Some(attempts) = self.attempts.clone() else {
            return action_failure(
                self.view(book_path, library_path, options),
                self.attempt_store_issue.clone().unwrap_or_else(|| {
                    failure(PublicationFailureCodeView::AttemptStoreUnavailable, None)
                }),
            );
        };
        let id = match parse_attempt_id(attempt_id) {
            Ok(id) => id,
            Err(failure_view) => {
                return action_failure(self.view(book_path, library_path, options), failure_view);
            }
        };
        let current_ready = projection.readiness.as_ref().ok();
        let current_reason = projection
            .readiness
            .as_ref()
            .err()
            .map(ReadinessUnavailableReason::from);
        let session = match attempts.resume(
            Path::new(book_path),
            projection.edition_id,
            id,
            current_ready,
            current_reason,
        ) {
            Ok(session) => session,
            Err(error) => {
                return action_failure(
                    self.view(book_path, library_path, options),
                    attempt_failure(error),
                );
            }
        };
        self.run_attempt(&attempts, session, book_path, library_path, options)
    }

    pub fn abandon(
        &self,
        book_path: &str,
        library_path: &str,
        attempt_id: &str,
        options: PublicationOptions,
    ) -> PublicationActionView {
        let canonical_path = match canonical_book_path(book_path) {
            Ok(path) => path,
            Err(failure_view) => {
                return action_failure(self.view(book_path, library_path, options), failure_view);
            }
        };
        if let Some((cached_id, edition_id, cached_path)) = self.cached_prepared_identity() {
            if cached_id != attempt_id || cached_path != canonical_path {
                return action_failure(
                    self.view(book_path, library_path, options),
                    failure(
                        PublicationFailureCodeView::PreparedAttemptPending {
                            attempt_id: cached_id,
                            edition_id,
                        },
                        None,
                    ),
                );
            }
            let Some(attempts) = self.attempts.clone() else {
                return action_failure(
                    self.view(book_path, library_path, options),
                    self.attempt_store_issue.clone().unwrap_or_else(|| {
                        failure(PublicationFailureCodeView::AttemptStoreUnavailable, None)
                    }),
                );
            };
            let Some(entry) = self.take_prepared_matching(attempt_id) else {
                return action_failure(
                    self.view(book_path, library_path, options),
                    failure(
                        PublicationFailureCodeView::PreparedAttemptMissing {
                            attempt_id: attempt_id.to_owned(),
                        },
                        None,
                    ),
                );
            };
            let failure_view = attempts
                .abandon_prepared(entry.prepared)
                .err()
                .map(attempt_failure);
            return PublicationActionView {
                view: self.view(book_path, library_path, options),
                prepared: None,
                run: None,
                failure: failure_view,
            };
        }
        let projection = match self.project(book_path, options) {
            Ok(projection) => projection,
            Err(failure_view) => {
                return action_failure(self.unavailable_view(failure_view.clone()), failure_view);
            }
        };
        let Some(attempts) = self.attempts.clone() else {
            return action_failure(
                self.view(book_path, library_path, options),
                self.attempt_store_issue.clone().unwrap_or_else(|| {
                    failure(PublicationFailureCodeView::AttemptStoreUnavailable, None)
                }),
            );
        };
        let id = match parse_attempt_id(attempt_id) {
            Ok(id) => id,
            Err(failure_view) => {
                return action_failure(self.view(book_path, library_path, options), failure_view);
            }
        };
        let failure_view = attempts
            .abandon(Path::new(book_path), projection.edition_id, id)
            .err()
            .map(attempt_failure);
        PublicationActionView {
            view: self.view(book_path, library_path, options),
            prepared: None,
            run: None,
            failure: failure_view,
        }
    }

    fn project(
        &self,
        book_path: &str,
        options: PublicationOptions,
    ) -> Result<Projection, PublicationFailureView> {
        let context =
            publication_context::for_book(Path::new(book_path), options).map_err(|error| {
                failure(
                    PublicationFailureCodeView::ContextUnavailable,
                    Some(error.to_string()),
                )
            })?;
        let PublicationIdentity::Edition { edition_id, .. } = &context.identity else {
            return Err(failure(
                PublicationFailureCodeView::EditionRequired,
                Some("Publication readiness is edition-scoped".into()),
            ));
        };
        let edition_id = *edition_id;
        let Some(edition_folder) = context.book_path.parent() else {
            return Err(failure(PublicationFailureCodeView::InvalidBookPath, None));
        };
        let readiness = self.readiness.project(edition_folder, &context, None);
        Ok(Projection {
            context,
            edition_id,
            readiness,
        })
    }

    fn view_from_projection(&self, projection: &Projection) -> PublicationView {
        let context = edition_context_view(&projection.context).expect("edition context");
        let readiness = Some(match &projection.readiness {
            Ok(readiness) => readiness_view(readiness),
            Err(error) => readiness_unavailable_view(error),
        });
        let ready = projection.readiness.as_ref().ok();
        let reason = projection
            .readiness
            .as_ref()
            .err()
            .map(ReadinessUnavailableReason::from);
        let (active_attempt, attempt_store_issue) = self.active_attempt(
            projection.edition_id,
            projection.context.book_path.as_path(),
            ready,
            reason.as_ref(),
        );
        let prepared_attempt = active_attempt
            .as_ref()
            .and_then(|attempt| self.prepared_view_for(&attempt.id));
        PublicationView {
            context,
            readiness,
            active_attempt,
            prepared_attempt,
            attempt_store_issue,
        }
    }

    fn unavailable_view(&self, failure_view: PublicationFailureView) -> PublicationView {
        PublicationView {
            context: PublicationContextView::Unavailable {
                code: failure_view.code,
                message: failure_view.message,
            },
            readiness: None,
            active_attempt: None,
            prepared_attempt: self.prepared_view_for_current(),
            attempt_store_issue: self.attempt_store_issue.clone(),
        }
    }

    fn active_attempt(
        &self,
        edition_id: EditionId,
        book_path: &Path,
        readiness: Option<&PublicationReadiness>,
        reason: Option<&ReadinessUnavailableReason>,
    ) -> (
        Option<PublicationAttemptView>,
        Option<PublicationFailureView>,
    ) {
        let Some(attempts) = &self.attempts else {
            return (None, self.attempt_store_issue.clone());
        };
        match attempts.load_active(book_path, edition_id) {
            Ok(Some(attempt)) => {
                let mut candidate = attempt;
                candidate.readiness = readiness.map(|readiness| AttemptReadiness {
                    fingerprint: readiness.fingerprint.clone(),
                    requires_confirmation: confirmation_required(readiness),
                });
                candidate.readiness_unavailable = reason.cloned();
                let status = confirmation_status(candidate.confirmation.as_ref(), &candidate);
                (Some(attempt_view(&candidate, status)), None)
            }
            Ok(None) => (None, None),
            Err(error) => (None, Some(attempt_failure(error))),
        }
    }

    fn prepared_view_for_current(&self) -> Option<PreparedAttemptView> {
        let guard = self
            .prepared
            .lock()
            .expect("publication prepared cache poisoned");
        guard.as_ref().map(prepared_view)
    }

    fn prepared_view_for(&self, attempt_id: &str) -> Option<PreparedAttemptView> {
        let guard = self
            .prepared
            .lock()
            .expect("publication prepared cache poisoned");
        guard
            .as_ref()
            .filter(|entry| entry.prepared.id().to_string() == attempt_id)
            .map(prepared_view)
    }

    fn cached_prepared_identity(&self) -> Option<(String, String, PathBuf)> {
        let guard = self
            .prepared
            .lock()
            .expect("publication prepared cache poisoned");
        guard.as_ref().map(|entry| {
            (
                entry.prepared.id().to_string(),
                entry.edition_id.to_string(),
                entry.book_path.clone(),
            )
        })
    }

    fn cache_prepared(&self, entry: PreparedEntry) -> Option<PreparedEntry> {
        let mut guard = self
            .prepared
            .lock()
            .expect("publication prepared cache poisoned");
        if guard.is_some() {
            return Some(entry);
        }
        *guard = Some(entry);
        None
    }

    fn take_prepared_matching(&self, attempt_id: &str) -> Option<PreparedEntry> {
        let mut guard = self
            .prepared
            .lock()
            .expect("publication prepared cache poisoned");
        if guard
            .as_ref()
            .is_some_and(|entry| entry.prepared.id().to_string() == attempt_id)
        {
            guard.take()
        } else {
            None
        }
    }

    fn run_attempt(
        &self,
        attempts: &Arc<PublicationAttemptManager>,
        session: PublicationAttemptSession,
        book_path: &str,
        library_path: &str,
        view_options: PublicationOptions,
    ) -> PublicationActionView {
        let attempt_id = session.id().to_string();
        let request = session.attempt().request;
        let readiness_unavailable = session
            .attempt()
            .readiness_unavailable
            .as_ref()
            .map(unavailable_reason_view);
        let context = publication_context::for_book(Path::new(book_path), request);
        let context = match context {
            Ok(context) => context,
            Err(error) => {
                let outcome = failed_outcome(session.id(), request);
                let finish_failure = attempts.finish(session, outcome.clone()).err();
                let run = run_view(
                    Some(attempt_id),
                    &outcome,
                    None,
                    readiness_unavailable,
                    false,
                );
                return PublicationActionView {
                    view: self.view(book_path, library_path, view_options),
                    prepared: None,
                    run: Some(run),
                    failure: Some(match finish_failure {
                        Some(error) => attempt_failure(error),
                        None => failure(
                            PublicationFailureCodeView::ContextUnavailable,
                            Some(error.to_string()),
                        ),
                    }),
                };
            }
        };
        match run_publication(&self.publication, context, library_path) {
            Ok(result) => {
                let outcome = attempt_outcome(&session, request, &result);
                match attempts.finish(session, outcome.clone()) {
                    Ok(settled) => {
                        let run = run_view(
                            Some(attempt_id),
                            &settled,
                            Some(&result),
                            readiness_unavailable,
                            settled.is_complete(),
                        );
                        PublicationActionView {
                            view: self.view(book_path, library_path, view_options),
                            prepared: None,
                            run: Some(run),
                            failure: None,
                        }
                    }
                    Err(error) => {
                        let run = run_view(
                            Some(attempt_id),
                            &outcome,
                            Some(&result),
                            readiness_unavailable,
                            false,
                        );
                        PublicationActionView {
                            view: self.view(book_path, library_path, view_options),
                            prepared: None,
                            run: Some(run),
                            failure: Some(attempt_failure(error)),
                        }
                    }
                }
            }
            Err(error) => {
                let outcome = failed_outcome(session.id(), request);
                let finish_failure = attempts.finish(session, outcome.clone()).err();
                let run = run_view(
                    Some(attempt_id),
                    &outcome,
                    None,
                    readiness_unavailable,
                    false,
                );
                PublicationActionView {
                    view: self.view(book_path, library_path, view_options),
                    prepared: None,
                    run: Some(run),
                    failure: Some(match finish_failure {
                        Some(error) => attempt_failure(error),
                        None => failure(
                            PublicationFailureCodeView::PublicationFailed,
                            Some(error.to_string()),
                        ),
                    }),
                }
            }
        }
    }
}

fn prepared_view(entry: &PreparedEntry) -> PreparedAttemptView {
    let attempt = entry.prepared.attempt();
    PreparedAttemptView {
        id: attempt.id.to_string(),
        edition_id: entry.edition_id.to_string(),
        request: attempt.request,
        readiness_fingerprint: attempt
            .readiness
            .as_ref()
            .map(|readiness| readiness.fingerprint.as_str().to_owned()),
        readiness_requires_confirmation: attempt
            .readiness
            .as_ref()
            .is_some_and(|readiness| readiness.requires_confirmation),
        readiness_unavailable: attempt
            .readiness_unavailable
            .as_ref()
            .map(unavailable_reason_view),
    }
}

fn action_failure(
    view: PublicationView,
    failure_view: PublicationFailureView,
) -> PublicationActionView {
    let prepared = view.prepared_attempt.clone();
    PublicationActionView {
        view,
        prepared,
        run: None,
        failure: Some(failure_view),
    }
}

#[cfg(test)]
#[path = "publication_tests.rs"]
mod tests;
