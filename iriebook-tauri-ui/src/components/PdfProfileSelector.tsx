import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChevronDown } from "lucide-react";
import { toast } from "sonner";
import {
  commands,
  type PdfPageProfile,
  type PdfPageProfileInfo,
} from "../bindings";
import { useAppContext } from "../contexts/AppContext";
import { setPdfProfile } from "../contexts/actions";
import { DEFAULT_PDF_PROFILE } from "../pdfProfile";
import { Button } from "./ui/button";
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
} from "./ui/dropdown-menu";

/**
 * The one global PDF page profile picker.
 *
 * Presentation only: it shows the shared selection from application state, asks
 * the backend to persist a change, and lets the host place it anywhere. The
 * per-book `profile.json` document stays a book artifact.
 */
export function PdfProfileSelector() {
  const { t } = useTranslation();
  const { state, dispatch } = useAppContext();
  const [profiles, setProfiles] = useState<PdfPageProfileInfo[]>([]);

  const activeProfile =
    state.publicationOptions.pdf_profile ?? DEFAULT_PDF_PROFILE;

  useEffect(() => {
    let cancelled = false;

    const loadProfiles = async () => {
      try {
        const result = await commands.getPdfPageProfiles();
        if (!cancelled && result?.status === "ok") {
          setProfiles(result.data);
        }
      } catch (error) {
        if (!cancelled) {
          console.error("Failed to load PDF page profiles:", error);
          setProfiles([]);
        }
      }
    };

    loadProfiles();

    return () => {
      cancelled = true;
    };
  }, []);

  const activeInfo = profiles.find((item) => item.profile === activeProfile);

  const handleChange = async (profile: PdfPageProfile) => {
    const result = await commands.setPdfProfile(profile);
    if (result?.status === "error") {
      toast.error(t("pdfProfile.selector.updateFailed"), {
        description: result.error,
      });
      return;
    }
    await dispatch(setPdfProfile(profile));
  };

  return (
    <div className="flex items-center gap-2" data-testid="pdf-profile-selector">
      <span className="text-xs uppercase tracking-wide text-muted-foreground">
        {t("pdfProfile.selector.label")}
      </span>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="gap-2"
            aria-label={t("pdfProfile.selector.label")}
            data-testid="pdf-profile-selector-trigger"
          >
            {activeInfo
              ? `${activeInfo.label} (${activeInfo.width} x ${activeInfo.height})`
              : activeProfile}
            <ChevronDown className="h-4 w-4 opacity-70" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuRadioGroup
            value={activeProfile}
            onValueChange={(value) => {
              void handleChange(value as PdfPageProfile);
            }}
          >
            {profiles.map((profile) => (
              <DropdownMenuRadioItem
                key={profile.profile}
                value={profile.profile}
                data-testid={`pdf-profile-option-${profile.profile}`}
              >
                {profile.label} ({profile.width} x {profile.height})
              </DropdownMenuRadioItem>
            ))}
          </DropdownMenuRadioGroup>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}
