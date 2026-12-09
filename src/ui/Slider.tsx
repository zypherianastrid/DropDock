import type { SliderProps as AriaSliderProps } from "react-aria-components";
import {
  Slider as AriaSlider,
  Label,
  SliderOutput,
  SliderThumb,
  SliderTrack,
} from "react-aria-components";

export interface SliderProps
  extends Omit<AriaSliderProps<number>, "className"> {
  label?: string;
  showOutput?: boolean;
  formatValue?: (value: number) => string;
  className?: string;
}

export function Slider({
  label,
  showOutput = true,
  formatValue,
  className = "",
  ...props
}: SliderProps) {
  return (
    <AriaSlider
      {...props}
      className={`flex flex-col gap-gutter-xs w-full ${className}`}
    >
      {label || showOutput ? (
        <div className="flex items-center justify-between gap-gutter-sm">
          {label ? (
            <Label className="font-label text-label-md text-dd-text">
              {label}
            </Label>
          ) : (
            <span />
          )}
          {showOutput ? (
            <SliderOutput className="font-mono text-mono-sm text-dd-text-muted tabular-nums">
              {({ state }) =>
                formatValue
                  ? formatValue(state.values[0] ?? 0)
                  : state.getThumbValueLabel(0)
              }
            </SliderOutput>
          ) : null}
        </div>
      ) : null}
      <SliderTrack className="relative h-5 w-full flex items-center cursor-pointer">
        {({ state }) => {
          const percent = state.getThumbPercent(0) * 100;
          return (
            <>
              <div className="w-full h-1.5 rounded-full bg-dd-surface-container overflow-hidden">
                <div
                  className="h-full bg-dd-primary rounded-full origin-left transition-transform duration-100 ease-state-change"
                  style={{ transform: `scaleX(${percent / 100})` }}
                />
              </div>
              <SliderThumb className="top-1/2 w-4 h-4 rounded-full bg-dd-surface border-2 border-dd-primary shadow-sm outline-none cursor-grab dragging:cursor-grabbing focus-visible:ring-2 focus-visible:ring-dd-primary focus-visible:ring-offset-1 transition-transform duration-100 ease-state-change dragging:scale-110" />
            </>
          );
        }}
      </SliderTrack>
    </AriaSlider>
  );
}
