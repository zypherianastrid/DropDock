import { type RefObject, useEffect, useState } from "react";

export interface UseViewportPageSizeOptions {
  /** Ref to the list/table container element whose top edge defines remaining viewport space. */
  containerRef: RefObject<HTMLElement | null>;
  /** Estimated height of a single row in CSS pixels. */
  rowHeight: number;
  /** Fixed vertical overhead inside the container (table header, border, padding). */
  headerHeight?: number;
  /** Vertical space reserved below the container (pagination bar + page bottom padding). */
  bottomReserve?: number;
  /** Minimum items shown per page even on very compact viewports. */
  minRows?: number;
  /** Maximum items shown per page even on ultra-tall monitors. */
  maxRows?: number;
  /** Fallback page size when viewport metrics are unavailable (e.g., SSR/tests). */
  fallbackRows?: number;
  /** Optional dependency key to trigger immediate re-measurement (e.g., route/view change). */
  recomputeKey?: string | number | boolean;
}

/**
 * Calculates how many list/table rows fit cleanly within the remaining viewport height
 * without triggering an outer vertical scrollbar.
 */
export function computeRowsForAvailableHeight(
  availableHeight: number,
  rowHeight: number,
  headerHeight = 40,
  bottomReserve = 76,
  minRows = 3,
  maxRows = 40,
): number {
  const usable = availableHeight - headerHeight - bottomReserve;
  if (!Number.isFinite(usable) || usable <= 0 || rowHeight <= 0) {
    return minRows;
  }
  const fit = Math.floor(usable / rowHeight);
  return Math.max(minRows, Math.min(maxRows, fit));
}

export function useViewportPageSize({
  containerRef,
  rowHeight,
  headerHeight = 40,
  bottomReserve = 76,
  minRows = 3,
  maxRows = 40,
  fallbackRows = 10,
  recomputeKey,
}: UseViewportPageSizeOptions): number {
  const [pageSize, setPageSize] = useState<number>(fallbackRows);

  useEffect(() => {
    void recomputeKey;
    const measure = () => {
      if (typeof window === "undefined" || window.innerHeight <= 0) return;
      const el = containerRef.current;
      if (!el) return;
      const rect = el.getBoundingClientRect();
      // When rendered in non-layout test environments (happy-dom), rect height/top are all 0.
      if (rect.top === 0 && rect.height === 0 && rect.width === 0) return;
      const available = Math.max(0, window.innerHeight - rect.top);
      const next = computeRowsForAvailableHeight(
        available,
        rowHeight,
        headerHeight,
        bottomReserve,
        minRows,
        maxRows,
      );
      setPageSize((prev) => (prev === next ? prev : next));
    };

    measure();
    const rafId =
      typeof requestAnimationFrame === "function"
        ? requestAnimationFrame(measure)
        : 0;
    window.addEventListener("resize", measure);

    let ro: ResizeObserver | undefined;
    if (typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(measure);
      if (containerRef.current) ro.observe(containerRef.current);
      if (document.body) ro.observe(document.body);
    }

    return () => {
      if (rafId && typeof cancelAnimationFrame === "function") {
        cancelAnimationFrame(rafId);
      }
      window.removeEventListener("resize", measure);
      ro?.disconnect();
    };
  }, [
    bottomReserve,
    containerRef,
    headerHeight,
    maxRows,
    minRows,
    recomputeKey,
    rowHeight,
  ]);

  return pageSize;
}
