import { vi } from "vitest";
import "@testing-library/jest-dom/vitest";
import { DEFAULT_PDF_PROFILE } from "../pdfProfile";

// Mock @tauri-apps/api/core (invoke)
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  Channel: vi.fn(),
  convertFileSrc: vi.fn((path: string) => `file://${path}`),
}));

// Mock @tauri-apps/api/event
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(() => Promise.resolve(() => {})),
  once: vi.fn(() => Promise.resolve(() => {})),
  emit: vi.fn(),
}));

// Mock bindings commands and events
vi.mock("../bindings", () => ({
  commands: {
    reconcileBookCollection: vi.fn((_previous, incoming) => Promise.resolve({ books: incoming, viewed_book_index: null })),
    restoreBookCollection: vi.fn(books => Promise.resolve({ books, viewed_book_index: books.length ? 0 : null })),
    getBookListView: vi.fn((books: unknown[]) => Promise.resolve({ status: "ok" as const, data: { indices: books.map((_, i) => i), languages: [] } })),
    getBookAnalysis: vi.fn(() =>
      Promise.resolve({
        status: "ok" as const,
        data: {
          stats: { total_words: 0, unique_words: 0, excluded_count: 0, top_words: [] },
          was_cached: false,
          cache_timestamp: 0,
          language: "en",
          selection: "metadata" as const,
          defaults: "english",
          defaults_policy_version: 1,
        },
      })
    ),
    createTranslationEdition: vi.fn(),
    publicationView: vi.fn(() =>
      Promise.resolve({
        status: "ok" as const,
        data: {
          context: {
            state: "unavailable" as const,
            code: { code: "edition_required" as const },
            message: "Publication is available only for a translation edition.",
          },
          readiness: null,
          active_attempt: null,
          prepared_attempt: null,
          attempt_store_issue: null,
        },
      })
    ),
    publicationStart: vi.fn(),
    publicationConfirm: vi.fn(),
    publicationResume: vi.fn(),
    publicationAbandon: vi.fn(),
    publicationPreview: vi.fn(),
    editorialOpen: vi.fn(),
    editorialInspectOpen: vi.fn(),
    editorialRecoverOpen: vi.fn(),
    editorialSettle: vi.fn(),
    editorialMetadataRefreshPreview: vi.fn(),
    editorialGitSave: vi.fn(),
    editorialGetLatest: vi.fn(),
    editorialSwitchLibrary: vi.fn(),
    editorialReconnect: vi.fn(),
    editorialLiveRecovery: vi.fn(),
    editorialInspectLibraryStatus: vi.fn(),
    editorialConfirmLibraryStatus: vi.fn(),
    editorialInspectStatus: vi.fn(),
    editorialConfirmStatus: vi.fn(),
    editorialCheckpoints: vi.fn(),
    editorialResume: vi.fn(),
    editorialApply: vi.fn(),
    editorialSourcePreview: vi.fn(),
    editorialSourcePlan: vi.fn(),
    editorialRecover: vi.fn(),
    loadSession: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    saveSession: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    setPublicationOptions: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    setPdfProfile: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    getBookOutputs: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: [] })
    ),
    scanBooks: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: [] })
    ),
    openFile: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    getBookSatelliteFiles: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: [] })
    ),
    openBookSatelliteFile: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    loadCoverImage: vi.fn(() =>
      Promise.resolve({
        status: "ok" as const,
        data: { data_url: "data:image/png;base64,abc123", width: 100, height: 150 },
      })
    ),
    coverPanelState: vi.fn(),
    getPdfPageProfiles: vi.fn(),
    getBookPdfProfile: vi.fn(() =>
      Promise.resolve({
        status: "ok" as const,
        data: {
          active_profile: DEFAULT_PDF_PROFILE,
          active_label: "Draft2Digital",
          width: "5.5in",
          height: "8.5in",
          identifier_display: "simple" as const,
          profile_path: "/tmp/book/profiles/pdf/draft_2_digital/profile.json",
        },
      })
    ),
    getBookPdfProfileDocument: vi.fn(() =>
      Promise.resolve({
        status: "ok" as const,
        data: {
          id: "draft_2_digital" as const,
          label: "Draft2Digital",
          page: { width: "5.5in", height: "8.5in" },
          title_page: { bottom_lines: [] },
          render: {
            enabled: true,
            font_family: "Liberation Serif",
            font_size: "11pt",
            line_spacing: 1.2,
            inner_margin: "2.2cm",
            outer_margin: "1.8cm",
            top_margin: "1.8cm",
            bottom_margin: "1.8cm",
            justified: true,
            pdf_engine: "xelatex",
          },
          copyright: { type: "standard" as const },
          identifier_display: "simple" as const,
          readonly: true,
        },
      })
    ),
    getBookPdfProfileDefaults: vi.fn(() =>
      Promise.resolve({
        id: "draft_2_digital" as const,
          label: "Draft2Digital",
          page: { width: "5.5in", height: "8.5in" },
          title_page: { bottom_lines: [] },
          render: {
            enabled: true,
            font_family: "Liberation Serif",
            font_size: "11pt",
            line_spacing: 1.2,
            inner_margin: "2.2cm",
            outer_margin: "1.8cm",
            top_margin: "1.8cm",
            bottom_margin: "1.8cm",
            justified: true,
            pdf_engine: "xelatex",
          },
          copyright: { type: "standard" as const },
        identifier_display: "simple" as const,
        readonly: true,
      })
    ),
    saveBookPdfProfileDocument: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    coverAssociateDesign: vi.fn(),    coverSetArtwork: vi.fn(),
    coverClearArtwork: vi.fn(),
    coverSaveCustomVariables: vi.fn(),
    coverSaveFields: vi.fn(),
    coverToggleFieldFormatting: vi.fn(),
    coverSaveSetup: vi.fn(),
    coverProfilePageCount: vi.fn(),
    coverDesignsState: vi.fn(),
    coverDesignCreate: vi.fn(),
    coverDesignDuplicate: vi.fn(),
    coverDesignRename: vi.fn(),
    coverDesignResetToDefault: vi.fn(),
    coverDesignDelete: vi.fn(),
    coverDesignImport: vi.fn(),
    coverDesignPath: vi.fn(),
    contentImagesState: vi.fn(),
    contentImagesImport: vi.fn(),
    contentImagesReplace: vi.fn(),
    contentImagesRename: vi.fn(),
    contentImagesDelete: vi.fn(),
    contentImagesSaveLayout: vi.fn(),
    coverPreviewFront: vi.fn(),
    coverAdoptFront: vi.fn(),
    coverPreviewWrap: vi.fn(),
    coverExportWrap: vi.fn(),
    loadBookMetadata: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: {} })
    ),
    saveBookMetadata: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    getBookStyleOptions: vi.fn(() =>
      Promise.resolve({
        status: "ok" as const,
        data: {
          title_page_series_star: "✦",
          scene_break: "❦",
          previous_books_enabled: true,
          previous_books_heading: "Cărțile anterioare",
        },
      })
    ),
    saveBookStyleOptions: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    selectFolder: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    selectFile: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    selectFiles: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: [] })
    ),
    addBook: vi.fn(() =>
      Promise.resolve({
        status: "error" as const,
        error: { code: "unknown" as const, message: "addBook not configured" },
      })
    ),
    checkDuplicate: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    gitGetStatus: vi.fn(() =>
      Promise.resolve({
        status: "ok" as const,
        data: { status: "Uninitialized" },
      })
    ),
    // GitHub auth commands
    githubCheckAuth: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: false })
    ),
    githubDeviceFlowStart: vi.fn(() =>
      Promise.resolve({
        status: "ok" as const,
        data: {
          deviceCode: "test-device-code",
          userCode: "TEST-CODE",
          verificationUri: "https://github.com/login/device",
          expiresIn: 900,
        },
      })
    ),
    githubDeviceFlowPoll: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: "test-token" })
    ),
    githubStoreToken: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    githubLogout: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    openBrowser: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    openAuthoringGuide: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    gitCheckInitialized: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: false })
    ),
    gitCloneRepository: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    gitSync: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: "Synced successfully" })
    ),
    gitSave: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: "Saved successfully" })
    ),
    gitGetLog: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: [] })
    ),
    gitGetRevisionDiffs: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: [] })
    ),
    // Google auth commands
    googleCheckAuth: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: false })
    ),
    googleAuthStart: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    googleAuthCancel: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    googleLogout: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    googleListDocs: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: [] })
    ),
    googleLinkDoc: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    googleAddBookFromDoc: vi.fn(() =>
      Promise.resolve({
        status: "ok" as const,
        data: { book_path: "", is_duplicate: false, books: [], new_book_index: null },
      })
    ),
    googleSyncDoc: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: "Synced" })
    ),
    googleSyncSelected: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    googleUnlinkDoc: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    // Translation connections and generation
    translationConnectionsView: vi.fn(() =>
      Promise.resolve({
        status: "ok" as const,
        data: { revision: "revision-0", connections: [], roles: { translator: null, assessor: null, knowledge: null } },
      })
    ),
    translationConnectionsUpsert: vi.fn(),
    translationConnectionsRemove: vi.fn(),
    translationConnectionsDuplicate: vi.fn(),
    translationConnectionsSetRole: vi.fn(),
    translationConnectionsDiscoverModels: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: [] })
    ),
    translationConnectionsStoreSecret: vi.fn(),
    translationConnectionsClearSecret: vi.fn(),
    translationGenerationPreview: vi.fn(),
    translationGenerationRegenerate: vi.fn(),
    translationGenerationStart: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    translationGenerationCancel: vi.fn(),
    translationGenerationAcknowledge: vi.fn(),
    translationGenerationOperations: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: [] })
    ),
    translationGenerationOperation: vi.fn(),
    translationGenerationSetKnowledgeBefore: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    translationGenerationAssembled: vi.fn(() =>
      Promise.resolve({
        status: "ok" as const,
        data: {
          operation: "operation-1",
          chapter: "chapter-1",
          status: "completed",
          complete: true,
          text: "Generated chapter.\n",
          missing_batches: [],
          rejected_batches: [],
        },
      })
    ),
    translationAutoPreview: vi.fn(() =>
      Promise.resolve({
        status: "ok" as const,
        data: {
          total_chapters: 2,
          candidates: 1,
          accepted_current: 1,
          retired: 0,
          empty: 0,
          skipped_existing: 0,
          blocked: 0,
          reusable_completed: 0,
          resumable: 0,
          needs_plan: 1,
          dirty: false,
          active_review: false,
          requires_reconnect: false,
          provider: "deterministic",
          model: "deterministic/echo",
          connection_error: null,
          block_code: null,
          block_reason: null,
          can_start: true,
          chapters: [
            {
              id: "chapter-1",
              heading: "One",
              position: 1,
              action: "plan",
              acceptance: "not_accepted",
              has_text: false,
              source_empty: false,
              operation: null,
              operation_status: null,
              detail: null,
            },
          ],
        },
      })
    ),
    translationAutoStart: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: "run-1" })
    ),
    translationAutoCancel: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    translationAutoStatus: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    translationAssessmentView: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: { chapter: "chapter-1", operations: [], report: null, uninterpretable: null } })
    ),
    translationAssessmentStart: vi.fn(),
    translationAssessmentCancel: vi.fn(),
    translationAssessmentAcknowledge: vi.fn(),
    translationAssessmentPreview: vi.fn(),
    translationAssessmentApply: vi.fn(),
    translationStructureValidation: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: { provider: "quote", issues: [] } })
    ),
    translationStructureCorrectionApply: vi.fn(),
    translationSourceCoverage: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: { chapters: [], current_count: 0, stale_count: 0, unknown_count: 0, affected_count: 0, retained_count: 0, retired_count: 0 } })
    ),
    translationSourceUpdatePreview: vi.fn(),
    translationSourceUpdateStart: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    translationSourceUpdateCancel: vi.fn(),
    translationSourceUpdateAcknowledge: vi.fn(),
    translationSourceUpdateOperations: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: [] })
    ),
    translationSourceUpdateOperation: vi.fn(),
    translationSourceRetire: vi.fn(),
    translationSourceProposal: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: null })
    ),
    translationSourceApply: vi.fn(),
    translationSourceResolve: vi.fn(),
    translationSourceAdvance: vi.fn(),
    translationOverlays: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: { source_snapshot_id: "", translation_snapshot_id: "", spans: [] } })
    ),
    translationInstructionsView: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: { book: null, edition: null } })
    ),
    translationInstructionsSave: vi.fn(),
    translationKnowledgeView: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: { revision: null, entries: [] } })
    ),
    translationKnowledgeAdd: vi.fn(),
    translationKnowledgeReplace: vi.fn(),
    translationKnowledgeSetStatus: vi.fn(),
    translationKnowledgeRemove: vi.fn(),
    translationKnowledgeRevisionView: vi.fn(() =>
      Promise.resolve({ status: "ok" as const, data: { chapter: "chapter-1", operations: [], latest: null } })
    ),
    translationKnowledgeRevisionStart: vi.fn(),
    translationKnowledgeRevisionApply: vi.fn(),
    translationKnowledgeRevisionReconcile: vi.fn(),
    translationKnowledgeRevisionCancel: vi.fn(),
    translationKnowledgeImportPreview: vi.fn(),
    translationKnowledgeImportAdopt: vi.fn(),
    translationKnowledgeImportCopyInstructions: vi.fn(),
  },
  events: {
    processingUpdateEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    gitOperationProgressEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    googleDocsProgressEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    googleDocsBatchSyncUpdateEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    bookListChangedEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    updateProgressEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    translationGenerationProgressEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    translationGenerationFinishedEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    translationGenerationFailedEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    translationAutoProgressEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    translationAutoFinishedEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    translationAutoFailedEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    translationAssessmentProgressEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    translationAssessmentFinishedEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    translationAssessmentFailedEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    translationSourceUpdateProgressEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    translationSourceUpdateFinishedEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    translationSourceUpdateFailedEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    knowledgeRevisionProgressEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    knowledgeRevisionFinishedEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
    knowledgeRevisionFailedEvent: {
      listen: vi.fn(() => Promise.resolve(() => {})),
      once: vi.fn(() => Promise.resolve(() => {})),
      emit: vi.fn(),
    },
  },
}));

// Stable mock functions for react-i18next (must be stable to avoid infinite effect loops)
const mockT = (key: string) => key;
const mockChangeLanguage = vi.fn();
const mockI18n = {
  changeLanguage: mockChangeLanguage,
  language: "en",
};

// Mock react-i18next with stable references
vi.mock("react-i18next", () => ({
  useTranslation: () => ({
    t: mockT,
    i18n: mockI18n,
  }),
  Trans: ({ children }: { children: React.ReactNode }) => children,
  initReactI18next: {
    type: "3rdParty",
    init: vi.fn(),
  },
}));
