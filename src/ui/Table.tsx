import type { ComponentProps, ReactNode } from "react";
import type { Key, Selection, SortDescriptor } from "react-aria-components";
import {
  Cell,
  Column,
  ColumnResizer,
  ResizableTableContainer,
  Row,
  Table,
  TableBody,
  TableHeader,
  TableLayout,
  Virtualizer,
} from "react-aria-components";

export interface TableColumnDef<T> {
  id: string;
  label: string;
  allowsSorting?: boolean;
  allowsResizing?: boolean;
  width?: ComponentProps<typeof Column>["width"];
  minWidth?: number;
  align?: "left" | "right";
  render: (row: T) => ReactNode;
}

export interface DataTableProps<T extends { id: string }> {
  "aria-label": string;
  columns: readonly TableColumnDef<T>[];
  rows: readonly T[];
  selectionMode?: "none" | "single" | "multiple";
  selectionBehavior?: "toggle" | "replace";
  selectedKeys?: Selection;
  onSelectionChange?: (keys: Selection) => void;
  sortDescriptor?: SortDescriptor;
  onSortChange?: (descriptor: SortDescriptor) => void;
  onRowAction?: (key: Key) => void;
  onRowContextMenu?: (row: T, point: { x: number; y: number }) => void;
  virtualized?: boolean;
  rowHeight?: number;
  maxHeight?: number | string;
  emptyState?: ReactNode;
  className?: string;
}

export function DataTable<T extends { id: string }>({
  "aria-label": ariaLabel,
  columns,
  rows,
  selectionMode = "none",
  selectionBehavior = "replace",
  selectedKeys,
  onSelectionChange,
  sortDescriptor,
  onSortChange,
  onRowAction,
  onRowContextMenu,
  virtualized = false,
  rowHeight = 56,
  maxHeight = 420,
  emptyState,
  className = "",
}: DataTableProps<T>) {
  const tableEl = (
    <Table
      aria-label={ariaLabel}
      selectionMode={selectionMode}
      selectionBehavior={
        selectionMode === "multiple" ? selectionBehavior : undefined
      }
      selectedKeys={selectedKeys}
      onSelectionChange={onSelectionChange}
      sortDescriptor={sortDescriptor}
      onSortChange={onSortChange}
      onRowAction={onRowAction}
      className="w-full text-left border-separate border-spacing-0 outline-none"
    >
      <TableHeader
        columns={columns as TableColumnDef<T>[]}
        className="sticky top-0 z-10 bg-dd-surface"
      >
        {(col) => {
          const isActions = col.id === "actions";
          return (
            <Column
              id={col.id}
              isRowHeader={col.id === columns[0]?.id}
              allowsSorting={col.allowsSorting}
              width={col.width}
              minWidth={col.minWidth}
              className={`group relative ${
                isActions
                  ? "px-2 lg:px-2.5 sticky right-0 z-20"
                  : "px-2 lg:px-3 xl:px-gutter-lg"
              } py-gutter-md font-label text-label-md text-dd-text-muted border-b border-dd-border bg-dd-surface select-none outline-none whitespace-nowrap ${
                col.align === "right" ? "text-right" : ""
              } ${col.allowsSorting ? "cursor-pointer hover:text-dd-text" : ""} focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-dd-primary`}
            >
              {({ allowsSorting, sortDirection }) => (
                <div
                  className={`flex items-center gap-gutter-xs ${
                    col.align === "right" ? "justify-end" : ""
                  }`}
                >
                  <span>{col.label}</span>
                  {allowsSorting ? (
                    <span
                      aria-hidden="true"
                      className={`font-mono text-label-sm ${
                        sortDirection ? "text-dd-text" : "opacity-40"
                      }`}
                    >
                      {sortDirection === "ascending"
                        ? "↑"
                        : sortDirection === "descending"
                          ? "↓"
                          : "↕"}
                    </span>
                  ) : null}
                  {col.allowsResizing ? (
                    <ColumnResizer
                      aria-label={`Resize ${col.label}`}
                      className="w-1.5 h-4 cursor-col-resize rounded-full bg-transparent hover:bg-dd-outline focus-visible:bg-dd-primary outline-none ml-auto"
                    />
                  ) : null}
                </div>
              )}
            </Column>
          );
        }}
      </TableHeader>
      <TableBody
        items={rows as T[]}
        renderEmptyState={() =>
          emptyState ? (
            <div className="p-gutter-xl text-center font-body text-body-sm text-dd-text-muted">
              {emptyState}
            </div>
          ) : null
        }
      >
        {(row) => (
          <Row
            id={row.id}
            columns={columns as TableColumnDef<T>[]}
            onContextMenu={
              onRowContextMenu
                ? (event) => {
                    event.preventDefault();
                    onRowContextMenu(row, {
                      x: event.clientX,
                      y: event.clientY,
                    });
                  }
                : undefined
            }
            className="group outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-dd-primary cursor-default"
          >
            {(col) => {
              const isActions = col.id === "actions";
              return (
                <Cell
                  className={`${
                    isActions
                      ? "px-2 lg:px-2.5"
                      : "px-2 lg:px-3 xl:px-gutter-lg"
                  } py-gutter-md align-middle border-b border-dd-border group-last:border-b-0 bg-dd-surface group-hover:bg-dd-surface-low group-selected:bg-dd-surface-container transition-colors duration-100 ease-state-change ${
                    col.align === "right" ? "text-right" : ""
                  } ${
                    isActions
                      ? "sticky right-0 z-10 overflow-visible whitespace-nowrap"
                      : "overflow-hidden"
                  }`}
                >
                  {col.render(row)}
                </Cell>
              );
            }}
          </Row>
        )}
      </TableBody>
    </Table>
  );

  if (virtualized) {
    return (
      <div
        className={`w-full bg-dd-surface border border-dd-border rounded-lg overflow-hidden shadow-[0_1px_2px_rgba(0,0,0,0.03)] dark:shadow-none ${className}`}
      >
        <section
          aria-label={ariaLabel}
          className="@container w-full focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-dd-primary"
        >
          <ResizableTableContainer
            className="w-full dropdock-scroll overflow-auto"
            style={{ maxHeight }}
          >
            <Virtualizer
              layout={TableLayout}
              layoutOptions={{ rowHeight, headingHeight: 40 }}
            >
              {tableEl}
            </Virtualizer>
          </ResizableTableContainer>
        </section>
      </div>
    );
  }

  return (
    <div
      className={`w-full bg-dd-surface border border-dd-border rounded-lg overflow-hidden shadow-[0_1px_2px_rgba(0,0,0,0.03)] dark:shadow-none ${className}`}
    >
      <section
        aria-label={ariaLabel}
        className="@container w-full focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-dd-primary"
      >
        <ResizableTableContainer className="w-full dropdock-scroll overflow-auto">
          {tableEl}
        </ResizableTableContainer>
      </section>
    </div>
  );
}
