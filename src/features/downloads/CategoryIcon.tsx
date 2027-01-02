import type { Category } from "../../lib/bindings";
import {
  type FileExtensionFamily,
  resolveFileTypeMeta,
} from "../../lib/fileExtensions";
import {
  IconAlbumOutline,
  IconAudioFileOutline,
  IconCode,
  IconDatabaseOutline,
  IconDeployedCodeOutline,
  IconDescriptionOutline,
  IconDraftOutline,
  IconDrawOutline,
  IconFolderZipOutline,
  IconFontDownloadOutline,
  IconHubOutline,
  IconImageOutline,
  IconInstallDesktopOutline,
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

interface IconTone {
  bg: string;
  fg: string;
}

const FAMILY_TONES: Record<FileExtensionFamily, IconTone> = {
  archive: {
    bg: "bg-amber-500/14 dark:bg-amber-400/16",
    fg: "text-amber-700 dark:text-amber-300",
  },
  disc: {
    bg: "bg-sky-500/14 dark:bg-sky-400/16",
    fg: "text-sky-700 dark:text-sky-300",
  },
  installer: {
    bg: "bg-indigo-500/14 dark:bg-indigo-400/18",
    fg: "text-indigo-700 dark:text-indigo-300",
  },
  mobile: {
    bg: "bg-emerald-500/14 dark:bg-emerald-400/16",
    fg: "text-emerald-700 dark:text-emerald-300",
  },
  package: {
    bg: "bg-blue-500/14 dark:bg-blue-400/18",
    fg: "text-blue-700 dark:text-blue-300",
  },
  terminal: {
    bg: "bg-slate-500/14 dark:bg-slate-400/18",
    fg: "text-slate-700 dark:text-slate-200",
  },
  pdf: {
    bg: "bg-red-500/14 dark:bg-red-400/16",
    fg: "text-red-700 dark:text-red-300",
  },
  document: {
    bg: "bg-blue-500/14 dark:bg-blue-400/18",
    fg: "text-blue-700 dark:text-blue-300",
  },
  spreadsheet: {
    bg: "bg-green-500/14 dark:bg-green-400/16",
    fg: "text-green-700 dark:text-green-300",
  },
  presentation: {
    bg: "bg-orange-500/14 dark:bg-orange-400/16",
    fg: "text-orange-700 dark:text-orange-300",
  },
  ebook: {
    bg: "bg-yellow-500/16 dark:bg-yellow-400/16",
    fg: "text-yellow-800 dark:text-yellow-300",
  },
  subtitle: {
    bg: "bg-teal-500/14 dark:bg-teal-400/16",
    fg: "text-teal-700 dark:text-teal-300",
  },
  video: {
    bg: "bg-violet-500/14 dark:bg-violet-400/18",
    fg: "text-violet-700 dark:text-violet-300",
  },
  audio: {
    bg: "bg-fuchsia-500/14 dark:bg-fuchsia-400/16",
    fg: "text-fuchsia-700 dark:text-fuchsia-300",
  },
  image: {
    bg: "bg-cyan-500/14 dark:bg-cyan-400/16",
    fg: "text-cyan-700 dark:text-cyan-300",
  },
  vector: {
    bg: "bg-rose-500/14 dark:bg-rose-400/16",
    fg: "text-rose-700 dark:text-rose-300",
  },
  model3d: {
    bg: "bg-purple-500/14 dark:bg-purple-400/18",
    fg: "text-purple-700 dark:text-purple-300",
  },
  font: {
    bg: "bg-zinc-500/14 dark:bg-zinc-400/18",
    fg: "text-zinc-700 dark:text-zinc-200",
  },
  code: {
    bg: "bg-teal-500/14 dark:bg-teal-400/16",
    fg: "text-teal-700 dark:text-teal-300",
  },
  data: {
    bg: "bg-sky-500/14 dark:bg-sky-400/16",
    fg: "text-sky-700 dark:text-sky-300",
  },
  database: {
    bg: "bg-cyan-500/14 dark:bg-cyan-400/16",
    fg: "text-cyan-700 dark:text-cyan-300",
  },
  security: {
    bg: "bg-rose-500/14 dark:bg-rose-400/16",
    fg: "text-rose-700 dark:text-rose-300",
  },
  ai: {
    bg: "bg-violet-500/14 dark:bg-violet-400/18",
    fg: "text-violet-700 dark:text-violet-300",
  },
  torrent: {
    bg: "bg-emerald-500/14 dark:bg-emerald-400/16",
    fg: "text-emerald-700 dark:text-emerald-300",
  },
  firmware: {
    bg: "bg-orange-500/14 dark:bg-orange-400/16",
    fg: "text-orange-700 dark:text-orange-300",
  },
  binary: {
    bg: "bg-slate-500/12 dark:bg-slate-400/16",
    fg: "text-slate-600 dark:text-slate-300",
  },
};

export const CATEGORY_TONES: Record<Category, IconTone> = {
  documents: {
    bg: "bg-blue-500/14 dark:bg-blue-400/18",
    fg: "text-blue-700 dark:text-blue-300",
  },
  media: {
    bg: "bg-violet-500/14 dark:bg-violet-400/18",
    fg: "text-violet-700 dark:text-violet-300",
  },
  applications: {
    bg: "bg-indigo-500/14 dark:bg-indigo-400/18",
    fg: "text-indigo-700 dark:text-indigo-300",
  },
  compressed: {
    bg: "bg-amber-500/14 dark:bg-amber-400/16",
    fg: "text-amber-700 dark:text-amber-300",
  },
  others: {
    bg: "bg-slate-500/12 dark:bg-slate-400/16",
    fg: "text-slate-600 dark:text-slate-300",
  },
};

function resolveFileTone(
  family: FileExtensionFamily,
  category: Category,
): IconTone {
  if (family === "binary") {
    return CATEGORY_TONES[category];
  }
  return FAMILY_TONES[family];
}

function renderCategoryGlyph(category: Category, sizeClass: string) {
  switch (category) {
    case "documents":
      return <IconDescriptionOutline aria-hidden="true" className={sizeClass} />;
    case "media":
      return <IconMovieOutline aria-hidden="true" className={sizeClass} />;
    case "applications":
      return (
        <IconInstallDesktopOutline aria-hidden="true" className={sizeClass} />
      );
    case "compressed":
      return <IconFolderZipOutline aria-hidden="true" className={sizeClass} />;
    default:
      return <IconDraftOutline aria-hidden="true" className={sizeClass} />;
  }
}

function renderFamilyGlyph(
  family: FileExtensionFamily,
  category: Category,
  sizeClass: string,
) {
  switch (family) {
    case "archive":
      return <IconFolderZipOutline aria-hidden="true" className={sizeClass} />;
    case "disc":
      return <IconAlbumOutline aria-hidden="true" className={sizeClass} />;
    case "installer":
      return (
        <IconInstallDesktopOutline aria-hidden="true" className={sizeClass} />
      );
    case "mobile":
      return <IconPhoneAndroidOutline aria-hidden="true" className={sizeClass} />;
    case "package":
      return (
        <IconDeployedCodeOutline aria-hidden="true" className={sizeClass} />
      );
    case "terminal":
      return <IconTerminal aria-hidden="true" className={sizeClass} />;
    case "pdf":
      return <IconPictureAsPdfOutline aria-hidden="true" className={sizeClass} />;
    case "document":
      return <IconDescriptionOutline aria-hidden="true" className={sizeClass} />;
    case "spreadsheet":
      return <IconTableChartOutline aria-hidden="true" className={sizeClass} />;
    case "presentation":
      return <IconSlideshowOutline aria-hidden="true" className={sizeClass} />;
    case "ebook":
      return <IconMenuBookOutline aria-hidden="true" className={sizeClass} />;
    case "subtitle":
      return <IconSubtitlesOutline aria-hidden="true" className={sizeClass} />;
    case "video":
      return <IconMovieOutline aria-hidden="true" className={sizeClass} />;
    case "audio":
      return <IconAudioFileOutline aria-hidden="true" className={sizeClass} />;
    case "image":
      return <IconImageOutline aria-hidden="true" className={sizeClass} />;
    case "vector":
      return <IconDrawOutline aria-hidden="true" className={sizeClass} />;
    case "model3d":
      return <IconViewInArOutline aria-hidden="true" className={sizeClass} />;
    case "font":
      return <IconFontDownloadOutline aria-hidden="true" className={sizeClass} />;
    case "code":
      return <IconCode aria-hidden="true" className={sizeClass} />;
    case "data":
      return <IconCode aria-hidden="true" className={sizeClass} />;
    case "database":
      return <IconDatabaseOutline aria-hidden="true" className={sizeClass} />;
    case "security":
      return <IconKeyOutline aria-hidden="true" className={sizeClass} />;
    case "ai":
      return <IconMemory aria-hidden="true" className={sizeClass} />;
    case "torrent":
      return <IconHubOutline aria-hidden="true" className={sizeClass} />;
    case "firmware":
      return <IconShieldLockOutline aria-hidden="true" className={sizeClass} />;
    default:
      return renderCategoryGlyph(category, sizeClass);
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
  const tone = resolveFileTone(family, category);

  return (
    <span
      aria-hidden="true"
      className={`w-9 h-9 rounded-lg border-0 flex items-center justify-center shrink-0 ${tone.bg} ${tone.fg} ${className}`}
    >
      {renderFamilyGlyph(family, category, "w-[18px] h-[18px]")}
    </span>
  );
}
