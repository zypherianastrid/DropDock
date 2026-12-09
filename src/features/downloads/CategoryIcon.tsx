import type { Category } from "../../lib/bindings";
import {
  type FileExtensionFamily,
  resolveFileTypeMeta,
} from "../../lib/fileExtensions";
import {
  IconAlbumOutline,
  IconApps,
  IconAudioFileOutline,
  IconCode,
  IconDatabaseOutline,
  IconDescriptionOutline,
  IconDraftOutline,
  IconDrawOutline,
  IconFolderZipOutline,
  IconFontDownloadOutline,
  IconHubOutline,
  IconImageOutline,
  IconKeyOutline,
  IconMemory,
  IconMenuBookOutline,
  IconMovieOutline,
  IconPhoneAndroidOutline,
  IconPictureAsPdfOutline,
  IconShieldLockOutline,
  IconSlideshowOutline,
  IconSubtitlesOutline,
  IconTableChartOutline,
  IconTerminal,
  IconViewInArOutline,
} from "../../ui";

function renderFamilyGlyph(
  family: FileExtensionFamily,
  category: Category,
  sizeClass: string,
) {
  const cls = `${sizeClass} text-dd-text-secondary`;
  switch (family) {
    case "archive":
      return <IconFolderZipOutline aria-hidden="true" className={cls} />;
    case "disc":
      return <IconAlbumOutline aria-hidden="true" className={cls} />;
    case "installer":
      return <IconApps aria-hidden="true" className={cls} />;
    case "mobile":
      return <IconPhoneAndroidOutline aria-hidden="true" className={cls} />;
    case "package":
      return <IconApps aria-hidden="true" className={cls} />;
    case "terminal":
      return <IconTerminal aria-hidden="true" className={cls} />;
    case "pdf":
      return <IconPictureAsPdfOutline aria-hidden="true" className={cls} />;
    case "document":
      return <IconDescriptionOutline aria-hidden="true" className={cls} />;
    case "spreadsheet":
      return <IconTableChartOutline aria-hidden="true" className={cls} />;
    case "presentation":
      return <IconSlideshowOutline aria-hidden="true" className={cls} />;
    case "ebook":
      return <IconMenuBookOutline aria-hidden="true" className={cls} />;
    case "subtitle":
      return <IconSubtitlesOutline aria-hidden="true" className={cls} />;
    case "video":
      return <IconMovieOutline aria-hidden="true" className={cls} />;
    case "audio":
      return <IconAudioFileOutline aria-hidden="true" className={cls} />;
    case "image":
      return <IconImageOutline aria-hidden="true" className={cls} />;
    case "vector":
      return <IconDrawOutline aria-hidden="true" className={cls} />;
    case "model3d":
      return <IconViewInArOutline aria-hidden="true" className={cls} />;
    case "font":
      return <IconFontDownloadOutline aria-hidden="true" className={cls} />;
    case "code":
      return <IconCode aria-hidden="true" className={cls} />;
    case "data":
      return <IconCode aria-hidden="true" className={cls} />;
    case "database":
      return <IconDatabaseOutline aria-hidden="true" className={cls} />;
    case "security":
      return <IconKeyOutline aria-hidden="true" className={cls} />;
    case "ai":
      return <IconMemory aria-hidden="true" className={cls} />;
    case "torrent":
      return <IconHubOutline aria-hidden="true" className={cls} />;
    case "firmware":
      return <IconShieldLockOutline aria-hidden="true" className={cls} />;
    default:
      if (category === "documents") {
        return <IconDescriptionOutline aria-hidden="true" className={cls} />;
      }
      if (category === "media") {
        return <IconMovieOutline aria-hidden="true" className={cls} />;
      }
      if (category === "applications") {
        return <IconApps aria-hidden="true" className={cls} />;
      }
      if (category === "compressed") {
        return <IconFolderZipOutline aria-hidden="true" className={cls} />;
      }
      return <IconDraftOutline aria-hidden="true" className={cls} />;
  }
}

export function CategoryIcon({
  category,
  filename,
  mimeType,
  className = "",
}: {
  category: Category;
  filename?: string | null;
  mimeType?: string | null;
  className?: string;
}) {
  const meta = filename
    ? resolveFileTypeMeta(filename, mimeType, category)
    : null;
  const family = meta?.family ?? "binary";
  const showExtTag = Boolean(meta?.ext || (meta && meta.shortTag !== "FILE"));

  return (
    <span
      aria-hidden="true"
      className={`w-9 h-9 rounded-md bg-dd-surface-container border border-dd-border flex flex-col items-center justify-center shrink-0 overflow-hidden ${className}`}
    >
      {renderFamilyGlyph(
        family,
        category,
        showExtTag ? "w-3.5 h-3.5" : "w-4 h-4",
      )}
      {showExtTag && meta ? (
        <span className="font-mono text-[8px] font-medium leading-none tracking-tight text-dd-text mt-0.5 uppercase max-w-full px-0.5 truncate">
          {meta.shortTag}
        </span>
      ) : null}
    </span>
  );
}
