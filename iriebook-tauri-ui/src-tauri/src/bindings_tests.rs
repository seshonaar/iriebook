#[test]
fn export_typescript_bindings() {
    super::export_typescript_bindings(&super::bindings_builder());
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/bindings.ts");
    let bindings = std::fs::read_to_string(path).unwrap();
    for command in [
        "editorialOpen",
        "editorialInspectOpen",
        "editorialRecoverOpen",
        "editorialCheckpoints",
        "editorialResume",
        "editorialApply",
        "editorialSettle",
        "editorialSwitchLibrary",
        "editorialReconnect",
        "editorialLiveRecovery",
        "editorialGetLatest",
        "editorialInspectLibraryStatus",
        "editorialConfirmLibraryStatus",
        "editorialInspectStatus",
        "editorialConfirmStatus",
        "editorialGitSave",
        "editorialSourcePreview",
        "editorialMetadataRefreshPreview",
        "editorialSourcePlan",
        "editorialRecover",
    ] {
        assert!(
            bindings.contains(&format!("{command}: (")),
            "Missing generated editor command {command}"
        );
    }
    for command in ["gitGetWorkspaceMode"] {
        assert!(
            bindings.contains(&format!("{command}: (")),
            "Missing generated workspace mode command {command}"
        );
    }
    for command in [
        "publicationView",
        "publicationStart",
        "publicationConfirm",
        "publicationResume",
        "publicationAbandon",
        "publicationPreview",
    ] {
        assert!(
            bindings.contains(&format!("{command}: (")),
            "Missing generated publication command {command}"
        );
    }
    for command in ["getBookStyleOptions", "saveBookStyleOptions"] {
        assert!(
            bindings.contains(&format!("{command}: (")),
            "Missing generated style command {command}"
        );
    }
    for command in [
        "coverPanelState",
        "coverAssociateDesign",
        "coverSaveCustomVariables",
        "coverSaveFields",
        "coverToggleFieldFormatting",
        "coverSaveSetup",
        "coverProfilePageCount",
        "coverPreviewFront",
        "coverAdoptFront",
        "coverExportWrap",
        "coverDesignsState",
        "coverDesignCreate",
        "coverDesignDuplicate",
        "coverDesignRename",
        "coverDesignResetToDefault",
        "coverDesignDelete",
        "coverDesignImport",
        "coverDesignPath",
    ] {
        assert!(
            bindings.contains(&format!("{command}: (")),
            "Missing generated cover command {command}"
        );
    }
    assert!(
        bindings.contains("toggleBookPin: ("),
        "Missing generated book-list command toggleBookPin"
    );
    assert!(
        bindings.contains("contentImagesState: ("),
        "Missing generated content-images command contentImagesState"
    );
    assert!(
        bindings.contains("contentImagesSaveLayout: ("),
        "Missing generated content-images command contentImagesSaveLayout"
    );
    assert!(
        bindings.contains("contentImagesOptimize: ("),
        "Missing generated content-images command contentImagesOptimize"
    );
    assert!(
        bindings.contains("translationGenerationAssembled: ("),
        "Missing generated generation command translationGenerationAssembled"
    );
    for command in [
        "translationAutoPreview",
        "translationAutoStart",
        "translationAutoCancel",
        "translationAutoStatus",
    ] {
        assert!(
            bindings.contains(&format!("{command}: (")),
            "Missing generated auto-translation command {command}"
        );
    }
    for command in [
        "translationAssessmentView",
        "translationAssessmentStart",
        "translationAssessmentCancel",
        "translationAssessmentAcknowledge",
        "translationAssessmentPreview",
        "translationAssessmentApply",
        "translationOverlays",
    ] {
        assert!(
            bindings.contains(&format!("{command}: (")),
            "Missing generated assessment command {command}"
        );
    }
    for command in [
        "translationStructureValidation",
        "translationStructureCorrectionApply",
    ] {
        assert!(
            bindings.contains(&format!("{command}: (")),
            "Missing generated structure-validation command {command}"
        );
    }
    for command in [
        "translationSourceCoverage",
        "translationSourceUpdatePreview",
        "translationSourceUpdateStart",
        "translationSourceUpdateCancel",
        "translationSourceUpdateAcknowledge",
        "translationSourceUpdateOperations",
        "translationSourceUpdateOperation",
        "translationSourceProposal",
        "translationSourceApply",
        "translationSourceResolve",
        "translationSourceAdvance",
        "translationSourceRetire",
    ] {
        assert!(
            bindings.contains(&format!("{command}: (")),
            "Missing generated source-update command {command}"
        );
    }
    for command in ["translationInstructionsView", "translationInstructionsSave"] {
        assert!(
            bindings.contains(&format!("{command}: (")),
            "Missing generated instruction command {command}"
        );
    }
    assert!(bindings.contains(
        "export type EditorRequest = {\n\tedition_id: string,\n\texpected_revision: string,\n\taction: EditorAction,\n};"
    ));
    assert!(bindings.contains(
        "export type EditorAssignment = {\n\tsection_index: number,\n\tprevious?: string | null,\n};"
    ));
    assert!(
        !bindings.contains("export type DraftCheckpoint"),
        "Do not expose portable storage schemas as the UI contract"
    );
    assert!(
        bindings.contains("async function typedError<T, E>"),
        "Commands keep the Result envelope expected by the UI"
    );
    assert!(
        !bindings.contains("SessionData_Serialize"),
        "Keep the UI contract in one unified serde type shape"
    );
}
