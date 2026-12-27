import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
  DropdownMenuShortcut,
} from "@/components/ui/dropdown-menu";
import { AboutDialog } from "./AboutDialog";
import { SettingsDialog } from "./SettingsDialog";
import { FolderOpenIcon, XIcon, HelpCircleIcon, DownloadIcon, BookOpenIcon, ShieldAlertIcon, SettingsIcon } from "lucide-react";
import { commands } from "../bindings";
import { toast } from "sonner";
import { useAppContext } from "../contexts/AppContext";
import { setLibraryRecoveryOpen } from "../contexts/actions";

interface MenuBarProps {
  onSelectFolder?: () => void;
  currentFolder?: string | null;
}

export function MenuBar({ onSelectFolder, currentFolder }: MenuBarProps) {
  const { t } = useTranslation();
  const { dispatch } = useAppContext();
  const [aboutDialogOpen, setAboutDialogOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);

  const handleOpenWorkspace = async () => {
    if (currentFolder) {
      try {
        const result = await commands.openFolder(currentFolder);
        if (result.status === "error") {
          throw new Error(result.error);
        }
        toast.success(t('toasts.success.workspaceOpened'));
      } catch (err) {
        toast.error(t('errors.operations.openWorkspace'), {
          description: String(err),
        });
      }
    } else {
      toast.info(t('toasts.info.noWorkspace'));
    }
  };

  const handleExit = () => {
    window.close();
  };

  const handleCheckForUpdates = async () => {
    // Errors are emitted as events and shown in Results panel
    await commands.checkForUpdates();
  };

  const handleOpenAuthoringGuide = async () => {
    try {
      const result = await commands.openAuthoringGuide();
      if (result.status === "error") {
        throw new Error(result.error);
      }
    } catch (err) {
      toast.error(t('help.guide.openError'), {
        description: String(err),
      });
    }
  };

  return (
    <>
      <div className="flex items-center h-10 bg-secondary/30 border-b border-border px-2 gap-1">
        {/* File Menu */}
        <DropdownMenu>
          <DropdownMenuTrigger className="px-3 py-1 text-sm rounded hover:bg-accent hover:text-accent-foreground outline-none">
            {t('menu.file.title')}
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start" className="w-56">
            <DropdownMenuItem onClick={onSelectFolder}>
              <FolderOpenIcon className="mr-2 h-4 w-4" />
              {t('menu.file.changeWorkspace')}
              <DropdownMenuShortcut>{t('menu.shortcuts.changeWorkspace')}</DropdownMenuShortcut>
            </DropdownMenuItem>
            <DropdownMenuItem
              onClick={handleOpenWorkspace}
              disabled={!currentFolder}
            >
              <FolderOpenIcon className="mr-2 h-4 w-4" />
              {t('menu.file.openWorkspaceFolder')}
            </DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem onClick={handleExit}>
              <XIcon className="mr-2 h-4 w-4" />
              {t('menu.file.exit')}
              <DropdownMenuShortcut>{t('menu.shortcuts.exit')}</DropdownMenuShortcut>
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>

        {/* Help Menu */}
        <DropdownMenu>
          <DropdownMenuTrigger className="px-3 py-1 text-sm rounded hover:bg-accent hover:text-accent-foreground outline-none">
            {t('menu.help.title')}
          </DropdownMenuTrigger>
          <DropdownMenuContent align="start">
            <DropdownMenuItem onClick={handleCheckForUpdates}>
              <DownloadIcon className="mr-2 h-4 w-4" />
              {t('menu.help.checkForUpdates')}
            </DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem onClick={handleOpenAuthoringGuide}>
              <BookOpenIcon className="mr-2 h-4 w-4" />
              {t('menu.help.authoringGuide')}
            </DropdownMenuItem>
            <DropdownMenuItem
              onClick={() => void dispatch(setLibraryRecoveryOpen(true))}
              disabled={!currentFolder}
            >
              <ShieldAlertIcon className="mr-2 h-4 w-4" />
              {t('menu.help.libraryRecovery')}
            </DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem onClick={() => setAboutDialogOpen(true)}>
              <HelpCircleIcon className="mr-2 h-4 w-4" />
              {t('menu.help.about')}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>

        <button
          type="button"
          className="ml-auto flex items-center rounded px-2 py-1 text-sm hover:bg-accent hover:text-accent-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring"
          aria-label={t('common.settings.open')}
          title={t('common.settings.open')}
          data-testid="open-settings"
          onClick={() => setSettingsOpen(true)}
        >
          <SettingsIcon className="h-4 w-4" />
        </button>
      </div>

      {/* About Dialog */}
      <AboutDialog open={aboutDialogOpen} onOpenChange={setAboutDialogOpen} />
      <SettingsDialog open={settingsOpen} onOpenChange={setSettingsOpen} />
    </>
  );
}
