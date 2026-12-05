import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import {
  commands,
  type BookMetadata,
  type BookOutputLink,
  type BookSatelliteFile,
  type ChangeBookResult,
  type PdfPageProfile,
  type PdfProfileState,
} from "../bindings";
import { Button } from "./ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "./ui/tabs";
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
} from "./ui/dropdown-menu";
import { MoreVertical, FileText, GitCompareArrows, FolderOpen, ChevronDown, Pencil } from "lucide-react";
import { useAppContext } from "../contexts/AppContext";
import { openDiffTab, setBookDetailTab, setCoverStatus } from "../contexts/actions";
import { CoverImage } from "./CoverImage";
import { BookCoverTab } from "./BookCoverTab";

interface MetadataDisplayProps {
  bookPath: string;
  coverImagePath: string | null;
  workspaceRoot: string | null;
  metadata: BookMetadata;
  onReplaceCover: () => void;
  onEdit: () => void;
  onBookChanged?: (result: ChangeBookResult) => void;
}

export function MetadataDisplay({
  bookPath,
  coverImagePath,
  workspaceRoot,
  metadata,
  onReplaceCover,
  onEdit,
  onBookChanged,
}: MetadataDisplayProps) {
  const { t } = useTranslation();
  const { state, dispatch } = useAppContext();
  const [isChanging, setIsChanging] = useState(false);
  const [outputLinks, setOutputLinks] = useState<BookOutputLink[]>([]);
  const [satelliteFiles, setSatelliteFiles] = useState<BookSatelliteFile[]>([]);
  const [pdfProfile, setPdfProfile] = useState<PdfProfileState | null>(null);

  useEffect(() => {
    let cancelled = false;

    const loadOutputs = async () => {
      try {
        const result = await commands.getBookOutputs(bookPath);
        if (!cancelled) {
          if (result.status === "ok") {
            setOutputLinks(result.data);
          } else {
            setOutputLinks([]);
          }
        }
      } catch (error) {
        if (!cancelled) {
          setOutputLinks([]);
        }
      }
    };

    loadOutputs();

    return () => {
      cancelled = true;
    };
  }, [bookPath, state.isProcessing]);

  useEffect(() => {
    let cancelled = false;

    const loadSatelliteFiles = async () => {
      try {
        const result = await commands.getBookSatelliteFiles();
        if (!cancelled) {
          setSatelliteFiles(result.status === "ok" ? result.data : []);
        }
      } catch (error) {
        if (!cancelled) {
          setSatelliteFiles([]);
        }
      }
    };

    loadSatelliteFiles();

    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    let cancelled = false;

    const loadPdfProfile = async () => {
      try {
        const result = await commands.getBookPdfProfile(bookPath);
        if (!cancelled && result.status === "ok") {
          setPdfProfile(result.data);
        }
      } catch (error) {
        if (!cancelled) {
          setPdfProfile(null);
        }
      }
    };

    loadPdfProfile();

    return () => {
      cancelled = true;
    };
  }, [bookPath]);

  const handleOpenOutput = async (path: string) => {
    try {
      const result = await commands.openFile(path);
      if (result.status === "error") {
        throw new Error(result.error);
      }
    } catch (error) {
      toast.error(t('errors.operations.viewBook'), {
        description: String(error),
      });
    }
  };

  const handleOpenFolder = async () => {
    try {
      const lastSlash = Math.max(bookPath.lastIndexOf("/"), bookPath.lastIndexOf("\\"));
      const folderPath = lastSlash > 0 ? bookPath.substring(0, lastSlash) : bookPath;
      await commands.openFolder(folderPath);
    } catch (error) {
      console.error("Failed to open folder:", error);
    }
  };

  const handleOpenSatelliteFile = async (fileName: string) => {
    try {
      const result = await commands.openBookSatelliteFile(bookPath, fileName);
      if (result.status === "error") {
        throw new Error(result.error);
      }
    } catch (error) {
      toast.error(t('metadata.display.openSatelliteFailed'), {
        description: String(error),
      });
    }
  };

  const handleChangeBookFile = async () => {
    if (!workspaceRoot) {
      console.error("No workspace root selected");
      return;
    }

    setIsChanging(true);

    try {
      // Open file dialog to select new markdown file
      const selectResult = await commands.selectFile(
        "Select New Markdown File",
        [["Markdown Files", ["md", "MD"]]]
      );
      if (selectResult.status === "error") {
        throw new Error(selectResult.error);
      }
      const newSource = selectResult.data;

      if (!newSource) {
        setIsChanging(false);
        return; // User cancelled
      }

      // Change the book file
      const result = await commands.changeBookFile(
        bookPath,
        newSource,
        workspaceRoot
      );
      if (result.status === "error") {
        throw new Error(result.error);
      }

      // Notify parent component
      if (onBookChanged) {
        onBookChanged(result.data);
      }
    } catch (error) {
      console.error("Failed to change book file:", error);
    } finally {
      setIsChanging(false);
    }
  };

  const handleViewChanges = async () => {
    try {
      const result = await commands.getBookProcessingDiff(bookPath);
      if (result.status === "error") {
        toast.error(result.error);
        return;
      }

      // Open diff tab (dispatch to AppContext)
      // Use book file name for tab title
      const fileName = bookPath.split('/').pop() || 'book';

      dispatch(openDiffTab({
        commitHash: "processed",
        filePath: bookPath,
        title: `${fileName} (processed)`,
        diffData: result.data,
      }));
    } catch (err) {
      toast.error(`Failed to compare: ${err}`);
    }
  };

  const handlePdfProfileChange = async (profile: string) => {
    try {
      const result = await commands.setBookPdfProfile(
        bookPath,
        profile as PdfPageProfile
      );
      if (result.status === "error") {
        throw new Error(result.error);
      }
      setPdfProfile(result.data);
    } catch (error) {
      toast.error("Failed to update PDF profile", { description: String(error) });
    }
  };

  const handleReplacePdfProfileImage = async (kind: "cover" | "print_cover") => {
    try {
      const selectResult = await commands.selectFile(
        kind === "cover" ? "Select PDF Cover" : "Select Print Cover",
        [["Images", ["jpg", "jpeg", "png", "gif", "webp"]]]
      );
      if (selectResult.status === "error") {
        throw new Error(selectResult.error);
      }
      if (!selectResult.data) {
        return;
      }

      const result = await commands.replaceBookPdfProfileImage(
        bookPath,
        selectResult.data,
        kind
      );
      if (result.status === "error") {
        throw new Error(result.error);
      }
      setPdfProfile(result.data);
    } catch (error) {
      toast.error("Failed to replace PDF profile image", {
        description: String(error),
      });
    }
  };

  const handleEditPdfProfile = async () => {
    if (!pdfProfile?.profile_path) {
      return;
    }

    try {
      const result = await commands.openFile(pdfProfile.profile_path);
      if (result.status === "error") {
        throw new Error(result.error);
      }
    } catch (error) {
      toast.error("Failed to open PDF profile", {
        description: String(error),
      });
    }
  };

  const handleCoverAdopted = (coverPath: string | null) => {
    if (coverPath) {
      dispatch(setCoverStatus(coverPath, { type: "not_started" }));
    }
  };

  const selectBookDetailTab = (value: string) => {
    if (value === "metadata" || value === "cover" || value === "pdf-profile") {
      void dispatch(setBookDetailTab(value));
    }
  };

  return (
    <Tabs
      value={state.bookDetailTab}
      onValueChange={selectBookDetailTab}
      className="w-full"
    >
      <div className="mb-2 flex w-full flex-wrap items-center gap-2">
        <Button
          type="button"
          onClick={handleOpenFolder}
          variant="outline"
          size="icon"
          aria-label={t('common.actions.openFolder')}
          title={t('common.actions.openFolder')}
        >
          <FolderOpen className="h-4 w-4" />
        </Button>
        {outputLinks.length > 0 && (
          <div className="flex items-center gap-2 text-base">
            {outputLinks.map((output) => (
              <Button
                key={output.path}
                type="button"
                variant="link"
                className="h-auto px-0 text-base lowercase text-sky-300 hover:text-sky-200"
                onClick={() => handleOpenOutput(output.path)}
              >
                {output.display_name}
              </Button>
            ))}
          </div>
        )}
        <TabsList className="h-9">
          <TabsTrigger value="metadata">Metadata</TabsTrigger>
          <TabsTrigger value="cover" data-testid="cover-panel-open">
            {t("cover.open")}
          </TabsTrigger>
          <TabsTrigger value="pdf-profile">PDF Profile</TabsTrigger>
        </TabsList>

        {/* Three-dots dropdown menu */}
        <DropdownMenu>
          <DropdownMenuTrigger asChild>
            <Button variant="outline" size="icon" className="ml-auto">
              <MoreVertical className="h-4 w-4" />
              <span className="sr-only">{t('common.actions.more')}</span>
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end">
            <DropdownMenuItem
              onClick={handleChangeBookFile}
              disabled={isChanging}
            >
              <FileText className="mr-2 h-4 w-4" />
              <span>
                {isChanging ? t('common.status.saving') : t('metadata.display.changeFile')}
              </span>
            </DropdownMenuItem>
            <DropdownMenuItem onClick={handleViewChanges}>
              <GitCompareArrows className="mr-2 h-4 w-4" />
              <span>{t('metadata.display.viewChanges')}</span>
            </DropdownMenuItem>
            {satelliteFiles.map((file) => (
              <DropdownMenuItem
                key={file.file_name}
                onClick={() => handleOpenSatelliteFile(file.file_name)}
              >
                <FileText className="mr-2 h-4 w-4" />
                <span>{t('metadata.display.openSatellite', { label: file.label })}</span>
              </DropdownMenuItem>
            ))}
          </DropdownMenuContent>
        </DropdownMenu>
      </div>

        <TabsContent value="metadata">
          <div className="relative" data-testid="metadata-view">
            <Button
              type="button"
              onClick={onEdit}
              variant="outline"
              size="icon"
              className="absolute right-0 top-0 z-10"
              aria-label={t('books.viewer.editMetadata')}
              title={t('books.viewer.editMetadata')}
            >
              <Pencil className="h-4 w-4" />
              <span className="sr-only">{t('books.viewer.editMetadata')}</span>
            </Button>
            <div className="flex flex-col gap-6 lg:flex-row">
              <div className="flex-shrink-0">
                <CoverImage
                  coverImagePath={coverImagePath}
                  onReplaceCover={onReplaceCover}
                />
              </div>
              <div className="space-y-3 pr-12">
                <div>
                  <label className="text-sm font-medium text-gray-600">{t('metadata.editor.fields.title')}</label>
                  <p className="text-base mt-1">{metadata.title}</p>
                </div>

                <div>
                  <label className="text-sm font-medium text-gray-600">{t('metadata.display.author')}</label>
                  <p className="text-base mt-1">{metadata.author}</p>
                </div>

                {metadata["belongs-to-collection"] && (
                  <div>
                    <label className="text-sm font-medium text-gray-600">
                      {t('metadata.editor.fields.collection')}
                    </label>
                    <p className="text-base mt-1">{metadata["belongs-to-collection"]}</p>
                  </div>
                )}

                {metadata["group-position"] !== null &&
                  metadata["group-position"] !== undefined && (
                    <div>
                      <label className="text-sm font-medium text-gray-600">
                        {t('metadata.editor.fields.position')}
                      </label>
                      <p className="text-base mt-1">{metadata["group-position"]}</p>
                    </div>
                  )}
              </div>
            </div>
          </div>
        </TabsContent>

        <TabsContent value="cover">
          <BookCoverTab
            key={bookPath}
            bookPath={bookPath}
            coverImagePath={coverImagePath}
            onReplaceCover={onReplaceCover}
            onAdopted={handleCoverAdopted}
          />
        </TabsContent>

        <TabsContent value="pdf-profile">
          <div className="space-y-4">
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button type="button" variant="outline" className="gap-2">
                  {pdfProfile
                    ? `${pdfProfile.active_label} (${pdfProfile.width} x ${pdfProfile.height})`
                    : "Loading PDF profile..."}
                  <ChevronDown className="h-4 w-4 opacity-70" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="start">
                <DropdownMenuRadioGroup
                  value={pdfProfile?.active_profile ?? ""}
                  onValueChange={handlePdfProfileChange}
                >
                  {pdfProfile?.available_profiles.map((profile) => (
                    <DropdownMenuRadioItem
                      key={profile.profile}
                      value={profile.profile}
                    >
                      {profile.label} ({profile.width} x {profile.height})
                    </DropdownMenuRadioItem>
                  ))}
                </DropdownMenuRadioGroup>
              </DropdownMenuContent>
            </DropdownMenu>

            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={handleEditPdfProfile}
              disabled={!pdfProfile?.profile_path}
            >
              Edit profile.json
            </Button>

            <div className="grid gap-6 md:grid-cols-2">
              <div className="space-y-2">
                <h4 className="font-medium">PDF embedded cover</h4>
                <CoverImage
                  coverImagePath={pdfProfile?.cover_path ?? null}
                  onReplaceCover={() => handleReplacePdfProfileImage("cover")}
                />
              </div>
              <div className="space-y-2">
                <h4 className="font-medium">Print cover</h4>
                <CoverImage
                  coverImagePath={pdfProfile?.print_cover_path ?? null}
                  onReplaceCover={() => handleReplacePdfProfileImage("print_cover")}
                />
              </div>
            </div>
          </div>
        </TabsContent>
    </Tabs>
  );
}
