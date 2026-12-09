import { useEffect, useId, useMemo, useRef, useState } from "react";
import { formatSpeed } from "../lib/format";

export interface SpeedChartProps {
  samples: number[];
  locale: string;
  height?: number;
  title: string;
  emptyLabel: string;
  currentLabel: string;
  avgLabel: string;
  peakLabel: string;
  className?: string;
}

export interface ChartPoint {
  x: number;
  y: number;
}

export interface SmoothChartGeometry {
  linePath: string;
  areaPath: string;
  points: ChartPoint[];
  lastPoint: ChartPoint | null;
  baselineY: number;
}

const DEFAULT_PLOT_WIDTH = 640;
const PAD_LEFT = 0;
const PAD_RIGHT = 6;
const PAD_TOP = 8;
const PAD_BOTTOM = 8;
const ANIMATION_DURATION_MS = 260;

function prefersReducedMotion(): boolean {
  if (
    typeof window === "undefined" ||
    typeof window.matchMedia !== "function"
  ) {
    return true;
  }
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

function easeOutCubic(t: number): number {
  const clamped = Math.max(0, Math.min(1, t));
  return 1 - (1 - clamped) ** 3;
}

/**
 * Generates monotone cubic Hermite (Fritsch-Carlson) SVG paths with zero left padding
 * so the curve aligns flush with the header text and flows smoothly without overshoot.
 */
export function buildSmoothChartGeometry(
  values: number[],
  width: number,
  height: number,
  scaleMaxInput?: number,
): SmoothChartGeometry {
  const safeWidth = Math.max(40, width);
  const safeHeight = Math.max(32, height);
  const innerWidth = Math.max(10, safeWidth - PAD_LEFT - PAD_RIGHT);
  const innerHeight = Math.max(10, safeHeight - PAD_TOP - PAD_BOTTOM);
  const baselineY = PAD_TOP + innerHeight;

  if (values.length === 0) {
    return {
      linePath: "",
      areaPath: "",
      points: [],
      lastPoint: null,
      baselineY,
    };
  }

  const maxVal = Math.max(scaleMaxInput ?? 0, ...values, 1);
  const points: ChartPoint[] =
    values.length === 1
      ? [
          {
            x: PAD_LEFT,
            y:
              PAD_TOP +
              innerHeight -
              (Math.max(0, values[0] ?? 0) / maxVal) * innerHeight,
          },
          {
            x: PAD_LEFT + innerWidth,
            y:
              PAD_TOP +
              innerHeight -
              (Math.max(0, values[0] ?? 0) / maxVal) * innerHeight,
          },
        ]
      : values.map((val, idx) => {
          const x = PAD_LEFT + (idx / (values.length - 1)) * innerWidth;
          const clamped = Math.max(0, val);
          const y = PAD_TOP + innerHeight - (clamped / maxVal) * innerHeight;
          return { x, y };
        });

  const first = points[0];
  if (!first) {
    return {
      linePath: "",
      areaPath: "",
      points,
      lastPoint: null,
      baselineY,
    };
  }

  const n = points.length;
  const lineParts: string[] = [`M ${first.x.toFixed(2)} ${first.y.toFixed(2)}`];

  const second = points[1];
  if (n === 2 && second) {
    lineParts.push(`L ${second.x.toFixed(2)} ${second.y.toFixed(2)}`);
  } else {
    // Fritsch-Carlson monotone cubic spline tangents
    const dxs: number[] = [];
    const slopes: number[] = [];
    for (let i = 0; i < n - 1; i++) {
      const p0 = points[i];
      const p1 = points[i + 1];
      if (!p0 || !p1) continue;
      const dx = p1.x - p0.x;
      const dy = p1.y - p0.y;
      dxs.push(dx);
      slopes.push(dx !== 0 ? dy / dx : 0);
    }

    const tangents: number[] = new Array(n).fill(0);
    tangents[0] = slopes[0] ?? 0;
    tangents[n - 1] = slopes[slopes.length - 1] ?? 0;

    for (let i = 1; i < n - 1; i++) {
      const sPrev = slopes[i - 1] ?? 0;
      const sNext = slopes[i] ?? 0;
      const dxPrev = dxs[i - 1] ?? 0;
      const dxNext = dxs[i] ?? 0;
      if (sPrev * sNext <= 0 || sPrev === 0 || sNext === 0) {
        tangents[i] = 0;
      } else {
        const w1 = 2 * dxNext + dxPrev;
        const w2 = dxNext + 2 * dxPrev;
        tangents[i] = (w1 + w2) / (w1 / sPrev + w2 / sNext);
      }
    }

    for (let i = 0; i < n - 1; i++) {
      const p0 = points[i];
      const p1 = points[i + 1];
      const dx = dxs[i] ?? 0;
      if (!p0 || !p1) continue;
      const t0 = tangents[i] ?? 0;
      const t1 = tangents[i + 1] ?? 0;
      const cp1x = p0.x + dx / 3;
      const cp1y = p0.y + (t0 * dx) / 3;
      const cp2x = p1.x - dx / 3;
      const cp2y = p1.y - (t1 * dx) / 3;
      lineParts.push(
        `C ${cp1x.toFixed(2)} ${cp1y.toFixed(2)}, ${cp2x.toFixed(2)} ${cp2y.toFixed(2)}, ${p1.x.toFixed(2)} ${p1.y.toFixed(2)}`,
      );
    }
  }

  const linePath = lineParts.join(" ");
  const lastPoint = points[points.length - 1] ?? null;
  const areaPath = lastPoint
    ? `${linePath} L ${lastPoint.x.toFixed(2)} ${baselineY.toFixed(2)} L ${first.x.toFixed(2)} ${baselineY.toFixed(2)} Z`
    : "";

  return { linePath, areaPath, points, lastPoint, baselineY };
}

function alignSourceSamples(prev: number[], nextLength: number): number[] {
  if (nextLength <= 0) return [];
  if (prev.length === nextLength) return prev;
  if (prev.length === 0) return new Array(nextLength).fill(0);
  if (prev.length < nextLength) {
    const padCount = nextLength - prev.length;
    const head = prev[0] ?? 0;
    return [...new Array(padCount).fill(head), ...prev];
  }
  return prev.slice(prev.length - nextLength);
}

/**
 * High-precision SVG transfer speed chart with 1:1 pixel scaling, flush-left alignment,
 * monotone cubic smoothing, and a geometrically round live endpoint marker.
 */
export function SpeedChart({
  samples,
  locale,
  height = 96,
  title,
  emptyLabel,
  currentLabel,
  avgLabel,
  peakLabel,
  className = "",
}: SpeedChartProps) {
  const gradientId = useId().replace(/:/g, "-");
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [plotWidth, setPlotWidth] = useState(DEFAULT_PLOT_WIDTH);
  const [animatedSamples, setAnimatedSamples] = useState<number[]>(samples);
  const renderedRef = useRef<number[]>(samples);
  const rafRef = useRef<number | null>(null);

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;

    const updateWidth = () => {
      const w = Math.round(el.getBoundingClientRect().width);
      if (w > 0) {
        setPlotWidth((prev) => (prev === w ? prev : w));
      }
    };

    updateWidth();

    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver((entries) => {
      for (const entry of entries) {
        const w = Math.round(entry.contentRect.width);
        if (w > 0) {
          setPlotWidth((prev) => (prev === w ? prev : w));
        }
      }
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    if (rafRef.current !== null) {
      cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
    }

    if (
      samples.length === 0 ||
      prefersReducedMotion() ||
      typeof requestAnimationFrame === "undefined"
    ) {
      renderedRef.current = samples;
      setAnimatedSamples(samples);
      return;
    }

    const from = alignSourceSamples(renderedRef.current, samples.length);
    const to = samples;
    const startTime = performance.now();

    const step = (now: number) => {
      const progress = Math.min(1, (now - startTime) / ANIMATION_DURATION_MS);
      const eased = easeOutCubic(progress);
      const nextFrame = to.map((targetVal, idx) => {
        const startVal = from[idx] ?? 0;
        return startVal + (targetVal - startVal) * eased;
      });
      renderedRef.current = nextFrame;
      setAnimatedSamples(nextFrame);
      if (progress < 1) {
        rafRef.current = requestAnimationFrame(step);
      } else {
        rafRef.current = null;
      }
    };

    rafRef.current = requestAnimationFrame(step);
    return () => {
      if (rafRef.current !== null) {
        cancelAnimationFrame(rafRef.current);
        rafRef.current = null;
      }
    };
  }, [samples]);

  const { current, avg, peak } = useMemo(() => {
    if (samples.length === 0) {
      return { current: 0, avg: 0, peak: 0 };
    }
    const last = samples[samples.length - 1] ?? 0;
    const total = samples.reduce((acc, v) => acc + v, 0);
    const max = Math.max(...samples, 1);
    return {
      current: last,
      avg: total / samples.length,
      peak: max,
    };
  }, [samples]);

  const displayValues = animatedSamples.length > 0 ? animatedSamples : samples;
  const geometry = useMemo(
    () =>
      buildSmoothChartGeometry(
        displayValues,
        plotWidth,
        height,
        Math.max(peak, ...displayValues, 1),
      ),
    [displayValues, plotWidth, height, peak],
  );

  const gridLines = [0.25, 0.5, 0.75];
  const innerHeight = Math.max(10, height - PAD_TOP - PAD_BOTTOM);

  return (
    <div
      className={`rounded-md border border-dd-border bg-dd-surface-low px-gutter-lg py-gutter-md flex flex-col gap-gutter-sm ${className}`.trim()}
    >
      <div className="flex flex-wrap items-center justify-between gap-gutter-sm">
        <span className="font-label text-label-md text-dd-text">{title}</span>
        <div className="flex flex-wrap items-center gap-gutter-md font-mono text-mono-xs text-dd-text-muted tabular-nums">
          <span>
            {currentLabel}:{" "}
            <strong className="text-dd-text font-medium">
              {formatSpeed(current, locale)}
            </strong>
          </span>
          <span>
            {avgLabel}:{" "}
            <strong className="text-dd-text-secondary font-medium">
              {formatSpeed(avg, locale)}
            </strong>
          </span>
          <span>
            {peakLabel}:{" "}
            <strong className="text-dd-text-secondary font-medium">
              {formatSpeed(peak, locale)}
            </strong>
          </span>
        </div>
      </div>

      {samples.length === 0 ? (
        <div
          style={{ height }}
          className="flex items-center justify-center rounded border border-dashed border-dd-border text-dd-text-muted font-body text-body-sm"
        >
          {emptyLabel}
        </div>
      ) : (
        <div ref={containerRef} className="w-full relative">
          <svg
            data-testid="speed-history-chart"
            width={plotWidth}
            height={height}
            viewBox={`0 0 ${plotWidth} ${height}`}
            role="img"
            aria-label={title}
            className="block w-full overflow-visible"
            style={{ height }}
          >
            <defs>
              <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
                <stop
                  offset="0%"
                  stopColor="var(--dd-primary)"
                  stopOpacity="0.16"
                />
                <stop
                  offset="100%"
                  stopColor="var(--dd-primary)"
                  stopOpacity="0.01"
                />
              </linearGradient>
            </defs>

            {gridLines.map((ratio) => {
              const y = PAD_TOP + innerHeight * ratio;
              return (
                <line
                  key={ratio}
                  x1={0}
                  y1={y}
                  x2={plotWidth - PAD_RIGHT}
                  y2={y}
                  stroke="var(--dd-border)"
                  strokeWidth="1"
                  strokeDasharray="3 3"
                />
              );
            })}

            {geometry.areaPath ? (
              <path d={geometry.areaPath} fill={`url(#${gradientId})`} />
            ) : null}

            {geometry.linePath ? (
              <path
                d={geometry.linePath}
                fill="none"
                stroke="var(--dd-primary)"
                strokeWidth="2"
                strokeLinecap="round"
                strokeLinejoin="round"
              />
            ) : null}

            {geometry.lastPoint ? (
              <circle
                cx={geometry.lastPoint.x}
                cy={geometry.lastPoint.y}
                r="3.5"
                fill="var(--dd-primary)"
                stroke="var(--dd-surface-low)"
                strokeWidth="1.5"
              />
            ) : null}
          </svg>
        </div>
      )}
    </div>
  );
}
