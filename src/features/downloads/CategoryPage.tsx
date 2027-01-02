import { useMemo, useState } from "react";
import type { SortDescriptor } from "react-aria-components";
import { useTranslation } from "react-i18next";
import { formatNumber } from "../../lib/format";
import { useAppSearch, useDownloadsData } from "../../lib/useAppData";
import { useAppStore } from "../../stores/appStore";
import {
  addToast,
  Badge,
  Button,
  EmptyState,
  IconAdd,
  IconDescriptionOutline,
  IconFolderOpenOutline,
  IconFolderZipOutline,
  IconInstallDesktopOutline,
  IconMoreHoriz,
  IconMovieOutline,
  IconSearch,
  IconSwapVert,
  Menu,
  type MenuEntry,
} from "../../ui";
import { DownloadQueueTable } from "./DownloadQueueTable";
import {
  type DownloadSortField,
  filterDownloadsBySearch,
  sortDownloads,
} from "./downloadFormatters";

type CategorySlug =
  | "documents"
  | "media"
  | "applications"
  | "compressed"
  | "others";

export interface CategoryPageProps {
  category: CategorySlug;
}

function renderCategoryEmptyIcon(category: CategorySlug, hasSearch: boolean) {
  const iconClass = "w-6 h-6 text-dd-text-muted";
  const inner = hasSearch ? (
    <IconSearch aria-hidden="true" className={iconClass} />
  ) : category === "documents" ? (
    <IconDescriptionOutline aria-hidden="true" className={iconClass} />
  ) : category === "media" ? (
    <IconMovieOutline aria-hidden="true" className={iconClass} />
  ) : category === "applications" ? (
    <IconInstallDesktopOutline aria-hidden="true" className={iconClass} />
  ) : category === "compressed" ? (
    <IconFolderZipOutline aria-hidden="true" className={iconClass} />
  ) : (
    <IconMoreHoriz aria-hidden="true" className={iconClass} />
  );

  return (
    <span className="w-12 h-12 rounded-xl bg-dd-surface-container border border-dd-border flex items-center justify-center">
      {inner}
    </span>
  );
}

const CATEGORY_SORT_FIELDS: DownloadSortField[] = [
  "added",
  "name",
  "size",
  "progress",
];

export function CategoryPage({ category }: CategoryPageProps) {
  const { t, i18n } = useTranslation();
  const { searchQuery } = useAppSearch();
  const { downloads, openDownloadFolder } = useDownloadsData();
  const openAddModal = useAppStore((s) => s.openAddModal);
  const [sortDescriptor, setSortDescriptor] = useState<SortDescriptor>({
    column: "added",
    direction: "descending",
  });

  const categoryName = t(`sidebar.${category}`);
  const categoryItems = useMemo(
    () => downloads.filter((d) => d.category === category),
    [category, downloads],
  );
  const displayedRows = useMemo(() => {
    const searched = filterDownloadsBySearch(categoryItems, searchQuery);
    const field = (sortDescriptor.column ?? "added") as DownloadSortField;
    const direction = sortDescriptor.direction ?? "descending";
    return sortDownloads(searched, field, direction);
  }, [categoryItems, searchQuery, sortDescriptor]);

  const countText = formatNumber(categoryItems.length, i18n.language);
  const currentSortField = (sortDescriptor.column ??
    "added") as DownloadSortField;

  const sortMenuItems: MenuEntry[] = CATEGORY_SORT_FIELDS.map((field) => ({
    id: field,
    label: t(`downloads.sortFields.${field}`),
  }));

  const handleSortMenuSelect = (id: string) => {
    const nextField = id as DownloadSortField;
    setSortDescriptor((prev) => ({
      column: nextField,
      direction:
        prev.column === nextField && prev.direction === "descending"
          ? "ascending"
          : "descending",
    }));
  };

  return (
    <div className="flex flex-col gap-gutter-xl flex-1 min-h-0 min-w-0 w-full">
      <div className="flex flex-wrap items-center justify-between gap-gutter-md shrink-0">
        <div className="flex items-center gap-gutter-md">
          <h1 className="font-headline text-headline-lg text-dd-text">
            {categoryName}
          </h1>
          <Badge>{t("pages.category.badge", { count: countText })}</Badge>
        </div>

        <div className="flex flex-wrap items-center gap-gutter-sm">
          <Button variant="primary" onPress={() => openAddModal()}>
            <IconAdd aria-hidden="true" className="w-4 h-4" />
            <span>{t("toolbar.newUrl")}</span>
          </Button>
          <Button
            variant="secondary"
            onPress={() =>
              void openDownloadFolder({ category }).catch((err) => {
                addToast({
                  title: err instanceof Error ? err.message : String(err),
                  tone: "error",
                });
              })
            }
          >
            <IconFolderOpenOutline aria-hidden="true" className="w-4 h-4" />
            <span>{t("toolbar.openFolder", { name: categoryName })}</span>
          </Button>
          <Menu
            aria-label="Sort category downloads"
            items={sortMenuItems}
            onAction={handleSortMenuSelect}
            trigger={
              <Button variant="secondary">
                <IconSwapVert aria-hidden="true" className="w-4 h-4" />
                <span>
                  {t("toolbar.sortBy", {
                    field: t(`downloads.sortFields.${currentSortField}`),
                  })}
                </span>
              </Button>
            }
          />
        </div>
      </div>

      {displayedRows.length === 0 ? (
        <div className="w-full flex-1 bg-dd-surface border border-dd-border rounded-lg shadow-[0_1px_2px_rgba(0,0,0,0.03)] dark:shadow-none flex items-center justify-center">
          <EmptyState
            icon={renderCategoryEmptyIcon(
              category,
              searchQuery.trim().length > 0,
            )}
            title={t("pages.category.emptyTitle", { category: categoryName })}
            description={t("pages.category.emptyDesc", {
              category: categoryName,
            })}
          />
        </div>
      ) : (
        <DownloadQueueTable
          rows={displayedRows}
          variant="category"
          sortDescriptor={sortDescriptor}
          onSortChange={setSortDescriptor}
          emptyState={
            <EmptyState
              icon={renderCategoryEmptyIcon(
                category,
                searchQuery.trim().length > 0,
              )}
              title={t("pages.category.emptyTitle", {
                category: categoryName,
              })}
              description={t("pages.category.emptyDesc", {
                category: categoryName,
              })}
            />
          }
        />
      )}
    </div>
  );
}
