import type { CalendarDate, Time } from "@internationalized/date";
import type {
  CalendarProps as AriaCalendarProps,
  DateFieldProps as AriaDateFieldProps,
  TimeFieldProps as AriaTimeFieldProps,
} from "react-aria-components";
import {
  Calendar as AriaCalendar,
  DateField as AriaDateField,
  TimeField as AriaTimeField,
  CalendarCell,
  CalendarGrid,
  CalendarGridBody,
  CalendarGridHeader,
  CalendarHeaderCell,
  CalendarHeading,
  DateInput,
  DateSegment,
  Label,
} from "react-aria-components";
import { IconButton } from "./Button";
import { IconChevronLeft, IconChevronRight } from "./Icons";

export interface DateFieldProps
  extends Omit<AriaDateFieldProps<CalendarDate>, "className" | "children"> {
  label?: string;
  className?: string;
}

export function DateField({ label, className = "", ...props }: DateFieldProps) {
  return (
    <AriaDateField
      {...props}
      className={`flex flex-col gap-gutter-xs ${className}`}
    >
      {label ? (
        <Label className="font-label text-label-md text-dd-text">{label}</Label>
      ) : null}
      <DateInput className="inline-flex items-center gap-0.5 px-gutter-md py-1.5 rounded bg-dd-surface-container border border-dd-border font-mono text-mono-sm text-dd-text focus-within:border-dd-outline focus-within:ring-2 focus-within:ring-dd-primary">
        {(segment) => (
          <DateSegment
            segment={segment}
            className="px-0.5 rounded-sm tabular-nums outline-none focus:bg-light-primary focus:text-light-on-primary dark:focus:bg-dark-primary dark:focus:text-dark-on-primary placeholder-shown:text-dd-text-muted"
          />
        )}
      </DateInput>
    </AriaDateField>
  );
}

export interface TimeFieldProps
  extends Omit<AriaTimeFieldProps<Time>, "className" | "children"> {
  label?: string;
  className?: string;
}

export function TimeField({ label, className = "", ...props }: TimeFieldProps) {
  return (
    <AriaTimeField
      {...props}
      className={`flex flex-col gap-gutter-xs ${className}`}
    >
      {label ? (
        <Label className="font-label text-label-md text-dd-text">{label}</Label>
      ) : null}
      <DateInput className="inline-flex items-center gap-0.5 px-gutter-md py-1.5 rounded bg-dd-surface-container border border-dd-border font-mono text-mono-sm text-dd-text focus-within:border-dd-outline focus-within:ring-2 focus-within:ring-dd-primary">
        {(segment) => (
          <DateSegment
            segment={segment}
            className="px-0.5 rounded-sm tabular-nums outline-none focus:bg-light-primary focus:text-light-on-primary dark:focus:bg-dark-primary dark:focus:text-dark-on-primary placeholder-shown:text-dd-text-muted"
          />
        )}
      </DateInput>
    </AriaTimeField>
  );
}

export interface CalendarProps
  extends Omit<AriaCalendarProps<CalendarDate>, "className" | "children"> {
  className?: string;
}

export function Calendar({ className = "", ...props }: CalendarProps) {
  return (
    <AriaCalendar
      {...props}
      className={`w-fit p-gutter-md rounded-lg bg-dd-surface border border-dd-border ${className}`}
    >
      <header className="flex items-center justify-between gap-gutter-sm mb-gutter-md">
        <IconButton
          slot="previous"
          aria-label="Previous month"
          className="w-7 h-7"
        >
          <IconChevronLeft className="w-4 h-4" />
        </IconButton>
        <CalendarHeading className="font-title text-title-sm text-dd-text" />
        <IconButton slot="next" aria-label="Next month" className="w-7 h-7">
          <IconChevronRight className="w-4 h-4" />
        </IconButton>
      </header>
      <CalendarGrid className="border-collapse">
        <CalendarGridHeader>
          {(day) => (
            <CalendarHeaderCell className="w-8 h-7 font-label text-label-sm text-dd-text-muted text-center">
              {day}
            </CalendarHeaderCell>
          )}
        </CalendarGridHeader>
        <CalendarGridBody>
          {(date) => (
            <CalendarCell
              date={date}
              className="w-8 h-8 rounded-sm flex items-center justify-center font-body text-body-sm tabular-nums cursor-pointer outline-none text-dd-text hover:bg-dd-surface-container selected:bg-light-primary selected:text-light-on-primary dark:selected:bg-dark-primary dark:selected:text-dark-on-primary outside-month:text-dd-text-muted/50 disabled:opacity-30 disabled:pointer-events-none focus-visible:ring-2 focus-visible:ring-dd-primary transition-colors duration-100 ease-state-change"
            />
          )}
        </CalendarGridBody>
      </CalendarGrid>
    </AriaCalendar>
  );
}
