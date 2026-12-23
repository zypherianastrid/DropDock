import { useMemo } from "react";
import { Button } from "./Button";
import { IconChevronLeft, IconChevronRight } from "./Icons";

export interface PaginationBarProps {
  currentPage: number;
  totalItems: number;
  pageSize: number;
  onPageChange: (page: number) => void;
  rangeLabel: string;
  prevLabel: string;
  nextLabel: string;
  className?: string;
}

type PageToken = number | "ellipsis-left" | "ellipsis-right";

export function buildPaginationTokens(
  currentPage: number,
  totalPages: number,
): PageToken[] {
  if (totalPages <= 7) {
    return Array.from({ length: totalPages }, (_, i) => i + 1);
  }
  const tokens: PageToken[] = [1];
  const start = Math.max(2, currentPage - 1);
  const end = Math.min(totalPages - 1, currentPage + 1);

  if (start > 2) tokens.push("ellipsis-left");
  for (let p = start; p <= end; p += 1) {
    tokens.push(p);
  }
  if (end < totalPages - 1) tokens.push("ellipsis-right");
  tokens.push(totalPages);
  return tokens;
}

export function PaginationBar({
  currentPage,
  totalItems,
  pageSize,
  onPageChange,
  rangeLabel,
  prevLabel,
  nextLabel,
  className = "",
}: PaginationBarProps) {
  const safePageSize = Math.max(1, pageSize);
  const totalPages = Math.max(1, Math.ceil(totalItems / safePageSize));
  const safePage = Math.max(1, Math.min(currentPage, totalPages));

  const tokens = useMemo(
    () => buildPaginationTokens(safePage, totalPages),
    [safePage, totalPages],
  );

  if (totalItems <= safePageSize) return null;

  return (
    <nav
      aria-label="Pagination"
      data-testid="pagination-bar"
      className={`px-0 py-1 bg-transparent flex flex-wrap items-center justify-between gap-gutter-sm shrink-0 ${className}`.trim()}
    >
      <span className="font-mono text-mono-xs text-dd-text-muted tabular-nums">
        {rangeLabel}
      </span>
      <div className="flex items-center gap-gutter-xs">
        <Button
          size="sm"
          variant="secondary"
          aria-label={prevLabel}
          isDisabled={safePage <= 1}
          onPress={() => onPageChange(Math.max(1, safePage - 1))}
          className="h-8 px-3 py-0 leading-none shrink-0"
        >
          <IconChevronLeft aria-hidden="true" className="w-4 h-4 shrink-0" />
          <span>{prevLabel}</span>
        </Button>

        {tokens.map((tok) =>
          typeof tok === "number" ? (
            <Button
              key={tok}
              size="sm"
              variant={tok === safePage ? "primary" : "secondary"}
              aria-current={tok === safePage ? "page" : undefined}
              onPress={() => onPageChange(tok)}
              className="h-8 w-8 p-0 leading-none shrink-0 justify-center items-center"
            >
              <span className="font-mono text-mono-xs tabular-nums">
                {tok}
              </span>
            </Button>
          ) : (
            <span
              key={tok}
              aria-hidden="true"
              className="inline-flex items-center justify-center h-8 w-8 font-mono text-mono-xs text-dd-text-muted select-none shrink-0"
            >
              …
            </span>
          ),
        )}

        <Button
          size="sm"
          variant="secondary"
          aria-label={nextLabel}
          isDisabled={safePage >= totalPages}
          onPress={() => onPageChange(Math.min(totalPages, safePage + 1))}
          className="h-8 px-3 py-0 leading-none shrink-0"
        >
          <span>{nextLabel}</span>
          <IconChevronRight aria-hidden="true" className="w-4 h-4 shrink-0" />
        </Button>
      </div>
    </nav>
  );
}
