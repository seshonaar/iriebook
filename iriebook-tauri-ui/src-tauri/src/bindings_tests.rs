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
            bindings.contains(&format!("async {command}(")),
            "Missing generated editor command {command}"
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
            bindings.contains(&format!("async {command}(")),
            "Missing generated publication command {command}"
        );
    }
    for command in ["getBookStyleOptions", "saveBookStyleOptions"] {
        assert!(
            bindings.contains(&format!("async {command}(")),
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
        "coverPreviewWrap",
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
            bindings.contains(&format!("async {command}(")),
            "Missing generated cover command {command}"
        );
    }
    assert!(
        bindings.contains("async contentImagesState("),
        "Missing generated content-images command contentImagesState"
    );
    assert!(
        bindings.contains("async contentImagesSaveLayout("),
        "Missing generated content-images command contentImagesSaveLayout"
    );
    for command in [
        "translationGenerationAssembled",
        "translationGenerationSetKnowledgeBefore",
    ] {
        assert!(
            bindings.contains(&format!("async {command}(")),
            "Missing generated generation command {command}"
        );
    }
    for command in [
        "translationAutoPreview",
        "translationAutoStart",
        "translationAutoCancel",
        "translationAutoStatus",
    ] {
        assert!(
            bindings.contains(&format!("async {command}(")),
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
            bindings.contains(&format!("async {command}(")),
            "Missing generated assessment command {command}"
        );
    }
    for command in [
        "translationStructureValidation",
        "translationStructureCorrectionApply",
    ] {
        assert!(
            bindings.contains(&format!("async {command}(")),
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
            bindings.contains(&format!("async {command}(")),
            "Missing generated source-update command {command}"
        );
    }
    for command in [
        "translationInstructionsView",
        "translationInstructionsSave",
        "translationKnowledgeView",
        "translationKnowledgeAdd",
        "translationKnowledgeReplace",
        "translationKnowledgeSetStatus",
        "translationKnowledgeRemove",
        "translationKnowledgeRevisionView",
        "translationKnowledgeRevisionStart",
        "translationKnowledgeRevisionApply",
        "translationKnowledgeRevisionReconcile",
        "translationKnowledgeRevisionCancel",
        "translationKnowledgeImportPreview",
        "translationKnowledgeImportAdopt",
        "translationKnowledgeImportCopyInstructions",
    ] {
        assert!(
            bindings.contains(&format!("async {command}(")),
            "Missing generated knowledge command {command}"
        );
    }
    assert!(bindings.contains("export type EditorRequest = { edition_id: string; expected_revision: string; action: EditorAction }"));
    assert!(bindings.contains(
        "export type EditorAssignment = { section_index: number; previous: string | null }"
    ));
    assert!(
        !bindings.contains("export type DraftCheckpoint"),
        "Do not expose portable storage schemas as the UI contract"
    );
}
